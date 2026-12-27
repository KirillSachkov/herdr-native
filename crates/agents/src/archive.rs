//! Reduce a local record to the public parts of its messages. This is not a
//! resume transcript. No model context, arguments, credentials, tool output,
//! pictures, original IDs or actionable attachments belong in the result.
use crate::{Agent, attach, claude, list, text};
use serde_json::Value;
use std::collections::HashMap;
use talk::{Act, Body, Item, Reached, Said, Step, StepState, Time, clip};

#[derive(Default)]
pub struct Archive {
    items: Vec<(Source, Item)>,
    asked: HashMap<String, usize>,
    at: Time,
}

// Some Codex versions record the same message up to three times. Prefer
// completed display items, then old events, then the old response format.
#[derive(Clone, Copy, PartialOrd, Ord, PartialEq, Eq)]
enum Source {
    Response,
    Event,
    Display,
}

impl Archive {
    pub fn line(&mut self, agent: Agent, bytes: &[u8]) {
        let Ok(line) = serde_json::from_slice::<Value>(bytes) else {
            return;
        };
        if let Ok(stamp) = text(&line, "timestamp").parse::<jiff::Timestamp>() {
            self.at = stamp.as_millisecond().max(0) as u64;
        }
        match agent {
            Agent::Claude => self.claude(&line),
            Agent::Codex => self.codex(&line),
            Agent::Acp(_) => {}
        }
    }

    fn claude(&mut self, line: &Value) {
        if line["isSidechain"] == true || line["isMeta"] == true || line["isCompactSummary"] == true
        {
            return;
        }
        let content = &line["message"]["content"];
        match text(line, "type") {
            "user" if !list(content).any(|b| b["type"] == "tool_result") => {
                if let Some(said) = Self::message(content) {
                    if let Some(after) = line["parentUuid"].as_str() {
                        let at = *self.asked.entry(after.into()).or_insert(self.items.len());
                        self.items.truncate(at);
                        self.asked.retain(|_, v| *v <= at);
                    }
                    self.push(Source::Display, said);
                }
            }
            "assistant" => {
                if let Some(words) = content.as_str() {
                    self.answer(Source::Display, words);
                }
                for block in list(content) {
                    match text(block, "type") {
                        "text" => self.answer(Source::Display, text(block, "text")),
                        "tool_use" => self.step(text(block, "name")),
                        _ => {}
                    }
                }
            }
            "attachment"
                if line["attachment"]["type"] == "queued_command"
                    && line["attachment"]["commandMode"] == "prompt" =>
            {
                if let Some(Body::User(mut said)) = Self::message(&line["attachment"]["prompt"]) {
                    said.mid = true;
                    self.push(Source::Display, Body::User(said));
                }
            }
            _ => {}
        }
    }

    fn codex(&mut self, line: &Value) {
        let p = &line["payload"];
        let item = &p["item"];
        let (source, role, content) = match (text(line, "type"), text(p, "type")) {
            ("event_msg", "item_completed") => match text(item, "type") {
                "UserMessage" | "userMessage" => (Source::Display, "user", &item["content"]),
                "AgentMessage" | "agentMessage" => (
                    Source::Display,
                    "assistant",
                    item.get("content").unwrap_or(&item["text"]),
                ),
                "CommandExecution"
                | "FileChange"
                | "McpToolCall"
                | "WebSearch"
                | "ImageView"
                | "CollabAgentToolCall" => return self.step(text(item, "type")),
                "Extension" => return self.step(text(item, "kind")),
                _ => return,
            },
            ("event_msg", "user_message") => (Source::Event, "user", &p["message"]),
            ("event_msg", "agent_message") => (Source::Event, "assistant", &p["message"]),
            ("response_item", "message") => (Source::Response, text(p, "role"), &p["content"]),
            _ => return,
        };
        match role {
            "user" => {
                if let Some(body) = Self::message(content) {
                    self.push(source, body);
                }
            }
            "assistant" => {
                if let Some(words) = content.as_str() {
                    self.answer(source, words);
                }
                for block in list(content) {
                    if matches!(text(block, "type"), "text" | "Text" | "output_text") {
                        self.answer(source, text(block, "text"));
                    }
                }
            }
            _ => {}
        }
    }

    fn message(content: &Value) -> Option<Body> {
        let words = if content.is_array() {
            let blocks = list(content)
                .filter(|b| {
                    matches!(
                        text(b, "type"),
                        "input_text" | "text" | "Text" | "skill" | "mention"
                    )
                })
                .cloned()
                .collect();
            Value::Array(blocks)
        } else {
            content.clone()
        };
        let (mut text, paths) = attach::received(&words)
            .filter(claude::is_typed)
            .unwrap_or_default();
        if [
            "<environment_context>",
            "# AGENTS.md instructions",
            "<permissions instructions>",
            "<turn_aborted>",
            "<subagent_notification>",
            "<collaboration_mode>",
        ]
        .iter()
        .any(|m| text.trim_start().starts_with(m))
        {
            return None;
        }
        if text.is_empty() {
            if !paths.is_empty()
                || list(content).any(|b| {
                    matches!(
                        crate::text(b, "type"),
                        "image" | "localImage" | "input_image" | "Image"
                    )
                })
            {
                text = "[attachment]".into();
            } else {
                return None;
            }
        }
        Some(Body::User(Said {
            text,
            files: vec![],
            mid: false,
            reached: Reached::Taken,
            turn: None,
            transition: None,
        }))
    }

    fn answer(&mut self, source: Source, words: &str) {
        if !words.trim().is_empty() {
            self.push(source, Body::Text { text: words.into() });
        }
    }

    fn step(&mut self, name: &str) {
        if name.is_empty()
            || !name
                .chars()
                .all(|c| c.is_alphanumeric() || "._-:/".contains(c))
        {
            return;
        }
        let mut step = Step::new(Act::Other {
            name: clip(name, 100),
            input: String::new(),
        });
        step.state = StepState::Done;
        self.push(Source::Display, Body::Step(step));
    }

    fn push(&mut self, source: Source, body: Body) {
        self.items.push((
            source,
            Item {
                id: String::new(),
                at: self.at,
                end: None,
                over: false,
                body,
            },
        ));
    }

    pub fn finish(self) -> Vec<Item> {
        let mut user = Source::Response;
        let mut answer = Source::Response;
        for (src, i) in &self.items {
            match i.body {
                Body::User(_) => user = user.max(*src),
                Body::Text { .. } => answer = answer.max(*src),
                _ => {}
            }
        }
        let mut items: Vec<Item> = vec![];
        for (src, mut i) in self.items {
            match &i.body {
                Body::User(_) if src != user => continue,
                Body::Text { .. } if src != answer => continue,
                Body::User(said) if !said.mid => {
                    if let Some(prev) = items.last_mut() {
                        prev.over = true;
                    }
                }
                _ => {}
            }
            i.id = format!("item-{}", items.len());
            items.push(i);
        }
        if let Some(last) = items.last_mut() {
            last.over = true;
        }
        items
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn read(agent: Agent, events: &[Value]) -> Vec<Item> {
        let mut archive = Archive::default();
        for e in events {
            archive.line(agent, &serde_json::to_vec(e).unwrap());
        }
        let items = archive.finish();
        let data = serde_json::to_string(&items).unwrap();
        assert!(!data.contains("private"));
        items
    }

    #[test]
    fn only_the_displayed_branch_and_no_tool_data() {
        let items = read(
            Agent::Claude,
            &[
                json!({"type":"user","parentUuid":"root","message":{"content":"private"}}),
                json!({"type":"assistant","message":{"content":[{"type":"text","text":"private"}]}}),
                json!({"type":"user","parentUuid":"root","message":{"content":"shop\n[File: /private/test]\n<about-this-chat>private"}}),
                json!({"type":"attachment","attachment":{"type":"queued_command","commandMode":"prompt","prompt":"or site"}}),
                json!({"type":"assistant","message":{"content":[{"type":"thinking","thinking":"private"},{"type":"tool_use","name":"Read","input":{"path":"private"}}]}}),
                json!({"type":"user","message":{"content":[{"type":"tool_result","content":"private"}]}}),
                json!({"type":"user","message":{"content":"<system-reminder>private"}}),
                json!({"type":"user","isMeta":true,"message":{"content":"private"}}),
                json!({"type":"assistant","isSidechain":true,"message":{"content":"private"}}),
                json!({"type":"assistant","message":{"content":[{"type":"text","text":"OK"}]}}),
            ],
        );
        assert_eq!(items.len(), 4);
        assert!(matches!(&items[0].body, Body::User(s) if s.text=="shop" && s.files.is_empty()));
        assert!(matches!(&items[1].body, Body::User(s) if s.mid));
        assert!(matches!(&items[2].body, Body::Step(s) if s.out.is_empty()));
        assert!(items[3].over);
    }

    #[test]
    fn completed_codex_items_win_over_prompt_context_and_repeated_events() {
        let items = read(
            Agent::Codex,
            &[
                json!({"type":"response_item","payload":{"type":"message","role":"developer","content":"private"}}),
                json!({"type":"response_item","payload":{"type":"message","role":"user","content":"private"}}),
                json!({"type":"event_msg","payload":{"type":"user_message","message":"private"}}),
                json!({"type":"event_msg","timestamp":"2026-01-01T00:00:00Z","payload":{"type":"item_completed","item":{"type":"UserMessage","content":[{"type":"text","text":"Hello"},{"type":"image","url":"private"}]}}}),
                json!({"type":"event_msg","payload":{"type":"item_completed","item":{"type":"Reasoning","text":"private"}}}),
                json!({"type":"event_msg","payload":{"type":"item_completed","item":{"type":"CommandExecution","command":"private"}}}),
                json!({"type":"event_msg","payload":{"type":"agent_message","message":"private"}}),
                json!({"type":"event_msg","payload":{"type":"item_completed","item":{"type":"AgentMessage","content":[{"type":"Text","text":"Hi"}]}}}),
            ],
        );
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].at, 1767225600000);
        assert!(matches!(&items[0].body,Body::User(s) if s.text=="Hello"));
        assert!(matches!(&items[2].body,Body::Text{text} if text=="Hi"));
    }

    #[test]
    fn older_codex_records_are_still_readable() {
        let items = read(
            Agent::Codex,
            &[
                json!({"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"<environment_context>private"}]}}),
                json!({"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"Hello"}]}}),
                json!({"type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"Hi"}]}}),
            ],
        );
        assert_eq!(items.len(), 2);
    }
}

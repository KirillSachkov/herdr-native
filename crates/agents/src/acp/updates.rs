//! Notifications and reverse RPCs for one ACP session.
use super::*;
use talk::{Act, Ask, AskWhat, Grant, Granted, Span, StepState, Task, TaskState};

fn action(tool: &Value) -> Act {
    let path = || {
        tool["locations"][0]["path"]
            .as_str()
            .or_else(|| tool["rawInput"]["path"].as_str())
            .unwrap_or_default()
            .into()
    };
    let title = text(tool, "title").to_string();
    match text(tool, "kind") {
        "read" => Act::Read { path: path() },
        "edit" => Act::Edit { path: path() },
        "execute" => Act::Run {
            command: tool["rawInput"]["command"]
                .as_str()
                .unwrap_or(&title)
                .into(),
            about: title,
        },
        "search" => Act::Search {
            what: title,
            place: path(),
        },
        "fetch" => Act::Web { what: title },
        _ => Act::Other {
            name: title,
            input: tool
                .get("rawInput")
                .map(Value::to_string)
                .unwrap_or_default(),
        },
    }
}
fn option<'a>(line: &'a Value, kind: &str) -> Option<&'a str> {
    list(&line["params"]["options"]).find(|o| o["kind"] == kind)?["optionId"].as_str()
}

impl Acp {
    pub(super) fn decide(line: &Value, answer: &Answer) -> Value {
        let kind = match answer {
            Answer::Allow => "allow_once",
            Answer::Always => "allow_always",
            Answer::Deny(_) | Answer::Chosen(_) => "reject_once",
        };
        let outcome = match option(line, kind) {
            Some(id) => json!({"outcome":"selected","optionId":id}),
            None => json!({"outcome":"cancelled"}),
        };
        json!({"jsonrpc":"2.0","id":line["id"],"result":{"outcome":outcome}})
    }
    pub(super) fn permission(&mut self, line: &Value, out: &mut Heard) {
        let params = &line["params"];
        let key = line["id"].to_string();
        let tool = &params["toolCall"];
        let kind = text(tool, "kind");
        let way = self.agent.profile().access(self.access);
        let mode = way.map(|w| w.id).unwrap_or("ask");
        let answer = if self.active.is_none()
            || self.cancelled
            || params["sessionId"].as_str() != self.session.as_deref()
            || mode == "plan"
        {
            Some(Answer::Deny(String::new()))
        } else if (mode == "full" || mode == "edits" && kind == "edit")
            && option(line, "allow_once").is_some()
        {
            Some(Answer::Allow)
        } else {
            None
        };
        if let Some(answer) = answer {
            self.replies.push_back(Self::decide(line, &answer));
            return;
        }
        let always = option(line, "allow_always").map(|_| {
            vec![Grant {
                what: Granted::Same,
                span: Span::Session,
            }]
        });
        self.permissions.insert(key.clone(), line.clone());
        out.tell(Event::Asked(Ask {
            id: key,
            from: None,
            what: AskWhat::Leave {
                act: action(tool),
                why: text(tool, "title").into(),
                edits: vec![],
                always,
                only_no: option(line, "allow_once").is_none(),
                rights: vec![],
            },
        }));
    }

    pub(super) fn update(&mut self, params: &Value, out: &mut Heard) {
        let update = &params["update"];
        if self.session.is_some() && self.session.as_deref() != params["sessionId"].as_str() {
            return;
        }
        let kind = text(update, "sessionUpdate");
        match kind {
            "available_commands_update" => {
                self.commands = list(&update["availableCommands"])
                    .filter_map(|v| {
                        Some(Command {
                            name: v["name"].as_str()?.trim_start_matches('/').into(),
                            about: text(v, "description").into(),
                            first: true,
                        })
                    })
                    .collect();
                self.offers(out);
            }
            "config_option_update" => {
                self.offered.renew(&update["configOptions"]);
                self.offers(out);
            }
            "current_mode_update" => self.offered.moded(text(update, "currentModeId")),
            "session_info_update" => {
                if let Some(title) = update["title"].as_str().filter(|s| !s.is_empty()) {
                    out.tell(Event::Title(title.into()));
                }
            }
            "usage_update" => {
                if let Some(used) = update["used"].as_u64() {
                    out.tell(Event::Context {
                        used,
                        window: update["size"].as_u64(),
                    });
                }
            }
            // session/load replays old messages. The journal already holds them.
            _ if self.active.is_none() => {}
            "agent_message_chunk" | "agent_thought_chunk" => {
                let thought = kind == "agent_thought_chunk";
                let more = text(&update["content"], "text");
                if more.is_empty() {
                    return;
                }
                if self.thought != Some(thought) {
                    self.thought = Some(thought);
                    self.paragraph += 1;
                }
                out.tell(Event::Grew {
                    id: format!(
                        "{}:{}",
                        self.active.as_deref().unwrap_or_default(),
                        self.paragraph
                    ),
                    thought,
                    more: more.into(),
                });
            }
            "tool_call" | "tool_call_update" => {
                self.thought = None;
                let Some(key) = update["toolCallId"].as_str() else {
                    return;
                };
                let id = format!("{}:{key}", self.active.as_deref().unwrap_or_default());
                let tool = self.tools.entry(key.into()).or_insert_with(|| json!({}));
                for (k, v) in update.as_object().into_iter().flatten() {
                    if !v.is_null() {
                        tool[k] = v.clone()
                    }
                }
                out.tell(Event::Step {
                    id: id.clone(),
                    act: action(tool),
                    edits: vec![],
                });
                let state = match text(tool, "status") {
                    "completed" => StepState::Done,
                    "failed" => StepState::Failed,
                    "cancelled" => StepState::Stopped,
                    _ => return,
                };
                let words = list(&tool["content"])
                    .filter_map(|c| c["content"]["text"].as_str())
                    .collect::<Vec<_>>()
                    .join("\n");
                let words = if words.is_empty() {
                    tool["rawOutput"].as_str().unwrap_or_default().into()
                } else {
                    words
                };
                out.tell(Event::StepEnded {
                    id,
                    state,
                    out: words,
                    edits: None,
                    pictures: vec![],
                    answers: vec![],
                });
                self.tools.remove(key);
            }
            "plan" => {
                let tasks = list(&update["entries"])
                    .enumerate()
                    .map(|(i, v)| Task {
                        id: i.to_string(),
                        text: text(v, "content").into(),
                        state: match text(v, "status") {
                            "completed" => TaskState::Done,
                            "in_progress" => TaskState::Now,
                            _ => TaskState::Todo,
                        },
                    })
                    .collect();
                out.tell(Event::Tasks(tasks));
            }
            _ => {}
        }
    }
}

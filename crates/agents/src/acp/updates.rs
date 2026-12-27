//! Notifications and reverse RPCs for one ACP session.
use super::*;
use talk::{Act, Hold, Note, RetryWhy, StepState, Task, TaskState};

fn picture(block: &Value) -> Option<String> {
    if block["type"] != "image" {
        return None;
    }
    let mime = block["mimeType"].as_str()?;
    if !matches!(
        mime,
        "image/png" | "image/jpeg" | "image/webp" | "image/gif"
    ) {
        return None;
    }
    let data = block["data"].as_str().filter(|s| !s.is_empty())?;
    Some(format!("data:{mime};base64,{data}"))
}

fn tasks(rows: &Value) -> Vec<Task> {
    list(rows)
        .enumerate()
        .filter_map(|(i, row)| {
            Some(Task {
                id: i.to_string(),
                text: row["content"]
                    .as_str()
                    .or_else(|| row["text"].as_str())?
                    .into(),
                state: match text(row, "status") {
                    "done" | "completed" => TaskState::Done,
                    "in_progress" | "inProgress" => TaskState::Now,
                    _ => TaskState::Todo,
                },
            })
        })
        .collect()
}

pub(super) fn retry_status(p: &Value, out: &mut Heard) {
    if p["active"] == false {
        out.tell(Event::Freed);
        return;
    }
    let code = p["statusCode"]
        .as_u64()
        .or_else(|| p["error"]["status"].as_u64());
    let why = match code {
        Some(429) => RetryWhy::TooMany,
        Some(500..) => RetryWhy::Overloaded,
        None if p["errorMessage"].is_null() && p["error"]["message"].is_null() => RetryWhy::Offline,
        _ => RetryWhy::Failed,
    };
    let until = p["retryAt"].as_u64().or_else(|| {
        u64::try_from(
            p["nextRetryAt"]
                .as_str()?
                .parse::<jiff::Timestamp>()
                .ok()?
                .as_millisecond(),
        )
        .ok()
    });
    out.tell(Event::Held(Hold::Retry {
        why,
        detail: crate::retry_detail(text(p, "errorMessage"))
            .or_else(|| crate::retry_detail(text(&p["error"], "message"))),
        count: p["attempt"].as_u64(),
        max: p["maxRetries"].as_u64(),
        until,
    }));
}
fn retry(words: &str, at: Time) -> Option<Hold> {
    let (progress, body) = words.strip_prefix("[Retry ")?.split_once(']')?;
    let (n, max) = progress.split_once('/')?;
    let secs = body
        .rsplit_once("Retrying in ")?
        .1
        .trim_end_matches('.')
        .strip_suffix('s')?
        .parse::<u64>()
        .ok()?;
    Some(Hold::Retry {
        detail: body
            .rsplit_once("Retrying in ")
            .and_then(|(msg, _)| crate::retry_detail(msg)),
        why: if body.contains("429") {
            RetryWhy::TooMany
        } else {
            RetryWhy::Failed
        },
        count: n.parse().ok(),
        max: max.parse().ok(),
        until: Some(at.saturating_add(secs.saturating_mul(1000))),
    })
}

fn merge(tool: &mut Value, update: &Value) {
    for (k, v) in update.as_object().into_iter().flatten() {
        if v.is_null() {
            continue;
        }
        if k == "rawInput"
            && let (Some(previous), Some(fields)) = (
                tool.get_mut(k).and_then(Value::as_object_mut),
                v.as_object(),
            )
        {
            previous.extend(fields.clone());
        } else if k == "content" && v.is_array() {
            let mut rows = v.as_array().unwrap().clone();
            for diff in list(&tool[k]).filter(|item| item["type"] == "diff") {
                if !rows
                    .iter()
                    .any(|r| r["type"] == "diff" && r["path"] == diff["path"])
                {
                    rows.push(diff.clone());
                }
            }
            tool[k] = Value::Array(rows);
        } else if !(k == "locations" && v.as_array().is_some_and(Vec::is_empty)) {
            tool[k] = v.clone();
        }
    }
}

/// Shell adapters can echo the command, pad the terminal transcript or
/// wrap a second copy of the output for the model. Keep actual JSON output.
fn output(tool: &Value) -> String {
    let raw = &tool["rawOutput"];
    let command = tool["rawInput"]["command"].as_str().unwrap_or("").trim();
    let bare = (raw["type"] == "shell_result")
        .then(|| raw["output"].as_str())
        .flatten();
    let displayed;
    let words = if let Some(bare) = bare {
        bare
    } else {
        displayed = list(&tool["content"])
            .filter_map(|item| item["content"]["text"].as_str())
            .filter(|s| {
                !s.starts_with("[current working directory")
                    && (command.is_empty() || s.trim().trim_start_matches("$ ") != command)
            })
            .collect::<Vec<_>>()
            .join("\n");
        if displayed.trim().is_empty() {
            raw.as_str()
                .or_else(|| {
                    ["output", "stdout", "text", "error"]
                        .iter()
                        .filter_map(|k| raw[*k].as_str())
                        .find(|s| !s.is_empty())
                })
                .unwrap_or("")
        } else {
            &displayed
        }
    };
    let words = words.trim_end();
    let body = words
        .rsplit_once('\n')
        .filter(|(_, end)| end.starts_with("<shellId: ") && end.ends_with('>'))
        .map_or(words, |(body, _)| body);
    let mut cleaned = String::with_capacity(body.len());
    for line in body.lines() {
        cleaned.push_str(line.trim_end());
        cleaned.push('\n');
    }
    talk::clip_middle(cleaned.trim_end())
}

pub(super) fn action(tool: &Value, targets: &targets::Targets) -> Act {
    let path = || targets.paths.first().copied().unwrap_or_default().into();
    let title = text(tool, "title").to_string();
    let named = [&tool["_meta"]["toolName"], &tool["name"], &tool["title"]]
        .into_iter()
        .find_map(Value::as_str)
        .unwrap_or_default()
        .to_ascii_lowercase()
        .replace('_', "");
    let kind = match named.as_str() {
        "write" | "writefile" | "createfile" => "write",
        "readfile" | "read" => "read",
        "replace" | "edit" | "editfile" | "multiedit" | "applypatch" => "edit",
        "bash" | "shell" | "runshellcommand" | "executecommand" => "execute",
        "glob" | "grep" | "searchfiles" => "search",
        "websearch" | "webfetch" => "fetch",
        "task" | "spawnagent" => "agent",
        "todowrite" | "writetodos" => "tasks",
        _ => text(tool, "kind"),
    };
    match kind {
        "write" => Act::Write { path: path() },
        "agent" => Act::Agent {
            about: title,
            prompt: text(&tool["rawInput"], "prompt").into(),
        },
        "tasks" => Act::Tasks,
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
impl Acp {
    pub(super) fn live_update(
        &mut self,
        p: &Value,
        at: Time,
        settings: &Settings,
        out: &mut Heard,
    ) {
        let kind = text(&p["update"], "sessionUpdate");
        let before = if kind == "config_option_update" {
            self.offered.now("model")
        } else {
            None
        };
        self.update(p, at, out);
        if !self.current(p) || !matches!(kind, "current_mode_update" | "config_option_update") {
            return;
        }
        if kind == "config_option_update"
            && settings.model == before
            && let Some(model) = self.offered.now("model")
            && Some(&model) != before.as_ref()
        {
            out.model = Some(model);
        }
        let row = self.agent.profile();
        let Some(mode) = self.offered.now("mode").filter(|m| !m.is_empty()) else {
            return;
        };
        if settings.access != self.access || row.access(self.access).is_some_and(|w| w.mode == mode)
        {
            return;
        }
        let maps = |a: &Access| {
            row.access(Some(*a))
                .is_some_and(|w| w.mode == mode && w.set.is_none() && !w.rules && w.env.is_none())
        };
        if let Some(choice) = row.allowed().into_iter().find(maps)
            && choice != Access::Full
        {
            out.access = Some(choice);
            // A notification may restrict a running turn but never grant new rights.
            if choice < self.access.unwrap_or(Access::Ask) {
                self.access = Some(choice);
            }
        }
    }

    pub(super) fn update(&mut self, params: &Value, at: Time, out: &mut Heard) {
        let update = &params["update"];
        if self.session.is_some() && self.session.as_deref() != params["sessionId"].as_str() {
            return;
        }
        let kind = text(update, "sessionUpdate");
        let turn = self.active.as_deref().or(self.finished.as_deref());
        match kind {
            "available_commands_update" => {
                self.commands = list(&update["availableCommands"])
                    .filter_map(|v| {
                        let name = v["name"].as_str()?.trim().trim_start_matches('/');
                        if name.is_empty()
                            || name.contains(char::is_whitespace)
                            || matches!(
                                name.to_ascii_lowercase().replace('_', "-").as_str(),
                                "allow-all"
                                    | "always-approve"
                                    | "permissions"
                                    | "autopilot"
                                    | "yolo"
                            )
                        {
                            return None;
                        }
                        Some(Command {
                            name: name.into(),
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
                if self.active.is_some()
                    && let Some(retry) = update["_meta"].get("opencode/retry")
                {
                    if retry.is_null() {
                        out.tell(Event::Freed)
                    } else {
                        retry_status(retry, out)
                    }
                }
                if let Some(title) = update["title"].as_str().map(attach::titled).filter(|s| {
                    !s.is_empty()
                        && !s.starts_with("New session")
                        && !s.starts_with("New Agent")
                        && !matches!(*s, "Untitled" | "New Chat" | "New chat")
                }) {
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
            // Ignore session/load replay. After a successful turn only
            // accept content, never a new plan, retry or prompt for access.
            _ if self.active.is_none()
                && (turn.is_none()
                    || !matches!(
                        kind,
                        "agent_message_chunk"
                            | "agent_thought_chunk"
                            | "tool_call"
                            | "tool_call_update"
                    )) => {}
            "agent_message_chunk" | "agent_thought_chunk" => {
                let thought = kind == "agent_thought_chunk";
                let more = text(&update["content"], "text");
                if let Some(data) = picture(&update["content"]) {
                    self.paragraph += 1;
                    self.thought = None;
                    let id = format!("{}:image:{}", turn.unwrap_or_default(), self.paragraph);
                    out.tell(Event::Step {
                        id: id.clone(),
                        act: Act::Picture {
                            prompt: String::new(),
                        },
                        edits: vec![],
                    });
                    out.tell(Event::StepEnded {
                        id,
                        state: StepState::Done,
                        out: String::new(),
                        edits: None,
                        pictures: vec![data],
                        answers: vec![],
                    });
                    return;
                }
                if more.is_empty() || more.starts_with("[MODE_UPDATE]") {
                    return;
                }
                if let Some(hold) = retry(more, at) {
                    if self.active.is_some() {
                        out.tell(Event::Held(hold));
                    }
                    return;
                }
                let msg = text(update, "messageId");
                if self.thought != Some(thought)
                    || !msg.is_empty() && !self.message_id.is_empty() && self.message_id != msg
                {
                    if more.trim().is_empty() {
                        return;
                    }
                    self.thought = Some(thought);
                    self.paragraph += 1;
                    self.message_id.clear();
                }
                if !msg.is_empty() && self.message_id.is_empty() {
                    self.message_id = msg.into();
                }
                out.tell(Event::Grew {
                    id: format!("{}:{}", turn.unwrap_or_default(), self.paragraph),
                    thought,
                    more: more.into(),
                });
            }
            "tool_call" | "tool_call_update" => {
                self.thought = None;
                let Some(key) = update["toolCallId"].as_str() else {
                    return;
                };
                let id = format!("{}:tool:{key}", turn.unwrap_or_default());
                let tool = self.tools.entry(key.into()).or_insert_with(|| json!({}));
                merge(tool, update);
                let running = !matches!(text(tool, "status"), "completed" | "failed" | "cancelled");
                if running
                    && tool["rawInput"].is_null()
                    && let Some([item]) = tool["content"].as_array().map(Vec::as_slice)
                    && let Some(s) = item["content"]["text"]
                        .as_str()
                        .filter(|s| s.starts_with('{'))
                {
                    if let Ok(Value::Object(fields)) = serde_json::from_str(s) {
                        tool["rawInput"] = Value::Object(fields);
                    }
                    // An incomplete argument fragment must not survive a
                    // later completion containing no content of its own.
                    tool["content"] = Value::Null;
                }
                let mut targets = targets::Targets::default();
                targets.include(tool);
                let act = action(tool, &targets);
                let read_picture = match &act {
                    Act::Read { path }
                        if tool["status"] == "completed" && talk::is_picture(path) =>
                    {
                        Some(
                            std::path::Path::new(&self.folder)
                                .join(path)
                                .to_string_lossy()
                                .into_owned(),
                        )
                    }
                    _ => None,
                };
                if self.active.is_some()
                    && matches!(act, Act::Tasks)
                    && !self.native_tasks
                    && tool["status"] != "failed"
                    && tool["rawInput"]["todos"].is_array()
                {
                    out.tell(Event::Tasks(tasks(&tool["rawInput"]["todos"])));
                }
                out.tell(Event::Step {
                    id: id.clone(),
                    act,
                    edits: targets.edits,
                });
                let state = match text(tool, "status") {
                    "completed" => StepState::Done,
                    "failed" => StepState::Failed,
                    "cancelled" => StepState::Stopped,
                    _ => return,
                };
                let words = output(tool);
                let mut pictures: Vec<_> = list(&tool["content"])
                    .filter_map(|c| picture(&c["content"]))
                    .take(8)
                    .collect();
                if pictures.is_empty() {
                    pictures.extend(read_picture);
                }
                out.tell(Event::StepEnded {
                    id,
                    state,
                    out: words,
                    edits: None,
                    pictures,
                    answers: vec![],
                });
                self.tools.remove(key);
            }
            "plan" => {
                self.native_tasks = true;
                out.tell(Event::Tasks(tasks(&update["entries"])));
            }
            "notice" => {
                if let Some(message) = [
                    &update["message"],
                    &update["text"],
                    &update["content"]["text"],
                ]
                .into_iter()
                .find_map(Value::as_str)
                .filter(|m| !m.is_empty())
                {
                    out.tell(Event::Note(Note::Warning {
                        text: talk::clip(message, 600),
                    }));
                }
            }
            "compaction_update" => match text(update, "status") {
                "in_progress" => out.tell(Event::Held(Hold::Compact)),
                status => {
                    out.tell(Event::Freed);
                    match status {
                        "completed" => out.tell(Event::Note(Note::Compacted {
                            from: None,
                            to: None,
                        })),
                        "failed" => out.tell(Event::Note(Note::CompactFailed {
                            why: text(update, "message").into(),
                        })),
                        _ => {}
                    }
                }
            },
            "user_message_chunk" => {}
            _ => out.tell(Event::Unknown(format!("update {kind}"))),
        }
    }
}

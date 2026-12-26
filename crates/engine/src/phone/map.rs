//! Projection for the existing mobile web app. Never serialize a whole
//! AgentRow, file attachment, agent command or local journal to the relay.
use crate::engine::history::step;
use serde_json::{Value, json};
use std::path::Path;
use talk::{
    wire::{AgentRow, Row},
    *,
};

fn modes(row: &AgentRow) -> Vec<Access> {
    row.acp
        .as_ref()
        .map(|a| a.modes.clone())
        .unwrap_or_else(|| vec![Access::Ask, Access::Edits, Access::Plan, Access::Full])
}

pub fn catalogue(row: &AgentRow) -> Value {
    let models: Vec<_> = row
        .models
        .iter()
        .filter(|m| !m.id.is_empty() && m.id != "default")
        .map(|m| {
            let speeds: Vec<_> = m
                .speeds
                .iter()
                .map(|(id, name)| json!({"id":id,"name":name}))
                .collect();
            let mut v = json!({"id":m.id,"name":m.name,"speeds":speeds});
            if !m.efforts.is_empty() {
                v["efforts"] = json!(m.efforts);
            }
            v
        })
        .collect();
    let access: Vec<_> = modes(row).into_iter().map(|id| json!({"id":id})).collect();
    json!({"mode":row.usual.access,"modes":access,"model":row.usual.model,"effort":row.usual.effort,
        "speed":row.usual.speed,"discover":row.installed && row.acp.is_some(),"models":models})
}

pub fn choose(r: &Row, agent: &AgentRow, msg: &Value) -> Option<Settings> {
    if msg["agent"] != r.agent || agent.agent != r.agent {
        return None;
    }
    let mut s = r.settings.clone();
    if msg["op"] == "chat.access" {
        let value: Access = serde_json::from_value(msg["value"].clone()).ok()?;
        s.access = Some(*modes(agent).iter().find(|&&mode| mode == value)?);
        return Some(s);
    }
    let id = msg["model"]
        .as_str()
        .filter(|s| !s.is_empty() && *s != "default")?;
    let model = agent.models.iter().find(|m| m.id == id)?;
    let speed = |v: &str| v == "default" || model.speeds.iter().any(|(i, _)| i == v);
    if msg["op"] == "chat.model" {
        if !model.efforts.is_empty()
            && s.effort
                .as_ref()
                .is_some_and(|e| !model.efforts.contains(e))
        {
            s.effort = None;
        }
        if s.speed
            .as_ref()
            .or(agent.usual.speed.as_ref())
            .is_some_and(|v| !speed(v))
        {
            s.speed = Some("default".into());
        }
        s.model = Some(id.into());
    } else {
        if s.model
            .as_ref()
            .or(agent.usual.model.as_ref())
            .map(String::as_str)
            != Some(id)
        {
            return None;
        }
        let value = msg["value"].as_str()?;
        match msg["field"].as_str()? {
            "effort" if model.efforts.iter().any(|v| v == value) => s.effort = Some(value.into()),
            "speed" if !model.speeds.is_empty() && speed(value) => s.speed = Some(value.into()),
            _ => return None,
        }
    }
    Some(s)
}

fn ask(a: &Ask) -> Value {
    let mut choices = vec![json!({"id":"allow","label":"Allow"})];
    let mut v = match &a.what {
        AskWhat::Questions { questions } => {
            let list: Vec<_> = questions
                .iter()
                .map(|q| {
                    let options: Vec<_> = q
                        .options
                        .iter()
                        .map(|o| json!({"label":o.label,"description":o.about}))
                        .collect();
                    json!({"id":q.id,"text":q.text,"options":options,"multi":q.many})
                })
                .collect();
            return json!({"kind":"question","id":a.id,"questions":list});
        }
        AskWhat::Leave {
            act,
            edits,
            why,
            always,
            only_no,
            rights,
            choices: grants,
        } => {
            if !grants.is_empty() {
                choices = grants
                    .iter()
                    .enumerate()
                    .map(|(i, (_, label))| json!({"id":format!("grant-{i}"),"label":label}))
                    .collect();
            } else if *only_no {
                choices.clear();
            } else if always.is_some() {
                choices.push(json!({"id":"always","label":"Always allow"}));
            }
            let detail = match act {
                Act::Other { input, .. } => input.clone(),
                _ if !rights.is_empty() => json!(rights).to_string(),
                _ => String::new(),
            };
            json!({"title":step(act),"about":why,"detail":detail,"diff":edits})
        }
        AskWhat::Rights { rights, why } => {
            choices.push(json!({"id":"always","label":"Allow for session"}));
            json!({"title":"Permissions","about":why,"detail":json!(rights).to_string()})
        }
        AskWhat::Plan { text } => json!({"title":"Plan","detail":text}),
    };
    choices.push(json!({"id":"deny","label":"Deny"}));
    v["choices"] = json!(choices);
    v["id"] = json!(a.id);
    v
}

pub fn answer(a: &Ask, msg: &Value) -> Option<Answer> {
    if msg["ask"] != a.id {
        return None;
    }
    let choice = msg["choice"].as_str()?;
    if let AskWhat::Questions { questions } = &a.what {
        if choice != "allow" {
            return None;
        }
        let chosen: std::collections::BTreeMap<String, Vec<String>> =
            serde_json::from_value(msg["answers"].clone()).ok()?;
        if chosen.len() != questions.len()
            || !questions.iter().all(|q| {
                chosen.get(&q.id).is_some_and(|list| {
                    !list.is_empty()
                        && (q.many || list.len() == 1)
                        && list.iter().all(|s| !s.trim().is_empty())
                })
            })
        {
            return None;
        }
        return Some(Answer::Chosen(chosen));
    }
    if msg.get("answers").is_some() {
        return None;
    }
    if let AskWhat::Leave { choices, .. } = &a.what
        && !choices.is_empty()
        && choice != "deny"
    {
        let n = choice.strip_prefix("grant-")?.parse::<usize>().ok()?;
        let key = choices.get(n)?.0.clone();
        return Some(Answer::Chosen([("permission".into(), vec![key])].into()));
    }
    match choice {
        "deny" => Some(Answer::Deny(String::new())),
        "allow" if !matches!(a.what, AskWhat::Leave { only_no: true, .. }) => Some(Answer::Allow),
        "always"
            if matches!(
                a.what,
                AskWhat::Leave {
                    only_no: false,
                    always: Some(_),
                    ..
                } | AskWhat::Rights { .. }
            ) =>
        {
            Some(Answer::Always)
        }
        _ => None,
    }
}

pub fn state(row: &Row, head: Option<&Head>) -> Value {
    let end = match row.ended {
        Ended::Done => "ok",
        Ended::Broken => "error",
        _ => "",
    };
    let mut c = json!({"id":row.chat,"project":row.project,"cwd":row.folder,"open":row.opened,"updated":row.updated,
        "title":row.title.words().unwrap_or_default(),"agent":row.agent,"branch":row.branch,
        "status":row.status,"end":end,"line":row.line,"model":row.settings.model,
        "speed":row.settings.speed,"effort":row.settings.effort,"mode":row.settings.access,
        "asks":[],"jobs":if row.going.is_some(){vec![true]}else{vec![]}});
    if let Some(h) = head {
        c["status"] = json!(h.status);
        c["asks"] = Value::Array(h.asks.iter().map(ask).collect());
        c["jobs"] = json!(h.jobs.iter().map(|j| &j.title).collect::<Vec<_>>());
        c["ctx"] = json!(h.context);
        c["queue"] = Value::Array(h.queue.iter().map(|q| json!({"text":q.text})).collect());
        if c["model"].is_null() {
            c["model"] = json!(h.model);
        }
    }
    c
}

pub fn item(i: &Item) -> Value {
    let mut v = json!({"id":i.id,"ts":i.at,"end":i.end,"over":i.over});
    let (kind, text) = match &i.body {
        Body::Text { text } => ("text", text.as_str()),
        Body::Thought { text } => ("think", text.as_str()),
        Body::User(s) => {
            v["files"] = Value::Array(
                s.files
                    .iter()
                    .filter_map(|f| Path::new(f).file_name())
                    .map(|f| json!({"name":f.to_string_lossy()}))
                    .collect(),
            );
            ("user", s.text.as_str())
        }
        Body::Step(s) => {
            let st = match s.state {
                StepState::Runs => "run",
                StepState::Failed => "error",
                StepState::Done => "done",
                StepState::Stopped => "stopped",
            };
            let icon = match s.act {
                Act::Run { .. } => "terminal",
                Act::Edit { .. } | Act::Write { .. } => "edit",
                Act::Read { .. } => "file",
                Act::Search { .. } | Act::Web { .. } => "search",
                _ => "plug",
            };
            v["tool"] = json!({"icon":icon,"title":step(&s.act),"out":s.out,"st":st,"quiet":matches!(s.act,Act::Tasks)});
            ("tool", "")
        }
        Body::Error(p) => (
            "error",
            if p.text.is_empty() {
                "The agent stopped"
            } else {
                &p.text
            },
        ),
        Body::Note(_) => ("note", ""),
    };
    v["kind"] = json!(kind);
    v["text"] = json!(text);
    v
}

pub fn usage(p: Plan) -> Value {
    let windows:Vec<_>=p.limits.iter().map(|l|{
        let name=match l.span{Stretch::Week=>"Weekly".to_owned(), Stretch::Hours(n)=>format!("{n} h"),Stretch::Days(n)=>format!("{n} d"),Stretch::Unknown=>"Plan".into()};
        json!({"name":l.model.as_ref().unwrap_or(&name),"percent":l.used,"plan":l.model.is_none(),"resets":l.resets})
    }).collect();
    json!({"windows":windows,"error":p.error.as_ref().map(|_|"Unavailable")})
}

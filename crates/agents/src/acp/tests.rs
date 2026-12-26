//! Exercise the wire one recorded line at a time, including a restart.
use super::*;
use crate::{Agent, Picture};

fn take(b: &mut dyn Bridge, w: &Want, method: &str) -> Value {
    let next = b.next(w);
    assert_eq!(next.len(), 1, "expected {method}: {next:?}");
    assert_eq!(text(&next[0], "method"), method);
    b.wrote(&next[0], 0, &mut Heard::default());
    next[0].clone()
}
fn hear(b: &mut dyn Bridge, v: Value, settings: &Settings) -> Heard {
    let mut out = Heard::default();
    b.heard(&v, settings, 1, &mut out);
    out
}
fn reply(b: &mut dyn Bridge, id: &str, result: Value, s: &Settings) -> Heard {
    hear(b, json!({"jsonrpc":"2.0","id":id,"result":result}), s)
}
fn launch(access: Access) -> (Box<dyn Bridge>, Settings) {
    let s = Settings {
        access: Some(access),
        ..Default::default()
    };
    let (_, mut b) = Acp::begin(Adapter::Cursor, &Begin::New("new".into()), &s, "/shop");
    take(&mut *b, &Want::default(), "initialize");
    reply(
        &mut *b,
        "hello",
        json!({"protocolVersion":1,"agentCapabilities":{"promptCapabilities":{"image":true}}}),
        &s,
    );
    let open = take(&mut *b, &Want::default(), "session/new");
    assert_eq!(open["params"]["mcpServers"], json!([]));
    let out = reply(
        &mut *b,
        "open",
        json!({"sessionId":"a","modes":{"currentModeId":"agent","availableModes":[{"id":"agent"},{"id":"plan"}]}}),
        &s,
    );
    assert!(matches!(out.events.as_slice(), [Event::Session(_)]));
    (b, s)
}
fn message() -> Message {
    Message {
        id: "u1".into(),
        text: "check".into(),
        ..Default::default()
    }
}
fn ask(session: &str, kind: &str) -> Value {
    json!({"method":"session/request_permission","id":12,"params":{"sessionId":session,
        "toolCall":{"kind":kind,"title":"check"},
        "options":[{"optionId":"y","kind":"allow_once"},{"optionId":"n","kind":"reject_once"}]}})
}
#[test]
fn permissions_use_the_sent_policy_and_session_after_restart() {
    for (mode, session, kind, answer) in [
        (Access::Ask, "a", "execute", None),
        (Access::Edits, "a", "execute", None),
        (Access::Edits, "a", "edit", Some("y")),
        (Access::Full, "a", "execute", Some("y")),
        (Access::Full, "b", "execute", Some("n")),
        (Access::Plan, "a", "edit", Some("n")),
    ] {
        let (mut b, settings) = launch(mode);
        let m = message();
        let w = Want {
            settings,
            message: Some(&m),
            ..Default::default()
        };
        if mode == Access::Plan {
            take(&mut *b, &w, "session/set_mode");
            reply(&mut *b, "configure", json!({}), &w.settings);
        }
        take(&mut *b, &w, "session/prompt");
        let mut b = Agent::Acp(Adapter::Cursor).load(b.save()).unwrap();
        let changed = Settings {
            access: Some(Access::Full),
            ..Default::default()
        };
        let out = hear(&mut *b, ask(session, kind), &changed);
        if let Some(expected) = answer {
            let sent = take(&mut *b, &w, "");
            assert_eq!(sent["result"]["outcome"]["optionId"], expected);
        } else {
            assert!(matches!(out.events.as_slice(), [Event::Asked(_)]));
        }
        assert!(b.next(&w).is_empty());
    }
}

#[test]
fn outdated_and_incompatible_agents_never_receive_the_prompt() {
    let settings = Settings::default();
    let m = message();
    for hello in [
        json!({"protocolVersion":1,"agentInfo":{"version":"1.9.9"}}),
        json!({"protocolVersion":2}),
    ] {
        let (_, mut b) = Acp::begin(
            Adapter::Opencode,
            &Begin::New("new".into()),
            &settings,
            "/shop",
        );
        take(&mut *b, &Want::default(), "initialize");
        let heard = reply(&mut *b, "hello", hello, &settings);
        assert!(matches!(heard.events.as_slice(), [Event::Refused(_)]));
        assert!(
            b.next(&Want {
                message: Some(&m),
                ..Default::default()
            })
            .is_empty()
        );
    }
    assert!(older("v1.9", "1.18"));
    assert!(!older("unknown", "1.18"));
}

#[test]
fn pictures_plans_output_and_usage_are_session_scoped() {
    let (mut b, settings) = launch(Access::Ask);
    let m = message();
    let w = Want {
        settings,
        message: Some(&m),
        pictures: vec![Picture {
            media: "image/png".into(),
            data: "YQ==".into(),
        }],
        ..Default::default()
    };
    let sent = take(&mut *b, &w, "session/prompt");
    assert_eq!(sent["params"]["prompt"][1]["mimeType"], "image/png");
    let mut update = |session: &str, body: Value| {
        hear(
            &mut *b,
            json!({"method":"session/update","params":{"sessionId":session,"update":body}}),
            &w.settings,
        )
        .events
    };
    let usage = json!({"sessionUpdate":"usage_update","used":20,"size":100});
    assert!(update("b", usage.clone()).is_empty());
    assert!(matches!(
        update("a", usage).as_slice(),
        [Event::Context {
            used: 20,
            window: Some(100)
        }]
    ));
    assert!(
        matches!(update("a",json!({"sessionUpdate":"plan","entries":[{"content":"read","status":"in_progress"}]})).as_slice(),[Event::Tasks(rows)] if rows[0].text=="read")
    );
    update(
        "a",
        json!({"sessionUpdate":"tool_call","kind":"execute","title":"ls","toolCallId":"1"}),
    );
    let events = update(
        "a",
        json!({"sessionUpdate":"tool_call_update","toolCallId":"1","status":"completed","rawOutput":"site"}),
    );
    assert!(
        matches!(events.as_slice(),[Event::Step{act:talk::Act::Run{command,..},..},Event::StepEnded{out,..}] if command=="ls" && out=="site")
    );
}

#[test]
fn login_and_quota_errors_are_distinct_before_and_during_a_turn() {
    for fault in [
        json!({"code":-32000}),
        json!({"code":-32603,"data":{"status":401}}),
        json!({"message":"Internal error: unauthorized"}),
        json!({"data":{"errorKind":"login_required"}}),
        json!({"data":{"details":"Invalid API key"}}),
    ] {
        assert_eq!(
            failure(&fault),
            Problem {
                why: Why::LoggedOut,
                text: String::new()
            }
        );
    }
    for reset in [
        json!(123),
        json!("1970-01-01T00:02:03Z"),
        json!("1970-01-01T03:02:03+03:00"),
    ] {
        let fault = json!({"code":-32000,"data":{"status":429,"resetAt":reset}});
        assert_eq!(
            failure(&fault).why,
            Why::Limit {
                until: Some(123_000)
            }
        );
    }
    let limited = json!({"message":"rate-limit","data":{"resetsAt":1700000000000u64}});
    assert_eq!(
        failure(&limited).why,
        Why::Limit {
            until: Some(1700000000000)
        }
    );
    let other =
        failure(&json!({"message":"Internal error: unavailable","data":{"details":"try again"}}));
    assert_eq!(other, problem("unavailable. try again"));
    let (mut bridge, settings) = launch(Access::Ask);
    let msg = message();
    let w = Want {
        settings,
        message: Some(&msg),
        ..Default::default()
    };
    let sent = take(&mut *bridge, &w, "session/prompt");
    let out = hear(
        &mut *bridge,
        json!({"id":sent["id"],"error":{"code":401}}),
        &w.settings,
    );
    assert!(matches!(
        out.events.as_slice(),
        [
            Event::Ended(End::Broken(Problem {
                why: Why::LoggedOut,
                ..
            })),
            Event::Rests
        ]
    ));
}

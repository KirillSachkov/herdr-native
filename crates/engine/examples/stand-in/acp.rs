use super::*;

pub fn run(row: &agents::AcpRow) {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args == ["--version"] {
        println!("OpenCode 2.0.0");
        return;
    }
    assert_eq!(args, row.args);
    assert!(std::env::var_os("HERDR_ACP_RULES").is_none());
    for name in row.unset {
        assert!(std::env::var_os(name).is_none());
    }
    for (name, value) in row.env {
        if *name != "KILO_PERMISSION" {
            assert_eq!(std::env::var(name).unwrap(), *value);
        }
    }
    if row.id == "opencode" {
        let cfg: Value =
            serde_json::from_str(&std::env::var("OPENCODE_CONFIG_CONTENT").unwrap()).unwrap();
        assert_eq!(cfg["permissions"][1]["effect"], "ask");
    }
    if row.id == "kilo" {
        let cfg: Value = serde_json::from_str(&std::env::var("KILO_PERMISSION").unwrap()).unwrap();
        assert_eq!(cfg["bash"], "ask");
        assert_eq!(cfg["question"], "deny");
    }
    let mut pending = Value::Null;
    let reply = |id: &Value, result: Value| out(json!({"jsonrpc":"2.0","id":id,"result":result}));
    let done = |id: &Value, words: &str| {
        out(
            json!({"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"shop","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":format!("Done: {words}")}}}}),
        );
        reply(id, json!({"stopReason":"end_turn"}));
    };
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        let v: Value = serde_json::from_str(&line).unwrap();
        let p = &v["params"];
        let id = &v["id"];
        match v["method"].as_str().unwrap_or("") {
            "initialize" => reply(
                id,
                json!({"protocolVersion":1,"agentInfo":{"version":row.from},"agentCapabilities":{"loadSession":true,"promptCapabilities":{"image":true}}}),
            ),
            "session/new" if home().join("needs-login").is_file() => {
                out(
                    json!({"jsonrpc":"2.0","id":id,"error":{"code":-32000,"message":"login required"}}),
                );
            }
            "session/new" | "session/load" => {
                if v["method"] == "session/load" {
                    assert_eq!(p["sessionId"], "shop");
                }
                started();
                add(&home().join("opens"), v["method"].as_str().unwrap());
                let modes = row
                    .modes
                    .iter()
                    .filter(|w| !w.mode.is_empty())
                    .map(|w| json!({"id":w.mode}))
                    .collect::<Vec<_>>();
                reply(
                    id,
                    json!({"sessionId":"shop","modes":{"currentModeId":row.modes[0].mode,"availableModes":modes},
                    "models":{"currentModelId":"small","availableModels":[{"modelId":"small","name":"Small"},{"modelId":"big","name":"Big"}]},
                    "configOptions":[{"id":"allow_all","currentValue":"off","options":[{"value":"off"},{"value":"on"}]}]}),
                );
            }
            "session/set_model" | "session/set_mode" | "session/set_config_option" => {
                add(&home().join("settings"), &line);
                reply(id, json!({}));
            }
            "session/prompt" => {
                assert_eq!(p["sessionId"], "shop");
                let mut blocks = p["prompt"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter_map(|b| b["text"].as_str());
                let words = blocks.next_back().unwrap();
                if let Some(before) = blocks.next() {
                    std::fs::write(home().join("retelling"), before).unwrap();
                }
                add(&home().join("words"), words);
                pending = id.clone();
                match words {
                    "hang" => {}
                    "ask" => out(
                        json!({"jsonrpc":"2.0","method":"session/request_permission","id":42,"params":{"sessionId":"shop","toolCall":{"kind":"execute","title":"ls"},"options":[{"kind":"allow_once","optionId":"yes"},{"kind":"reject_once","optionId":"no"}]}}),
                    ),
                    _ => done(id, words),
                }
            }
            "" if id == 42 => done(
                &pending,
                v["result"]["outcome"]["optionId"].as_str().unwrap(),
            ),
            "session/cancel" => reply(&pending, json!({"stopReason":"cancelled"})),
            _ => panic!("Unknown method {v}"),
        }
    }
}

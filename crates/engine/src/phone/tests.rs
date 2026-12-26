use super::*;
use talk::wire::{PhoneAction, Row};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt};

fn settings() -> Config {
    let mut c = Config::default();
    c.configure(&["shop".into(), "https://shop.example".into()])
        .unwrap();
    c
}

#[test]
fn phone_server_uses_a_bare_origin_and_explicit_activation() {
    let mut c = settings();
    assert!(!c.enabled);
    assert!(c.change(&Live::default(), "pair", &[], 0).is_err());
    for (host, url) in [
        ("-ofoo", "https://shop.example"),
        ("shop site", "https://shop.example"),
        ("shop", "http://shop.example"),
        ("shop", "https://a@shop.example"),
        ("shop", "https://shop.example/tree"),
    ] {
        assert!(c.configure(&[host.into(), url.into()]).is_err());
    }
    let key = c.identity.clone();
    c.configure(&[
        "--stdio".into(),
        "agent@shop".into(),
        "https://SHOP.example:443/".into(),
        "shop".into(),
    ])
    .unwrap();
    assert!(c.stdio);
    assert_eq!(c.origin, "https://shop.example");
    assert_eq!(c.identity, key);
    assert!(
        c.configure(&["shop".into(), c.origin.clone(), "x".repeat(49)])
            .is_err()
    );
    assert!(
        c.configure(&[
            "shop".into(),
            c.origin.clone(),
            "shop".into(),
            "relative".into()
        ])
        .is_err()
    );
}

#[test]
fn phone_approval_consumes_only_the_live_registered_invitation() {
    let mut c = settings();
    let mut l = Live::default();
    let at = 1000;
    c.change(&l, "on", &[], at).unwrap();
    c.change(&l, "pair", &[], at).unwrap();
    let old = c.offer.clone().unwrap();
    c.change(&l, "pair", &[], at).unwrap();
    let offer = c.offer.clone().unwrap();
    assert_ne!(old.code, offer.code);
    assert!(c.change(&l, "cancel", &[old.id], at).is_err());
    assert!(c.current(at - 1).is_none());
    assert!(c.current(at + TTL).is_none());
    assert_eq!(offer.code.len(), 16);
    let status = c.status(&l, at, false).unwrap().to_string();
    assert!(!status.contains(&offer.code) && !status.contains(&c.identity));
    assert!(!serde_json::to_string(&c).unwrap().contains(&offer.code));
    let qr = c.status(&l, at, true).unwrap();
    assert_eq!(qr["code"], offer.code);
    let rows = qr["rows"].as_array().unwrap();
    assert!(rows.len() > 20 && rows.iter().all(|r| r.as_str().unwrap().len() == rows.len()));
    let id = ["request".into()];
    l.online = true;
    l.pending = Some(Wait {
        offer: offer.id.clone(),
        pin: "123456".into(),
        device: Device {
            id: "request".into(),
            name: "iPad".into(),
            public: "device key".into(),
            created: at,
        },
    });
    assert!(c.change(&l, "approve", &id, at).is_err());
    l.registered = Some(offer.id);
    let wait = c.status(&l, at, true).unwrap();
    assert_eq!(wait["pending"]["pin"], "123456");
    assert!(wait["code"].is_null());
    assert!(c.change(&l, "approve", &["old".into()], at).is_err());
    assert!(c.change(&l, "decline", &["old".into()], at).is_err());
    let mut declined = c.clone();
    declined.change(&l, "decline", &id, at).unwrap();
    assert!(declined.current(at).is_none());
    assert!(declined.change(&l, "approve", &id, at).is_err());
    assert!(c.change(&l, "approve", &id, at + TTL).is_err());
    c.change(&l, "approve", &id, at).unwrap();
    assert!(c.change(&l, "approve", &id, at).is_err());
    assert!(c.current(at).is_none());
    assert!(
        c.configure(&["site".into(), "https://site.example".into()])
            .is_err()
    );
    c.change(&l, "pair", &[], at).unwrap();
    c.change(&l, "off", &[], at).unwrap();
    assert!(c.offer.is_none());
    let mut c: Config = serde_json::from_slice(&serde_json::to_vec(&c).unwrap()).unwrap();
    let status = c.status(&l, at, false).unwrap();
    assert_eq!(status["devices"][0]["connected"], false);
    assert!(!status.to_string().contains("device key"));
    c.change(&l, "revoke", &id, at).unwrap();
    assert!(c.devices.is_empty());
}

pub(super) struct Sandbox(pub(super) Home);
impl Sandbox {
    pub(super) fn new() -> Self {
        Self(
            Home::at(std::path::PathBuf::from(format!(
                "/tmp/hn-phone-{}",
                Uuid::new_v4()
            )))
            .unwrap(),
        )
    }
}
impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(self.0.path());
    }
}

#[tokio::test]
#[ignore = "uses the companion application's Web Crypto module via HERDR_PHONE_MODULE"]
async fn phone_webcrypto_round_trip() -> Result<()> {
    tokio::time::timeout(Duration::from_secs(12), round_trip()).await?
}

async fn round_trip() -> Result<()> {
    use std::process::Stdio;
    use tokio::{io::BufReader, net::UnixListener, sync::watch};
    let root = Sandbox::new();
    let home = root.0.clone();
    let listener = UnixListener::bind(home.engine()?)?;
    let mut c = settings();
    c.change(&Live::default(), "on", &[], now())?;
    c.change(&Live::default(), "pair", &[], now())?;
    let mut child = tokio::process::Command::new("node")
        .args(["--input-type=module", "-e", include_str!("peer.mjs")])
        .arg(std::env::var("HERDR_PHONE_MODULE")?)
        .arg(&c.offer.as_ref().unwrap().code)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    let from = child.stdout.take().unwrap();
    let to = child.stdin.take().unwrap();
    let mut trace = BufReader::new(child.stderr.take().unwrap()).lines();
    let live = Shared::default();
    let state = live.clone();
    let (tx, mut rx) = watch::channel(c.clone());
    let task = tokio::spawn(async move { relay::serve(&home, &mut rx, &state, from, to).await });
    let pin = trace.next_line().await?.context("no PIN")?;
    let device = {
        let l = live.lock().unwrap();
        let pending = l
            .pending
            .as_ref()
            .unwrap_or_else(|| panic!("no pairing request: {pin}"));
        assert_eq!(pin, pending.pin);
        assert!(l.connected.is_empty());
        [pending.device.id.clone()]
    };
    assert!(
        tokio::time::timeout(Duration::from_millis(30), listener.accept())
            .await
            .is_err()
    );
    c.change(&live.lock().unwrap(), "approve", &device, now())?;
    tx.send_replace(c.clone());
    let (sock, _) = listener.accept().await?;
    let (rx, mut writer) = sock.into_split();
    let mut lines = BufReader::new(rx).lines();
    let hello: Call = serde_json::from_str(&lines.next_line().await?.unwrap())?;
    assert!(matches!(hello.request, Request::Hello { version: VERSION }));
    let row = Row {
        chat: "a".into(),
        agent: "codex".into(),
        folder: "/w/shop".into(),
        opened: 1,
        ..Default::default()
    };
    let news = News::Rows {
        revision: [1, 1],
        rows: vec![row],
        gone: vec![],
    };
    writer
        .write_all(format!("{}\n", serde_json::to_string(&news)?).as_bytes())
        .await?;
    let call: Call = serde_json::from_str(&lines.next_line().await?.unwrap())?;
    assert!(
        matches!(call.request,Request::PhoneDo{action:PhoneAction::Send(m),..} if m.text=="hello" && !m.now)
    );
    c.palette = Some(PhonePalette {
        dark: true,
        colors: [0x112233ff; 18],
    });
    tx.send_replace(c.clone());
    assert_eq!(trace.next_line().await?.as_deref(), Some("dark"));
    c.palette = Some(PhonePalette {
        dark: false,
        colors: [0xfefeffff; 18],
    });
    tx.send_replace(c.clone());
    assert_eq!(trace.next_line().await?.as_deref(), Some("light"));
    let reply = News::Reply {
        to: call.id,
        error: None,
    };
    writer
        .write_all(format!("{}\n", serde_json::to_string(&reply)?).as_bytes())
        .await?;
    assert_eq!(trace.next_line().await?.as_deref(), Some("reconnected"));
    c.change(&live.lock().unwrap(), "revoke", &device, now())?;
    tx.send_replace(c);
    assert_eq!(trace.next_line().await?.as_deref(), Some("revoked"));
    assert!(child.wait().await?.success());
    let _ = task.await?;
    Ok(())
}

#[test]
fn phone_files_are_ordered_private_and_bound_to_one_chat_and_connection() -> Result<()> {
    use base64::{Engine, engine::general_purpose::STANDARD as B64};
    use std::os::unix::fs::PermissionsExt;
    let root = Sandbox::new();
    let mut file = upload::Upload::default();
    let part = 1024 * 1024;
    let mut msg = json!({"name":"../../file.txt","token":"t","size":part*25+1,"offset":0,"data":B64.encode(vec![7;part])});
    assert!(file.part("a", &msg).is_err());
    msg["size"] = json!(part * 25);
    assert_eq!(file.part("a", &msg)?, part);
    let send = json!({"op":"upload.send","token":"t"});
    assert!(file.finish("a", &send, &root.0).is_err());
    msg["offset"] = json!(part * 2);
    assert!(file.part("a", &msg).is_err());
    msg["offset"] = json!(part);
    assert!(file.part("b", &msg).is_err());
    assert!(upload::Upload::default().part("a", &msg).is_err());
    msg["token"] = json!("u");
    assert!(file.part("a", &msg).is_err());
    msg["token"] = json!("t");
    for i in 1..25 {
        msg["offset"] = json!(i * part);
        assert_eq!(file.part("a", &msg)?, (i + 1) * part);
    }
    assert!(file.finish("b", &send, &root.0).is_err());
    let saved = file.finish("a", &send, &root.0)?;
    let path = Path::new(&saved[0]);
    assert_eq!(path.parent(), Some(root.0.path().join("pasted").as_path()));
    assert_eq!(path.metadata()?.len(), 25 * part as u64);
    assert_eq!(path.metadata()?.permissions().mode() & 0o777, 0o600);
    assert!(file.finish("a", &send, &root.0).is_err());
    assert!(file.finish("a", &json!({"upload":[{}]}), &root.0).is_err());
    Ok(())
}

#[test]
fn phone_choices_and_model_settings_are_checked_against_the_current_offer() {
    use talk::{Answer, Ask, AskWhat, Model, Question, wire::AgentRow};
    let ask = Ask {
        id: "q".into(),
        from: None,
        what: AskWhat::Questions {
            questions: vec![Question {
                id: "a".into(),
                header: String::new(),
                text: "Shop?".into(),
                options: vec![],
                many: false,
            }],
        },
    };
    let mut message = json!({"ask":"q","choice":"allow","answers":{"a":["yes"]}});
    assert!(matches!(
        map::answer(&ask, &message),
        Some(Answer::Chosen(_))
    ));
    for invalid in [
        json!({"a":[true]}),
        json!({"a":"yes"}),
        json!({"b":["yes"]}),
        json!({"a":["x","y"]}),
        json!({"a":[]}),
    ] {
        message["answers"] = invalid;
        assert!(map::answer(&ask, &message).is_none());
    }
    message["answers"] = json!({"a":["ok"]});
    message["choice"] = json!(2);
    assert!(map::answer(&ask, &message).is_none());
    let a = AgentRow {
        agent: "codex".into(),
        name: "local".into(),
        acp: None,
        installed: true,
        can: Default::default(),
        usual: Default::default(),
        models: vec![Model {
            id: "small".into(),
            name: "Small".into(),
            about: "private".into(),
            efforts: vec!["low".into()],
            speeds: vec![],
        }],
    };
    let catalog = map::catalogue(&a).to_string();
    assert!(
        catalog.contains("Small") && !catalog.contains("private") && !catalog.contains("installed")
    );
    let mut row = Row {
        agent: a.agent.clone(),
        ..Default::default()
    };
    row.settings.effort = Some("high".into());
    row.settings.speed = Some("fast".into());
    let mut m = json!({"agent":"codex","op":"chat.model","model":"small"});
    let next = map::choose(&row, &a, &m).unwrap();
    assert_eq!(next.speed.as_deref(), Some("default"));
    assert!(next.effort.is_none());
    m["op"] = json!("chat.option");
    m["field"] = json!("effort");
    m["value"] = json!("low");
    assert!(map::choose(&row, &a, &m).is_none());
    row.settings = next;
    assert_eq!(
        map::choose(&row, &a, &m).unwrap().effort.as_deref(),
        Some("low")
    );
    m["value"] = json!("high");
    assert!(map::choose(&row, &a, &m).is_none());
    m["op"] = json!("chat.access");
    m["value"] = json!("plan");
    assert_eq!(
        map::choose(&row, &a, &m).unwrap().access,
        Some(talk::Access::Plan)
    );
    m["agent"] = json!("other");
    assert!(map::choose(&row, &a, &m).is_none());
}

#[test]
fn phone_unreadable_trust_is_preserved_without_starting_a_worker() -> Result<()> {
    let root = Sandbox::new();
    let journal = Journal::open(&root.0.path().join("journal.db"))?;
    let mut config = settings();
    config.enabled = true;
    config.identity.clear();
    journal.learn(FACT, &config)?;
    let mut phone = Phone::load(&journal, &root.0);
    assert!(phone.worker.is_none());
    assert!(
        phone
            .call(
                &journal,
                &root.0,
                &[
                    "configure".into(),
                    "shop".into(),
                    "https://shop.example".into()
                ]
            )
            .is_err()
    );
    assert!(journal.fact::<Config>(FACT)?.unwrap().identity.is_empty());
    Ok(())
}

#[test]
fn phone_preserves_the_agent_permission_buttons_and_plan_windows() {
    use talk::*;
    let a = Ask {
        id: "q".into(),
        from: None,
        what: AskWhat::Leave {
            act: Act::Run {
                command: "ls".into(),
                about: String::new(),
            },
            edits: vec![],
            why: "list".into(),
            always: None,
            only_no: false,
            choices: vec![
                ("once".into(), "This time".into()),
                ("session".into(), "This session".into()),
            ],
            rights: vec![],
        },
    };
    let h = Head {
        asks: vec![a.clone()],
        context: Some((10, 100)),
        ..Default::default()
    };
    let state = map::state(&Row::default(), Some(&h));
    assert_eq!(state["ctx"], json!([10, 100]));
    let choices = &state["asks"][0]["choices"];
    assert_eq!(choices[1]["label"], "This session");
    assert_eq!(choices[2]["id"], "deny");
    assert!(map::answer(&a, &json!({"ask":"q","choice":"allow"})).is_none());
    let answer = map::answer(&a, &json!({"ask":"q","choice":choices[1]["id"]}));
    assert_eq!(
        answer,
        Some(Answer::Chosen(
            [("permission".into(), vec!["session".into()])].into()
        ))
    );
    let usage = map::usage(Plan {
        limits: vec![Limit {
            span: Stretch::Week,
            used: 12.,
            resets: Some(90),
            ..Default::default()
        }],
        ..Default::default()
    });
    assert_eq!(usage["windows"][0]["percent"], 12.);
    assert_eq!(usage["windows"][0]["resets"], 90);
}

#[tokio::test]
async fn phone_lost_connection_invalidates_waiting_approval_and_off_closes_the_link() -> Result<()>
{
    tokio::time::timeout(Duration::from_secs(5), lost_link()).await?
}

async fn lost_link() -> Result<()> {
    use tokio::{
        io::{BufReader, duplex, split},
        sync::watch,
    };
    let home = Sandbox::new();
    let mut c = settings();
    c.change(&Live::default(), "on", &[], now())?;
    c.change(&Live::default(), "pair", &[], now())?;
    let live = Shared::default();
    let (tx, rx) = watch::channel(c.clone());
    let mut tx = Some(tx);
    for first in [true, false] {
        let (host, fake) = duplex(8192);
        let (input, output) = split(host);
        let (read, mut write) = split(fake);
        let mut lines = BufReader::new(read).lines();
        let mut config = rx.clone();
        let root = home.0.clone();
        let status = live.clone();
        let task =
            tokio::spawn(
                async move { relay::serve(&root, &mut config, &status, input, output).await },
            );
        let reg: Value = serde_json::from_str(&lines.next_line().await?.unwrap())?;
        let route = &reg["offer"];
        let ack = json!({"registered":true,"offer":route});
        let open = json!({"open":true,"session":"one","route":route});
        write
            .write_all(format!("{ack}\n{open}\n").as_bytes())
            .await?;
        let greeting: Value = serde_json::from_str(&lines.next_line().await?.unwrap())?;
        let computer = serde_json::from_str(greeting["data"].as_str().unwrap())?;
        let device = Identity::create()?.hello()?;
        let mut keys = Identity::load(&c.identity)?.connect(
            &computer,
            &device,
            &c.origin,
            &c.offer.as_ref().unwrap().code,
        )?;
        keys.as_phone();
        let mut phone = serde_json::to_value(device)?;
        phone["proof"] = json!(keys.seal(r#"{"name":"iPad"}"#)?);
        let frame = json!({"session":"one","data":phone.to_string()});
        write.write_all(format!("{frame}\n").as_bytes()).await?;
        let waiting: Value = serde_json::from_str(&lines.next_line().await?.unwrap())?;
        assert_eq!(
            keys.open(waiting["data"].as_str().unwrap())?,
            r#"{"waiting":true}"#
        );
        let request = [live
            .lock()
            .unwrap()
            .pending
            .as_ref()
            .unwrap()
            .device
            .id
            .clone()];
        if first {
            write.shutdown().await?;
        } else {
            tx.take();
            assert!(lines.next_line().await?.is_none());
        }
        assert!(task.await?.is_err());
        assert!(
            c.change(&live.lock().unwrap(), "approve", &request, now())
                .is_err()
        );
        assert!(c.devices.is_empty());
        if !first {
            break;
        }
    }
    Ok(())
}

// Interactive companion check. Only a disposable stand-in preview is eligible.
// The gateway must already be running on the two supplied loopback ports.
#[tokio::test]
#[ignore = "local browser and companion in a temporary Herdr Native Demo"]
async fn phone_in_a_disposable_preview() -> Result<()> {
    use tokio::{
        net::TcpStream,
        sync::watch,
        time::{sleep, timeout},
    };
    let root = std::path::PathBuf::from(std::env::var("HERDR_PHONE_DEMO")?).canonicalize()?;
    ensure!(root.parent() == Some(Path::new("/tmp").canonicalize()?.as_path()));
    let name = root.file_name().unwrap().to_str().unwrap();
    let id = name
        .strip_prefix("hn-demo.")
        .context("use scripts/preview-native")?;
    ensure!(id.len() == 8 && std::fs::read_to_string(root.join("session"))? == id);
    let agent = root.join("Herdr Native Demo.app/Contents/MacOS/stand-in");
    for program in ["claude", "codex"] {
        ensure!(root.join("home/.local/bin").join(program).canonicalize()? == agent);
    }
    let engine = root.join("engine");
    ensure!(engine.symlink_metadata()?.is_dir());
    let home = Home::at(engine)?;
    let site = std::env::var("HERDR_PHONE_SITE")?.parse::<u16>()?;
    let port = std::env::var("HERDR_PHONE_UPLINK")?.parse::<u16>()?;
    let mut c = settings();
    c.origin = format!("http://127.0.0.1:{site}");
    c.change(&Live::default(), "on", &[], now())?;
    c.change(&Live::default(), "pair", &[], now())?;
    let dir = root.join("phone-check");
    std::fs::create_dir(&dir)?;
    let live = Shared::default();
    let state = live.clone();
    let (tx, mut rx) = watch::channel(c.clone());
    let (input, output) = TcpStream::connect(("127.0.0.1", port)).await?.into_split();
    let task =
        tokio::spawn(async move { relay::serve(&home, &mut rx, &state, input, output).await });
    timeout(Duration::from_secs(600), async {
        let path = dir.join("status");
        loop {
            ensure!(!task.is_finished(), "disconnected");
            let reply = c.status(&live.lock().unwrap(), now(), true)?;
            let text = serde_json::to_string(&reply)?;
            if std::fs::read_to_string(&path).ok().as_ref() != Some(&text) {
                std::fs::write(dir.join("next"), text)?;
                std::fs::rename(dir.join("next"), &path)?;
            }
            if let Ok(request) = std::fs::read_to_string(dir.join("request")) {
                std::fs::remove_file(dir.join("request"))?;
                if request.trim() == "exit" {
                    break;
                }
                let (op, id) = request.trim().split_once(' ').context("action and id")?;
                ensure!(matches!(op, "approve" | "decline" | "revoke"));
                c.change(&live.lock().unwrap(), op, &[id.to_owned()], now())?;
                tx.send_replace(c.clone());
            }
            sleep(Duration::from_millis(100)).await;
        }
        Ok::<(), anyhow::Error>(())
    })
    .await??;
    drop(tx);
    let _ = task.await?;
    Ok(())
}

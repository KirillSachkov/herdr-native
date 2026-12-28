use super::*;
#[cfg(unix)]
use talk::wire::PhoneAction;
use talk::wire::Row;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt};

fn settings() -> Config {
    let mut c = Config::default();
    c.configure(&["shop".into(), "https://shop.example".into()])
        .unwrap();
    c
}

#[test]
fn phone_setup_saves_and_enables_only_the_first_server() {
    let mut c = Config::default();
    let live = Live::default();
    let mut args = [
        "ssh-shop".into(),
        "https://shop.example/path".into(),
        "Shop".into(),
    ];
    assert!(c.change(&live, "setup", &args, 1).is_err());
    assert!(!c.enabled && c.host.is_empty());
    args[1] = "https://shop.example".into();
    c.change(&live, "setup", &args, 2).unwrap();
    let status = c.status(&live, 2, false).unwrap();
    assert_eq!(status["origin"], "https://shop.example");
    assert_eq!(status["enabled"], true);
    assert!(!status.to_string().contains("ssh-shop"));
    args[0] = "ssh-site".into();
    assert!(c.change(&live, "setup", &args, 3).is_err());
    assert_eq!(c.host, "ssh-shop");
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
    c.change(&l, "on", &[], at).unwrap();
    assert!(c.enabled && c.offer.is_none());
    assert_eq!(c.devices[0].id, id[0]);
    c.change(&l, "off", &[], at).unwrap();
    c.change(&l, "revoke", &id, at).unwrap();
    assert!(c.devices.is_empty());
}

pub(super) struct Sandbox(pub(super) Home);
impl Sandbox {
    pub(super) fn new() -> Self {
        #[cfg(unix)]
        let dir = std::path::PathBuf::from("/tmp");
        #[cfg(windows)]
        let dir = std::env::temp_dir();
        Self(Home::at(dir.join(format!("hn-phone-{}", Uuid::new_v4()))).unwrap())
    }
}
impl Drop for Sandbox {
    fn drop(&mut self) {
        #[cfg(windows)]
        if let Ok(path) = self.0.engine()
            && let Some(short) = path.parent()
            && !short.starts_with(self.0.path())
        {
            let _ = std::fs::remove_dir_all(short);
        }
        let _ = std::fs::remove_dir_all(self.0.path());
    }
}

#[tokio::test]
async fn phone_local_connection_opens_with_its_own_key_and_closes_both_pumps() -> Result<()> {
    use std::io::Read;
    use tokio::io::AsyncReadExt;
    let home = Sandbox::new();
    let socket = home.0.engine()?;
    let opening = b"0102030405060708090a0b0c0d0e0f10\n";
    client::create_private(&socket.with_extension("key"), opening)?;
    let listener = client::local::Listener::bind(&socket)?;
    let mut stream = bridge::local(&socket).await?;
    let (mut peer, _) = listener.accept()?;
    let wait = Duration::from_secs(5);
    peer.set_read_timeout(Some(wait))?;
    peer.set_write_timeout(Some(wait))?;
    let payload = vec![b'q'; 128 << 10];
    let exchange = tokio::task::spawn_blocking(move || -> Result<()> {
        let mut key = [0; 33];
        peer.read_exact(&mut key)?;
        ensure!(&key == opening);
        let mut input = vec![0; payload.len()];
        peer.read_exact(&mut input)?;
        ensure!(input == payload);
        peer.write_all(&input)?;
        ensure!(peer.read(&mut key)? == 0, "client did not hang up");
        Ok(())
    });
    tokio::time::timeout(wait, async {
        let data = vec![b'q'; 128 << 10];
        stream.write_all(&data).await?;
        let mut received = vec![0; data.len()];
        stream.read_exact(&mut received).await?;
        ensure!(received == data);
        drop(stream);
        exchange.await?
    })
    .await?
}

#[cfg(unix)]
#[tokio::test]
#[ignore = "uses the companion application's Web Crypto module via HERDR_PHONE_MODULE"]
async fn phone_webcrypto_round_trip() -> Result<()> {
    tokio::time::timeout(Duration::from_secs(12), round_trip()).await?
}

#[cfg(unix)]
async fn round_trip() -> Result<()> {
    use std::process::Stdio;
    use tokio::{io::BufReader, net::UnixListener, sync::watch};
    let root = Sandbox::new();
    let home = root.0.clone();
    let endpoint = home.engine()?;
    let first = "0102030405060708090a0b0c0d0e0f10";
    client::create_private(
        &endpoint.with_extension("key"),
        format!("{first}\n").as_bytes(),
    )?;
    let listener = UnixListener::bind(endpoint)?;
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
    assert_eq!(lines.next_line().await?.as_deref(), Some(first));
    let hello: Call = serde_json::from_str(&lines.next_line().await?.unwrap())?;
    assert!(matches!(hello.request, Request::Hello { version: VERSION }));
    let choice: Call = serde_json::from_str(&lines.next_line().await?.unwrap())?;
    assert!(matches!(
        choice.request,
        Request::Language { choice: None, .. }
    ));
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
        russian: true,
        colors: [0x112233ff; 18],
    });
    tx.send_replace(c.clone());
    assert_eq!(trace.next_line().await?.as_deref(), Some("dark"));
    c.palette = Some(PhonePalette {
        dark: false,
        russian: false,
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
    #[cfg(unix)]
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
    assert_eq!(
        path.parent().unwrap().canonicalize()?,
        root.0.path().join("pasted")
    );
    assert_eq!(path.metadata()?.len(), 25 * part as u64);
    #[cfg(unix)]
    assert_eq!(path.metadata()?.permissions().mode() & 0o777, 0o600);
    #[cfg(windows)]
    client::private::open_read(path)?;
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
                attachments: false,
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
    let next = map::choose(&row, None, &a, &m).unwrap();
    assert_eq!(next.speed.as_deref(), Some("default"));
    assert!(next.effort.is_none());
    m["op"] = json!("chat.option");
    m["field"] = json!("effort");
    m["value"] = json!("low");
    assert!(map::choose(&row, None, &a, &m).is_none());
    // An unconfigured thread can learn the actual model in its first turn.
    let actual = talk::Head {
        model: Some("small".into()),
        ..Default::default()
    };
    assert_eq!(
        map::choose(&row, Some(&actual), &a, &m)
            .unwrap()
            .effort
            .as_deref(),
        Some("low")
    );
    let mut alias = a.clone();
    alias.models[0].name = "Opus 5.6".into();
    let opus = talk::Head {
        model: Some("claude-opus-5-6[1m]".into()),
        ..Default::default()
    };
    assert_eq!(map::active(&row, Some(&opus), &alias).unwrap().id, "small");
    row.settings.model = Some("large".into());
    assert!(map::choose(&row, Some(&actual), &a, &m).is_none());
    row.settings = next;
    assert_eq!(
        map::choose(&row, None, &a, &m).unwrap().effort.as_deref(),
        Some("low")
    );
    m["value"] = json!("high");
    assert!(map::choose(&row, None, &a, &m).is_none());
    m["op"] = json!("chat.access");
    m["value"] = json!("plan");
    assert_eq!(
        map::choose(&row, None, &a, &m).unwrap().access,
        Some(talk::Access::Plan)
    );
    m["agent"] = json!("other");
    assert!(map::choose(&row, None, &a, &m).is_none());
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
    let usage = map::usage(&Plan {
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
    if let Ok(name) = std::env::var("HERDR_PHONE_LABEL") {
        c.name = name;
        if std::env::var("HERDR_PHONE_LEGACY").as_deref() == Ok("yes") {
            return legacy::preview_connector(home, &c.name, &c.origin, port).await;
        }
        let russian = std::env::var("HERDR_PHONE_LANGUAGE").as_deref() == Ok("ru");
        let dark = std::env::var("HERDR_PHONE_THEME").as_deref() == Ok("dark");
        c.palette = Some(PhonePalette {
            dark,
            russian,
            colors: [if c.name == "Shop" {
                0x112233ff
            } else {
                0x445566ff
            }; 18],
        });
        // Only exercise the ordinary desktop refresh on the two stand-ins
        // above. A phone never has a request that starts a limits query.
        let path = home.engine()?;
        let mut socket = bridge::local(&path).await?;
        for request in [Request::Hello { version: VERSION }, Request::Plans] {
            let line = serde_json::to_string(&Call { id: 0, request })?;
            socket.write_all(format!("{line}\n").as_bytes()).await?;
        }
        let mut replies = tokio::io::BufReader::new(socket).lines();
        timeout(Duration::from_secs(10), async {
            while let Some(line) = replies.next_line().await? {
                if let News::Plans {
                    plans,
                    asking: false,
                } = serde_json::from_str(&line)?
                    && !plans.is_empty()
                {
                    return Ok(());
                }
            }
            bail!("stand-ins returned no limits")
        })
        .await??;
    }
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
                if matches!(request.trim(), "appearance" | "palette") {
                    let palette = c.palette.as_mut().context("test palette")?;
                    if request.trim() == "appearance" {
                        palette.dark = !palette.dark;
                    } else {
                        palette.colors[0] = 0x223344ff;
                    }
                    tx.send_replace(c.clone());
                    continue;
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

#[test]
fn phone_uses_the_desktop_words_and_shows_the_scope_before_consent() {
    use phrases::lang::{book as tr, using};
    use talk::*;

    let offer = |only_no| Ask {
        id: "q".into(),
        from: None,
        what: AskWhat::Leave {
            act: Act::Edit {
                path: "goods".into(),
            },
            edits: vec![Edit::of("goods", "boots", "coat")],
            why: "fix order".into(),
            always: Some(vec![Grant {
                what: Granted::Folder("shop".into()),
                span: Span::Session,
            }]),
            only_no,
            choices: if only_no {
                vec![("yes".into(), "Allow".into())]
            } else {
                vec![]
            },
            rights: vec![Right::Network, Right::Write("goods".into())],
        },
    };
    let show = |what| {
        let head = Head {
            asks: vec![what],
            ..Default::default()
        };
        map::state(&Row::default(), Some(&head))["asks"][0].take()
    };
    let variants = [false, true].map(|russian| {
        using(russian, || {
            let edit = show(offer(false));
            assert_eq!(edit["choices"][0]["label"], tr::ALLOW.get());
            assert_eq!(edit["choices"][1]["label"], tr::FOR_WHOLE_SESSION.get());
            assert_eq!(edit["choices"][2]["label"], tr::DENY.get());
            let details = edit["detail"].as_str().unwrap();
            for piece in [
                "goods",
                "− boots",
                "+ coat",
                "shop",
                tr::NETWORK.get(),
                tr::UNTIL_SESSION_ENDS.get(),
            ] {
                assert!(details.contains(piece), "{details}");
            }
            assert!(edit.get("diff").is_none());
            let deny = show(offer(true));
            assert_eq!(
                deny["choices"],
                json!([{"id":"deny","label":tr::DENY.get()}])
            );
            let plan = show(Ask {
                id: "p".into(),
                from: None,
                what: AskWhat::Plan {
                    text: "Check shop".into(),
                },
            });
            assert_eq!(plan["choices"][0]["label"], tr::ACCEPT_PLAN.get());
            assert_eq!(plan["choices"][1]["label"], tr::KEEP_PLANNING.get());
            let access = show(Ask {
                id: "p".into(),
                from: None,
                what: AskWhat::Rights {
                    rights: vec![Right::Host("shop.test".into())],
                    why: "connect".into(),
                },
            });
            assert_eq!(access["title"], tr::GIVE_MORE_ACCESS.get());
            assert_eq!(access["choices"][1]["label"], tr::FOR_WHOLE_SESSION.get());
            assert!(access["detail"].as_str().unwrap().contains("shop.test"));
            edit
        })
    });
    assert_ne!(variants[0]["choices"], variants[1]["choices"]);
    for choice in ["allow", "always", "grant-0"] {
        assert!(map::answer(&offer(true), &json!({"ask":"q","choice":choice})).is_none());
    }
    assert!(matches!(
        map::answer(&offer(true), &json!({"ask":"q","choice":"deny"})),
        Some(Answer::Deny(_))
    ));
}

#[test]
fn phone_keeps_a_failed_command_on_its_own_step_when_the_turn_succeeds() {
    use talk::*;
    let mut row = Row {
        agent: "codex".into(),
        folder: "/w/shop".into(),
        ended: Ended::Done,
        ..Default::default()
    };
    let mut command = Step::new(Act::Run {
        command: "ls missing".into(),
        about: "Check stock".into(),
    });
    command.state = StepState::Failed;
    command.out = "missing file".into();
    let step = map::item(
        &Item {
            id: "check".into(),
            at: 1,
            end: Some(2),
            over: false,
            body: Body::Step(command),
        },
        &row,
    );
    assert_eq!(step["kind"], "tool");
    assert_eq!(step["tool"]["icon"], "terminal");
    assert_eq!(step["tool"]["st"], "error");
    assert_eq!(step["tool"]["out"], "missing file");
    let done = map::state(&row, None);
    assert_eq!(done["end"], "ok");
    assert!(done.get("errors").is_none());
    row.ended = Ended::Broken;
    assert_eq!(map::state(&row, None)["end"], "error");
}

#[test]
fn phone_shows_notes_and_results_but_no_login_command_or_private_logs() {
    use talk::*;
    let show = |body| {
        map::item(
            &Item {
                id: "i".into(),
                at: 0,
                end: Some(1),
                over: true,
                body,
            },
            &Row {
                agent: "codex".into(),
                folder: "/w/shop".into(),
                ..Default::default()
            },
        )
    };
    let sign_in = show(Body::Error(Problem {
        why: Why::SignIn {
            agent: "claude".into(),
            name: "Claude Code".into(),
            command: "sensitive".into(),
            interactive: true,
        },
        text: "sensitive".into(),
    }));
    assert!(!sign_in.to_string().contains("sensitive"));
    for why in [
        Why::Other,
        Why::NotInstalled,
        Why::Gone,
        Why::Limit { until: None },
    ] {
        let fault = show(Body::Error(Problem {
            why,
            text: "private diagnostic".to_owned(),
        }));
        assert!(!fault.to_string().contains("private diagnostic"), "{fault}");
        assert!(fault["text"].as_str().unwrap().contains("Codex"));
    }
    assert!(sign_in["text"].as_str().unwrap().contains("Claude Code"));
    assert_eq!(
        show(Body::Note(Note::Stopped))["text"],
        phrases::acts::note(&Note::Stopped)
    );

    let mut command = Step::new(Act::Run {
        command: "ls -l".into(),
        about: "Shop".into(),
    });
    command.log = Some("/private/transcript".into());
    command.pictures.push("/private/image".into());
    command.out = "order".into();
    let step = show(Body::Step(command));
    assert_eq!(step["tool"]["detail"], "ls -l");
    assert_eq!(step["tool"]["out"], "order");
    assert!(!step.to_string().contains("/private/"));
    let mut answered = Step::new(Act::Ask {
        questions: vec!["Colour?".into()],
        answers: vec![("Colour?".into(), "red".into())],
    });
    answered.out = "ok".into();
    let step = show(Body::Step(answered));
    assert_eq!(step["tool"]["detail"], "Colour?\n→ red");
    assert_eq!(step["tool"]["out"], "");
    let mut edit = Step::new(Act::Edit {
        path: "items".into(),
    });
    edit.edits
        .push(Edit::of("items", "", "new\n".repeat(75).as_str()));
    let step = show(Body::Step(edit));
    let detail = step["tool"]["detail"].as_str().unwrap();
    assert_eq!(detail.matches("+ new").count(), 60);
    assert!(detail.ends_with("15"));
}

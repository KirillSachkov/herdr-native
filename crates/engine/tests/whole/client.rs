//! A program that goes through the `client` crate, as the window does.

use crate::rig::*;
use client::{Client, Word};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use talk::wire::*;
use talk::*;

#[test]
fn help_and_version_never_start_an_engine_or_create_a_home() {
    let root = std::env::temp_dir().join(format!("hn-help-{}", std::process::id()));
    let call = |args: &[&str]| {
        let out = Rig::command(&root, USUAL).args(args).output().unwrap();
        assert!(out.status.success());
        assert!(!root.exists());
        String::from_utf8(out.stdout).unwrap()
    };
    let help = call(&[]);
    assert_eq!(help, call(&["--help"]));
    for part in [
        "engine",
        "kit",
        "lang",
        "terminal",
        "host",
        "HERDR_NATIVE_HOME",
    ] {
        assert!(help.contains(part));
    }
    assert_eq!(
        call(&["--version"]),
        format!(
            "herdr-native-engine {} (wire {VERSION})\n",
            env!("CARGO_PKG_VERSION")
        )
    );
}

#[test]
fn separate_homes_never_share_a_journal_or_a_socket() {
    let one = Rig::new("one-home", USUAL);
    let two = Rig::new("other-home", USUAL);
    assert_ne!(one.socket(), two.socket());
    assert_ne!(one.home().journal(), two.home().journal());
    let mut a = one.view();
    let mut b = two.view();
    a.begin(&one, "claude");
    b.begin(&two, "codex");
    assert!(one.home().journal().is_file() && two.home().journal().is_file());
    assert!(!one.root.join("home/.local/state/herdr-native").exists());
    assert!(!two.root.join("home/.local/state/herdr-native").exists());
}

type Heard = Arc<(Mutex<Vec<Word>>, Condvar)>;

fn client(rig: &Rig, starts: bool) -> (Client, Heard) {
    let heard = Heard::default();
    let (to, root) = (heard.clone(), rig.root.clone());
    let start = move || {
        anyhow::ensure!(starts, "no engine here");
        let mut engine = Rig::command(&root, USUAL).arg("engine").spawn()?;
        std::fs::write(root.join("engine.pid"), engine.id().to_string())?;
        std::thread::spawn(move || engine.wait());
        Ok(())
    };
    let client = Client::new(rig.home(), start, move |word| {
        to.0.lock().unwrap().push(word);
        to.1.notify_all();
    });
    (client, heard)
}

/// The first word that fits, whenever it comes.
fn hears<T>(heard: &Heard, what: &str, is: impl Fn(&Word) -> Option<T>) -> T {
    let till = Instant::now() + Duration::from_secs(12);
    let mut words = heard.0.lock().unwrap();
    loop {
        if let Some(found) = words.iter().find_map(&is) {
            return found;
        }
        let left = till.saturating_duration_since(Instant::now());
        assert!(!left.is_zero(), "never heard {what}: {words:#?}");
        words = heard.1.wait_timeout(words, left).unwrap().0;
    }
}

fn reply(heard: &Heard, id: u64) -> Option<Refusal> {
    hears(heard, "a reply", |w| match w {
        Word::News(News::Reply { to, error }) if *to == id => Some(*error),
        _ => None,
    })
}

fn send(id: &str, text: &str) -> Request {
    let message = Message {
        id: id.into(),
        text: text.into(),
        ..Message::default()
    };
    Request::Send {
        chat: CHAT.into(),
        message,
        now: false,
    }
}

#[test]
fn what_was_asked_with_no_engine_there_is_done_once_by_the_next_one() {
    let mut rig = Rig::new("client", USUAL);
    let (client, heard) = client(&rig, true);
    let new = Request::New {
        chat: CHAT.into(),
        agent: "claude".into(),
        folder: rig.root.join("work").to_string_lossy().into(),
        settings: Settings::default(),
    };
    let first = client.ask(new.clone());
    client.ask(Request::Watch { chat: CHAT.into() });
    assert_eq!(reply(&heard, first), None);
    rig.crash();
    // The client starts an engine by itself, and this one knows the chat.
    let sent = client.ask(send("u1", "hello"));
    assert_eq!(reply(&heard, sent), None);
    // The same message under another number: the answer to the first was lost.
    assert_eq!(reply(&heard, client.ask(send("u1", "hello"))), None);
    hears(&heard, "the answer", |w| match w {
        Word::News(News::Rows { rows, .. }) => {
            rows.iter().find(|r| r.line == "Done: hello").map(|_| ())
        }
        _ => None,
    });
    // It was watched all along, also over the crash.
    let view = rig.view();
    let mut view = { view };
    view.watch();
    assert_eq!(view.now().texts(), ["Done: hello"]);
    let told = heard.0.lock().unwrap().clone();
    let here = told.iter().filter(|w| **w == Word::Here).count();
    assert_eq!(here, 2);
    let whole = |w: &&Word| matches!(w, Word::News(News::Chat { .. }));
    assert_eq!(told.iter().filter(whole).count(), 2, "{told:#?}");
    assert!(
        told.iter()
            .any(|w| matches!(w, Word::News(News::Update { .. })))
    );
}

#[test]
fn a_chat_made_twice_and_closed_twice_is_no_refusal() {
    let rig = Rig::new("client-twice", USUAL);
    let (client, heard) = client(&rig, true);
    let new = || Request::New {
        chat: CHAT.into(),
        agent: "claude".into(),
        folder: "/".into(),
        settings: Settings::default(),
    };
    let close = || Request::Close { chat: CHAT.into() };
    for request in [new(), new(), close(), close()] {
        assert_eq!(reply(&heard, client.ask(request)), None);
    }
    let gone = client.ask(send("u1", "hello"));
    assert_eq!(reply(&heard, gone), Some(Refusal::NoChat));
}

#[test]
fn an_engine_that_cannot_start_is_told_of_once_and_looked_for_on() {
    let mut rig = Rig::new("client-none", USUAL);
    rig.crash();
    let (client, heard) = client(&rig, false);
    let why = hears(&heard, "why", |w| match w {
        Word::Away(why) => Some(why.clone()),
        _ => None,
    });
    assert_eq!(why, "no engine here");
    let asked = client.ask(Request::Close { chat: "x".into() });
    rig.again();
    assert_eq!(reply(&heard, asked), None);
    let words = heard.0.lock().unwrap();
    let away = |w: &&Word| matches!(w, Word::Away(_));
    assert_eq!(words.iter().filter(away).count(), 1);
}

#[test]
fn a_silent_start_names_the_log_and_recovers() {
    let mut rig = Rig::new("client-silent", USUAL);
    rig.crash();
    let heard = Heard::default();
    let to = heard.clone();
    let began = Instant::now();
    let client = Client::new(
        rig.home(),
        || Ok(()),
        move |word| {
            to.0.lock().unwrap().push(word);
            to.1.notify_all();
        },
    );
    let why = hears(&heard, "log", |w| match w {
        Word::Away(why) => Some(why.clone()),
        _ => None,
    });
    assert!(began.elapsed() >= Duration::from_secs(3));
    assert!(
        why.ends_with(&*rig.home().path().join("engine.log").to_string_lossy()),
        "{why}"
    );
    rig.again();
    assert_eq!(
        reply(&heard, client.ask(Request::Close { chat: "x".into() })),
        None
    );
    assert!(heard.0.lock().unwrap().contains(&Word::Here));
}

#[test]
fn a_socket_is_not_an_answer() {
    use std::os::unix::net::UnixListener;
    let mut rig = Rig::new("client-not-ready", USUAL);
    rig.crash();
    let socket = rig.socket();
    let _ = std::fs::remove_file(&socket);
    let listener = UnixListener::bind(socket).unwrap();
    let (client, heard) = client(&rig, false);
    let (connection, _) = listener.accept().unwrap();
    hears(&heard, "a timeout", |w| match w {
        Word::Away(why) if why.ends_with("engine.log") => Some(()),
        _ => None,
    });
    drop(connection);
    drop(listener);
    rig.again();
    assert_eq!(
        reply(&heard, client.ask(Request::Close { chat: "x".into() })),
        None
    );
    assert!(heard.0.lock().unwrap().contains(&Word::Here));
}

#[test]
fn a_window_keeps_the_place_of_an_unseen_chat_but_receives_only_its_row() {
    let mut rig = Rig::new("hidden", USUAL);
    let mut other = rig.view();
    other.begin(&rig, "claude");
    let (client, heard) = client(&rig, false);
    let ask = |request| assert_eq!(reply(&heard, client.ask(request)), None);
    let view = |chat: Option<&str>| {
        ask(Request::Viewing {
            chat: chat.map(str::to_owned),
        })
    };
    let watch = |chat: &str| ask(Request::Watch { chat: chat.into() });
    let clear = || heard.0.lock().unwrap().clear();
    let no_answer = || {
        let words = heard.0.lock().unwrap();
        assert!(
            !words.iter().any(|w| matches!(
                w,
                Word::News(News::Chat {chat, ..} | News::Update {chat, ..}) if chat==CHAT
            )),
            "{words:?}"
        );
    };
    let finished = |expected: &str| {
        hears(&heard, "only the row", |word| match word {
            Word::News(News::Rows { rows, .. }) => rows
                .iter()
                .any(|r| r.chat == CHAT && r.line == expected)
                .then_some(()),
            _ => None,
        })
    };
    view(Some(CHAT));
    watch(CHAT);
    ask(Request::New {
        chat: "b".into(),
        agent: "codex".into(),
        folder: rig.root.join("work").to_string_lossy().into(),
        settings: Settings::default(),
    });
    view(Some("b"));
    watch("b");
    clear();
    other.send("u1", "shop", false);
    other.till("the other window receives the words", |s| {
        s.texts() == ["Done: shop"]
    });
    finished("Done: shop");
    no_answer();
    clear();
    rig.crash();
    rig.again();
    hears(
        &heard,
        "the current chat after reconnect",
        |word| match word {
            Word::News(News::Chat { chat, .. }) if chat == "b" => Some(()),
            _ => None,
        },
    );
    view(None);
    ask(send("u2", "site"));
    finished("Done: site");
    no_answer();
    view(Some(CHAT));
    view(Some(CHAT));
    let words = heard.0.lock().unwrap();
    let chats: Vec<_> = words
        .iter()
        .filter_map(|word| match word {
            Word::News(News::Chat { chat, items, .. }) if chat == CHAT => Some(items),
            _ => None,
        })
        .collect();
    assert_eq!(chats.len(), 1);
    let texts = chats[0].iter().filter_map(|item| match &item.body {
        Body::Text { text } => Some(text.as_str()),
        _ => None,
    });
    assert_eq!(texts.collect::<Vec<_>>(), ["Done: shop", "Done: site"]);
    drop(words);
    view(Some("b"));
    ask(Request::Unwatch { chat: CHAT.into() });
    clear();
    view(Some(CHAT));
    no_answer();
}

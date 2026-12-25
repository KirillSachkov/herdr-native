//! A program that goes through the `client` crate, as the window does.

use crate::rig::*;
use client::{Client, Word};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use talk::wire::*;
use talk::*;

type Heard = Arc<(Mutex<Vec<Word>>, Condvar)>;

fn client(rig: &Rig, starts: bool) -> (Client, Heard) {
    let heard = Heard::default();
    let (to, root) = (heard.clone(), rig.root.clone());
    let start = move || {
        anyhow::ensure!(starts, "no engine here");
        let mut engine = Rig::command(&root, USUAL).spawn()?;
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
    let remove = || Request::Remove { chat: CHAT.into() };
    for request in [new(), new(), remove(), remove()] {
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
    let asked = client.ask(Request::Remove { chat: "x".into() });
    rig.again();
    assert_eq!(reply(&heard, asked), None);
    let words = heard.0.lock().unwrap();
    let away = |w: &&Word| matches!(w, Word::Away(_));
    assert_eq!(words.iter().filter(away).count(), 1);
}

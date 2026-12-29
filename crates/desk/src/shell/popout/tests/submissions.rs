//! Two first messages submitted from a second window, before the engine
//! acknowledges either. A fresh client can never receive the old replies.
use super::*;
use talk::wire::{AgentRow, Refusal};

fn empty_thread() -> Vec<Word> {
    let mut batch = replies("a");
    for word in &mut batch {
        if let Word::News(News::Rows { rows, .. }) = word {
            rows[0].session = None;
            rows[0].temporary = true;
        }
    }
    for agent in ["claude", "codex"] {
        batch.push(Word::News(News::Agent(AgentRow {
            agent: agent.into(),
            name: agent.into(),
            installed: true,
            acp: None,
            can: Default::default(),
            models: vec![],
            usual: Default::default(),
        })));
    }
    batch
}

fn reply(peer: &Peer, to: u64, error: Option<Refusal>, cx: &mut TestAppContext) {
    peer.tx
        .try_send(Word::News(News::Reply { to, error }))
        .unwrap();
    cx.run_until_parked();
}

fn child(
    model: &Entity<Model>,
    peers: &RefCell<Vec<Peer>>,
    top: &mut VisualTestContext,
    cx: &mut TestAppContext,
) -> (Peer, VisualTestContext) {
    show(top, "row-a");
    let handle = window(model, "a", cx);
    let peer = peers.borrow().last().unwrap().clone();
    for word in empty_thread() {
        peer.tx.try_send(word).unwrap();
    }
    activate(handle, cx);
    let view = VisualTestContext::from_window(handle.into(), cx);
    view.simulate_resize(size(px(1350.), px(900.)));
    cx.run_until_parked();
    (peer, view)
}

fn send(peer: &Peer, view: &mut VisualTestContext, text: &str) -> u64 {
    write(view, text);
    click(view, "attach", MouseButton::Left);
    view.simulate_path_prompt_response(|_| Some(vec![format!("/work/shop/{text}.md").into()]));
    view.run_until_parked();
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    peer.commands
        .borrow()
        .iter()
        .position(|r| {
            matches!(r, Request::Send {message,..}
        if message.text == text && message.files.len() == 1)
        })
        .expect("sent with its attachment") as u64
        + 1
}

#[derive(Clone, Copy)]
enum Outcome {
    Pending(usize),
    BothRefused,
    Accepted(usize),
    TimedOut,
}

fn recover(after: Outcome, cx: &mut TestAppContext) {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join("window.json");
    let peers = Rc::new(RefCell::new(Vec::new()));
    let model = main_model(theme(), path.clone(), peers.clone(), cx);
    let main = cx.add_window(|w, cx| Shell::new(model.clone(), w, cx));
    let mut top = VisualTestContext::from_window(main.into(), cx);
    model.update(cx, |m, cx| m.hear(empty_thread(), cx));
    activate(main, cx);
    write(&mut top, "independent draft");
    let (peer, mut other) = child(&model, &peers, &mut top, cx);
    let tickets = [
        send(&peer, &mut other, "cart"),
        send(&peer, &mut other, "shipping"),
    ];
    write(&mut other, "later");
    let refused = Some(Refusal::NotReceived);
    let expected = match after {
        Outcome::Pending(i) => {
            reply(&peer, tickets[1 - i], refused, cx);
            "cart\n\nshipping\n\nlater"
        }
        Outcome::BothRefused | Outcome::TimedOut => {
            reply(&peer, tickets[1], refused, cx);
            let error = if matches!(after, Outcome::TimedOut) {
                Some(Refusal::Unconfirmed)
            } else {
                refused
            };
            reply(&peer, tickets[0], error, cx);
            "cart\n\nshipping\n\nlater"
        }
        Outcome::Accepted(i) => {
            reply(&peer, tickets[i], None, cx);
            if i == 0 {
                "shipping\n\nlater"
            } else {
                "cart\n\nlater"
            }
        }
    };
    other.simulate_keystrokes(KEYS.close_window);
    cx.run_until_parked();
    assert!(peer.tx.is_closed());
    model.update(cx, |m, _| m.save_now());
    let saved = std::fs::read_to_string(&path).unwrap();
    for text in ["cart", "shipping", "later"] {
        let quoted = format!("\"{text}\"");
        assert_eq!(saved.contains(text), expected.contains(text), "{text}");
        assert!(saved.matches(&quoted).count() <= 1);
    }
    assert_eq!(field(main, cx), "independent draft");
    activate(main, cx);
    let (next, mut again) = child(&model, &peers, &mut top, cx);
    let handle = window(&model, "a", cx);
    assert_eq!(field(handle, cx), expected);
    let files = handle
        .update(cx, |s, _, cx| s.composer.read(cx).draft(cx).files)
        .unwrap();
    let names = ["cart", "shipping"]
        .into_iter()
        .filter(|name| expected.contains(name))
        .map(|name| format!("/work/shop/{name}.md"))
        .collect::<Vec<_>>();
    assert_eq!(files, names);
    click(&mut again, "agent", MouseButton::Left);
    click(&mut again, "line-1", MouseButton::Left);
    assert_eq!(field(handle, cx), "");
    assert!(again.debug_bounds("park-draft").is_none());
    again.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(!next.commands.borrow().iter().any(|r| matches!(
        r,
        Request::Send { .. } | Request::Pass { .. } | Request::New { .. }
    )));
    click(&mut again, "agent", MouseButton::Left);
    click(&mut again, "line-0", MouseButton::Left);
    click(&mut again, "park-draft", MouseButton::Left);
    assert_eq!(field(handle, cx), expected);
    assert_eq!(field(main, cx), "independent draft");
    main.update(cx, |_, w, _| w.remove_window()).unwrap();
    cx.run_until_parked();
    assert!(next.tx.is_closed());
}

#[gpui::test]
fn closing_between_two_first_receipts_keeps_both_messages_in_order(cx: &mut TestAppContext) {
    for pending in [0, 1] {
        recover(Outcome::Pending(pending), cx);
    }
}

#[gpui::test]
fn reopening_after_first_refusals_preserves_the_intended_agent(cx: &mut TestAppContext) {
    recover(Outcome::BothRefused, cx);
    recover(Outcome::TimedOut, cx);
}

#[gpui::test]
fn only_an_unconfirmed_first_message_returns_after_window_close(cx: &mut TestAppContext) {
    for accepted in [0, 1] {
        recover(Outcome::Accepted(accepted), cx);
    }
}

#[gpui::test]
fn an_empty_thread_lost_on_restart_offers_its_first_messages_only_in_new(cx: &mut TestAppContext) {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join("window.json");
    let peers = Rc::new(RefCell::new(Vec::new()));
    let model = main_model(theme(), path.clone(), peers.clone(), cx);
    let main = cx.add_window(|w, cx| Shell::new(model.clone(), w, cx));
    let mut top = VisualTestContext::from_window(main.into(), cx);
    model.update(cx, |m, cx| m.hear(empty_thread(), cx));
    activate(main, cx);
    let (peer, mut other) = child(&model, &peers, &mut top, cx);
    let first = send(&peer, &mut other, "cart");
    send(&peer, &mut other, "shipping");
    reply(&peer, first, Some(Refusal::NotReceived), cx);
    write(&mut other, "today");
    let gone = || {
        Word::News(News::Rows {
            revision: [0; 2],
            rows: vec![],
            gone: vec!["a".into()],
        })
    };
    peer.tx.try_send(gone()).unwrap();
    model.update(cx, |m, cx| m.hear([gone()], cx));
    cx.run_until_parked();
    assert!(peer.tx.is_closed());
    model.update(cx, |m, _| m.save_now());
    main.update(cx, |_, w, _| w.remove_window()).unwrap();
    cx.run_until_parked();
    drop(model);

    let calls = Rc::new(RefCell::new(Vec::new()));
    let model = recording_model(theme(), path, peers, calls.clone(), cx);
    let main = cx.add_window(|w, cx| Shell::new(model.clone(), w, cx));
    let mut top = VisualTestContext::from_window(main.into(), cx);
    let mut batch = empty_thread();
    for word in &mut batch {
        if let Word::News(News::Rows { rows, .. }) = word {
            rows[0].original = Some(2);
        }
    }
    model.update(cx, |m, cx| {
        m.hear(batch, cx);
        m.go(Page::Chat("a".into()), cx);
    });
    activate(main, cx);
    assert_eq!(field(main, cx), "");
    assert!(top.debug_bounds("park-draft").is_none());
    model.update(cx, |m, cx| {
        m.desk.kept.agent = "claude".into();
        m.go(Page::New, cx);
    });
    cx.run_until_parked();
    assert_eq!(field(main, cx), "");
    click(&mut top, "park-draft", MouseButton::Left);
    assert_eq!(field(main, cx), "cart\n\nshipping\n\ntoday");
    assert!(top.debug_bounds("file: cart.md").is_some());
    assert!(top.debug_bounds("file: shipping.md").is_some());
    click(&mut top, "agent", MouseButton::Left);
    click(&mut top, "line-1", MouseButton::Left);
    assert_eq!(field(main, cx), "");
    assert!(top.debug_bounds("park-draft").is_none());
    assert!(!calls.borrow().iter().any(|r| matches!(
        r,
        Request::New { .. } | Request::Send { .. } | Request::Pass { .. }
    )));
    main.update(cx, |_, w, _| w.remove_window()).unwrap();
    cx.run_until_parked();
}

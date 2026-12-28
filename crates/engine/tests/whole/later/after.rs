use super::*;
use std::fs;
use talk::dispatch::After;

const SOURCE: &str = "source";

fn running(rig: &Rig, view: &mut View, prompt: &str) -> (Seen, View, After) {
    let target = ready(view);
    let mut source = rig.view();
    let row = target.row();
    assert_eq!(
        source.ask(Request::New {
            chat: SOURCE.into(),
            folder: row.folder.clone(),
            agent: row.agent.clone(),
            settings: Settings::default(),
        }),
        None
    );
    source.turn_to(SOURCE);
    fs::write(rig.root.join("agent/hold-step"), "").unwrap();
    source.send("first", prompt, false);
    let active = source.till("a receipt for this turn", |s| s.row().completion.is_some());
    let after = After::new(active.row(), Some(row))
        .unwrap_or_else(|| panic!("advertised an unusable turn {:?} for {row:?}", active.row()));
    (target, source, after)
}

fn finish(rig: &Rig) {
    fs::remove_file(rig.root.join("agent/hold-step")).unwrap();
}

fn take(agent: &str) -> Request {
    Request::EditQueue {
        chat: CHAT.into(),
        message: "later".into(),
        agent: agent.into(),
        ticket: "return".into(),
    }
}

fn held(view: &View) {
    let held = view.till("waiting without a timer", |s| s.head.later.is_some());
    let draft = held.head.later.unwrap();
    assert_eq!(draft.after.unwrap().chat, SOURCE);
    assert_eq!(draft.at, 0);
    assert!(draft.paused.is_none());
}

fn interrupted(view: &mut View) {
    let seen = view.till("manual recovery", |s| paused(s, Paused::Interrupted));
    assert_eq!(seen.texts(), ["Done: shop"]);
    assert_eq!(view.ask(early()), Some(Refusal::PendingWork));
    assert_eq!(view.ask(take(&seen.row().agent)), None);
    assert!(view.now().head.later.is_none());
}

with_each! {
    the_selected_turn_triggers_once_without_a_window_or_a_chain(rig, view, USUAL) {
        let (target, mut source, after) = running(&rig, &mut view, "hold-step private-source");
        let later = |receipt| schedule(&target, When::After(receipt), vec![]);
        let mut unknown = View::connection(&rig.socket());
        assert_eq!(unknown.ask(later(after.clone())), Some(Refusal::Unknown));
        let mut stale = after.clone();
        stale.turn += 1;
        assert_eq!(view.ask(later(stale)), Some(Refusal::Over));
        let mut stale = after.clone();
        stale.target_turn += 1;
        assert_eq!(view.ask(later(stale)), Some(Refusal::Over));
        let mut stale = after.clone();
        stale.token[0] ^= 1;
        assert_eq!(view.ask(later(stale)), Some(Refusal::Over));
        let mut stale = after.clone();
        stale.chat = CHAT.into();
        assert_eq!(view.ask(later(stale)), Some(Refusal::Over));

        let mut request = later(after.clone());
        let prompt = "hold stream";
        if let Request::Schedule { message, .. } = &mut request {
            message.text = prompt.into();
        }
        assert_eq!(view.ask(request.clone()), None);
        assert_eq!(view.ask(request.clone()), None);
        held(&view);
        source.till("the receipt is claimed", |s| s.row().completion.is_none());
        let mut third = rig.view();
        assert!(third.now().rows.iter().any(|r| r.chat == SOURCE && r.completion.is_none()));
        assert_eq!(third.ask(Request::New {
            chat: "third".into(),
            folder: target.row().folder.clone(),
            agent: target.row().agent.clone(),
            settings: Settings::default(),
        }), None);
        let mut duplicate = later(After { target_turn: 0, ..after.clone() });
        if let Request::Schedule { chat, to, .. } = &mut duplicate {
            *chat = "third".into();
            to.session = None;
        }
        assert_eq!(third.ask(duplicate), Some(Refusal::Over));
        source.send("again", "another source turn", false);
        drop(third);
        drop(view);
        drop(source);
        finish(&rig);

        let mut reopened = rig.view();
        reopened.watch();
        let working = reopened.till("automatic turn accepted", |s| {
            s.said("later").is_some_and(|m| m.reached == Reached::Taken)
                && s.row().status == Status::Working
        });
        assert!(working.row().completion.is_none());
        assert_eq!(working.said("later").unwrap().text, prompt);
        assert!(working.head.later.is_none());
        fs::write(rig.root.join("agent/retry-go"), "").unwrap();
        let sent = reopened.answered(prompt);
        assert_eq!(sent.row().turn, target.row().turn + 1);
        assert!(!sent.texts().join(" ").contains("private-source"));
        assert_eq!(reopened.ask(request), None);
        let mut late = later(after);
        if let Request::Schedule { message, .. } = &mut late {
            message.id = "different".into();
        }
        assert_eq!(reopened.ask(late), Some(Refusal::Over));
        assert!(reopened.now().head.queue.is_empty());
    }

    a_failed_turn_does_not_arm_its_successor(rig, view, USUAL) {
        let (target, mut source, after) = running(&rig, &mut view, "hold-step limit");
        assert_eq!(view.ask(schedule(&target, When::After(after), vec![])), None);
        held(&view);
        finish(&rig);
        source.till("source error", |s| s.row().ended == Ended::Broken);
        source.send("second", "successful", true);
        source.answered("successful");
        interrupted(&mut view);
    }

    closing_the_source_intercepts_its_completion(rig, view, USUAL) {
        let (target, mut source, after) = running(&rig, &mut view, "hold-step");
        let turn = after.turn;
        assert_eq!(view.ask(schedule(&target, When::After(after), vec![])), None);
        held(&view);
        assert_eq!(source.ask(Request::StopAndClose { chat: SOURCE.into(), turn }), None);
        finish(&rig);
        interrupted(&mut view);
    }

    an_unconfirmed_receipt_is_not_replayed_when_the_engine_returns(rig, view, USUAL) {
        let (target, _source, after) = running(&rig, &mut view, "hold-step");
        let request = schedule(&target, When::After(after), vec![]);
        assert_eq!(view.ask(request.clone()), None);
        held(&view);
        rig.crash();
        finish(&rig);
        rig.again();
        view = rig.view();
        view.watch();
        assert_eq!(view.ask(request), None);
        interrupted(&mut view);
    }
}

with_each! {
    returning_or_sending_now_releases_the_claim_before_the_source_finishes(rig, view, USUAL) {
        let (target, source, after) = running(&rig, &mut view, "hold-step");
        let later = |receipt| schedule(&target, When::After(receipt), vec![]);
        assert_eq!(view.ask(later(after.clone())), None);
        held(&view);
        assert_eq!(view.ask(take(&target.row().agent)), None);
        let active = source.till("source available again", |s| s.row().completion.is_some());
        assert_eq!(active.row().completion, Some(after.token));
        let mut next = later(after);
        if let Request::Schedule { message, .. } = &mut next {
            message.id = "second".into();
        }
        assert_eq!(view.ask(next), None);
        held(&view);
        assert_eq!(view.ask(Request::SendEarly { chat: CHAT.into(), message: "second".into() }), None);
        let delivered = view.answered("compare site");
        assert!(delivered.said("later").is_none());
        assert!(delivered.said("second").is_some());
        assert!(delivered.head.later.is_none());
        finish(&rig);
        source.answered("hold-step");
        assert!(view.now().head.queue.is_empty());
    }

    a_waiting_question_must_be_answered_before_the_event(rig, view, USUAL) {
        let prompt = "hold-step stale-finish ask";
        let (target, mut source, after) = running(&rig, &mut view, prompt);
        let mut other = rig.view();
        other.watch();
        let request = schedule(&target, When::After(after.clone()), vec![]);
        assert_eq!(view.ask(request.clone()), None);
        assert_eq!(other.ask(request), None);
        let mut different = schedule(&target, When::After(after), vec![]);
        if let Request::Schedule { message, .. } = &mut different {
            message.id = "other".into();
        }
        assert_eq!(other.ask(different), Some(Refusal::Over));
        held(&other);
        source.send("next", "after permission", false);
        finish(&rig);
        let question = source.till("source question", |s| !s.head.asks.is_empty());
        assert_eq!(question.head.queue.len(), 1);
        assert_eq!(question.head.queue[0].id, "next");
        held(&view);
        assert_eq!(view.now().texts(), ["Done: shop"]);
        source.answer(Answer::Allow);
        source.answered("after permission");
        let done = view.answered("compare site");
        let also = other.answered("compare site");
        assert_eq!(done.row().turn, target.row().turn + 1);
        assert_eq!(done.texts(), also.texts());
    }

    the_same_turn_cannot_authorize_a_replaced_attachment(rig, view, USUAL) {
        let (target, source, after) = running(&rig, &mut view, "hold-step");
        let path = rig.root.join("work/cart.txt");
        fs::write(&path, "shop").unwrap();
        let names = vec![path.to_string_lossy().to_string()];
        assert_eq!(view.ask(schedule(&target, When::After(after), names)), None);
        held(&view);
        fs::rename(&path, rig.root.join("original")).unwrap();
        fs::write(&path, "shop").unwrap();
        finish(&rig);
        source.answered("hold-step");
        let saved = view.till("replaced file", |s| paused(s, Paused::Changed));
        assert_eq!(saved.texts(), ["Done: shop"]);
        assert_eq!(saved.head.later.as_ref().unwrap().message.files.len(), 1);
    }

    changing_the_target_invalidates_the_trigger_before_delivery(rig, view, USUAL) {
        let (target, source, after) = running(&rig, &mut view, "hold-step");
        assert_eq!(view.ask(schedule(&target, When::After(after), vec![])), None);
        held(&view);
        view.set(Settings { model: Some("changed".into()), ..target.row().settings.clone() });
        finish(&rig);
        source.answered("hold-step");
        let saved = view.till("changed target", |s| paused(s, Paused::Changed));
        assert_eq!(saved.texts(), ["Done: shop"]);
        assert!(saved.head.later.unwrap().after.is_some());
    }
}

fn confirmed(rig: &mut Rig, view: &mut View, attachment: bool) {
    let (target, source, after) = running(rig, view, "hold-step");
    let before = view.now().work.settings;
    let cap = WorkSettings {
        turn_limit: Some(TurnLimit::Fixed(0)),
        ..before
    };
    assert_eq!(view.ask(Request::WorkSettings { before, after: cap }), None);
    let mut files = vec![];
    if attachment {
        let path = rig.root.join("work/cart.txt");
        fs::write(&path, "shop").unwrap();
        files.push(path.display().to_string());
    }
    let request = schedule(&target, When::After(after), files.clone());
    assert_eq!(view.ask(request.clone()), None);
    held(view);
    finish(rig);
    source.answered("hold-step");
    let saved = |s: &Seen| {
        if attachment {
            // The file check must wait for a slot. The event is already durable.
            s.head
                .later
                .as_ref()
                .is_some_and(|p| p.after.is_none() && p.paused.is_none() && p.at > 0)
        } else {
            // Without files it can already be in the ordinary queue.
            s.head.waiting_slot == Some(0) && s.head.queue.len() == 1
        }
    };
    view.till("committed success", saved);
    rig.crash();
    rig.again();
    *view = rig.view();
    view.watch();
    view.till("still paused by capacity", saved);
    // Reconnect may retry the request whose acknowledgement was lost.
    assert_eq!(view.ask(request.clone()), None);
    assert_eq!(
        view.ask(Request::WorkSettings {
            before: cap,
            after: before
        }),
        None
    );
    let sent = view.till("one automatic turn", |s| {
        s.row().status == Status::Idle
            && s.said("later").is_some_and(|m| m.reached == Reached::Taken)
    });
    let message = sent.said("later").unwrap();
    assert_eq!(message.text, "compare site");
    assert_eq!(message.files, files);
    assert_eq!(sent.row().turn, target.row().turn + 1);
    assert!(sent.head.later.is_none() && sent.head.queue.is_empty());
    assert_eq!(view.ask(request), None);
    assert!(view.now().head.later.is_none());
}

with_each! {
    the_confirmed_trigger_survives_restart_before_its_file_check(rig, view, USUAL) {
        confirmed(&mut rig, &mut view, true);
    }
    a_committed_turn_waiting_for_a_slot_survives_without_another_event(rig, view, USUAL) {
        confirmed(&mut rig, &mut view, false);
    }
}

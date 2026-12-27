//! The buttons for a delayed receipt and an agent that has stopped listening.
use super::*;

#[gpui::test]
fn the_silence_warning_leaves_codex_and_the_next_message_to_the_person(cx: &mut TestAppContext) {
    let rig = Rig::new("window-silent", "500,600000,600000,15000,5000,3000,350");
    let mut observer = rig.view();
    observer.begin(&rig, "codex");
    observer.send("u1", "shop", true);
    observer.answered_by("shop", "codex");
    let mut r = open(cx, &rig);
    let first = r.current().session;
    r.post("mute");
    r.till("silence", |m, _| {
        m.here().is_some_and(|o| o.head.hold == Some(Hold::Silent))
    });
    r.scene.frame(230);
    r.scene.adapter(true);
    let words = "The agent has been silent since your message. It may have it or not: wait, or stop and send it again";
    r.scene.control(words);
    assert_eq!(r.current().status, Status::Working);
    r.scene.press("send");
    r.till("stopped", |m, _| {
        m.desk.open().is_some_and(|r| r.status == Status::Idle)
            && m.here().is_some_and(|o| o.head.hold.is_none())
    });
    r.scene.frame(230);
    r.post("recall");
    r.done("codex", "recall");
    assert_eq!(r.current().session, first);
    assert!(!r.texts().iter().any(|text| text.contains("mute")));
}

#[gpui::test]
fn clicking_stop_before_codex_names_the_turn_stops_only_that_turn(cx: &mut TestAppContext) {
    let rig = Rig::new("window-early-stop", "5000,600000,600000");
    let mut observer = rig.view();
    observer.begin(&rig, "codex");
    let mut r = open(cx, &rig);
    let wait = rig.root.join("agent/block-setup");
    std::fs::write(&wait, "turn/start").unwrap();
    r.post("count 5000 every 10");
    r.till("receipt before the turn", |m, _| {
        m.here()
            .is_some_and(|o| o.head.status == Status::Working && o.head.queue.is_empty())
    });
    rig::until("unanswered turn/start", || {
        rig.root.join("agent/blocked-pid").is_file()
    });
    r.scene.frame(230);
    r.scene.press("send");
    r.scene.press("send");
    std::fs::remove_file(wait).unwrap();
    let seen = observer.till("stop", |s| s.row().ended == Ended::Stopped);
    assert_eq!(
        seen.items
            .iter()
            .filter(|i| matches!(i.body, Body::Note(Note::Stopped)))
            .count(),
        1
    );
    assert!(seen.items.iter().any(|i|matches!(&i.body,Body::User(s) if s.reached==Reached::Taken && s.text=="count 5000 every 10")));
    assert!(seen.head.queue.is_empty());
    r.till("stopped", |m, _| {
        m.desk.open().is_some_and(|row| row.ended == Ended::Stopped)
    });
    r.scene.frame(230);
    r.post("site");
    r.done("codex", "site");
}

#[gpui::test]
fn the_stop_button_retries_a_missed_acp_cancel_in_the_same_session(cx: &mut TestAppContext) {
    let rig = Rig::new("window-cancel", "5000,600000,600000");
    rig.install_acp(".kimi-code/bin", "kimi");
    std::fs::write(rig.root.join("agent/miss-stops"), "1").unwrap();
    let mut observer = rig.view();
    observer.begin(&rig, "kimi");
    observer.send("u1", "hang", true);
    observer.till("active", |s| {
        s.said("u1").is_some() && s.row().session.is_some()
    });
    let mut r = open(cx, &rig);
    let first = r.current().session;
    r.scene.press("send");
    r.till("end of turn", |m, _| {
        m.desk.open().is_some_and(|row| row.ended == Ended::Stopped)
    });
    assert_eq!(
        std::fs::read_to_string(rig.root.join("agent/cancels")).unwrap(),
        "shop\nshop\n"
    );
    r.scene.frame(230);
    r.post("site");
    r.done("kimi", "site");
    assert_eq!(r.current().session, first);
}

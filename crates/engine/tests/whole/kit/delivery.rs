//! Drive both ends through the same public commands as the two windows.
use super::*;

fn task(rig: &Rig, words: &str) -> String {
    run(rig, CHAT, &["new", "--report", "--title", "Review", words])
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap()
        .to_owned()
}

fn replies(seen: &Seen) -> Vec<&Said> {
    seen.items
        .iter()
        .filter_map(|item| match &item.body {
            Body::User(s) if s.text.starts_with("<thread kind=\"report\"") => Some(s),
            _ => None,
        })
        .collect()
}

fn idle(rig: &Rig) -> View {
    let mut parent = rig.view();
    parent.begin(rig, "claude");
    parent.send("u1", "first", false);
    parent.answered("first");
    parent
}

#[test]
fn the_next_private_conversation_is_not_sent_back() {
    let rig = Rig::new("private-followup", USUAL);
    let parent = idle(&rig);
    let child = task(&rig, "check");
    parent.till("first answer", |s| {
        replies(s).len() == 1 && s.head.status == Status::Idle
    });
    let mut view = rig.view();
    view.turn_to(&child);
    view.send("p1", "only here", false);
    view.answered("only here");
    run(&rig, CHAT, &["send", &child, "second"]).unwrap();
    let seen = parent.till("second answer", |s| replies(s).len() >= 2);
    let all = replies(&seen);
    assert_eq!(all.len(), 2);
    assert!(all[0].text.contains("Done: check"));
    assert!(
        all[1].text.contains("Done: second") && !all[1].text.contains("only here"),
        "{all:?}"
    );
}

#[test]
fn a_reply_joins_a_working_parent() {
    let rig = Rig::new("working-parent", USUAL);
    let mut parent = idle(&rig);
    parent.send("u2", "count 2000 every 5", true);
    parent.till("in turn", |s| {
        s.head.status == Status::Working && s.row().turn == 2
    });
    task(&rig, "check");
    let seen = parent.till("a steer", |s| !replies(s).is_empty());
    assert!(replies(&seen)[0].mid);
    assert_eq!(seen.head.status, Status::Working);
    parent.stop();
}

#[test]
fn a_reply_never_wakes_a_blocked_stopped_or_broken_parent() {
    for (words, expected) in [
        ("ask", Ended::No),
        ("count 500 every 10", Ended::Stopped),
        ("crash", Ended::Broken),
    ] {
        let rig = Rig::new(&format!("park-{expected:?}"), USUAL);
        let mut parent = idle(&rig);
        parent.send("u2", words, true);
        if expected == Ended::Stopped {
            parent.till("working", |s| {
                s.row().turn == 2 && s.row().status == Status::Working
            });
            parent.stop();
        }
        let status = if expected == Ended::No {
            Status::Blocked
        } else {
            Status::Idle
        };
        parent.till("waiting for person", |s| {
            s.row().turn == 2 && s.row().status == status && s.row().ended == expected
        });
        task(&rig, "check");
        let seen = parent.till("reply parked", |s| !s.head.queue.is_empty());
        assert_eq!(seen.head.queue.len(), 1);
        assert!(seen.head.queue[0].text.contains("Done: check") && !seen.head.queue[0].now);
        std::thread::sleep(Duration::from_millis(150));
        let seen = parent.now();
        assert_eq!(seen.head.queue.len(), 1);
        assert_eq!(seen.head.status, status);
        assert!(replies(&seen).is_empty());
    }
}

#[test]
fn a_broken_child_reports_once_then_finishes_the_task() {
    let mut rig = Rig::new("broken-child", USUAL);
    let parent = idle(&rig);
    let child = task(&rig, "crash");
    let seen = parent.till("the crash", |s| {
        replies(s).len() == 1 && s.head.status == Status::Idle
    });
    let text = &replies(&seen)[0].text;
    assert!(
        text.contains("end=\"error\"") && text.contains("out of luck"),
        "{text}"
    );
    rig.crash();
    rig.again();
    let mut parent = rig.view();
    parent.watch();
    let mut view = rig.view();
    view.turn_to(&child);
    view.send("c2", "fixed", true);
    view.answered("fixed");
    let seen = parent.till("result", |s| replies(s).len() >= 2);
    let all = replies(&seen);
    assert_eq!(all.len(), 2);
    assert!(
        all[1].text.contains("Done: fixed") && !all[1].text.contains("out of luck"),
        "{all:?}"
    );
}

#[test]
fn the_answer_includes_the_queue_and_names_background_work() {
    let rig = Rig::new("child-queue", USUAL);
    let parent = idle(&rig);
    let id = task(&rig, "check ask");
    let mut child = rig.view();
    child.turn_to(&id);
    child.till("question", |s| s.head.status == Status::Blocked);
    child.send("c2", "second back", false);
    child.answer(Answer::Allow);
    child.answered("second back");
    let seen = parent.till("report", |s| !replies(s).is_empty());
    let text = &replies(&seen)[0].text;
    for expected in [
        "Done: check ask",
        "Done: second back",
        "Still running: npm run dev",
    ] {
        assert!(text.contains(expected), "{text}");
    }
    child.send("c3", "private", true);
    child.answered("private");
    std::thread::sleep(Duration::from_millis(1300));
    assert_eq!(replies(&parent.now()).len(), 1);
}

#[test]
fn a_lost_child_is_reported_in_the_queue_through_two_restarts() {
    let mut rig = Rig::new("lost-child", USUAL);
    let original = idle(&rig);
    let initial = rig.agent();
    let child = task(&rig, "count 2000 every 10");
    let mut view = rig.view();
    view.turn_to(&child);
    view.till("child at work", |s| {
        s.head.status == Status::Working && !s.texts().is_empty()
    });
    let pid = rig.agent();
    assert_ne!(pid, initial);
    let host = parent(pid);
    let process = Command::new("ps")
        .args(["-p", &host.to_string(), "-o", "command="])
        .output()
        .unwrap();
    let command = String::from_utf8_lossy(&process.stdout);
    assert!(command.contains("herdr-native-engine host "), "{command}");
    drop(original);
    rig.crash();
    // Only the host of this stand-in, as in the full crash test.
    assert_eq!(parent(pid), host);
    assert_eq!(unsafe { libc::kill(host, libc::SIGKILL) }, 0);
    for _ in 0..2 {
        rig.again();
        let mut parent = rig.view();
        parent.watch();
        parent.till("queued report", |s| !s.head.queue.is_empty());
        std::thread::sleep(Duration::from_millis(1150));
        let seen = parent.now();
        assert_eq!(seen.head.queue.len(), 1);
        assert!(seen.head.queue[0].text.contains("end=\"error\""));
        let report = &seen.head.queue[0].text;
        assert!(
            report.contains("Interrupted: the engine restarted"),
            "{report}"
        );
        assert!(
            !report.contains("The agent exited before finishing."),
            "{report}"
        );
        assert_eq!(seen.head.status, Status::Idle);
        assert!(replies(&seen).is_empty());
        rig.crash();
    }
}

#[test]
fn a_command_wakes_the_child_without_repeating_the_first_answer() {
    for words in ["file ready", ""] {
        let rig = Rig::new(&format!("wake-{}", words.len()), USUAL);
        let parent = idle(&rig);
        let id = task(&rig, "check back");
        let mut child = rig.view();
        child.turn_to(&id);
        let seen = parent.till("first", |s| {
            replies(s).len() == 1 && s.head.status == Status::Idle
        });
        assert!(
            replies(&seen)[0]
                .text
                .contains("Still running: npm run dev")
        );
        std::fs::write(rig.root.join("agent/job-reply"), words).unwrap();
        let job = child.now().head.jobs[0].id.clone();
        assert_eq!(child.ask(Request::StopJob { chat: id, job }), None);
        child.till("finished", |s| {
            s.head.jobs.is_empty() && s.head.status == Status::Idle
        });
        if words.is_empty() {
            std::thread::sleep(Duration::from_millis(1500));
            assert_eq!(replies(&parent.now()).len(), 1);
        } else {
            let seen = parent.till("the rest", |s| replies(s).len() == 2);
            let text = &replies(&seen)[1].text;
            assert!(
                text.contains(words) && !text.contains("check back"),
                "{text}"
            );
        }
    }
}

#[test]
fn compaction_is_not_an_answer_and_a_subagent_holds_the_result() {
    let rig = Rig::new("held-child", USUAL);
    let parent = idle(&rig);
    let id = task(&rig, "compact-only");
    let mut child = rig.view();
    child.turn_to(&id);
    child.till("summary", |s| {
        s.items
            .iter()
            .any(|i| matches!(i.body, Body::Note(Note::Compacted { .. })))
            && s.head.status == Status::Idle
    });
    std::thread::sleep(Duration::from_millis(1300));
    assert!(replies(&parent.now()).is_empty());
    child.send("c2", "check reviewer", true);
    let seen = child.answered("check reviewer");
    let job = seen
        .head
        .jobs
        .iter()
        .find(|job| job.agent)
        .unwrap()
        .id
        .clone();
    std::thread::sleep(Duration::from_millis(1300));
    assert!(replies(&parent.now()).is_empty());
    assert_eq!(child.ask(Request::StopJob { chat: id, job }), None);
    let seen = parent.till("report after the last subagent", |s| !replies(s).is_empty());
    assert!(replies(&seen)[0].text.contains("Done: check reviewer"));
}

#[test]
fn the_whole_result_is_either_owed_or_queued_and_the_heir_gets_it_once() {
    let mut rig = Rig::new("queued-inheritance", USUAL);
    let mut parent = idle(&rig);
    parent.send("u2", "count 2000 every 5", true);
    parent.till("busy", |s| {
        s.row().turn == 2 && s.head.status == Status::Working
    });
    parent.stop();
    parent.till("stopped", |s| s.row().ended == Ended::Stopped);
    let id = task(&rig, "check totals");
    let store = rusqlite::Connection::open_with_flags(
        rig.home().journal(),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .unwrap();
    // Read both sides from the same commit, up to and including delivery.
    let pair = || {
        store
            .query_row(
                "SELECT json_extract(c.data, '$.family.owes'),
                coalesce(json_array_length(p.data, '$.talk.queue'), 0)
         FROM chats c, chats p WHERE c.id=?1 AND p.id=?2",
                [&id, CHAT],
                |r| Ok((r.get::<_, bool>(0)?, r.get::<_, i64>(1)?)),
            )
            .unwrap()
    };
    assert_eq!(pair(), (true, 0));
    let until = Instant::now() + Duration::from_secs(8);
    loop {
        let state = pair();
        if state == (false, 1) {
            break;
        }
        assert_eq!(state, (true, 0));
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(10));
    }
    drop(store);
    rig.crash();
    rig.again();
    let mut original = rig.view();
    original.watch();
    original.till("durable reply", |s| {
        s.head.queue.len() == 1 && s.head.queue[0].text.contains("check totals")
    });
    let next = run(&rig, CHAT, &["new", "--handoff", "take over"]).unwrap();
    let next = next.split_whitespace().next().unwrap();
    let changed = original.till("queue moved", |s| {
        s.head.queue.is_empty()
            && s.rows
                .iter()
                .any(|r| r.chat == id && r.parent.as_deref() == Some(next))
    });
    assert!(replies(&changed).is_empty());
    let mut successor = rig.view();
    successor.turn_to(next);
    let delivered = successor.till("inherited answer", |s| replies(s).len() == 1);
    assert!(
        delivered
            .items
            .iter()
            .any(|i| matches!(&i.body,Body::User(s)
        if s.text.starts_with("<thread kind=\"handoff\"") && s.text.contains(&id)))
    );
    assert!(replies(&delivered)[0].text.contains("Done: check totals"));
    rig.crash();
    rig.again();
    let mut after = rig.view();
    after.turn_to(next);
    after.till("still here", |s| replies(s).len() == 1);
    std::thread::sleep(Duration::from_millis(1200));
    assert_eq!(replies(&after.now()).len(), 1);
}

#[test]
fn stopping_in_the_window_keeps_the_assignment_but_the_parent_can_cancel_it() {
    for cancel in [false, true] {
        let rig = Rig::new(if cancel { "cancel-job" } else { "pause-job" }, USUAL);
        let parent = idle(&rig);
        let id = task(&rig, "question");
        let mut child = rig.view();
        child.turn_to(&id);
        child.till("pending", |s| s.row().status == Status::Blocked);
        if cancel {
            run(&rig, CHAT, &["stop", &id]).unwrap();
        } else {
            child.stop();
        }
        child.till("stopped", |s| s.row().ended == Ended::Stopped);
        assert!(replies(&parent.now()).is_empty());
        child.send("later", "all set", true);
        child.answered("all set");
        if cancel {
            std::thread::sleep(Duration::from_millis(1300));
            assert!(replies(&parent.now()).is_empty());
        } else {
            let seen = parent.till("report after continuing", |s| !replies(s).is_empty());
            assert!(replies(&seen)[0].text.contains("all set"));
        }
    }
}

#[test]
fn a_long_unicode_answer_has_a_link_to_the_last_uncut_turn() {
    let rig = Rig::new("cut-answer", USUAL);
    let parent = idle(&rig);
    let input = format!("{} last word", "я".repeat(12_100));
    let id = task(&rig, &input);
    let seen = parent.till("short report", |s| !replies(s).is_empty());
    let report = talk::kit::Letter::parse(&replies(&seen)[0].text).unwrap();
    assert_eq!(
        (report.kind, report.chat, report.agent),
        ("report", id.as_str(), "claude")
    );
    assert!(!report.broken);
    assert_eq!(report.title, "Review");
    let (answer, note) = report.text.split_once("\n\nFull answer: ").unwrap();
    assert_eq!(answer.trim_end_matches('…').chars().count(), 12000);
    assert!(!answer.contains("last word"));
    assert_eq!(note, format!("kit read {id} --answer"));
    let full = run(&rig, CHAT, &["read", &id, "--answer"]).unwrap();
    assert!(full.contains("last word"));
}

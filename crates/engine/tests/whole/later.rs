use super::*;
use std::time::{SystemTime, UNIX_EPOCH};
use talk::dispatch::{Destination, Paused, When};

fn wall() -> Time {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as Time
}

fn schedule(seen: &Seen, when: When, files: Vec<String>) -> Request {
    Request::Schedule {
        chat: CHAT.into(),
        message: Message {
            id: "later".into(),
            text: "compare site".into(),
            files,
            now: false,
        },
        to: Box::new(Destination::from(seen.row())),
        when,
    }
}

fn early() -> Request {
    Request::SendEarly {
        chat: CHAT.into(),
        message: "later".into(),
    }
}

fn join(seen: &Seen) -> Request {
    Request::JoinQueue {
        chat: CHAT.into(),
        ticket: "joined".into(),
        to: Box::new(Destination::from(seen.row())),
        turn: seen.row().turn,
        expected: seen.head.queue.clone(),
    }
}

fn paused(seen: &Seen, why: Paused) -> bool {
    seen.head
        .later
        .as_ref()
        .is_some_and(|p| p.paused == Some(why))
}

fn ready(view: &mut View) -> Seen {
    view.send("first", "shop", false);
    view.answered("shop");
    view.till("saved session", |s| {
        s.row().status == Status::Idle && s.row().session.is_some()
    })
}

with_each! {
    joining_a_queue_checks_every_draft_before_steering_one_message(rig, view, USUAL) {
        view.send("first", "count 240 every 5", true);
        view.till("the stream", |s| !s.texts().is_empty());
        view.send("a", "first note", false);
        view.send("b", "second note", false);
        let before = view.till("two drafts", |s| s.head.queue.len()==2);
        assert_eq!(view.ask(Request::Reorder { chat: CHAT.into(), message: "b".into(), place: 0 }), None);
        let moved = view.till("the new order", |s| s.head.queue[0].id=="b");
        assert_eq!(view.ask(join(&before)), Some(Refusal::PendingWork));
        let mut edited = join(&moved);
        if let Request::JoinQueue { expected, .. } = &mut edited {
            expected[0].text = "a change".into();
        }
        assert_eq!(view.ask(edited), Some(Refusal::PendingWork));
        assert_eq!(view.ask(join(&moved)), None);
        let accepted = view.till("a single receipt", |s| s.said("joined").is_some_and(|m| m.reached == Reached::Taken));
        let said = accepted.said("joined").unwrap();
        assert_eq!(said.text, "second note\n\nfirst note");
        assert!(said.mid && accepted.head.queue.is_empty());
        assert!(accepted.said("a").is_none() && accepted.said("b").is_none());
        assert!(view.ask(join(&moved)).is_some());
        view.answered("count 240 every 5");
    }

    undo_is_exclusive_across_windows_and_a_crash(rig, view, USUAL) {
        let start = ready(&mut view);
        let mut other = rig.view();
        other.watch();
        assert_eq!(view.ask(schedule(&start,When::Undo(wall()-60_000),vec![])),Some(Refusal::Over));
        let before = wall();
        let request = schedule(&start, When::Undo(wall()), vec![]);
        assert_eq!(view.ask(request.clone()), None);
        let saved = other.till("held draft", |s| s.head.later.is_some());
        let draft = saved.head.later.as_ref().unwrap();
        assert!(draft.undo && draft.at >= before + When::GRACE);
        assert_eq!(view.ask(request.clone()), None);
        assert_eq!(view.now().head.later.as_ref().unwrap().at, draft.at);
        let edit = |ticket:&str| Request::EditQueue {
            chat: CHAT.into(), message: "later".into(), agent: start.row().agent.clone(), ticket: ticket.into(),
        };
        assert_eq!(other.ask(edit("right")), None);
        assert_eq!(view.ask(edit("left")), Some(Refusal::Sent));
        assert_eq!(view.ask(early()), Some(Refusal::Sent));
        rig.crash();
        rig.again();
        view = rig.view();
        view.watch();
        assert_eq!(view.ask(edit("right")), None);
        assert_eq!(view.ask(request), None);
        let seen = view.now();
        assert!(seen.head.later.is_none() && seen.said("later").is_none());
    }

    a_future_draft_keeps_its_file_and_is_delivered_once_after_restart(rig, view, USUAL) {
        let start = ready(&mut view);
        let path = rig.root.join("work").join("sale 文.txt");
        std::fs::write(&path, "shop").unwrap();
        let files = vec![path.to_string_lossy().into_owned()];
        assert_eq!(view.ask(schedule(&start, When::At(wall()-1), files.clone())), Some(Refusal::Over));
        let at = wall() + 2300;
        let request = schedule(&start, When::At(at), files.clone());
        assert_eq!(view.ask(request.clone()), None);
        rig.crash();
        rig.again();
        view = rig.view();
        view.watch();
        let held = view.till("scheduled after restart", |s| s.head.later.is_some());
        assert_eq!(held.head.later.unwrap().message.files, files);
        let seen = view.till("one new turn", |s| s.head.status == Status::Idle && s.said("later").is_some_and(|m| m.reached == Reached::Taken));
        assert!(wall() >= at);
        assert!(seen.head.later.is_none() && seen.head.queue.is_empty());
        assert_eq!(seen.said("later").unwrap().files, files);
        assert_eq!(view.ask(request), None);
        assert!(view.now().head.later.is_none());
        assert_eq!(view.ask(early()), Some(Refusal::Sent));
    }

    a_missed_deadline_and_a_missing_file_stay_visible_for_confirmation(rig, view, USUAL) {
        let start = ready(&mut view);
        let path = rig.root.join("work").join("list.txt");
        std::fs::write(&path, "cart").unwrap();
        let files = vec![path.to_string_lossy().into_owned()];
        assert_eq!(view.ask(schedule(&start, When::At(wall()+60_000), files.clone())), None);
        rig.crash();
        std::fs::remove_file(&path).unwrap();
        // Advance the deadline on disk instead of depending on how quickly the machine boots.
        let db=rusqlite::Connection::open(rig.home().journal()).unwrap();
        let saved:String=db.query_row("SELECT data FROM chats WHERE id=?1",[CHAT],|row|row.get(0)).unwrap();
        let mut kept:serde_json::Value=serde_json::from_str(&saved).unwrap();
        kept["appointment"]["draft"]["at"]=json!(1);
        db.execute("UPDATE chats SET data=?1 WHERE id=?2", [kept.to_string(), CHAT.into()]).unwrap();
        drop(db);
        rig.again();
        view=rig.view();
        view.watch();
        let missed=view.till("missed", |s| paused(s, Paused::Missed));
        assert!(missed.said("later").is_none());
        assert_eq!(view.ask(early()), None);
        let absent=view.till("missing attachment", |s| paused(s, Paused::Unavailable));
        assert!(absent.said("later").is_none());
        std::fs::write(&path, "cart").unwrap();
        view.set(Settings {model:Some("different".into()), ..start.row().settings.clone()});
        assert_eq!(view.ask(early()), Some(Refusal::Over));
        view.set(start.row().settings.clone());
        assert_eq!(view.ask(early()), None);
        let sent=view.till("confirmed", |s| s.said("later").is_some_and(|m| m.reached == Reached::Taken));
        assert_eq!(sent.said("later").unwrap().files, files);
    }

    the_deadline_never_answers_a_question_or_restarts_a_stopped_chat(rig, view, USUAL) {
        let start = ready(&mut view);
        assert_eq!(view.ask(schedule(&start, When::At(wall()+1500), vec![])), None);
        view.send("q", "ask", false);
        view.till("one question", |s| !s.head.asks.is_empty());
        assert_eq!(view.ask(early()), Some(Refusal::PendingWork));
        let held = view.till("held while waiting", |s| paused(s, Paused::Interrupted));
        assert!(held.said("later").is_none() && held.head.asks.len()==1);
        view.answer(Answer::Allow);
        let answer = view.answered("ask");
        assert!(paused(&answer, Paused::Interrupted));
        view.send("working", "count 300 every 5", false);
        view.till("another turn", |s| s.head.status == Status::Working);
        assert_eq!(view.ask(early()), None);
        let waiting = view.till("behind the turn", |s| s.head.queue.iter().any(|m| m.id=="later"));
        assert!(waiting.head.later.is_none());
        view.stop();
        let stopped = view.till("the queue waits", |s| s.head.queue_paused);
        assert!(stopped.said("later").is_none());
    }
}

with_each! {
    the_first_delayed_message_keeps_the_engine_not_the_agent_awake(rig,view,"300,600000,500") {
        let start = view.till("a fresh chat", |s| s.rows.iter().any(|r| r.chat==CHAT));
        let before = wall();
        assert_eq!(view.ask(schedule(&start,When::Undo(wall()),vec![])),None);
        drop(view);
        // No connection keeps the engine alive. Starting the provider before
        // the undo period ends would make this first message irrevocable.
        let _ = rig.agent();
        assert!(wall() >= before+When::GRACE);
        let mut view=rig.view();
        view.watch();
        let sent=view.answered("compare site");
        assert!(sent.head.later.is_none());
        assert_eq!(sent.said("later").unwrap().reached,Reached::Taken);
    }

    a_prepared_new_chat_accepts_its_first_draft_before_the_window_knows_the_session(rig,view,USUAL) {
        let agent=view.now().row().agent.clone();
        let folder=rig.root.join("work").to_string_lossy().into_owned();
        assert_eq!(view.ask(Request::Ahead{chat:"next".into(),agent:agent.clone(),folder:folder.clone(),settings:Settings::default()}),None);
        let pid=rig.agent();
        assert_eq!(view.ask(Request::New{chat:"next".into(),agent:agent.clone(),folder:folder.clone(),settings:Settings::default()}),None);
        view.turn_to("next");
        view.till("ready", |s| s.rows.iter().any(|r|r.chat=="next" && r.idle_host && (agent!="codex" || r.session.is_some())));
        let to=Destination{agent, folder, settings:Settings::default(), session:None};
        let message=Message{id:"first".into(),text:"hello".into(),..Default::default()};
        assert_eq!(view.ask(Request::Schedule{chat:"next".into(),to:Box::new(to),message,when:When::Undo(wall())}),None);
        assert_eq!(view.ask(Request::SendEarly{chat:"next".into(),message:"first".into()}),None);
        view.answered("hello");
        assert_eq!(pid,rig.agent());
    }

    closing_a_chat_with_a_future_draft_requires_confirmation_on_reopen(rig,view,USUAL) {
        let start=ready(&mut view);
        assert_eq!(view.ask(schedule(&start,When::At(wall()+60_000),vec![])),None);
        assert_eq!(view.ask(Request::Close{chat:CHAT.into()}),None);
        assert_eq!(view.ask(Request::Reopen{chat:CHAT.into()}),None);
        view.watch();
        assert!(paused(&view.now(),Paused::Interrupted));
        assert_eq!(view.ask(early()),None);
        view.answered("compare site");
    }
}

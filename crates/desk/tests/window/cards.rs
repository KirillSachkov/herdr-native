//! What the agent asks, and what becomes of words that are on their way.

use super::*;

fn blocked(asks: Vec<Ask>) -> Head {
    Head {
        status: Status::Blocked,
        asks,
        ..Head::default()
    }
}

fn update(scene: &mut Scene, head: Head) {
    let update = Update {
        head: Some(head),
        ..Update::default()
    };
    scene.hear(vec![Word::News(News::Update {
        chat: "a".into(),
        update: Box::new(update),
    })]);
}

fn no(scene: &mut Scene, error: Refusal) {
    let error = Some(error);
    let to = scene.last.get() - u64::from(error == Some(Refusal::NoAgent));
    scene.hear(vec![Word::News(News::Reply { to, error })]);
}

fn ask(id: &str, what: AskWhat) -> Ask {
    Ask {
        id: id.into(),
        from: None,
        what,
    }
}

fn question(id: &str, texts: &[&str]) -> Ask {
    let one = |text: &&str| Question {
        id: text.to_string(),
        header: String::new(),
        text: text.to_string(),
        many: false,
        options: ["red", "blue"]
            .map(|label| Choice {
                label: label.into(),
                about: String::new(),
            })
            .into(),
    };
    let questions = texts.iter().map(one).collect();
    ask(id, AskWhat::Questions { questions })
}

#[gpui::test]
fn a_message_that_did_not_go_comes_back(cx: &mut TestAppContext) {
    let mut scene = Scene::with(cx, Head::default());
    scene.write("fix it");
    scene.keys("enter");
    // What is written meanwhile is another message.
    scene.write("and then");
    assert_eq!(scene.field(), "and then");
    no(&mut scene, Refusal::InUse);
    assert_eq!(scene.field(), "fix it\n\nand then");
    assert!(scene.sees("field-issue"));
    scene.cx.executor().advance_clock(Duration::from_secs(30));
    scene.cx.run_until_parked();
    assert!(scene.sees("field-issue"));
    // It is told once.
    no(&mut scene, Refusal::InUse);
    assert_eq!(scene.field(), "fix it\n\nand then");
    scene.press("send");
    assert!(!scene.sees("field-issue"));
}

#[gpui::test]
fn a_thread_that_was_not_made_leaves_its_words_for_another(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, None, vec![row("a", 1, Status::Idle)]);
    scene.go(Page::New);
    scene.write("fix it");
    scene.keys("enter");
    no(&mut scene, Refusal::NoAgent);
    assert!(scene.sees("field-issue"));
    assert_eq!(scene.desk(|d| d.page.clone()), Page::New);
    assert_eq!(scene.desk(|d| d.rows().len()), 1);
    assert_eq!(scene.field(), "fix it");
    // One who has gone elsewhere stays there, and finds them on that page.
    scene.keys("enter");
    scene.go(Page::Chat("a".into()));
    scene.write("mine");
    no(&mut scene, Refusal::NoAgent);
    assert_eq!(scene.field(), "mine");
    scene.go(Page::New);
    assert_eq!(scene.field(), "fix it");
}

#[gpui::test]
fn the_field_comes_down_with_the_first_message_only(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, None, vec![row("a", 1, Status::Idle)]);
    scene.go(Page::Chat("a".into()));
    assert!(!scene.sees("glides"));
    scene.go(Page::New);
    let middle = scene.cx.debug_bounds("field: lit").unwrap();
    scene.write("fix it");
    scene.keys("enter");
    assert!(scene.sees("glides"));
    let down = scene.cx.debug_bounds("field: lit").unwrap();
    assert!(down.top() >= middle.top());
    // Another one that is opened has its field where it is.
    scene.go(Page::New);
    scene.go(Page::Chat("a".into()));
    assert!(!scene.sees("glides"));
}

#[gpui::test]
fn the_server_card_offers_only_the_permission_span_it_was_given(cx: &mut TestAppContext) {
    for session in [false, true] {
        let question = ask(
            "page",
            AskWhat::Leave {
                act: Act::Other {
                    name: "shop".into(),
                    input: "https://shop.invalid/cart".into(),
                },
                edits: vec![],
                why: String::new(),
                always: session.then(Vec::new),
                only_no: false,
                choices: vec![],
                rights: vec![],
            },
        );
        let mut scene = Scene::with(cx, blocked(vec![question]));
        assert!(scene.sees("asks: shop?") && scene.sees("asked: https://shop.invalid/cart"));
        assert_eq!(scene.sees("always"), session);
        look_at_the_card();
        scene.press(if session { "always" } else { "allow" });
        assert_eq!(
            scene.answers(),
            [if session {
                Answer::Always
            } else {
                Answer::Allow
            }]
        );
    }
}

#[gpui::test]
fn the_card_says_what_is_asked_and_who_waits(cx: &mut TestAppContext) {
    let mut long = Edit::of("/w/shop/a.rs", "", &"x\n".repeat(300));
    long.lines.truncate(300);
    let edit = AskWhat::Leave {
        act: Act::Edit {
            path: "/w/shop/a.rs".into(),
        },
        edits: vec![long],
        why: "It is outside of the folder".into(),
        always: Some(vec![]),
        only_no: false,
        choices: vec![],
        rights: vec![],
    };
    let mut scene = Scene::with(cx, blocked(vec![ask("1", edit), leave("2"), leave("3")]));
    for words in [
        "asks: Edit a.rs?",
        "asks: and more: 2",
        "asked: It is outside of the folder",
    ] {
        assert!(scene.sees(words), "{words}");
    }
    // A long one is scrolled inside of the card.
    let tall = scene.cx.debug_bounds("asked").unwrap().size.height;
    let window = scene.cx.update(|window, _| window.viewport_size().height);
    assert!(tall < window * 0.35, "{tall}");
    // The choices, and the first of them stands out.
    assert!(scene.sees("allow") && scene.sees("always") && scene.sees("deny"));
    // Another question does not take its place while it waits.
    let head = blocked(vec![leave("2"), leave("3")]);
    update(&mut scene, head);
    assert!(scene.sees("asks: Run this command?") && scene.sees("asked: rm x"));
}

#[gpui::test]
fn a_plan_is_accepted_or_goes_on(cx: &mut TestAppContext) {
    let plan = AskWhat::Plan {
        text: "# One\n\n- two".into(),
    };
    let mut scene = Scene::with(cx, blocked(vec![ask("p", plan)]));
    assert!(scene.sees("asks: The plan is ready"));
    look_at_the_card();
    scene.press("plan-on");
    assert_eq!(scene.answers(), [Answer::Deny(String::new())]);
    scene.press("accept");
    assert_eq!(scene.answers(), [Answer::Allow]);
}

#[gpui::test]
fn one_that_only_can_be_denied_says_why(cx: &mut TestAppContext) {
    let form = AskWhat::Leave {
        act: Act::Other {
            name: "shop".into(),
            input: "{}".into(),
        },
        edits: vec![],
        why: "Answer it in a terminal".into(),
        always: None,
        only_no: true,
        choices: vec![],
        rights: vec![],
    };
    let mut scene = Scene::with(cx, blocked(vec![ask("f", form)]));
    assert!(scene.sees("asked: Answer it in a terminal"));
    assert!(scene.sees("deny") && !scene.sees("allow") && !scene.sees("always"));
}

#[gpui::test]
fn words_with_a_file_are_no_answer(cx: &mut TestAppContext) {
    let mut scene = Scene::with(cx, blocked(vec![question("q", &["one", "two"])]));
    let composer = scene.shell.read_with(&scene.cx, |s, _| s.composer.clone());
    scene.write("look here");
    composer.update(&mut scene.cx, |c, cx| {
        c.attach(&[PathBuf::from("/w/shop/a.txt")], cx)
    });
    scene.cx.run_until_parked();
    scene.asked();
    scene.keys("enter");
    assert_eq!(scene.sent(), [("look here".into(), false)]);
    // Plain words are.
    scene.write("green");
    scene.keys("enter");
    assert!(scene.sent().is_empty());
    assert!(scene.sees("asks: two"));
}

#[gpui::test]
fn a_question_asked_anew_begins_anew(cx: &mut TestAppContext) {
    let mut scene = Scene::with(cx, blocked(vec![question("q", &["one", "two"])]));
    look_at_the_card();
    scene.press("option-0");
    assert!(scene.sees("asks: two"));
    // Another one comes behind it: the card stays, and so does the place in it.
    let both = vec![question("q", &["one", "two"]), question("r", &["three"])];
    update(&mut scene, blocked(both));
    assert!(scene.sees("asks: two"));
    update(&mut scene, blocked(vec![question("q2", &["one", "two"])]));
    assert!(scene.sees("asks: one"));
    look_at_the_card();
    scene.press("option-1");
    look_at_the_card();
    scene.press("option-1");
    let blue = || vec!["blue".to_owned()];
    let both = BTreeMap::from([("one".to_owned(), blue()), ("two".to_owned(), blue())]);
    assert_eq!(scene.answers(), [Answer::Chosen(both)]);
}

#[gpui::test]
fn a_late_refusal_returns_only_its_own_words_to_their_thread(cx: &mut TestAppContext) {
    let mut scene = Scene::with(cx, Head::default());
    scene.write("first");
    scene.keys("enter");
    let first = scene.last.get();
    scene.write("second");
    scene.keys("enter");
    let second = scene.last.get();
    scene.go(Page::New);
    scene.write("somewhere else");
    let reply = |to, error| Word::News(News::Reply { to, error });
    scene.hear(vec![
        reply(second, None),
        reply(first, Some(Refusal::InUse)),
        reply(second, Some(Refusal::NoChat)),
    ]);
    assert_eq!(scene.field(), "somewhere else");
    assert!(!scene.sees("field-issue"));
    scene.go(Page::Chat("a".into()));
    assert_eq!(scene.field(), "first");
}

#[gpui::test]
fn a_thread_waiting_for_permission_opens_and_takes_an_answer(cx: &mut TestAppContext) {
    let rows = ["a", "b", "c"].map(|chat| row(chat, 1, Status::Idle));
    let mut scene = Scene::new(cx, None, rows.into());
    scene.go(Page::Chat("a".into()));
    scene.tell("a", Head::default());
    for (chat, selector, look) in [("b", "row-b", Look::light()), ("c", "row-c", Look::dark())] {
        scene.cx.update(|window, cx| {
            look.install(cx);
            window.refresh();
        });
        scene.cx.run_until_parked();
        scene.rows(vec![row(chat, 1, Status::Blocked)], &[]);
        scene.press(selector);
        scene.tell(chat, blocked(vec![leave("run")]));
        assert!(scene.sees("asks: Run this command?"));
        assert!(scene.sees("asked: rm x"));
        let hint = scene
            .shell
            .read_with(&scene.cx, |s, cx| s.composer.read(cx).placeholder(cx));
        assert_eq!(hint, "Or write what to do instead");
        look_at_the_card();
        scene.press("allow");
        let answer = scene
            .asked()
            .into_iter()
            .find(|r| matches!(r, Request::Answer { .. }));
        assert_eq!(
            answer,
            Some(Request::Answer {
                chat: chat.into(),
                ask: "run".into(),
                answer: Answer::Allow,
            })
        );
        scene.go(Page::Chat("a".into()));
    }
}

#[gpui::test]
fn the_card_answers_the_oldest_child_but_typing_stays_here(cx: &mut TestAppContext) {
    let mut scene = Scene::with(cx, blocked(vec![question("q", &["parent"])]));
    let child = |id: &str, at, text: &str| Row {
        parent: Some("a".into()),
        child_asks: vec![question("q", &[text])],
        ..row(id, at, Status::Blocked)
    };
    scene.rows(vec![child("c", 3, "later"), child("b", 2, "first")], &[]);
    assert!(scene.sees("asks: first"));
    scene.write("for the parent");
    scene.keys("enter");
    let requests = scene.asked();
    assert!(requests.iter().any(|r|matches!(r,Request::Send{chat,message,now:false} if chat=="a" && message.text=="for the parent")));
    assert!(!requests.iter().any(|r| matches!(r, Request::Answer { .. })));
    look_at_the_card();
    scene.press("option-0");
    assert!(
        scene
            .asked()
            .iter()
            .any(|r| matches!(r,Request::Answer{chat,ask,..} if chat=="b" && ask=="q"))
    );
    scene.rows(vec![], &["b"]);
    assert!(scene.sees("asks: later"));
    scene.frame(200);
    scene.press("child-words");
    assert_eq!(scene.desk(|d| d.page.clone()), Page::Chat("c".into()));
    scene.rows(vec![], &["c"]);
    scene.go(Page::Chat("a".into()));
    assert!(scene.sees("asks: parent"));
}

#[gpui::test]
fn a_provider_can_offer_several_distinct_grants(cx: &mut TestAppContext) {
    let mut permission = leave("p");
    let AskWhat::Leave { choices, .. } = &mut permission.what else {
        unreachable!()
    };
    *choices = vec![
        ("once".into(), "Only now".into()),
        ("local".into(), "Always in shop".into()),
        ("all".into(), "Everywhere".into()),
    ];
    let mut scene = Scene::with(cx, blocked(vec![permission]));
    assert!(scene.sees("deny") && !scene.sees("allow") && !scene.sees("always"));
    scene.press("grant-1");
    assert!(scene.answers().is_empty());
    look_at_the_card();
    scene.press("grant-1");
    assert_eq!(
        scene.answers(),
        [Answer::Chosen(
            [("permission".into(), vec!["local".into()])].into()
        )]
    );
}

#[gpui::test]
fn the_next_question_grows_in_place_and_cannot_take_a_stray_click(cx: &mut TestAppContext) {
    let mut scene = Scene::with(cx, blocked(vec![leave("1")]));
    scene.cx.update(|_, cx| cx.set_reduce_motion(false));
    scene.frame(220);
    let top = |s: &mut Scene, name| f32::from(s.cx.debug_bounds(name).unwrap().top());
    let before = top(&mut scene, "asks: Run this command?");
    let field = top(&mut scene, "field: lit");
    let plan = AskWhat::Plan {
        text: "A step\n\n".repeat(24),
    };
    update(&mut scene, blocked(vec![ask("2", plan)]));
    let first = top(&mut scene, "asks: The plan is ready");
    assert_eq!(before, first);
    scene.frame(50);
    let middle = top(&mut scene, "asks: The plan is ready");
    assert!(middle < before);
    update(&mut scene, blocked(vec![leave("3")]));
    assert_eq!(top(&mut scene, "asks: Run this command?"), middle);
    scene.press("allow");
    assert!(scene.answers().is_empty());
    scene.frame(220);
    assert_eq!(top(&mut scene, "asks: Run this command?"), before);
    assert_eq!(top(&mut scene, "field: lit"), field);
    update(&mut scene, Head::default());
    assert!(!scene.sees("allow"));
    scene.frame(50);
    assert!(scene.sees("dock-card"));
    scene.frame(220);
    assert!(!scene.sees("dock-card"));
}

#[gpui::test]
fn the_tray_follows_its_content_without_borrowing_space_from_another_chat(cx: &mut TestAppContext) {
    let mut scene = Scene::with(cx, Head::default());
    scene.cx.update(|_, cx| cx.set_reduce_motion(false));
    scene.frame(220);
    let tasks = Head {
        tasks: vec![Task {
            id: "1".into(),
            state: TaskState::Now,
            text: "Check the order".into(),
        }],
        ..Head::default()
    };
    update(&mut scene, tasks.clone());
    let h = |s: &mut Scene| f32::from(s.cx.debug_bounds("dock-tray").unwrap().size.height);
    scene.frame(45);
    let middle = h(&mut scene);
    scene.frame(220);
    let closed = h(&mut scene);
    assert!(0. < middle && middle < closed, "{middle} {closed}");
    scene.press("Tasks 0 of 1");
    scene.frame(45);
    let more = h(&mut scene);
    scene.frame(220);
    assert!(closed < more && more < h(&mut scene));
    update(&mut scene, Head::default());
    assert!(!scene.sees("tray"));
    assert!(scene.sees("dock-tray"));
    scene.go(Page::New);
    assert!(!scene.sees("dock-tray"));
    scene.go(Page::Chat("a".into()));
    scene.cx.update(|_, cx| cx.set_reduce_motion(true));
    update(&mut scene, tasks);
    assert_eq!(
        h(&mut scene),
        f32::from(scene.cx.debug_bounds("tray").unwrap().size.height)
    );
    update(&mut scene, Head::default());
    assert!(!scene.sees("dock-tray"));
}

/// Check the position of the final row throughout the transition.
#[gpui::test]
fn the_end_stays_above_the_field_on_every_frame(cx: &mut TestAppContext) {
    use gpui::{ScrollDelta, ScrollEvent, point, px};
    let mut scene = Scene::new(cx, None, vec![row("a", 1, Status::Blocked)]);
    scene.go(Page::Chat("a".into()));
    scene.cx.update(|_, cx| cx.set_reduce_motion(false));
    let items = (0..60)
        .map(|i| Item {
            id: format!("reply{i}"),
            at: 1,
            end: None,
            over: true,
            body: Body::Text {
                text: format!("Order number {i}."),
            },
        })
        .collect();
    scene.hear(vec![Word::News(News::Chat {
        chat: "a".into(),
        start: 0,
        items,
        head: Box::new(blocked(vec![leave("1")])),
    })]);
    scene.frame(220);
    let feed = scene.model(|m| m.here().unwrap().feed.clone());
    let list = feed.read_with(&scene.cx, |f, _| f.list().clone());
    let last = list.item_count() - 1;
    let gap = |s: &mut Scene| {
        let end = list.bounds_for_item(last).unwrap().bottom();
        let top = s.cx.debug_bounds("dock-card").unwrap().top();
        f32::from(top - end)
    };
    let start = gap(&mut scene);
    assert!((0.0..24.).contains(&start), "{start}");
    let first = list.logical_scroll_top().item_ix;
    let check = |s: &mut Scene| assert!((gap(s) - start).abs() <= 1., "{} != {start}", gap(s));
    scene.write("a\nb\nc\nd\ne");
    check(&mut scene);
    let mut head = blocked(vec![ask(
        "2",
        AskWhat::Plan {
            text: "A step\n\n".repeat(12),
        },
    )]);
    head.tasks = vec![Task {
        id: "1".into(),
        state: TaskState::Now,
        text: "Check the order".into(),
    }];
    update(&mut scene, head);
    for ms in [0, 20, 45, 75, 80] {
        scene.frame(ms);
        check(&mut scene);
    }
    scene.press("Tasks 0 of 1");
    for ms in [0, 35, 75, 120] {
        scene.frame(ms);
        check(&mut scene);
    }
    assert!(list.logical_scroll_top().item_ix > first);
    let position = list.bounds_for_item(last).unwrap().center();
    scene.cx.simulate_event(ScrollEvent {
        position,
        delta: ScrollDelta::Pixels(point(px(0.), px(850.))),
        ..Default::default()
    });
    scene.cx.run_until_parked();
    assert!(list.logical_scroll_top().item_ix <= first);
    assert!(scene.sees("to-end"));
    scene.press("to-end");
    check(&mut scene);
}

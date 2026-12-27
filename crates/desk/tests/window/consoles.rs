use super::*;
use desk::{Console, TerminalAgent};

fn change(scene: &mut Scene, f: impl FnOnce(&mut Model, &mut gpui::Context<Model>)) {
    let m = scene.shell.read_with(&scene.cx, |s, _| s.model.clone());
    scene.cx.update(|_, cx| m.update(cx, f));
    scene.cx.run_until_parked();
}
fn agent(pid: u32, status: Status) -> TerminalAgent {
    TerminalAgent {
        probe: TerminalProbe {
            key: "one".into(),
            agent: "codex".into(),
            pids: vec![pid],
            folder: "/w/shop".into(),
            ..Default::default()
        },
        title: "cart".into(),
        status,
        changed: 100,
        ..Default::default()
    }
}
fn identify(scene: &mut Scene, agent: TerminalAgent) -> u64 {
    change(scene, |m, cx| m.console_agent("one", Some(agent), cx));
    scene
        .asked()
        .iter()
        .find_map(|r| match r {
            Request::TerminalSessions { generation, .. } => Some(*generation),
            _ => None,
        })
        .unwrap()
}
fn reply(scene: &mut Scene, generation: u64, session: &str) {
    let past = Past {
        agent: "codex".into(),
        session: session.into(),
        folder: "/w/shop".into(),
        project: "/w/shop".into(),
        title: "the cart".into(),
        ..Default::default()
    };
    scene.hear(vec![Word::News(News::TerminalSessions {
        generation,
        sessions: vec![("one".into(), past)],
    })]);
    scene.frame(240);
}

#[gpui::test]
fn the_terminal_owns_the_agent_row_until_it_exits(cx: &mut TestAppContext) {
    let own = Row {
        agent: "codex".into(),
        session: Some("shop-session".into()),
        unread: true,
        ..row("a", 12, Status::Idle)
    };
    let mut scene = Scene::new(cx, None, vec![own, row("b", 15, Status::Idle)]);
    scene.go(Page::Chat("b".into()));
    change(&mut scene, |m, cx| {
        m.attach_console(
            Console::new("one".into(), "/w/shop".into(), 90),
            Some("b".into()),
            false,
            cx,
        )
    });
    let ticket = identify(&mut scene, agent(11, Status::Blocked));
    reply(&mut scene, ticket, "shop-session");
    assert_eq!(scene.desk(|d| d.order().len()), 2);
    assert!(!scene.sees("row-a"));
    assert!(scene.sees("console-row") && scene.sees("console-mark-Asks"));
    let label = |s: &Scene| s.desk(|d| d.console_title(d.console().unwrap()));
    change(&mut scene, |m, cx| {
        m.console_agent("one", Some(agent(11, Status::Working)), cx)
    });
    scene.frame(220);
    assert!(scene.sees("console-mark-Works"));
    assert!(!scene.sees("console-mark-Done"));
    change(&mut scene, |m, cx| {
        m.console_agent("one", Some(agent(11, Status::Idle)), cx)
    });
    scene.frame(220);
    assert!(scene.sees("console-mark-Done"));
    scene.press("console-row");
    scene.frame(220);
    assert_eq!(label(&scene), "thread a");
    assert_eq!(scene.desk(|d| d.console().unwrap().opened), 12);
    assert!(!scene.sees("console-mark-Done"));
    assert!(
        scene
            .asked()
            .iter()
            .all(|r| !matches!(r, Request::Watch { .. } | Request::Open { .. }))
    );
    change(&mut scene, |m, _| m.desk.kept.list_hidden = true);
    assert_eq!(scene.desk(|d| d.order().len()), 2);
    change(&mut scene, |m, cx| {
        m.desk.kept.list_hidden = false;
        m.console_ended("one", cx)
    });
    scene.frame(240);
    assert!(scene.sees("row-a") && !scene.sees("console-row"));
    assert_eq!(scene.desk(|d| d.page.clone()), Page::Chat("b".into()));
    assert!(scene.desk(|d| d.kept.closed.is_empty()));
}

#[gpui::test]
fn late_matches_do_not_replace_a_new_agent_and_undo_reads_the_right_session(
    cx: &mut TestAppContext,
) {
    let mut scene = Scene::with(cx, Head::default());
    change(&mut scene, |m, cx| {
        m.attach_console(
            Console::new("one".into(), "/w/shop".into(), 10),
            Some("a".into()),
            true,
            cx,
        )
    });
    let old = identify(&mut scene, agent(1, Status::Working));
    let live = identify(&mut scene, agent(2, Status::Idle));
    reply(&mut scene, live, "new-session");
    reply(&mut scene, old, "old-session");
    assert_eq!(
        scene
            .desk(|d| d.console().unwrap().session.clone())
            .as_deref(),
        Some("new-session")
    );
    assert_eq!(
        scene.desk(|d| d.console_title(d.console().unwrap())),
        "the cart"
    );
    let at = scene.cx.debug_bounds("console-row").unwrap().center();
    scene.cx.simulate_mouse_move(at, None, Modifiers::default());
    scene.cx.run_until_parked();
    scene.press("close-console");
    change(&mut scene, |m, cx| m.console_ended("one", cx));
    reply(&mut scene, live, "not-here");
    assert_eq!(scene.desk(|d| d.kept.past_terminals.len()), 1);
    scene.asked();
    scene.keys("cmd-shift-t");
    let requests = scene.asked();
    assert!(requests.iter().any(|r|matches!(r,Request::Open{agent,session,folder,..} if agent=="codex" && session=="new-session" && folder=="/w/shop")));
    assert!(scene.desk(|d| d.kept.past_terminals.is_empty()));
}

#[gpui::test]
fn the_search_can_pin_and_rename_a_session_without_opening_it(cx: &mut TestAppContext) {
    use talk::wire::Bookmark;
    let mut scene = Scene::with(cx, Head::default());
    let saved = past("session-shop", "Cart", None);
    let menu = |s: &mut Scene| {
        s.keys("cmd-k");
        s.write("cart");
        s.hear(found("cart", vec![saved.clone()], false));
        s.press_right("found-0");
        s.asked();
    };
    menu(&mut scene);
    scene.press("line-0");
    assert_eq!(
        scene.asked(),
        [Request::Remember {
            past: Box::new(saved.clone()),
            change: Bookmark::Pin
        }]
    );
    menu(&mut scene);
    scene.press("line-1");
    assert!(scene.sees("rename"));
    scene.write("Basket");
    scene.keys("enter");
    assert_eq!(
        scene.asked(),
        [Request::Remember {
            past: Box::new(saved.clone()),
            change: Bookmark::Name("Basket".into())
        }]
    );
    scene.hear(vec![Word::News(News::Reply {
        to: scene.last.get(),
        error: Some(talk::wire::Refusal::Unknown),
    })]);
    assert!(scene.sees("rename") && scene.model(|m| m.notice.is_some()));
    scene.keys("enter");
    assert!(
        matches!(scene.asked().as_slice(),[Request::Remember{change:Bookmark::Name(name),..}] if name=="Basket")
    );
    scene.hear(vec![Word::News(News::Reply {
        to: scene.last.get(),
        error: None,
    })]);
    assert!(!scene.sees("rename"));
    assert_eq!(scene.desk(|d| d.page.clone()), Page::Chat("a".into()));
}

#[gpui::test]
fn the_menu_applies_only_to_the_idle_session_it_was_opened_for(cx: &mut TestAppContext) {
    let mut scene = Scene::three(cx);
    let _launches = super::pages::record_launches(&mut scene);
    let returned = Rc::new(RefCell::new(Vec::new()));
    let record = returned.clone();
    let model = scene.shell.read_with(&scene.cx, |s, _| s.model.clone());
    scene.cx.update(|_, cx| {
        cx.subscribe(&model, move |_, event: &desk::Happened, _| {
            if let desk::Happened::ReturnConsole(choice) = event {
                record.borrow_mut().push(choice.clone())
            }
        })
        .detach()
    });
    change(&mut scene, |m, cx| {
        m.attach_console(
            Console::new("one".into(), "/w/shop".into(), 123),
            None,
            true,
            cx,
        )
    });
    let generation = identify(&mut scene, agent(23, Status::Idle));
    reply(&mut scene, generation, "shop-session");
    assert!(scene.sees("return-chat"));
    scene.press_right("console-row");
    change(&mut scene, |m, cx| {
        m.console_agent("one", Some(agent(23, Status::Working)), cx)
    });
    scene.press("line-2");
    assert!(returned.borrow().is_empty());
    assert!(!scene.sees("return-chat"));
    change(&mut scene, |m, cx| {
        m.console_agent("one", Some(agent(23, Status::Idle)), cx)
    });
    scene.press_right("console-row");
    scene.press("line-0");
    assert!(scene.asked().iter().any(|r|matches!(r,Request::Remember{past,change:talk::wire::Bookmark::Pin} if past.session=="shop-session")));
    scene.press_right("console-row");
    scene.press("line-1");
    assert!(scene.sees("rename"));
    scene.write("Gift cart");
    scene.keys("enter");
    assert!(scene.asked().iter().any(|r|matches!(r,Request::Remember{past,change:talk::wire::Bookmark::Name(name)} if past.session=="shop-session" && name=="Gift cart")));
    scene.hear(vec![Word::News(News::Reply {
        to: scene.last.get(),
        error: None,
    })]);
    scene.press("return-chat");
    let choice = returned.take().pop().unwrap();
    change(&mut scene, |m, cx| {
        let open = m.take_return(&choice).unwrap();
        m.console_ended("one", cx);
        open(m, cx);
    });
    assert!(scene.asked().iter().any(
        |r| matches!(r,Request::Open{agent,session,..} if agent=="codex"&&session=="shop-session")
    ));
    assert!(scene.desk(|d| d.kept.closed.is_empty()));
}

#[gpui::test]
fn a_new_child_or_unread_thread_cannot_be_marked_unread(cx: &mut TestAppContext) {
    let mut scene = Scene::three(cx);
    let menu = |s: &mut Scene| {
        s.press_right("row-a");
        let n = s.model(|m| m.menu.as_ref().unwrap().lines.all.len());
        s.keys("escape");
        n
    };
    let no_session = menu(&mut scene);
    let item = Row {
        session: Some("cart".into()),
        ..row("a", 1, Status::Idle)
    };
    scene.rows(vec![item.clone()], &[]);
    let idle = menu(&mut scene);
    // Pin, mark, copy session ID.
    assert_eq!(no_session + 3, idle);
    scene.go(Page::Chat("b".into()));
    scene.rows(
        vec![Row {
            unread: true,
            ..item.clone()
        }],
        &[],
    );
    assert_eq!(menu(&mut scene) + 1, idle);
    scene.rows(
        vec![Row {
            parent: Some("b".into()),
            ..item
        }],
        &[],
    );
    scene.frame(200);
    if !scene.sees("row-a") {
        scene.press("children-b");
        scene.frame(200);
    }
    assert_eq!(menu(&mut scene) + 1, idle);
}

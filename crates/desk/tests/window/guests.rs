use super::*;
use desk::Tab;
use serde_json::{Value, json};

fn request(scene: &mut Scene, last: &mut u64, msg: Value) {
    let model = scene.shell.read_with(&scene.cx, |s, _| s.model.clone());
    scene
        .cx
        .update(|_, cx| model.update(cx, |m, cx| m.from_guest(msg, last, cx)));
    scene.cx.run_until_parked();
}

#[gpui::test]
fn replacing_a_menu_with_a_dialog_restores_the_original_keyboard(cx: &mut TestAppContext) {
    let mut scene = Scene::with(cx, Head::default());
    scene.write("draft");
    scene.press("model");
    assert!(scene.model(|m| m.menu.is_some()));
    scene.keys("cmd-k");
    assert_eq!(over(&scene), Some("find"));
    assert!(scene.model(|m| m.menu.is_none()));
    request(
        &mut scene,
        &mut 0,
        json!({"at":feed::now(),"what":"agent","row":{"ask":1}}),
    );
    assert!(scene.model(|m| m.menu.is_some()));
    assert_eq!(over(&scene), None);
    scene.keys("escape");
    scene.write("1");
    assert_eq!(scene.field(), "draft1");
    scene.press("access");
    scene.cx.simulate_click(
        gpui::point(gpui::px(4.), gpui::px(360.)),
        Modifiers::default(),
    );
    scene.cx.run_until_parked();
    assert!(scene.model(|m| m.menu.is_none() && m.over.is_none()));
    scene.write("2");
    assert_eq!(scene.field(), "draft12");
    scene.press("model");
    scene.keys("cmd-k");
    scene.keys("cmd-w");
    assert!(scene.model(|m| m.menu.is_none() && m.over.is_none()));
    assert_eq!(scene.desk(|d| d.page.clone()), Page::Chat("a".into()));
}

#[gpui::test]
fn delayed_panel_requests_cannot_change_a_newer_draft_or_open_an_old_file(cx: &mut TestAppContext) {
    let mut scene = Scene::with(cx, Head::default());
    let mut last = 0;
    let now = feed::now();
    scene.write("newer");
    request(
        &mut scene,
        &mut last,
        json!({"at":now - 6_000, "what":"file", "row":{"path":"src/cart.rs"}}),
    );
    assert_eq!(scene.desk(|d| d.kept.panel.tab), None);
    let add = |at| json!({"at":at,"what":"words","row":{"text":"add"}});
    for stamp in [now - 3_100, u64::MAX] {
        request(&mut scene, &mut last, add(stamp));
    }
    assert_eq!(last, now - 3_100);
    assert_eq!(scene.field(), "newer");
    for stamp in [now, now - 1, now] {
        request(&mut scene, &mut last, add(stamp));
    }
    assert_eq!(
        scene.field(),
        "newer

add"
    );
    assert!(scene.sent().is_empty());
}

#[gpui::test]
fn a_guest_can_prepare_words_but_never_send_them(cx: &mut TestAppContext) {
    let mut scene = Scene::with(cx, Head::default());
    let mut last = 0;
    let now = feed::now();
    let here = scene.model(Model::on_screen);
    assert_eq!(
        here,
        json!({"chat":true,"agent":"claude","cwd":"/w/shop","pane":null})
    );
    assert_eq!(here["cwd"], "/w/shop");
    scene.write("old");
    let add = json!({"at":now,"what":"words","row":{"text":"then"}});
    request(&mut scene, &mut last, add.clone());
    request(&mut scene, &mut last, add);
    request(
        &mut scene,
        &mut last,
        json!({"at":now + 1,"what":"words","row":{"first":true,"text":"/read"}}),
    );
    assert_eq!(scene.field(), "/read\n\nold\n\nthen");
    assert!(scene.sent().is_empty());
    scene.go(Page::New);
    let next = scene.model(Model::on_screen);
    assert_eq!(next["chat"], true);
    assert!(next["pane"].is_null());
    assert_eq!(next["cwd"], "/w/shop");
    assert_eq!(next["agent"], "claude");
}

#[gpui::test]
fn words_for_a_shell_are_copied_and_never_typed_or_sent(cx: &mut TestAppContext) {
    let mut scene = Scene::with(cx, Head::default());
    let launches = super::pages::record_launches(&mut scene);
    let model = scene.shell.read_with(&scene.cx, |s, _| s.model.clone());
    scene.write("old draft");
    scene.cx.update(|_, cx| {
        model.update(cx, |m, cx| {
            m.attach_console(
                desk::Console::new("one".into(), "/w/site".into(), feed::now()),
                Some("a".into()),
                true,
                cx,
            )
        })
    });
    scene.cx.run_until_parked();
    assert_eq!(
        scene.model(Model::on_screen),
        json!({"cwd":"/w/site","agent":null,"chat":false,"pane":null})
    );
    request(
        &mut scene,
        &mut 0,
        json!({"at":feed::now(),"what":"words","row":{"text":"review\nshop"}}),
    );
    assert_eq!(
        scene
            .cx
            .read_from_clipboard()
            .and_then(|item| item.text())
            .as_deref(),
        Some("review\nshop")
    );
    assert!(scene.sent().is_empty() && launches.borrow().is_empty());
    scene.go(Page::Chat("a".into()));
    assert_eq!(scene.field(), "old draft");
}

#[gpui::test]
fn a_panel_can_open_a_file_and_return_to_a_closed_thread(cx: &mut TestAppContext) {
    let mut scene = Scene::with(cx, Head::default());
    let mut last = 0;
    let now = feed::now();
    request(
        &mut scene,
        &mut last,
        json!({"at":now,"what":"file","row":{"path":"src/cart.rs"}}),
    );
    assert_eq!(scene.desk(|d| d.kept.panel.tab), Some(Tab::Files));
    scene.go(Page::New);
    request(
        &mut scene,
        &mut last,
        json!({"at":now + 1,"what":"thread","row":{"id":"a"}}),
    );
    assert_eq!(scene.desk(|d| d.page.clone()), Page::Chat("a".into()));
    request(
        &mut scene,
        &mut last,
        json!({"at":now + 2,"what":"thread","row":{"id":"b"}}),
    );
    assert!(
        scene
            .asked()
            .iter()
            .any(|r| matches!(r,Request::Reopen{chat} if chat=="b"))
    );
    scene.rows(vec![row("b", 2, Status::Idle)], &[]);
    assert_eq!(scene.desk(|d| d.page.clone()), Page::Chat("b".into()));
}

#[gpui::test]
fn the_panel_picker_commits_only_the_confirmed_agent_and_leaves_the_chat_alone(
    cx: &mut TestAppContext,
) {
    let mut scene = Scene::with(cx, Head::default());
    let mut last = 0;
    let now = feed::now();
    let ask = |at: u64| json!({"what":"agent","row":{"ask":"shop","tree":true},"at":now + at});
    let before = scene.desk(|d| (d.kept.agent.clone(), d.kept.choices.clone()));
    scene.write("old");
    request(&mut scene, &mut last, ask(1));
    scene.press("line-1");
    scene.press("line-3");
    scene.press("choice: High");
    scene.press("line-9");
    scene.keys("escape");
    assert_eq!(
        scene.desk(|d| (d.kept.agent.clone(), d.kept.choices.clone())),
        before
    );
    request(&mut scene, &mut last, ask(1));
    assert!(scene.model(|m| m.menu.is_none()));
    request(&mut scene, &mut last, ask(2));
    scene.press("line-1");
    scene.press("line-3");
    scene.press("choice: High");
    scene.press("line-0");
    scene.press("line-4");
    scene.press("line-1");
    scene.keys("enter");
    assert!(scene.model(|m| m.menu.is_none()));
    scene.desk(|d| {
        assert_eq!(d.kept.agent, "codex");
        assert_eq!(d.kept.choices["codex"].model.as_deref(), Some("big"));
        assert_eq!(d.kept.choices["codex"].effort.as_deref(), Some("high"));
        assert_eq!(d.kept.choices.get("claude"), before.1.get("claude"));
        assert_eq!(d.page, Page::Chat("a".into()));
        assert_eq!(d.settings(), Settings::default());
    });
    assert_eq!(scene.field(), "old");
    assert!(!scene.asked().iter().any(|r| matches!(
        r,
        Request::New { .. } | Request::Set { .. } | Request::Send { .. }
    )));
}

#[gpui::test]
fn a_panel_needs_an_installed_agent_and_a_request_id(cx: &mut TestAppContext) {
    let mut scene = Scene::with(cx, Head::default());
    let mut last = 0;
    let now = feed::now();
    request(
        &mut scene,
        &mut last,
        json!({"what":"agent","row":{},"at":now}),
    );
    assert!(scene.model(|m| m.menu.is_none()));
    for id in ["codex", "claude"] {
        let mut a = agent(id);
        a.installed = false;
        scene.hear(vec![Word::News(News::Agent(a))]);
    }
    request(
        &mut scene,
        &mut last,
        json!({"what":"agent","row":{"ask":5},"at":now + 1}),
    );
    scene.keys("enter");
    assert!(scene.model(|m| m.menu.as_ref().unwrap().lines.foot.is_empty()));
    scene.hear(vec![Word::News(News::Agent(agent("codex")))]);
    assert!(scene.model(|m| m.menu.as_ref().unwrap().lines.foot.len() == 2));
    scene.keys("enter");
    assert_eq!(scene.desk(|d| d.kept.agent.clone()), "codex");
}

#[gpui::test]
fn the_splitter_remembers_the_tree_code_terminal_and_each_installed_tab(cx: &mut TestAppContext) {
    use gpui::{MouseButton, point, px, size};
    let mut scene = Scene::with(cx, Head::default());
    scene.cx.update(|_, cx| {
        cx.set_reduce_motion(true);
        scene.shell.update(cx, |shell, cx| {
            let tab = |id: &str, width| desk::Guest {
                id: id.into(),
                name: id.into(),
                title: id.into(),
                icon: None,
                width,
                props: Value::Null,
            };
            shell.install_guests(
                vec![
                    tab("terminal", 580.),
                    tab("orders", 820.),
                    tab("stock", 400.),
                    tab("shipments", 625.),
                ],
                Box::new(|tab, _, cx| {
                    if tab.id == "shipments" {
                        return Err("Cannot load shipments".into());
                    }
                    Ok(cx.new(|_| gpui::Empty).into())
                }),
                cx,
            );
        });
    });
    scene.cx.run_until_parked();
    scene.press("hide-list");
    scene.cx.simulate_resize(size(px(900.), px(760.)));
    scene.frame(200);
    let at = |s: &mut Scene| s.cx.debug_bounds("pull-panel").unwrap().center();
    let width = |s: &mut Scene, wanted: f32| {
        let w = 900. - f32::from(at(s).x);
        assert!((wanted - w).abs() < 2., "expected {wanted}, got {w}");
    };
    let choose = |s: &mut Scene, pixels: f32| {
        let (left, none) = (MouseButton::Left, Modifiers::default());
        let from = at(s);
        let to = point(px(900. - pixels), from.y);
        s.cx.simulate_mouse_down(from, left, none);
        for p in [from + (to - from) / 2., to, to] {
            s.cx.simulate_mouse_move(p, left, none);
        }
        s.cx.simulate_mouse_up(to, left, none);
        s.cx.run_until_parked();
        width(s, pixels);
    };
    for (name, initial, chosen) in [
        ("guest-terminal", 495., 525.),
        ("guest-orders", 495., 385.),
        ("guest-stock", 400., 450.),
        ("guest-shipments", 495., 470.),
        ("files-tab", 300., 360.),
        ("changes-tab", 495., 560.),
    ] {
        scene.press(name);
        assert_eq!(scene.sees("panel-fails"), name == "guest-shipments");
        width(&mut scene, initial);
        choose(&mut scene, chosen);
        scene.press(name);
        assert!(!scene.sees("pull-panel"));
    }
    for (name, wanted) in [
        ("files-tab", 360.),
        ("changes-tab", 560.),
        ("guest-orders", 385.),
        ("guest-shipments", 470.),
        ("guest-stock", 450.),
        ("guest-terminal", 525.),
    ] {
        scene.press(name);
        width(&mut scene, wanted);
    }
    scene.press("guest-terminal");
    assert_eq!(scene.desk(|d| d.kept.panel.tab), None);
}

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
fn a_guest_can_prepare_words_but_never_send_them(cx: &mut TestAppContext) {
    let mut scene = Scene::with(cx, Head::default());
    let mut last = 0;
    let here = scene.model(Model::on_screen);
    assert_eq!(here["chat"], "a");
    assert_eq!(here["cwd"], "/w/shop");
    scene.write("old");
    let add = json!({"at":1,"what":"words","row":{"text":"then"}});
    request(&mut scene, &mut last, add.clone());
    request(&mut scene, &mut last, add);
    request(
        &mut scene,
        &mut last,
        json!({"at":2,"what":"words","row":{"first":true,"text":"/read"}}),
    );
    assert_eq!(scene.field(), "/read\n\nold\n\nthen");
    assert!(scene.sent().is_empty());
    scene.go(Page::New);
    let next = scene.model(Model::on_screen);
    assert!(next["chat"].is_null());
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
    assert_eq!(scene.model(Model::on_screen), json!({"cwd":"/w/site"}));
    request(
        &mut scene,
        &mut 0,
        json!({"at":1,"what":"words","row":{"text":"review\nshop"}}),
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
    request(
        &mut scene,
        &mut last,
        json!({"at":1,"what":"file","row":{"path":"src/cart.rs"}}),
    );
    assert_eq!(scene.desk(|d| d.kept.panel.tab), Some(Tab::Files));
    scene.go(Page::New);
    request(
        &mut scene,
        &mut last,
        json!({"at":2,"what":"thread","row":{"id":"a"}}),
    );
    assert_eq!(scene.desk(|d| d.page.clone()), Page::Chat("a".into()));
    request(
        &mut scene,
        &mut last,
        json!({"at":3,"what":"thread","row":{"id":"b"}}),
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
    let ask = |at| json!({"what":"agent","row":{"ask":"shop","tree":true},"at":at});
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
    request(
        &mut scene,
        &mut last,
        json!({"what":"agent","row":{},"at":1}),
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
        json!({"what":"agent","row":{"ask":5},"at":2}),
    );
    scene.keys("enter");
    assert!(scene.model(|m| m.menu.as_ref().unwrap().lines.foot.is_empty()));
    scene.hear(vec![Word::News(News::Agent(agent("codex")))]);
    assert!(scene.model(|m| m.menu.as_ref().unwrap().lines.foot.len() == 2));
    scene.keys("enter");
    assert_eq!(scene.desk(|d| d.kept.agent.clone()), "codex");
}

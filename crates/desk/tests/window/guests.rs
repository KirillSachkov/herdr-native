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

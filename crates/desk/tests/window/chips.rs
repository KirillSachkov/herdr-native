//! Inline annotations remain ordinary words on the wire and the clipboard.
use super::*;

fn mention(scene: &mut Scene) {
    scene.write("@ca");
    scene.hear(vec![Word::News(News::Found {
        folder: "/w/shop".into(),
        words: "ca".into(),
        files: vec!["src/cart.rs".into()],
    })]);
    scene.press("hint-0");
    scene.frame(20);
}

#[gpui::test]
fn a_file_chip_moves_with_the_cursor_and_returns_with_its_own_draft(cx: &mut TestAppContext) {
    let mut scene = Scene::three(cx);
    scene.write("Смотри здесь");
    scene.keys("left left left left left");
    mention(&mut scene);
    assert_eq!(scene.field(), "Смотри @src/cart.rs здесь");
    assert!(scene.sees("inline: cart.rs"));
    scene.keys("backspace");
    assert_eq!(scene.field(), "Смотри здесь");
    scene.keys("cmd-z");
    assert_eq!(scene.field(), "Смотри @src/cart.rs здесь");
    assert!(scene.sees("inline: cart.rs"));
    scene.go(Page::Chat("b".into()));
    scene.tell("b", Head::default());
    scene.write("Смотри @src/cart.rs здесь");
    assert!(!scene.sees("inline: cart.rs"));
    scene.go(Page::Chat("a".into()));
    scene.frame(200);
    assert!(scene.sees("inline: cart.rs"));
    scene.keys("enter");
    assert_eq!(scene.sent(), [("Смотри @src/cart.rs здесь".into(), false)]);
}

#[gpui::test]
fn the_reference_picker_uses_the_thread_id_and_returns_to_the_cursor(cx: &mut TestAppContext) {
    let mut scene = Scene::three(cx);
    scene.write("Compare here");
    scene.keys("left left left left");
    scene.press("insert-reference");
    scene.write("thread b");
    scene.press("found-0");
    assert_eq!(scene.field(), "Compare thread b [thread b] here");
    assert!(scene.sees("inline: thread b"));
    scene.keys("cmd-z");
    assert_eq!(scene.field(), "Compare here");
    scene.press("insert-reference");
    scene.write("thread b");
    scene.keys("enter");
    scene.press("inline: thread b");
    assert_eq!(scene.desk(|d| d.page.clone()), Page::Chat("b".into()));
    assert!(scene.sent().is_empty());
}

#[gpui::test]
fn a_replaced_thread_cannot_be_inserted_from_an_open_picker(cx: &mut TestAppContext) {
    let mut scene = Scene::three(cx);
    scene.write("Keep");
    scene.press("insert-reference");
    scene.write("thread b");
    scene.rows(vec![row("b", 9, Status::Idle)], &[]);
    scene.keys("enter");
    assert_eq!(scene.field(), "Keep");
    assert!(scene.sent().is_empty());
}

#[gpui::test]
fn referring_to_an_attachment_does_not_send_it_twice(cx: &mut TestAppContext) {
    let mut scene = Scene::three(cx);
    scene.press("attach");
    scene
        .cx
        .simulate_path_prompt_response(|_| Some(vec!["/w/shop/cart.rs".into()]));
    scene.cx.run_until_parked();
    scene.press("insert-reference");
    scene.write("cart.rs");
    scene.press("found-0");
    assert!(scene.sees("inline: cart.rs") && scene.sees("file: cart.rs"));
    scene.keys("enter");
    let sent = scene
        .asked()
        .into_iter()
        .find_map(|r| match r {
            Request::Send { message, .. } => Some(message),
            _ => None,
        })
        .unwrap();
    assert_eq!(sent.text, "@/w/shop/cart.rs");
    assert_eq!(sent.files, ["/w/shop/cart.rs"]);
}

#[gpui::test]
fn a_comment_reference_does_not_override_the_review_checkbox(cx: &mut TestAppContext) {
    let mut scene = Scene::beside(cx, Head::default());
    scene.comment("new-2", "better name");
    scene.press("insert-reference");
    scene.write("better name");
    scene.press("found-0");
    assert!(scene.sees("inline: a.rs:2"));
    scene.press("notes-off");
    scene.keys("cmd-l enter");
    assert_eq!(scene.sent(), [("@a.rs:2".into(), false)]);
}

fn quote(scene: &mut Scene, to: &desk::DraftTarget, text: &str) {
    let model = scene.shell.read_with(&scene.cx, |s, _| s.model.clone());
    scene.cx.update(|_, cx| {
        model.update(cx, |m, cx| m.quote_terminal(to, text.to_owned(), cx));
    });
    scene.cx.run_until_parked();
}

#[gpui::test]
fn the_terminal_selection_is_an_editable_quote_on_its_own_page(cx: &mut TestAppContext) {
    let mut scene = Scene::three(cx);
    let to = scene.model(|m| m.draft_target().unwrap());
    scene.write("aXYZb");
    scene.keys("left shift-left shift-left shift-left");
    quote(&mut scene, &to, "one\n\n  два");
    assert_eq!(scene.field(), "a\nTerminal:\n> one\n> \n>   два\n\nb");
    assert!(scene.sees("inline: Terminal"));
    scene.keys("cmd-z");
    assert_eq!(scene.field(), "aXYZb");
    scene.go(Page::Chat("b".into()));
    scene.tell("b", Head::default());
    quote(&mut scene, &to, "private");
    assert!(scene.field().is_empty());
    assert!(scene.sent().is_empty());
}

#[gpui::test]
fn a_long_terminal_quote_travels_with_its_file_through_undo_and_restart(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("window.json");
    let rows = vec![row("a", 1, Status::Idle), row("b", 2, Status::Idle)];
    let mut scene = Scene::new(cx, Some(path.clone()), rows.clone());
    scene.go(Page::Chat("a".into()));
    scene.tell("a", Head::default());
    let to = scene.model(|m| m.draft_target().unwrap());
    let words = "ж".repeat(20_000);
    scene.write("debug");
    quote(&mut scene, &to, &words);
    assert!(scene.sees("inline: Terminal · .txt"));
    let draft = scene.desk(|d| d.draft());
    assert_eq!(draft.files.len(), 1);
    let file = &draft.files[0];
    assert_eq!(std::fs::read_to_string(file).unwrap(), words);
    assert_eq!(draft.text, format!("debug @{file} "));
    scene.keys("cmd-z");
    assert_eq!(scene.field(), "debug");
    assert!(scene.desk(|d| d.draft().files.is_empty()));
    scene.keys(if cfg!(target_os = "macos") {
        "cmd-shift-z"
    } else {
        "ctrl-y"
    });
    assert_eq!(scene.desk(|d| d.draft()), draft);
    scene.go(Page::Chat("b".into()));
    scene.tell("b", Head::default());
    assert!(scene.desk(|d| d.draft().files.is_empty()));
    scene.go(Page::Chat("a".into()));
    assert_eq!(scene.desk(|d| d.draft()), draft);
    assert!(scene.sees("inline: Terminal · .txt"));
    let saved = scene.desk(|d| serde_json::to_string(&d.kept).unwrap());
    assert!(!saved.contains(&words));
    assert!(scene.sent().is_empty());
    drop(scene);
    std::fs::write(&path, saved).unwrap();
    let mut again = Scene::new(cx, Some(path), rows);
    again.go(Page::Chat("a".into()));
    again.tell("a", Head::default());
    again.frame(250);
    assert_eq!(again.field(), draft.text);
    assert!(again.sees("inline: Terminal · .txt"));
    again.keys("cmd-l enter");
    let sent = again
        .asked()
        .into_iter()
        .find_map(|r| match r {
            Request::Send { message, .. } => Some(message),
            _ => None,
        })
        .unwrap();
    assert_eq!(sent.files, draft.files);
}

//! One route for the sheet, the buttons and the live bindings.
use super::*;
use std::fs;

fn help(scene: &mut Scene) {
    scene.keys(if cfg!(target_os = "macos") {
        "cmd-/"
    } else {
        "ctrl-?"
    });
    assert_eq!(over(scene), Some("keys"));
}

fn chord(scene: &mut Scene, label: &str) -> String {
    let n = scene.control(label);
    n["aria"]["keyboard_shortcut"]
        .as_str()
        .unwrap_or_else(|| panic!("{n}"))
        .to_owned()
}

#[gpui::test]
fn the_two_columns_lead_to_all_active_keys_and_back(cx: &mut TestAppContext) {
    let mut scene = Scene::three(cx);
    scene.press("row-a");
    scene.adapter(true);
    help(&mut scene);
    for title in [
        "Threads",
        "Message",
        "Window",
        "Terminals",
        "Split to the right",
        "Split down",
        "Comment on the lines",
        "Terminal beside the thread",
        "Scroll a page",
        "First and last messages",
    ] {
        scene.control(title);
    }
    assert!(
        scene
            .tree()
            .iter()
            .all(|n| n["aria"]["label"] != "Close the pane")
    );
    scene.press("sheet-all");
    assert_eq!(
        chord(&mut scene, "Close the pane"),
        if cfg!(target_os = "macos") {
            "⇧⌘W"
        } else {
            "Ctrl+Shift+X"
        }
    );
    scene.control("Keyboard shortcuts");
    scene.spoken_click("Back");
    scene.control("All keys of Herdr");
    scene.keys("escape");
    assert_eq!(over(&scene), None);
    scene.keys(if cfg!(target_os = "macos") {
        "cmd-?"
    } else {
        "ctrl-shift-/"
    });
    assert_eq!(over(&scene), Some("keys"));
}

struct Fixtures;
impl desk::Host for Fixtures {}

#[gpui::test]
fn changing_only_the_order_in_the_file_updates_the_open_sheet_and_hint(cx: &mut TestAppContext) {
    let mut scene = Scene::three(cx);
    let home = tempfile::tempdir().unwrap();
    let file = home.path().join("native-keys.json");
    let keys = |a: &str, b: &str| {
        let text =
            format!(r#"{{"{a}":"find","{b}":"find","secondary-d":null,"ctrl-shift-d":null}}"#);
        fs::write(&file, text).unwrap();
    };
    keys("f9", "f7");
    scene.shell.update(&mut scene.cx, |shell, cx| {
        shell.watch_keys(file.clone(), Rc::new(Fixtures), cx)
    });
    scene.press("row-a");
    scene.adapter(true);
    let search = "Find a thread or project";
    assert_eq!(chord(&mut scene, search), "F9");
    help(&mut scene);
    let visible = |scene: &mut Scene| {
        scene
            .tree()
            .into_iter()
            .filter(|n| n["aria"]["label"] == search)
            .filter_map(|n| n["aria"]["keyboard_shortcut"].as_str().map(str::to_owned))
            .collect::<Vec<_>>()
    };
    assert!(visible(&mut scene).contains(&"F9 F7".into()));
    assert!(
        scene
            .tree()
            .iter()
            .all(|n| n["aria"]["label"] != "Split to the right")
    );
    fs::write(&file, "{").unwrap();
    scene.frame(1200);
    assert!(visible(&mut scene).contains(&"F9 F7".into()));
    // A replacement may have the same size, content and a different order.
    std::thread::sleep(Duration::from_millis(5));
    keys("f7", "f9");
    scene.frame(1200);
    let updated = visible(&mut scene);
    assert!(updated.contains(&"F7 F9".into()), "{updated:?}");
    assert!(updated.contains(&"F7".into()), "{updated:?}");
    scene.keys("escape f7");
    assert_eq!(over(&scene), Some("find"));
}

#[gpui::test]
fn digit_and_arrow_shortcuts_follow_the_visible_order_from_the_field(cx: &mut TestAppContext) {
    let mut scene = Scene::three(cx);
    scene.press("row-a");
    let page = |s: &Scene| s.desk(|d| d.page.clone());
    for place in [2, 3, 1, 2, 9] {
        let expected = scene
            .desk(|d| d.at(place - 1))
            .unwrap_or_else(|| page(&scene));
        scene.keys(&format!("cmd-{place}"));
        assert_eq!(page(&scene), expected);
        if let Page::Chat(id) = expected {
            scene.tell(&id, Head::default())
        }
    }
    let down = if cfg!(target_os = "macos") {
        ["ctrl-tab", "cmd-]", "cmd-shift-]", "cmd-alt-down"]
    } else {
        ["ctrl-tab", "alt-]", "ctrl-pagedown", "alt-down"]
    };
    let up = if cfg!(target_os = "macos") {
        ["ctrl-shift-tab", "cmd-[", "cmd-shift-[", "cmd-alt-up"]
    } else {
        ["ctrl-shift-tab", "alt-[", "ctrl-pageup", "alt-up"]
    };
    for (keys, by) in [(down, 1), (up, -1)] {
        for key in keys {
            let expected = scene.desk(|d| d.step(by)).unwrap();
            scene.keys("cmd-l");
            scene.keys(key);
            assert_eq!(page(&scene), expected, "{key}");
            if let Page::Chat(id) = expected {
                scene.tell(&id, Head::default())
            }
        }
    }
    scene.keys("cmd-b");
    assert!(scene.desk(|d| d.kept.list_hidden));
    scene.keys("cmd-b");
    assert!(!scene.desk(|d| d.kept.list_hidden));
}

#[gpui::test]
fn the_palette_starts_and_stops_the_window_meter(cx: &mut TestAppContext) {
    let mut scene = Scene::three(cx);
    scene.press("row-a");
    assert!(!scene.cx.update(|_, cx| feed::perf::active(cx)));
    for (words, enabled) in [("performance", true), ("быстродействия", false)] {
        scene.keys("cmd-shift-p");
        scene.write(words);
        assert!(scene.sees("found-0"));
        scene.press("found-0");
        scene.frame(240);
        assert_eq!(over(&scene), None);
        assert_eq!(scene.cx.update(|_, cx| feed::perf::active(cx)), enabled);
        assert_eq!(scene.desk(|d| d.page.clone()), Page::Chat("a".into()));
    }
}

#[gpui::test]
fn the_palette_visits_every_ready_look_then_returns_to_the_first(cx: &mut TestAppContext) {
    let mut scene = Scene::three(cx);
    scene.press("row-a");
    let mut ids = Vec::new();
    for _ in 0..=7 {
        scene.keys("cmd-shift-p");
        scene.write("next look");
        scene.press("found-0");
        scene.frame(230);
        assert!(over(&scene).is_none());
        let next = scene
            .desk(|d| ready().iter().position(|r| r.is(&d.kept.list.shape)))
            .unwrap();
        if let Some(last) = ids.last() {
            assert_eq!(next, (last + 1) % 7);
        }
        ids.push(next);
    }
    assert_eq!(ids[0], ids[7]);
}

#[gpui::test]
fn a_chat_ignores_split_and_close_pane_first_takes_a_dialog(cx: &mut TestAppContext) {
    let mut scene = Scene::three(cx);
    scene.press("row-a");
    scene.asked();
    let close = if cfg!(target_os = "macos") {
        "cmd-shift-w"
    } else {
        "ctrl-shift-x"
    };
    scene.keys(if cfg!(target_os = "macos") {
        "cmd-d cmd-shift-d"
    } else {
        "ctrl-shift-d alt-shift-d"
    });
    assert_eq!(scene.desk(|d| d.page.clone()), Page::Chat("a".into()));
    assert!(scene.desk(|d| d.kept.panel.tab.is_none()));
    help(&mut scene);
    scene.keys(close);
    assert_eq!(over(&scene), None);
    scene.keys(close);
    assert!(
        scene
            .asked()
            .iter()
            .all(|r| !matches!(r, Request::Close { .. }))
    );
    scene.pass(250);
    scene.keys(close);
    assert!(
        scene
            .asked()
            .iter()
            .any(|r| matches!(r,Request::Close{chat} if chat=="a"))
    );
}

fn editor(cx: &mut TestAppContext, path: &std::path::Path) -> Scene {
    let mut scene = Scene::three(cx);
    scene.shell.update(&mut scene.cx, |shell, cx| {
        shell.watch_keys(path.to_owned(), Rc::new(Fixtures), cx)
    });
    scene.press("row-a");
    scene.write("private draft");
    scene.adapter(true);
    scene.press("preferences");
    scene.press("settings-edit-keys");
    assert_eq!(over(&scene), Some("edit-shortcuts"));
    scene
}

#[gpui::test]
fn assigning_an_existing_shortcut_requires_a_click_and_never_runs_its_previous_command(
    cx: &mut TestAppContext,
) {
    let home = tempfile::tempdir().unwrap();
    let file = home.path().join("keys.json");
    let original = r#"{"f9":"close","f11":null}"#;
    fs::write(&file, original).unwrap();
    let mut scene = editor(cx, &file);
    scene.write("найти тред");
    scene.press("shortcut-find");
    scene.press("shortcut-add");
    scene.keys("f9");
    assert!(scene.sees("shortcut-save"));
    scene.control("Reassign");
    assert!(
        scene
            .asked()
            .iter()
            .all(|r| !matches!(r, Request::Close { .. }))
    );
    assert_eq!(fs::read_to_string(&file).unwrap(), original);
    scene.press("shortcut-save");
    scene.frame(1200);
    let read: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    assert_eq!(read["f9"], "find");
    assert_eq!(read.get("f11"), Some(&serde_json::Value::Null));
    scene.keys("escape");
    assert_eq!(scene.field(), "private draft");
    scene.keys("f9");
    assert_eq!(over(&scene), Some("find"));
    scene.keys("escape");
    assert_eq!(scene.field(), "private draft");
}

#[gpui::test]
fn changing_removing_and_resetting_a_binding_preserves_other_shortcuts(cx: &mut TestAppContext) {
    let home = tempfile::tempdir().unwrap();
    let file = home.path().join("keys.json");
    let original = r#"{"f7":"look","f8":null}"#;
    fs::write(&file, original).unwrap();
    let mut scene = editor(cx, &file);
    scene.write("new thread");
    scene.keys("enter");
    scene.press("shortcut-replace-0");
    scene.keys("x");
    assert!(scene.sees("shortcut-problem"));
    scene.keys("escape");
    assert!(scene.sees("shortcut-replace-0"));
    assert_eq!(fs::read_to_string(&file).unwrap(), original);
    scene.press("shortcut-replace-0");
    scene.keys("f10");
    scene.press("shortcut-save");
    let read = || serde_json::from_slice::<serde_json::Value>(&fs::read(&file).unwrap()).unwrap();
    let default = if cfg!(target_os = "macos") {
        "cmd-n"
    } else {
        "ctrl-shift-n"
    };
    assert_eq!(read().get(default), Some(&serde_json::Value::Null));
    assert_eq!(read()["f10"], "new");
    scene.press("shortcut-remove-0");
    assert_eq!(read().get("f10"), Some(&serde_json::Value::Null));
    scene.press("shortcut-reset");
    assert!(read().get(default).is_none());
    assert_eq!(read()["f7"], "look");
    assert_eq!(read().get("f8"), Some(&serde_json::Value::Null));
    scene.press("shortcut-back");
    assert!(scene.sees("shortcut-new"));
    scene.keys("escape");
    assert_eq!(scene.field(), "private draft");
}

#[gpui::test]
fn an_external_edit_requires_reloading_before_a_shortcut_can_be_reassigned(
    cx: &mut TestAppContext,
) {
    let home = tempfile::tempdir().unwrap();
    let file = home.path().join("keys.json");
    let mut scene = editor(cx, &file);
    scene.press("shortcut-find");
    scene.press("shortcut-add");
    scene.keys("f12");
    let change = r#"{"f12":"look"}"#;
    fs::write(&file, change).unwrap();
    scene.press("shortcut-save");
    assert_eq!(fs::read_to_string(&file).unwrap(), change);
    assert!(scene.sees("shortcut-problem"));
    scene.press("shortcut-retry");
    scene.press("shortcut-add");
    scene.keys("f12");
    scene.control("Reassign");
    scene.press("shortcut-cancel");
    assert_eq!(fs::read_to_string(&file).unwrap(), change);
    scene.keys("escape");
    assert_eq!(scene.field(), "private draft");
}

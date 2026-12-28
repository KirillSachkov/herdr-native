//! Ask the GPUI platform adapter for the tree that an assistive client sees.
use super::*;
use serde_json::Value;

impl Scene {
    pub(super) fn adapter(&mut self, active: bool) {
        let handle = self.cx.update(|w, _| w.window_handle());
        assert!(self.cx.test_window(handle).simulate_accessibility(active));
        self.frame(20);
        assert_eq!(self.cx.update(|w, _| w.is_a11y_active()), active);
    }

    pub(super) fn tree(&mut self) -> Vec<Value> {
        self.cx.run_until_parked();
        let data = self.cx.update(|w, cx| {
            w.draw(cx).clear(cx);
            w.debug_a11y_tree_json().expect("activated tree")
        });
        let tree: Value = serde_json::from_str(&data).unwrap();
        tree["nodes"]
            .as_object()
            .unwrap()
            .values()
            .cloned()
            .collect()
    }

    pub(super) fn control(&mut self, label: &str) -> Value {
        self.tree()
            .into_iter()
            .find(|n| n["aria"]["label"] == label)
            .unwrap_or_else(|| panic!("no control called {label}"))
    }

    pub(super) fn spoken_click(&mut self, label: &str) {
        let node = self.control(label);
        let actions = node["aria"]["on_action"].as_array().expect("actions");
        assert!(actions.iter().any(|a| a == "Click"), "{node}");
        let id = node["accesskit_id"].as_str().unwrap().parse().unwrap();
        let handle = self.cx.update(|w, _| w.window_handle());
        self.cx.test_window(handle).simulate_accessible_click(id);
        self.frame(30);
    }

    fn focused_control(&mut self) -> Value {
        self.frame(30);
        let data = self.cx.update(|w, cx| {
            w.draw(cx).clear(cx);
            w.debug_a11y_tree_json().expect("activated tree")
        });
        let tree: Value = serde_json::from_str(&data).unwrap();
        let id = tree["gpui_focus"].as_str().expect("a focused control");
        tree["nodes"][id]["aria"].clone()
    }

    fn activate(&mut self, key: &'static str) {
        self.keys(key);
        self.cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse(key).unwrap(),
        });
        self.frame(30);
    }
}

#[gpui::test]
fn keyboard_and_spoken_actions_reach_the_last_setting_and_return_to_the_draft(
    cx: &mut TestAppContext,
) {
    let mut scene = Scene::three(cx);
    scene
        .cx
        .simulate_resize(gpui::size(gpui::px(740.), gpui::px(320.)));
    scene.adapter(true);
    scene.write("draft");
    scene.press("preferences");
    for (name, checked) in [
        ("Changed files as a tree", "False"),
        ("Show all diffs", "False"),
        ("Markdown preview", "True"),
    ] {
        let control = scene.control(name);
        assert_eq!(control["aria"]["role"], "CheckBox");
        assert_eq!(control["aria"]["toggled"], checked);
    }
    scene.keys("shift-tab");
    assert_eq!(scene.focused_control()["label"], "Markdown preview");
    let end = scene.cx.debug_bounds("settings-preview").unwrap().bottom();
    assert!(end < scene.cx.debug_bounds("app-settings").unwrap().bottom());
    scene.activate("space");
    assert_eq!(scene.focused_control()["toggled"], "False");
    assert!(scene.desk(|d| d.kept.panel.source));
    scene.keys("tab");
    assert_eq!(scene.focused_control()["label"], "Close");
    scene.keys("shift-tab");
    assert_eq!(scene.focused_control()["label"], "Markdown preview");
    scene.keys("shift-tab");
    assert_eq!(scene.focused_control()["label"], "Show all diffs");
    scene.activate("enter");
    assert!(scene.desk(|d| d.kept.panel.row));
    scene.spoken_click("Changed files as a tree");
    assert!(scene.desk(|d| d.kept.panel.tree));
    scene.keys("escape");
    scene.write("!");
    assert_eq!(scene.field(), "draft!");
    scene.press("limits-line");
    scene.keys("tab");
    let again = "At 0%, refresh when the limit resets";
    assert_eq!(scene.focused_control()["label"], again);
    scene.activate("enter");
    assert_eq!(scene.control(again)["aria"]["toggled"], "True");
    scene.spoken_click(again);
    assert!(!scene.desk(|d| d.kept.limits_again));
}

#[gpui::test]
fn list_controls_expose_their_current_choice_and_keyboard_reaches_reset(cx: &mut TestAppContext) {
    let mut scene = Scene::three(cx);
    scene.adapter(true);
    scene.press("look-of-list");
    assert_eq!(scene.control("List")["aria"]["selected"], true);
    assert_eq!(scene.control("T3 Code")["aria"]["toggled"], "True");
    scene.spoken_click("Orca");
    assert_eq!(scene.control("Orca")["aria"]["toggled"], "True");
    scene.spoken_click("All settings");
    assert_eq!(scene.control("Fewer settings")["aria"]["expanded"], true);
    let high = "Height: High";
    scene.spoken_click(high);
    assert_eq!(scene.control(high)["aria"]["toggled"], "True");
    scene.keys("escape");
    scene.press("look-of-list");
    scene.keys("shift-tab");
    assert_eq!(scene.focused_control()["label"], "Reset");
    scene.activate("enter");
    assert_eq!(scene.control("T3 Code")["aria"]["toggled"], "True");
    scene.spoken_click("Language");
    assert_eq!(scene.control("Language")["aria"]["selected"], true);
    assert_eq!(scene.control("English")["aria"]["role"], "RadioButton");
    assert_eq!(scene.control("Русский")["aria"]["toggled"], "False");
}

#[gpui::test]
fn the_adapter_exposes_the_search_button_and_routes_its_action(cx: &mut TestAppContext) {
    let mut scene = Scene::three(cx);
    scene.adapter(true);
    let search = "Find a thread or project";
    assert!(
        scene
            .tree()
            .iter()
            .any(|n| n["aria"]["role"] == "Button" && n["aria"]["label"] == search)
    );
    // A second draw without a model update takes the cached view path.
    scene.spoken_click(search);
    assert_eq!(over(&scene), Some("find"));
    scene.keys("escape");
    scene.adapter(false);
    scene.press("search");
    assert_eq!(over(&scene), Some("find"));
}

#[gpui::test]
fn the_selected_thread_and_its_status_follow_the_spoken_action(cx: &mut TestAppContext) {
    let mut scene = Scene::three(cx);
    scene.adapter(true);
    scene.rows(
        vec![row("b", 2, Status::Blocked), row("c", 1, Status::Working)],
        &[],
    );
    let active = "thread a, shop";
    let needs = "Needs you";
    let working = "Working";
    let next = format!("thread b, shop, {needs}");
    for label in [needs, working] {
        assert_eq!(scene.control(label)["aria"]["role"], "Image");
    }
    assert_eq!(scene.control(active)["aria"]["selected"], true);
    assert_eq!(scene.control(&next)["aria"]["selected"], false);
    scene.spoken_click(&next);
    assert_eq!(scene.desk(|d| d.page.clone()), Page::Chat("b".into()));
    assert_eq!(scene.control(&next)["aria"]["selected"], true);
    assert_eq!(scene.control(active)["aria"]["selected"], false);
    scene.press("row-a");
    assert_eq!(scene.control(active)["aria"]["selected"], true);
}

#[test]
fn menus_and_icon_tabs_expose_names_states_and_actions_in_both_languages() {
    // All windows in an application share the language. Keep the switch
    // out of other concurrently running tests and their engine requests.
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "access::spoken_languages", "--ignored"])
        .status()
        .unwrap();
    assert!(status.success());
}

#[gpui::test]
#[ignore = "the parent test gives the application a private language"]
fn spoken_languages(cx: &mut TestAppContext) {
    let mut scene = Scene::three(cx);
    scene.adapter(true);
    for (choice, files, look, limits, model, send) in [
        (
            Language::En,
            "Files",
            "Look of the list",
            "Limits",
            "Model",
            "Send",
        ),
        (
            Language::Ru,
            "Файлы",
            "Вид списка",
            "Лимиты",
            "Модель",
            "Отправить",
        ),
    ] {
        scene.hear(vec![Word::News(News::Language { choice })]);
        scene.frame(30);
        assert_eq!(scene.control(files)["aria"]["role"], "Tab");
        scene.spoken_click(files);
        assert_eq!(scene.control(files)["aria"]["selected"], true);
        scene.press("files-tab");
        assert_eq!(scene.control(files)["aria"]["selected"], false);

        for (label, of) in [(look, "look"), (limits, "limits")] {
            assert_eq!(scene.control(label)["aria"]["expanded"], false);
            scene.spoken_click(label);
            assert_eq!(over(&scene), Some(of));
            assert_eq!(scene.control(label)["aria"]["expanded"], true);
            scene.keys("escape");
            assert!(over(&scene).is_none());
        }
        scene.spoken_click(model);
        assert!(scene.model(|m| m.menu.is_some()));
        assert_eq!(scene.control(model)["aria"]["expanded"], true);
        scene.keys("escape");
        assert_eq!(scene.control(send)["aria"]["on_action"], Value::Null);
        scene.write("draft");
        assert!(
            scene.control(send)["aria"]["on_action"]
                .as_array()
                .unwrap()
                .iter()
                .any(|a| a == "Click")
        );
        scene.keys("cmd-a backspace");
    }

    // A second window can switch languages while a search is in progress.
    scene.keys("cmd-shift-p");
    scene.write("найти проект");
    assert!(scene.sees("found-0"));
    assert!(!scene.sees("found-1"));
    for (choice, label) in [
        (Language::Ru, "Найти тред или проект"),
        (Language::En, "Find a thread or project"),
    ] {
        scene.hear(vec![Word::News(News::Language { choice })]);
        scene.frame(30);
        assert!(scene.sees("found-0"));
        assert!(!scene.sees("found-1"));
        assert!(
            scene.tree().iter().any(|n| n["aria"]["role"] == "ListItem"
                && n["aria"]["selected"] == true
                && n["aria"]["label"] == label),
            "selected row: {label}"
        );
    }
    scene.press("found-0");
    assert_eq!(over(&scene), Some("find"));
}

#[gpui::test]
fn the_unread_and_background_icons_are_named_until_the_state_changes(cx: &mut TestAppContext) {
    let mut scene = Scene::three(cx);
    scene.adapter(true);
    let mut b = row("b", 2, Status::Idle);
    let mut c = row("c", 1, Status::Idle);
    b.ended = Ended::Broken;
    b.unread = true;
    c.unread = true;
    c.ended = Ended::Done;
    scene.rows(vec![b.clone(), c.clone()], &[]);
    for label in ["Error", "Done"] {
        assert_eq!(scene.control(label)["aria"]["role"], "Image");
    }
    b.unread = false;
    c.unread = false;
    c.going = Some("build".into());
    scene.rows(vec![b, c], &[]);
    assert_eq!(
        scene.control("At work in the background")["aria"]["role"],
        "Image"
    );
    let nodes = scene.tree();
    assert!(
        !nodes
            .iter()
            .any(|n| n["aria"]["label"] == "Error" || n["aria"]["label"] == "Done")
    );
}

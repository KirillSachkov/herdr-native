//! Ask the GPUI platform adapter for the tree that an assistive client sees.
use super::*;
use serde_json::Value;

impl Scene {
    fn adapter(&mut self, active: bool) {
        let handle = self.cx.update(|w, _| w.window_handle());
        assert!(self.cx.test_window(handle).simulate_accessibility(active));
        self.frame(20);
        assert_eq!(self.cx.update(|w, _| w.is_a11y_active()), active);
    }

    fn tree(&mut self) -> Vec<Value> {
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

    fn spoken_click(&mut self, label: &str) {
        let nodes = self.tree();
        let node = nodes
            .iter()
            .find(|n| n["aria"]["label"] == label)
            .unwrap_or_else(|| panic!("no control called {label}"));
        let actions = node["aria"]["on_action"].as_array().expect("actions");
        assert!(actions.iter().any(|a| a == "Click"), "{node}");
        let id = node["accesskit_id"].as_str().unwrap().parse().unwrap();
        let handle = self.cx.update(|w, _| w.window_handle());
        self.cx.test_window(handle).simulate_accessible_click(id);
        self.frame(30);
    }
}

#[gpui::test]
fn the_adapter_exposes_the_search_button_and_routes_its_action(cx: &mut TestAppContext) {
    let mut scene = Scene::three(cx);
    scene.adapter(true);
    let search = feed::lang::t("Find a thread or project", "Найти тред или проект");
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

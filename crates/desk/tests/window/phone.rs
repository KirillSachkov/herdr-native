//! Inviting one phone with the mouse. Neither end opens a network connection.
use super::*;
use serde_json::{Value, json};

fn request(scene: &mut Scene, want: &[&str]) -> u64 {
    let got: Vec<_> = scene
        .asked()
        .into_iter()
        .filter_map(|r| match r {
            Request::Phone { args, tag, .. } => Some((args, tag)),
            _ => None,
        })
        .collect();
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0].0, want);
    got[0].1
}

fn reply(scene: &mut Scene, tag: u64, state: Value) {
    scene.hear(vec![Word::News(News::Phone {
        tag,
        result: Ok(state),
    })]);
}

fn fail(scene: &mut Scene, tag: u64) {
    scene.hear(vec![Word::News(News::Phone {
        tag,
        result: Err("unavailable".into()),
    })]);
}

fn ready() -> Value {
    json!({"configured":true,"online":true,"enabled":true,"devices":[],
    "name":"Shop","origin":"https://shop.example",
    "code":"ABCDEFGH234567XY","rows":vec!["101010101010101010101";21],
    "offer":{"id":"first","ready":true,"expires":feed::now()+600000}})
}

#[gpui::test]
fn the_relay_form_keeps_edits_on_error_and_requests_one_invitation(cx: &mut TestAppContext) {
    let mut scene = Scene::with(cx, Head::default());
    scene.write("private draft");
    scene.press("phone");
    let tag = request(&mut scene, &["show"]);
    fail(&mut scene, tag);
    assert!(scene.sees("phone-error"));
    scene.press("phone-show");
    let tag = request(&mut scene, &["show"]);
    reply(&mut scene, tag, json!({"configured":false,"enabled":false}));
    assert!(scene.sees("phone-form"));
    scene.press("phone-host");
    scene.write("ssh-shop");
    scene.keys("tab");
    scene.write("https://shop.example/path");
    scene.press("phone-name");
    scene.write("Shop");
    scene.press("phone-setup");
    let tag = request(
        &mut scene,
        &["setup", "ssh-shop", "https://shop.example/path", "Shop"],
    );
    fail(&mut scene, tag);
    assert!(scene.sees("phone-error") && scene.sees("phone-form"));
    scene.press("phone-origin");
    scene.keys("cmd-a");
    scene.write("https://shop.example");
    scene.press("phone-setup");
    let tag = request(
        &mut scene,
        &["setup", "ssh-shop", "https://shop.example", "Shop"],
    );
    let mut state = json!({"configured":true,"enabled":true,"devices":[]});
    reply(&mut scene, tag, state.clone());
    assert!(scene.sees("phone-connecting") && !scene.sees("phone-error"));
    let tag = request(&mut scene, &["pair"]);
    state["error"] = json!(true);
    reply(&mut scene, tag, state);
    assert!(scene.sees("phone-reconnecting") && !scene.sees("phone-qr"));
    scene.pass(1200);
    let status = request(&mut scene, &["status"]);
    let mut invite = ready();
    invite["offer"]["ready"] = json!(false);
    reply(&mut scene, status, invite);
    assert!(scene.sees("phone-preparing") && !scene.sees("phone-groups"));
    scene.pass(1200);
    let status = request(&mut scene, &["status"]);
    let mut shown = ready();
    shown["rows"] = Value::Null;
    shown["code"] = Value::Null;
    reply(&mut scene, status, shown);
    assert!(scene.sees("phone-online") && scene.sees("phone-groups"));
    let size = scene.cx.debug_bounds("phone-qr").unwrap().size;
    assert_eq!(size.width, size.height);
    scene.press("phone-url");
    assert_eq!(
        scene
            .cx
            .read_from_clipboard()
            .and_then(|i| i.text())
            .as_deref(),
        Some("https://shop.example")
    );
    scene.press("phone-close");
    assert!(!scene.sees("mobile"));
    assert_eq!(scene.field(), "private draft");
}

#[gpui::test]
fn cancelling_wins_over_a_poll_and_a_failed_refresh_hides_the_pin(cx: &mut TestAppContext) {
    let mut scene = Scene::with(cx, Head::default());
    scene.press("phone");
    let tag = request(&mut scene, &["show"]);
    reply(&mut scene, tag, ready());
    scene.pass(1200);
    let old = request(&mut scene, &["status"]);
    scene.press("phone-cancel");
    let cancel = request(&mut scene, &["cancel", "first"]);
    let mut idle = json!({"configured":true,"enabled":true,"online":true,"devices":[]});
    reply(&mut scene, cancel, idle.clone());
    reply(&mut scene, old, ready());
    assert!(scene.sees("phone-pair") && !scene.sees("phone-qr"));
    scene.press("phone-pair");
    let tag = request(&mut scene, &["pair"]);
    reply(&mut scene, tag, ready());
    scene.press("phone-pair");
    let again = request(&mut scene, &["pair"]);
    assert!(!scene.sees("phone-qr"));
    let mut another = ready();
    another["offer"]["id"] = json!("second");
    reply(&mut scene, again, another.clone());
    scene.pass(1200);
    let tag = request(&mut scene, &["status"]);
    another["pending"] = json!({"id":"request","pin":"123456","name":"Browser"});
    reply(&mut scene, tag, another.clone());
    assert!(scene.sees("phone-pin") && !scene.sees("phone-qr"));
    scene.pass(1200);
    let tag = request(&mut scene, &["status"]);
    fail(&mut scene, tag);
    assert!(!scene.sees("phone-approve") && !scene.sees("phone-pin"));
    scene.press("phone-show");
    let tag = request(&mut scene, &["show"]);
    reply(&mut scene, tag, another);
    scene.press("phone-decline");
    let tag = request(&mut scene, &["decline", "request"]);
    idle["devices"] =
        json!([{"id":"a","name":"Browser","connected":true,"created":1730000000000u64}]);
    reply(&mut scene, tag, idle.clone());
    assert!(scene.sees("phone-active"));
    scene.press("phone-confirm");
    scene.press("phone-keep");
    assert!(
        scene
            .asked()
            .iter()
            .all(|r| !matches!(r, Request::Phone { .. }))
    );
    scene.press("phone-off");
    let tag = request(&mut scene, &["off"]);
    idle["devices"][0]["connected"] = json!(false);
    idle["enabled"] = json!(false);
    reply(&mut scene, tag, idle.clone());
    assert!(scene.sees("phone-disabled") && scene.sees("phone-away"));
    scene.pass(2100);
    scene.press("phone-on");
    let tag = request(&mut scene, &["on"]);
    idle["enabled"] = json!(true);
    reply(&mut scene, tag, idle);
    assert!(
        scene
            .asked()
            .iter()
            .all(|r| !matches!(r, Request::Phone { .. }))
    );
    assert!(scene.sees("phone-pair"));
}

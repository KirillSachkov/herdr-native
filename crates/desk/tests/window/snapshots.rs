use super::*;
use std::fs;
mod portable;

fn id(i: usize) -> String {
    format!("{}{:032x}", snapshot::PREFIX, i)
}

fn fixture(count: usize) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let views = dir.path().join(snapshot::DIR);
    fs::create_dir(&views).unwrap();
    let mut index = snapshot::Index {
        at: 50,
        selected: Some(id(1)),
        rows: vec![],
    };
    for i in 1..=count {
        let chat = id(i);
        let row = Row {
            title: Title::Words(format!("Order {i}")),
            updated: (count - i + 1) as Time,
            ..row(&chat, if i <= 2 { i as Time } else { 0 }, Status::Idle)
        };
        index.rows.push(row);
        let items = [Item {
            id: "item-0".into(),
            at: 1,
            over: true,
            end: None,
            body: Body::Text {
                text: format!("Invoice {i}"),
            },
        }];
        fs::write(views.join(chat), serde_json::to_vec(&items).unwrap()).unwrap();
    }
    fs::write(
        views.join(snapshot::INDEX),
        serde_json::to_vec(&index).unwrap(),
    )
    .unwrap();
    dir
}

fn item(scene: &Scene) -> Option<String> {
    scene.shell.read_with(&scene.cx, |s, cx| {
        let feed = s.model.read(cx).here()?.feed.read(cx);
        Some(feed.rows().words(0)?.all().to_string())
    })
}

fn local(scene: &mut Scene) {
    for request in scene.asked.take() {
        assert!(
            !format!("{request:?}").contains(snapshot::PREFIX),
            "{request:?}"
        );
        assert!(
            !matches!(
                request,
                Request::Past { .. }
                    | Request::Send { .. }
                    | Request::Open { .. }
                    | Request::Watch { .. }
                    | Request::Reopen { .. }
                    | Request::Look { .. }
                    | Request::Unwatch { .. }
                    | Request::Close { .. }
            ),
            "{request:?}"
        );
    }
}

#[gpui::test]
fn opened_and_older_threads_are_browsed_locally(cx: &mut TestAppContext) {
    let dir = fixture(90);
    let mut scene = Scene::new(cx, Some(dir.path().join("window.json")), vec![]);
    assert_eq!(scene.desk(|d| d.rows().len()), 2);
    assert_eq!(item(&scene).as_deref(), Some("Invoice 1"));
    assert!(scene.sees("kit-snapshot") && !scene.sees("agent-terminal"));
    scene.press("row-kit-view-00000000000000000000000000000002");
    assert_eq!(item(&scene).as_deref(), Some("Invoice 2"));
    scene.press("browse-snapshot");
    scene.write("order 90");
    scene.press("found-0");
    assert_eq!(item(&scene).as_deref(), Some("Invoice 90"));
    assert_eq!(scene.desk(|d| d.rows().len()), 3);
    scene.keys("cmd-f");
    scene.write("invoice");
    scene.frame(200);
    assert_eq!(
        scene.model(|m| m.seeks.as_ref().and_then(|s| s.places.clone())),
        Some(vec![0])
    );
    scene.keys("escape");
    scene.keys("cmd-w");
    assert!(!scene.desk(|d| d.row(&id(90)).is_some()));
    scene.keys("cmd-shift-t");
    assert_eq!(item(&scene).as_deref(), Some("Invoice 90"));
    scene.hear(vec![Word::Away("again".into()), Word::Here]);
    scene.rows(vec![], &[]);
    assert_eq!(scene.desk(|d| d.rows().len()), 3);
    assert_eq!(item(&scene).as_deref(), Some("Invoice 90"));
    local(&mut scene);
}

#[gpui::test]
fn a_snapshot_has_no_send_or_resume_target(cx: &mut TestAppContext) {
    let dir = fixture(4);
    let mut scene = Scene::new(cx, Some(dir.path().join("window.json")), vec![]);
    let commands = pages::record_launches(&mut scene);
    let model = scene.shell.read_with(&scene.cx, |s, _| s.model.clone());
    scene.cx.update(|window, cx| {
        model.update(cx, |m, cx| {
            m.run(desk::menu::Do::ResumeTerminal(id(1)), window, cx);
            assert!(!m.send(
                desk::Draft {
                    text: "no".into(),
                    files: vec![]
                },
                false,
                cx
            ));
            m.copy(&id(1), None, cx);
            cx.notify();
        })
    });
    scene.frame(50);
    assert!(commands.take().is_empty());
    assert!(!scene.sees("agent-terminal"));
    scene.press_right("row-kit-view-00000000000000000000000000000001");
    assert!(scene.sees("line-2") && scene.sees("export-thread") && !scene.sees("line-4"));
    scene.press("line-0");
    assert!(scene.desk(|d| d.row(&id(1)).unwrap().pinned > 0));
    scene.press_right("row-kit-view-00000000000000000000000000000001");
    scene.press("line-2");
    assert_eq!(item(&scene).as_deref(), Some("Invoice 2"));
    scene.keys("cmd-k");
    scene.write("order 1");
    scene.keys("enter");
    assert_eq!(item(&scene).as_deref(), Some("Invoice 1"));
    assert_eq!(scene.desk(|d| d.row(&id(1)).unwrap().pinned), 0);
    local(&mut scene);
    scene.keys("cmd-n");
    assert_eq!(scene.desk(|d| d.page.clone()), Page::New);
    assert!(!scene.sees("kit-snapshot"));
    scene.write("Fresh");
    assert_eq!(scene.field(), "Fresh");
}
#[gpui::test]
fn the_rail_and_its_search_in_a_snapshot_send_nothing(cx: &mut TestAppContext) {
    let dir = fixture(3);
    let talk = dir.path().join(snapshot::DIR).join(id(1));
    let bytes = serde_json::to_vec(&super::seek::turns(0, 60)).unwrap();
    fs::write(&talk, &bytes).unwrap();
    let mut scene = Scene::new(cx, Some(dir.path().join("window.json")), vec![]);
    scene.frame(500);
    local(&mut scene);
    assert!(scene.sees("kit-snapshot") && scene.sees("message-rail"));
    scene.keys("cmd-shift-h");
    scene.write("order 24");
    assert!(scene.sees("prompt-count: 1 of 1") && scene.sees("prompt-reply: Delivery day 24."));
    assert!(!scene.sees("prompt-continue"));
    scene.press("prompt-24");
    scene.frame(200);
    assert!(scene.sees("said-i48") && !scene.sees("prompts"));
    scene.press("prompt-mark-0");
    assert!(scene.sees("said-i0"));
    scene.press("row-kit-view-00000000000000000000000000000002");
    assert!(!scene.sees("message-rail"));
    assert_eq!(item(&scene).as_deref(), Some("Invoice 2"));
    local(&mut scene);
    assert_eq!(fs::read(talk).unwrap(), bytes);
}

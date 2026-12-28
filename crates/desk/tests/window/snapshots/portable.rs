use super::*;
use std::path::Path;
use talk::history::{Cursor, Read};

fn choose(scene: &mut Scene, want: &str) {
    let (_, warning) = scene.cx.pending_prompt().expect("explicit warning");
    assert!(warning.contains(want), "{warning}");
    scene.cx.simulate_prompt_answer("Choose file…");
    scene.cx.run_until_parked();
}

fn export(scene: &mut Scene, path: &Path) {
    scene.press_right("row-live");
    scene.press("export-thread");
    choose(scene, "secrets");
    assert!(scene.cx.did_prompt_for_new_path());
    scene
        .cx
        .simulate_new_path_selection(|_| Some(path.to_owned()));
    scene.cx.run_until_parked();
}

fn import(scene: &mut Scene, path: &Path) {
    scene.press("preferences");
    scene.press("settings-storage");
    scene.press("storage-import-thread");
    choose(scene, "reading and search");
    assert!(scene.cx.did_prompt_for_paths());
    scene
        .cx
        .simulate_path_prompt_response(|_| Some(vec![path.to_owned()]));
    scene.cx.run_until_parked();
    scene.frame(200);
}

fn request(scene: &mut Scene) -> Read {
    scene
        .asked()
        .into_iter()
        .find_map(|r| match r {
            Request::History { chat, read } if chat == "live" => Some(read),
            _ => None,
        })
        .expect("one page, independent of the current viewport")
}

fn response(scene: &mut Scene, read: &Read, start: usize, text: &str, newer: usize) {
    let item = Item {
        id: format!("private-{start}"),
        at: start as u64 + 1,
        end: None,
        over: true,
        body: Body::Text {
            text: text.to_owned(),
        },
    };
    scene.hear(vec![Word::News(News::History {
        chat: "live".into(),
        ticket: read.ticket,
        page: Some(history::Page {
            start,
            items: vec![item],
            newer,
        }),
    })]);
}

#[gpui::test]
fn export_pages_do_not_move_the_reader_and_an_import_is_local_even_after_restart(
    cx: &mut TestAppContext,
) {
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("shop.jsonl.gz");
    let profile = temp.path().join("window.json");
    let mut scene = Scene::new(
        cx,
        Some(profile.clone()),
        vec![row("live", 1, Status::Idle)],
    );
    scene.press("row-live");
    scene.tell("live", Head::default());
    scene.write("draft stays here");
    export(&mut scene, &file);
    let first = request(&mut scene);
    assert_eq!(first.cursor, Cursor::First);
    let rich = "Stock ![image](https://shop.invalid/cart.png)\n[read](file:///w/shop/cart.rs)";
    response(&mut scene, &first, 0, rich, 1);
    let second = request(&mut scene);
    assert!(matches!(&second.cursor,Cursor::After(key) if key.id=="private-0" && key.at==Some(1)));
    assert_ne!(first.ticket, second.ticket);
    assert!(!file.exists());
    response(&mut scene, &second, 1, "More stock", 0);
    assert!(file.is_file());
    assert_eq!(scene.field(), "draft stays here");
    assert_eq!(scene.desk(|d| d.page.clone()), Page::Chat("live".into()));
    assert_eq!(item(&scene), None);
    scene.asked.take();
    import(&mut scene, &file);
    let id = scene.desk(|d| d.open().unwrap().chat.clone());
    assert!(snapshot::is_view(&id));
    assert!(scene.desk(|d| {
        let r = d.open().unwrap();
        r.folder.is_empty()
            && r.project.is_empty()
            && r.session.is_none()
            && r.live.is_none()
            && r.terminal.is_none()
    }));
    assert!(scene.sees("kit-snapshot") && scene.sees("archive-0"));
    assert_eq!(item(&scene).as_deref(), Some(rich));
    // The local reader ignores a conflicting row or payload from a live client.
    scene.rows(vec![row(&id, 4, Status::Working)], &[&id]);
    scene.tell(&id, Head::default());
    assert_eq!(item(&scene).as_deref(), Some(rich));
    assert!(scene.desk(|d| d.open().unwrap().folder.is_empty()));
    scene.keys("cmd-f");
    scene.write("stock");
    scene.frame(210);
    assert_eq!(
        scene.model(|m| m.seeks.as_ref().and_then(|s| s.places.clone())),
        Some(vec![0, 1])
    );
    scene.keys("escape");
    local(&mut scene);
    let saved = temp
        .path()
        .join("thread-views")
        .join(format!("{id}.jsonl.gz"));
    let stamp = saved.metadata().unwrap().modified().unwrap();
    import(&mut scene, &file);
    assert_eq!(
        scene.desk(|d| d
            .rows()
            .iter()
            .filter(|r| snapshot::is_view(&r.chat))
            .count()),
        1
    );
    assert_eq!(saved.metadata().unwrap().modified().unwrap(), stamp);
    assert_eq!(scene.desk(|d| d.page.clone()), Page::Chat(id.clone()));
    scene.frame(600);
    let settings = fs::read_to_string(&profile).unwrap();
    assert!(!settings.contains("shop.invalid"));
    let mut next = Scene::new(cx, Some(profile), vec![row("live", 1, Status::Idle)]);
    next.frame(200);
    assert_eq!(next.desk(|d| d.page.clone()), Page::Chat(id));
    assert_eq!(item(&next).as_deref(), Some(rich));
    local(&mut next);
    next.press("row-live");
    next.tell("live", Head::default());
    assert_eq!(next.field(), "draft stays here");
    assert!(next.model(|m| m.draft_target().is_some()));
    next.asked.take();
    next.keys("cmd-k");
    assert!(
        next.asked()
            .iter()
            .any(|r| matches!(r, Request::Past { .. }))
    );
}

#[gpui::test]
fn cancelled_and_stale_exports_never_write_a_partial_file(cx: &mut TestAppContext) {
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("shop.jsonl.gz");
    let mut scene = Scene::new(
        cx,
        Some(temp.path().join("window.json")),
        vec![row("live", 1, Status::Idle)],
    );
    scene.press_right("row-live");
    scene.press("export-thread");
    scene.cx.simulate_prompt_answer("Cancel");
    scene.cx.run_until_parked();
    assert!(!scene.cx.did_prompt_for_new_path());
    assert!(
        !scene
            .asked()
            .iter()
            .any(|r| matches!(r, Request::History { .. }))
    );
    export(&mut scene, &file);
    let first = request(&mut scene);
    response(&mut scene, &first, 0, "Stock", 1);
    let last = request(&mut scene);
    scene.rows(vec![row("live", 2, Status::Idle)], &[]);
    response(&mut scene, &last, 1, "New owner", 0);
    assert!(!file.exists());
    export(&mut scene, &file);
    let next = request(&mut scene);
    scene.hear(vec![Word::Away("break".into())]);
    response(&mut scene, &next, 0, "Late", 0);
    assert!(!file.exists());
}

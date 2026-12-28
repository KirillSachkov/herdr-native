//! Real editors in a main and a thread window on one checkout.
use super::*;
use std::fs;
use std::path::Path;

struct Desktop {
    model: Entity<Model>,
    main: WindowHandle<Shell>,
    top: VisualTestContext,
    peers: Rc<RefCell<Vec<Peer>>>,
    root: String,
    opened: u64,
}

fn data(root: &str, opened: u64) -> Vec<Word> {
    let mut batch = replies("a");
    for word in &mut batch {
        if let Word::News(News::Rows { rows, .. }) = word {
            for row in rows {
                row.folder = root.into();
                row.project = root.into();
                row.checkout = root.into();
                row.opened = opened;
            }
        }
    }
    batch
}

impl Desktop {
    fn new(home: &Path, root: &Path, opened: u64, cx: &mut TestAppContext) -> Self {
        let peers = Rc::new(RefCell::new(Vec::new()));
        let model = main_model(theme(), home.join("window.json"), peers.clone(), cx);
        let main = cx.add_window(|w, cx| Shell::new(model.clone(), w, cx));
        let top = VisualTestContext::from_window(main.into(), cx);
        top.simulate_resize(size(px(1350.), px(900.)));
        activate(main, cx);
        let root = client::place::wire(root);
        model.update(cx, |m, cx| m.hear(data(&root, opened), cx));
        cx.run_until_parked();
        Self {
            model,
            main,
            top,
            peers,
            root,
            opened,
        }
    }

    fn separate(&mut self, cx: &mut TestAppContext) -> VisualTestContext {
        show(&mut self.top, "row-a");
        let child = window(&self.model, "a", cx);
        let peer = self.peers.borrow().last().unwrap().clone();
        for word in data(&self.root, self.opened) {
            peer.tx.try_send(word).unwrap();
        }
        activate(child, cx);
        let other = VisualTestContext::from_window(child.into(), cx);
        other.simulate_resize(size(px(1350.), px(900.)));
        cx.run_until_parked();
        other
    }

    fn close(self, cx: &mut TestAppContext) {
        self.model.update(cx, |m, _| m.save_now());
        self.main.update(cx, |_, w, _| w.remove_window()).unwrap();
        drop(self);
        cx.run_until_parked();
        assert!(cx.update(|cx| cx.windows().is_empty()));
    }
}

fn press(view: &mut VisualTestContext, id: &'static str) {
    click(view, id, MouseButton::Left);
}

fn cart(view: &mut VisualTestContext) {
    if view.debug_bounds("files").is_none() {
        press(view, "files-tab");
    }
    press(view, "leaf-0");
    assert!(view.debug_bounds("paper-body").is_some());
}

fn type_into(view: &mut VisualTestContext, text: &str) {
    press(view, "paper-body");
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-up"
    } else {
        "ctrl-home"
    });
    write(view, text);
    assert!(view.debug_bounds("paper-save").is_some());
}

#[gpui::test]
fn returning_to_main_keeps_a_separate_edit_and_its_original_version(cx: &mut TestAppContext) {
    let home = tempfile::tempdir().unwrap();
    let shop = tempfile::tempdir().unwrap();
    let path = shop.path().join("cart.txt");
    fs::write(&path, "order").unwrap();
    let mut desk = Desktop::new(home.path(), shop.path(), 1, cx);
    cart(&mut desk.top);
    type_into(&mut desk.top, "main ");
    let mut other = desk.separate(cx);
    cart(&mut other);
    type_into(&mut other, "second ");
    // Close before the 700 ms timer. Saving the first copy must never
    // remove the second or silently advance its base version.
    press(&mut other, "return-main");
    drop(other);
    activate(desk.main, cx);
    assert_eq!(fs::read_to_string(&path).unwrap(), "order");
    press(&mut desk.top, "paper-save");
    assert_eq!(fs::read_to_string(&path).unwrap(), "main order");
    desk.close(cx);
    let mut desk = Desktop::new(home.path(), shop.path(), 1, cx);
    let mut other = desk.separate(cx);
    cart(&mut other);
    assert!(other.debug_bounds("take-theirs").is_some());
    press(&mut other, "keep-mine");
    assert_eq!(fs::read_to_string(&path).unwrap(), "second order");
    desk.close(cx);
}

fn blocked(desk: &Desktop, path: &str, cx: &mut TestAppContext) -> bool {
    let file = talk::Changed {
        path: path.into(),
        how: talk::How::Changed,
        added: 1,
        removed: 1,
        version: "1".into(),
    };
    let reason = desk.model.read_with(cx, |m, cx| {
        crate::files::FilesView::review_conflict(&m.desk, &desk.root, &[file], cx)
    });
    if let Some(warning) = reason {
        assert!(
            warning.contains("Shop a") && warning.contains(path),
            "{warning}"
        );
        true
    } else {
        false
    }
}

#[gpui::test]
fn a_closed_edit_still_protects_its_file_from_restore_and_rewind(cx: &mut TestAppContext) {
    let home = tempfile::tempdir().unwrap();
    let shop = tempfile::tempdir().unwrap();
    let path = shop.path().join("cart.txt");
    fs::write(&path, "order").unwrap();
    let mut desk = Desktop::new(home.path(), shop.path(), 1, cx);
    let mut other = desk.separate(cx);
    cart(&mut other);
    type_into(&mut other, "second ");
    assert!(blocked(&desk, "cart.txt", cx));
    press(&mut other, "return-main");
    drop(other);
    activate(desk.main, cx);
    assert!(!blocked(&desk, "other.txt", cx));
    assert!(blocked(&desk, "cart.txt", cx), "closed window");
    desk.close(cx);
    let mut desk = Desktop::new(home.path(), shop.path(), 1, cx);
    assert!(blocked(&desk, "cart.txt", cx), "after restart");
    let mut other = desk.separate(cx);
    cart(&mut other);
    press(&mut other, "paper-save");
    assert_eq!(fs::read_to_string(&path).unwrap(), "second order");
    assert!(!blocked(&desk, "cart.txt", cx));
    desk.close(cx);
}

#[gpui::test]
fn a_successful_save_after_close_retires_only_the_submitted_draft(cx: &mut TestAppContext) {
    let home = tempfile::tempdir().unwrap();
    let shop = tempfile::tempdir().unwrap();
    let path = shop.path().join("cart.txt");
    fs::write(&path, "order").unwrap();
    let mut desk = Desktop::new(home.path(), shop.path(), 1, cx);
    let mut other = desk.separate(cx);
    cart(&mut other);
    type_into(&mut other, "second ");
    let child = window(&desk.model, "a", cx);
    child
        .update(cx, |s, w, cx| {
            s.files.update(cx, |files, cx| files.save(w, cx));
            w.remove_window();
        })
        .unwrap();
    drop(other);
    cx.run_until_parked();
    assert_eq!(fs::read_to_string(&path).unwrap(), "second order");
    assert!(!blocked(&desk, "cart.txt", cx), "save finished after close");
    desk.close(cx);
    let desk = Desktop::new(home.path(), shop.path(), 1, cx);
    assert!(!blocked(&desk, "cart.txt", cx), "stale draft after restart");
    desk.close(cx);
}

#[gpui::test]
fn both_editors_survive_disconnect_and_quit_without_giving_a_reused_id_the_old_text(
    cx: &mut TestAppContext,
) {
    let home = tempfile::tempdir().unwrap();
    let shop = tempfile::tempdir().unwrap();
    let path = shop.path().join("cart.txt");
    fs::write(&path, "order").unwrap();
    let mut desk = Desktop::new(home.path(), shop.path(), 1, cx);
    cart(&mut desk.top);
    type_into(&mut desk.top, "main ");
    let mut other = desk.separate(cx);
    cart(&mut other);
    type_into(&mut other, "extra ");
    let peer = desk.peers.borrow().last().unwrap().clone();
    peer.tx.try_send(Word::Away("offline".into())).unwrap();
    cx.run_until_parked();
    for word in data(&desk.root, 1) {
        peer.tx.try_send(word).unwrap();
    }
    cx.run_until_parked();
    assert!(other.debug_bounds("paper-save").is_some());
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(750));
    cx.run_until_parked();
    drop(other);
    desk.close(cx);
    let mut desk = Desktop::new(home.path(), shop.path(), 2, cx);
    let mut other = desk.separate(cx);
    cart(&mut other);
    assert!(other.debug_bounds("paper-save").is_none());
    drop(other);
    desk.close(cx);
    let mut desk = Desktop::new(home.path(), shop.path(), 1, cx);
    let mut other = desk.separate(cx);
    cart(&mut other);
    press(&mut other, "paper-save");
    assert_eq!(fs::read_to_string(&path).unwrap(), "extra order");
    activate(desk.main, cx);
    cart(&mut desk.top);
    assert!(desk.top.debug_bounds("take-theirs").is_some());
    press(&mut desk.top, "keep-mine");
    assert_eq!(fs::read_to_string(&path).unwrap(), "main order");
    desk.close(cx);
}

#[path = "../../../../tests/support/repositories.rs"]
mod repositories;

#[gpui::test]
fn files_and_changes_in_a_thread_window_validate_their_own_member(cx: &mut TestAppContext) {
    let temp = tempfile::tempdir().unwrap();
    let home = client::Home::at(temp.path().join("profile")).unwrap();
    let paths = repositories::pair(&home);
    let plan =
        client::place::worktree::group::Plan::new(home.path(), "0123456789abcdef", &paths).unwrap();
    let root = Path::new(plan.root());
    let members = plan.create().unwrap();
    let (api, site) = (&members[0], &members[1]);
    let state = home.path().join("window.json");
    for _ in 0..2 {
        let mut desk = Desktop::new(home.path(), root, 1, cx);
        if desk.top.debug_bounds("files").is_none() {
            press(&mut desk.top, "files-tab");
        }
        assert_eq!(
            desk.model.read_with(cx, |m, _| m.root()).as_ref(),
            Some(api)
        );
        let mut other = desk.separate(cx);
        let child = window(&desk.model, "a", cx);
        let model = child.update(cx, |s, _, _| s.model.clone()).unwrap();
        assert!(model.read_with(cx, |m, _| m.home_folder().is_none()));
        desk.model.update(cx, |m, _| m.save_now());
        let before = fs::read(&state).unwrap();
        press(&mut other, "files-tab");
        assert!(other.debug_bounds("tree-name").is_some(), "member selector");
        press(&mut other, "tree-name");
        press(&mut other, "member-site");
        assert_eq!(model.read_with(cx, |m, _| m.root()).as_ref(), Some(site));
        press(&mut other, "changes-tab");
        let peer = desk.peers.borrow().last().unwrap().clone();
        assert!(
            peer.commands
                .borrow()
                .iter()
                .any(|r| matches!(r,Request::Changes{folder} if folder==site))
        );
        peer.tx
            .try_send(Word::News(News::Changes {
                folder: site.clone(),
                changes: Ok(Box::new(talk::Changes::default())),
            }))
            .unwrap();
        cx.run_until_parked();
        press(&mut other, "tree");
        assert!(other.debug_bounds("member-api").is_some());
        model.update(cx, |m, _| m.save_now());
        assert_eq!(fs::read(&state).unwrap(), before);
        activate(desk.main, cx);
        assert_eq!(
            desk.model.read_with(cx, |m, _| m.root()).as_ref(),
            Some(api)
        );
        desk.close(cx);
    }
    fs::rename(site, root.join("moved")).unwrap();
    fs::create_dir(site).unwrap();
    let mut desk = Desktop::new(home.path(), root, 1, cx);
    let mut other = desk.separate(cx);
    press(&mut other, "files-tab");
    assert!(other.debug_bounds("leaf-0").is_none());
    press(&mut other, "changes-tab");
    let child = window(&desk.model, "a", cx);
    assert!(
        child
            .update(cx, |s, _, cx| s.model.read(cx).root())
            .unwrap()
            .is_none()
    );
    let peer = desk.peers.borrow().last().unwrap().clone();
    assert!(
        !peer
            .commands
            .borrow()
            .iter()
            .any(|r| matches!(r, Request::Changes { .. }))
    );
    desk.close(cx);
}

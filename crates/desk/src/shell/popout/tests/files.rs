//! Real editors in a main and a thread window on one checkout.
use super::*;
use std::fs;
use std::path::Path;

struct Desktop {
    model: Entity<Model>,
    main: WindowHandle<Shell>,
    top: VisualTestContext,
    peers: Rc<RefCell<Vec<Peer>>>,
    calls: Rc<RefCell<Vec<Request>>>,
    root: String,
    opened: u64,
    original: Option<u64>,
}

fn data(root: &str, opened: u64, original: Option<u64>) -> Vec<Word> {
    let mut batch = replies("a");
    for word in &mut batch {
        if let Word::News(News::Rows { rows, .. }) = word {
            for row in rows {
                row.folder = root.into();
                row.project = root.into();
                row.checkout = root.into();
                row.opened = opened;
                row.original = original;
            }
        }
    }
    batch
}

impl Desktop {
    fn new(home: &Path, root: &Path, opened: u64, cx: &mut TestAppContext) -> Self {
        Self::start(home, root, opened, None, cx)
    }

    fn start(
        home: &Path,
        root: &Path,
        opened: u64,
        original: Option<u64>,
        cx: &mut TestAppContext,
    ) -> Self {
        let peers = Rc::new(RefCell::new(Vec::new()));
        let calls = Rc::new(RefCell::new(Vec::new()));
        let model = recording_model(
            theme(),
            home.join("window.json"),
            peers.clone(),
            calls.clone(),
            cx,
        );
        let main = cx.add_window(|w, cx| Shell::new(model.clone(), w, cx));
        let top = VisualTestContext::from_window(main.into(), cx);
        top.simulate_resize(size(px(1350.), px(900.)));
        activate(main, cx);
        let root = client::place::wire(root);
        model.update(cx, |m, cx| m.hear(data(&root, opened, original), cx));
        cx.run_until_parked();
        Self {
            model,
            main,
            top,
            peers,
            calls,
            root,
            opened,
            original,
        }
    }

    fn separate(&mut self, cx: &mut TestAppContext) -> VisualTestContext {
        show(&mut self.top, "row-a");
        let child = window(&self.model, "a", cx);
        let peer = self.peers.borrow().last().unwrap().clone();
        for word in data(&self.root, self.opened, self.original) {
            peer.tx.try_send(word).unwrap();
        }
        activate(child, cx);
        let other = VisualTestContext::from_window(child.into(), cx);
        other.simulate_resize(size(px(1350.), px(900.)));
        cx.run_until_parked();
        other
    }

    fn lose_chat(&mut self, cx: &mut TestAppContext) {
        let gone = || {
            Word::News(News::Rows {
                revision: [0; 2],
                rows: vec![],
                gone: vec!["a".into()],
            })
        };
        self.peers
            .borrow()
            .last()
            .unwrap()
            .tx
            .try_send(gone())
            .unwrap();
        self.model.update(cx, |m, cx| m.hear([gone()], cx));
        cx.run_until_parked();
        activate(self.main, cx);
        assert!(
            self.model
                .read_with(cx, |m, _| !m.windows.children.contains_key("a"))
        );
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
fn a_deleted_empty_copy_offers_both_messages_only_on_a_matching_new_page(cx: &mut TestAppContext) {
    deleted_copy(false, cx);
}

#[gpui::test]
fn exchanging_a_nonempty_new_field_cycles_through_all_three_messages(cx: &mut TestAppContext) {
    deleted_copy(true, cx);
}

fn copy(model: &Entity<Model>, cx: &mut TestAppContext) {
    model.update(cx, |m, cx| {
        let mut row = m.desk.row("a").unwrap().clone();
        row.copy = true;
        row.session = None;
        m.hear(
            [Word::News(News::Rows {
                revision: [0; 2],
                rows: vec![row],
                gone: vec![],
            })],
            cx,
        );
    });
    cx.run_until_parked();
}

#[gpui::test]
fn closing_a_copy_in_main_keeps_the_other_windows_message_and_file(cx: &mut TestAppContext) {
    let home = tempfile::tempdir().unwrap();
    let shop = tempfile::tempdir().unwrap();
    let path = shop.path().join("cart.txt");
    fs::write(&path, "order").unwrap();
    let mut desk = Desktop::new(home.path(), shop.path(), 1, cx);
    copy(&desk.model, cx);
    write(&mut desk.top, "main request");
    let mut other = desk.separate(cx);
    let child = window(&desk.model, "a", cx);
    copy(&child.update(cx, |s, _, _| s.model.clone()).unwrap(), cx);
    write(&mut other, "second request");
    cart(&mut other);
    type_into(&mut other, "extra ");
    activate(desk.main, cx);
    desk.top.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-w"
    } else {
        "ctrl-w"
    });
    let to = desk
        .calls
        .borrow()
        .iter()
        .position(|r| matches!(r, Request::Close{chat} if chat=="a"))
        .unwrap() as u64
        + 1;
    desk.lose_chat(cx);
    drop(other);
    desk.model.update(cx, |m, cx| {
        m.hear([Word::News(News::Reply { to, error: None })], cx);
        m.go(Page::New, cx);
    });
    cx.run_until_parked();
    press(&mut desk.top, "park-draft");
    assert_eq!(field(desk.main, cx), "second request");
    press(&mut desk.top, "park-draft");
    assert_eq!(field(desk.main, cx), "");
    cart(&mut desk.top);
    press(&mut desk.top, "recover-file-draft");
    press(&mut desk.top, "paper-save");
    assert_eq!(fs::read_to_string(path).unwrap(), "extra order");
    desk.close(cx);
}

#[gpui::test]
fn closing_the_window_keeps_its_field_but_closing_the_copy_discards_only_its_own(
    cx: &mut TestAppContext,
) {
    let home = tempfile::tempdir().unwrap();
    let shop = tempfile::tempdir().unwrap();
    let mut desk = Desktop::new(home.path(), shop.path(), 1, cx);
    copy(&desk.model, cx);
    write(&mut desk.top, "main request");
    let mut other = desk.separate(cx);
    let child = window(&desk.model, "a", cx);
    copy(&child.update(cx, |s, _, _| s.model.clone()).unwrap(), cx);
    write(&mut other, "second request");
    other.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-w"
    } else {
        "ctrl-w"
    });
    cx.run_until_parked();
    let closed = |r: &Request| matches!(r, Request::Close{chat} if chat=="a");
    assert!(!desk.peers.borrow()[0].commands.borrow().iter().any(closed));
    assert!(desk.peers.borrow()[0].tx.is_closed());
    activate(desk.main, cx);
    let mut other = desk.separate(cx);
    let child = window(&desk.model, "a", cx);
    copy(&child.update(cx, |s, _, _| s.model.clone()).unwrap(), cx);
    assert_eq!(field(child, cx), "second request");
    other.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-shift-backspace"
    } else {
        "ctrl-shift-backspace"
    });
    cx.run_until_parked();
    let child = desk.peers.borrow()[1].clone();
    let to = desk.calls.borrow().iter().position(closed);
    assert!(
        to.is_some(),
        "child sent Close = {}, child already disconnected = {}",
        child.commands.borrow().iter().any(closed),
        child.tx.is_closed()
    );
    assert!(!child.commands.borrow().iter().any(closed));
    desk.model.update(cx, |m, cx| {
        m.hear(
            [
                Word::News(News::Rows {
                    revision: [0; 2],
                    rows: vec![],
                    gone: vec!["a".into()],
                }),
                Word::News(News::Reply {
                    to: to.unwrap() as u64 + 1,
                    error: None,
                }),
            ],
            cx,
        );
        m.go(Page::New, cx);
    });
    activate(desk.main, cx);
    press(&mut desk.top, "park-draft");
    assert_eq!(field(desk.main, cx), "main request");
    press(&mut desk.top, "park-draft");
    assert_eq!(field(desk.main, cx), "");
    desk.close(cx);
}

fn deleted_copy(nonempty: bool, cx: &mut TestAppContext) {
    let home = tempfile::tempdir().unwrap();
    let shop = tempfile::tempdir().unwrap();
    let mut desk = Desktop::new(home.path(), shop.path(), 1, cx);
    copy(&desk.model, cx);
    write(&mut desk.top, "main request");
    let mut other = desk.separate(cx);
    let child = window(&desk.model, "a", cx);
    let extra = child.update(cx, |s, _, _| s.model.clone()).unwrap();
    copy(&extra, cx);
    if !nonempty {
        write(&mut other, "set aside");
        press(&mut other, "park-draft");
    }
    write(&mut other, "second request");
    desk.lose_chat(cx);
    drop(other);
    drop(extra);
    desk.close(cx);
    let mut desk = Desktop::new(home.path(), shop.path(), 2, cx);
    desk.model
        .update(cx, |m, cx| m.go(Page::Chat("a".into()), cx));
    cx.run_until_parked();
    assert_eq!(field(desk.main, cx), "");
    assert!(desk.top.debug_bounds("park-draft").is_none());
    desk.model.update(cx, |m, cx| {
        m.desk.kept.agent = "codex".into();
        m.go(Page::New, cx);
    });
    cx.run_until_parked();
    assert!(desk.top.debug_bounds("park-draft").is_none());
    desk.model.update(cx, |m, cx| {
        m.desk.kept.agent = "claude".into();
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(field(desk.main, cx), "");
    if nonempty {
        write(&mut desk.top, "Third");
    }
    press(&mut desk.top, "park-draft");
    assert_eq!(field(desk.main, cx), "main request");
    press(&mut desk.top, "park-draft");
    assert_eq!(field(desk.main, cx), "second request");
    press(&mut desk.top, "park-draft");
    assert_eq!(
        field(desk.main, cx),
        if nonempty { "Third" } else { "set aside" }
    );
    press(&mut desk.top, "park-draft");
    assert_eq!(field(desk.main, cx), "main request");
    desk.close(cx);
}

#[gpui::test]
fn the_first_message_makes_all_earlier_drafts_wait_for_a_real_reopen(cx: &mut TestAppContext) {
    let home = tempfile::tempdir().unwrap();
    let shop = tempfile::tempdir().unwrap();
    let mut desk = Desktop::new(home.path(), shop.path(), 1, cx);
    copy(&desk.model, cx);
    write(&mut desk.top, "main request");
    press(&mut desk.top, "park-draft");
    let mut other = desk.separate(cx);
    let child = window(&desk.model, "a", cx);
    copy(&child.update(cx, |s, _, _| s.model.clone()).unwrap(), cx);
    write(&mut other, "second request");
    // A different client sent a first message. The main window hears
    // about it before either editor learns that the thread was closed.
    desk.model
        .update(cx, |m, cx| m.hear(data(&desk.root, 1, None), cx));
    desk.lose_chat(cx);
    drop(other);
    desk.model.update(cx, |m, cx| {
        m.desk.kept.agent = "claude".into();
        m.go(Page::New, cx);
        assert_eq!(m.desk.kept.folder, desk.root);
    });
    cx.run_until_parked();
    assert!(desk.top.debug_bounds("park-draft").is_none());
    desk.close(cx);
    let mut desk = Desktop::start(home.path(), shop.path(), 3, Some(1), cx);
    desk.model.update(cx, |m, cx| {
        m.go(Page::Chat("a".into()), cx);
        m.hear([replies("a").pop().unwrap()], cx);
        assert!(m.can_insert());
    });
    cx.run_until_parked();
    press(&mut desk.top, "park-draft");
    assert_eq!(field(desk.main, cx), "main request");
    let _other = desk.separate(cx);
    assert_eq!(field(window(&desk.model, "a", cx), cx), "second request");
    desk.close(cx);
}

#[gpui::test]
fn a_close_from_another_client_and_reopen_restores_both_editors(cx: &mut TestAppContext) {
    let home = tempfile::tempdir().unwrap();
    let shop = tempfile::tempdir().unwrap();
    let path = shop.path().join("cart.txt");
    fs::write(&path, "order").unwrap();
    let mut desk = Desktop::new(home.path(), shop.path(), 1, cx);
    let mut other = desk.separate(cx);
    write(&mut other, "one new receipt");
    cart(&mut other);
    type_into(&mut other, "second ");
    desk.lose_chat(cx);
    drop(other);
    desk.close(cx);
    let mut desk = Desktop::start(home.path(), shop.path(), 3, Some(1), cx);
    desk.model
        .update(cx, |m, cx| m.go(Page::Chat("a".into()), cx));
    cx.run_until_parked();
    cart(&mut desk.top);
    assert!(desk.top.debug_bounds("recover-file-draft").is_none());
    let mut other = desk.separate(cx);
    assert_eq!(field(window(&desk.model, "a", cx), cx), "one new receipt");
    cart(&mut other);
    press(&mut other, "paper-save");
    assert_eq!(fs::read_to_string(&path).unwrap(), "second order");
    desk.close(cx);
}

#[gpui::test]
fn a_terminal_with_the_same_time_in_another_folder_does_not_inherit_the_window(
    cx: &mut TestAppContext,
) {
    let home = tempfile::tempdir().unwrap();
    let shop = tempfile::tempdir().unwrap();
    let site = tempfile::tempdir().unwrap();
    fs::write(shop.path().join("cart.txt"), "order").unwrap();
    let mut desk = Desktop::new(home.path(), shop.path(), 1, cx);
    let mut other = desk.separate(cx);
    write(&mut other, "second request");
    cart(&mut other);
    type_into(&mut other, "second ");
    drop(other);
    desk.close(cx);
    let mut desk = Desktop::new(home.path(), site.path(), 1, cx);
    let line = desk
        .model
        .read_with(cx, |m, _| m.window_choice("a").unwrap());
    assert_eq!(
        line,
        crate::menu::Line::pick(
            tr::OPEN_WINDOW.get(),
            false,
            crate::menu::Do::ThreadWindow("a".into())
        )
        .with("external-link")
    );
    let _other = desk.separate(cx);
    assert_eq!(field(window(&desk.model, "a", cx), cx), "");
    desk.close(cx);
    let mut desk = Desktop::new(home.path(), shop.path(), 1, cx);
    let mut other = desk.separate(cx);
    assert_eq!(field(window(&desk.model, "a", cx), cx), "second request");
    cart(&mut other);
    assert!(other.debug_bounds("paper-save").is_some());
    desk.close(cx);
}

#[gpui::test]
fn a_reused_thread_name_never_inherits_a_separate_message(cx: &mut TestAppContext) {
    let home = tempfile::tempdir().unwrap();
    let shop = tempfile::tempdir().unwrap();
    let mut desk = Desktop::new(home.path(), shop.path(), 1, cx);
    let mut other = desk.separate(cx);
    write(&mut other, "one new receipt");
    drop(other);
    desk.close(cx);
    let mut desk = Desktop::new(home.path(), shop.path(), 2, cx);
    let mut other = desk.separate(cx);
    assert_eq!(field(window(&desk.model, "a", cx), cx), "");
    write(&mut other, "another order");
    drop(other);
    desk.close(cx);
    let mut desk = Desktop::new(home.path(), shop.path(), 1, cx);
    let _other = desk.separate(cx);
    assert_eq!(field(window(&desk.model, "a", cx), cx), "one new receipt");
    desk.close(cx);
}

#[gpui::test]
fn a_pending_transfer_stops_on_navigation_and_when_its_owner_returns(cx: &mut TestAppContext) {
    let home = tempfile::tempdir().unwrap();
    let shop = tempfile::tempdir().unwrap();
    let path = shop.path().join("cart.txt");
    fs::write(&path, "order").unwrap();
    let mut desk = Desktop::new(home.path(), shop.path(), 1, cx);
    let mut other = desk.separate(cx);
    cart(&mut other);
    type_into(&mut other, "second ");
    drop(other);
    desk.close(cx);
    let mut desk = Desktop::new(home.path(), shop.path(), 2, cx);
    cart(&mut desk.top);
    let begin = |desk: &mut Desktop, cx: &mut TestAppContext| {
        let position = desk
            .top
            .debug_bounds("recover-file-draft")
            .unwrap()
            .center();
        desk.top
            .simulate_mouse_down(position, MouseButton::Left, Modifiers::default());
        // Dispatch the press, but let the other window get in before I/O
        // can finish and the UI executor can accept the transfer.
        cx.test_window(desk.main.into())
            .simulate_input(gpui::PlatformInput::MouseUp(gpui::MouseUpEvent {
                position,
                button: MouseButton::Left,
                modifiers: Modifiers::default(),
                click_count: 1,
            }));
    };
    begin(&mut desk, cx);
    desk.top.deactivate_window();
    cx.run_until_parked();
    activate(desk.main, cx);
    assert!(desk.top.debug_bounds("paper-save").is_none());
    begin(&mut desk, cx);
    desk.model
        .update(cx, |m, cx| m.go(Page::Chat("b".into()), cx));
    cx.run_until_parked();
    desk.model
        .update(cx, |m, cx| m.go(Page::Chat("a".into()), cx));
    cx.run_until_parked();
    assert!(desk.top.debug_bounds("paper-save").is_none());
    begin(&mut desk, cx);
    desk.opened = 3;
    desk.original = Some(1);
    desk.model.update(cx, |m, cx| {
        m.hear(data(&desk.root, desk.opened, desk.original), cx)
    });
    cx.run_until_parked();
    assert!(desk.top.debug_bounds("recover-file-draft").is_none());
    assert!(desk.top.debug_bounds("paper-save").is_none());
    let mut other = desk.separate(cx);
    cart(&mut other);
    press(&mut other, "paper-save");
    assert_eq!(fs::read_to_string(&path).unwrap(), "second order");
    desk.close(cx);
}

#[gpui::test]
fn a_lost_windows_file_is_available_only_by_an_explicit_local_action(cx: &mut TestAppContext) {
    let home = tempfile::tempdir().unwrap();
    let shop = tempfile::tempdir().unwrap();
    let path = shop.path().join("cart.txt");
    fs::write(&path, "order").unwrap();
    let mut desk = Desktop::new(home.path(), shop.path(), 1, cx);
    let mut other = desk.separate(cx);
    cart(&mut other);
    type_into(&mut other, "second ");
    drop(other);
    desk.close(cx);
    let mut desk = Desktop::new(home.path(), shop.path(), 2, cx);
    let mut other = desk.separate(cx);
    cart(&mut other);
    assert!(other.debug_bounds("recover-file-draft").is_none());
    assert!(other.debug_bounds("paper-save").is_none());
    press(&mut other, "return-main");
    drop(other);
    activate(desk.main, cx);
    cart(&mut desk.top);
    assert!(desk.top.debug_bounds("paper-save").is_none());
    press(&mut desk.top, "recover-file-draft");
    assert!(desk.top.debug_bounds("paper-save").is_some());
    assert_eq!(fs::read_to_string(&path).unwrap(), "order");
    desk.close(cx);
    let mut desk = Desktop::new(home.path(), shop.path(), 2, cx);
    cart(&mut desk.top);
    press(&mut desk.top, "paper-save");
    assert_eq!(fs::read_to_string(&path).unwrap(), "second order");
    assert!(!blocked(&desk, "cart.txt", cx));
    desk.close(cx);
}

#[gpui::test]
fn a_failed_transfer_keeps_the_only_copy_and_does_not_advance_the_base(cx: &mut TestAppContext) {
    let home = tempfile::tempdir().unwrap();
    let shop = tempfile::tempdir().unwrap();
    let path = shop.path().join("cart.txt");
    fs::write(&path, "order").unwrap();
    let mut desk = Desktop::new(home.path(), shop.path(), 1, cx);
    let mut other = desk.separate(cx);
    cart(&mut other);
    type_into(&mut other, "second ");
    drop(other);
    desk.close(cx);
    let mut desk = Desktop::new(home.path(), shop.path(), 2, cx);
    cart(&mut desk.top);
    let folder = home.path().join("edits");
    let spare = home.path().join("aside");
    fs::rename(&folder, &spare).unwrap();
    fs::write(&folder, "not a directory").unwrap();
    press(&mut desk.top, "recover-file-draft");
    assert!(desk.top.debug_bounds("paper-save").is_none());
    assert!(desk.top.debug_bounds("recover-file-draft").is_some());
    fs::remove_file(&folder).unwrap();
    fs::rename(&spare, &folder).unwrap();
    desk.close(cx);
    let mut desk = Desktop::new(home.path(), shop.path(), 2, cx);
    cart(&mut desk.top);
    fs::write(&path, "changed by a colleague").unwrap();
    press(&mut desk.top, "recover-file-draft");
    assert_eq!(fs::read_to_string(&path).unwrap(), "changed by a colleague");
    assert!(desk.top.debug_bounds("keep-mine").is_some());
    desk.close(cx);
    let mut desk = Desktop::new(home.path(), shop.path(), 2, cx);
    cart(&mut desk.top);
    press(&mut desk.top, "keep-mine");
    assert_eq!(fs::read_to_string(&path).unwrap(), "second order");
    assert!(!blocked(&desk, "cart.txt", cx));
    desk.close(cx);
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
    for word in data(&desk.root, 1, None) {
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

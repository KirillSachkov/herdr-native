use super::*;
use talk::kit::Kit;

fn choose(cx: &mut TestAppContext) -> Scene {
    let mut scene = Scene::with(cx, Head::default());
    scene.go(Page::New);
    assert!(!scene.sees("branch"));
    let folder = scene.desk(|d| d.kept.folder.clone());
    let branches = vec!["next".into(), "main".into()];
    let trees = vec![Tree {
        path: folder.clone(),
        branch: Some("main".into()),
    }];
    scene.hear(vec![Word::News(News::Branches {
        folder,
        branches,
        trees,
    })]);
    assert!(scene.sees("place: Current checkout"));
    scene.press("checkout");
    scene.press("line-1");
    assert!(scene.sees("place: New work tree"));
    scene.press("checkout");
    scene.press("line-0");
    assert!(scene.sees("place: Current checkout"));
    scene.press("branch");
    scene.press("line-1");
    scene.write("Check totals");
    scene.keys("enter");
    let requests = scene.asked();
    assert!(requests.iter().any(|r| matches!(r, Request::Kit{command:Kit::New(new),..} if new.from.as_deref()==Some("next")&&new.worktree&&new.text=="Check totals")));
    assert!(
        !requests
            .iter()
            .any(|r| matches!(r, Request::New { .. } | Request::Send { .. }))
    );
    assert_eq!(scene.field(), "");
    scene.write("and tomorrow");
    scene
}

#[gpui::test]
fn the_worktree_keeps_what_was_typed_while_it_was_created(cx: &mut TestAppContext) {
    let mut scene = choose(cx);
    let mut next = row("b", 2, Status::Working);
    next.folder = "/w/totals".into();
    scene.rows(vec![next], &[]);
    scene.hear(vec![Word::News(News::Printed {
        result: Ok("b".into()),
    })]);
    assert_eq!(scene.desk(|d| d.page.clone()), Page::Chat("b".into()));
    assert_eq!(scene.field(), "and tomorrow");
    scene.go(Page::New);
    assert_eq!(scene.field(), "");
    scene.write("ordinary");
    scene.keys("enter");
    let requests = scene.asked();
    assert!(
        requests
            .iter()
            .any(|r| matches!(r,Request::New{folder,..} if folder=="/w/shop"))
    );
    assert!(!requests.iter().any(|r| matches!(r, Request::Kit { .. })));
}

#[gpui::test]
fn a_failed_worktree_gives_back_the_original_draft(cx: &mut TestAppContext) {
    let mut scene = choose(cx);
    scene.hear(vec![Word::News(News::Printed {
        result: Err("no commits".into()),
    })]);
    assert_eq!(scene.desk(|d| d.page.clone()), Page::New);
    assert_eq!(scene.field(), "Check totals\n\nand tomorrow");
    assert_eq!(scene.desk(|d| d.rows().len()), 1);
}

#[gpui::test]
fn picking_a_checkout_never_switches_a_branch(cx: &mut TestAppContext) {
    let mut scene = Scene::with(cx, Head::default());
    scene.go(Page::New);
    let folder = scene.desk(|d| d.kept.folder.clone());
    let dir = tempfile::tempdir().unwrap();
    let linked = dir.path().to_string_lossy().to_string();
    let trees = vec![
        Tree {
            path: folder.clone(),
            branch: Some("main".into()),
        },
        Tree {
            path: linked.clone(),
            branch: Some("linked".into()),
        },
    ];
    let branches = (0..83).map(|i| format!("b-{i}")).collect();
    scene.hear(vec![Word::News(News::Branches {
        folder: folder.clone(),
        branches,
        trees,
    })]);
    scene.press("branch");
    scene.press("line-1");
    assert_eq!(scene.desk(|d| d.kept.folder.clone()), linked);
    scene.press("checkout");
    scene.press("line-1");
    scene.press("branch");
    scene.press("line-1");
    assert_eq!(scene.desk(|d| d.kept.folder.clone()), linked);
    scene.press("checkout");
    scene.press("line-0");
    scene.press("branch");
    scene.write("b-82");
    scene.press("line-0");
    scene.write("check");
    scene.keys("enter");
    assert!(scene.asked().iter().any(|r|matches!(r, Request::Kit{command:Kit::New(new),folder,..} if folder==&linked && new.from.as_deref()==Some("b-82"))));
    scene.hear(vec![Word::News(News::Printed {
        result: Err("gone".into()),
    })]);
    drop(dir);
    scene.keys("enter");
    assert!(
        scene
            .asked()
            .iter()
            .any(|r| matches!(r,Request::New{folder:where_,..} if where_==&folder))
    );
}

#[gpui::test]
fn old_branch_labels_hold_their_places_without_switching_the_new_project(cx: &mut TestAppContext) {
    for quick in [false, true] {
        let mut scene = Scene::with(cx, Head::default());
        scene.hear(vec![Word::News(News::Projects(Projects {
            used: vec![("/w/site".into(), feed::now())],
            ..Projects::default()
        }))]);
        scene.go(Page::New);
        let reply = |folder: &str, name: &str| {
            Word::News(News::Branches {
                folder: folder.into(),
                branches: vec![name.into()],
                trees: vec![Tree {
                    path: folder.into(),
                    branch: Some(name.into()),
                }],
            })
        };
        scene.hear(vec![reply("/w/shop", "cart")]);
        assert!(scene.sees("branch"));
        scene.press("folder");
        scene.press("line-1");
        assert_eq!(scene.desk(|d| d.kept.folder.clone()), "/w/site");
        scene.hear(vec![reply("/w/shop", "old")]);
        assert!(scene.sees("previous-branch") && !scene.sees("branch"));
        scene.press("previous-branch");
        assert!(scene.model(|m| m.menu.is_none()));
        scene
            .cx
            .executor()
            .advance_clock(Duration::from_millis(249));
        scene.cx.run_until_parked();
        assert!(scene.sees("previous-checkout"));
        if quick {
            scene.hear(vec![reply("/w/site", "next")]);
            assert!(!scene.sees("previous-branch") && scene.sees("branch"));
        }
        scene.cx.executor().advance_clock(Duration::from_millis(2));
        scene.cx.run_until_parked();
        assert!(!scene.sees("previous-checkout"));
        assert_eq!(scene.sees("branch"), quick);
        if !quick {
            scene.write("hello");
            scene.keys("enter");
            assert!(
                scene
                    .asked()
                    .iter()
                    .any(|r| matches!(r, Request::New {folder,..} if folder=="/w/site"))
            );
        }
    }
}

#[gpui::test]
fn the_folder_picker_caps_the_list_and_keeps_add_in_view(cx: &mut TestAppContext) {
    let mut scene = Scene::with(cx, Head::default());
    let used = (0..53)
        .map(|n| (format!("/w/p{n:02}"), feed::now()))
        .collect();
    scene.hear(vec![Word::News(News::Projects(Projects {
        used,
        ..Projects::default()
    }))]);
    scene.go(Page::New);
    scene.press("folder");
    let add = scene.cx.debug_bounds("line-41").unwrap();
    assert!(!scene.sees("line-42"));
    for _ in 0..25 {
        scene.keys("down");
    }
    assert_eq!(scene.cx.debug_bounds("line-41").unwrap(), add);
    scene.write(" p52 ");
    scene.keys("enter");
    assert_eq!(scene.desk(|d| d.kept.folder.clone()), "/w/p52");
    scene.hear(vec![Word::News(News::Projects(Projects {
        hidden: vec!["/w/site".into()],
        ..Projects::default()
    }))]);
    scene.press("folder");
    scene.write("site");
    scene.keys("enter");
    assert_eq!(scene.desk(|d| d.kept.folder.clone()), "/w/site");
}

#[gpui::test]
fn the_checkout_and_its_plus_both_open_a_draft_here(cx: &mut TestAppContext) {
    let mut fix = row("b", 2, Status::Working);
    fix.folder = "/w/fix".into();
    fix.project = "/w/shop".into();
    fix.checkout = "/w/fix".into();
    fix.branch = Some("fix".into());
    let mut scene = Scene::new(cx, None, vec![row("a", 1, Status::Idle), fix]);
    scene.go(Page::Chat("b".into()));
    scene.press("look-of-list");
    scene.press("look-orca");
    scene.keys("escape");
    let fix = "checkout-/w/shop-/w/fix";
    scene.press(fix);
    assert_eq!(scene.desk(|d| d.page.clone()), Page::New);
    assert_eq!(scene.desk(|d| d.kept.folder.clone()), "/w/fix");
    scene.go(Page::Chat("a".into()));
    let at = scene.cx.debug_bounds(fix).unwrap().center();
    scene.cx.simulate_mouse_move(at, None, Modifiers::default());
    scene.cx.run_until_parked();
    scene.press("new-checkout-/w/shop-/w/fix");
    assert_eq!(scene.desk(|d| d.page.clone()), Page::New);
    assert_eq!(scene.desk(|d| d.kept.folder.clone()), "/w/fix");
}

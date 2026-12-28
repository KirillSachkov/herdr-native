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
    scene.asked.take();
    scene.go(Page::New);
    assert!(
        scene
            .asked
            .take()
            .iter()
            .any(|r| matches!(r,Request::Branches{folder} if folder=="/w/shop"))
    );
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
fn a_new_work_tree_arriving_late_leaves_the_selected_chat_in_place(cx: &mut TestAppContext) {
    let mut scene = choose(cx);
    scene.press("row-a");
    scene.write("answer here");
    let mut new = row("b", 2, Status::Working);
    new.folder = "/w/totals".into();
    scene.rows(vec![new], &[]);
    scene.hear(vec![Word::News(News::Printed {
        result: Ok("b".into()),
    })]);
    scene.frame(300);
    assert_eq!(scene.desk(|d| d.page.clone()), Page::Chat("a".into()));
    assert_eq!(scene.field(), "answer here");
    assert!(scene.sees("row-b"));
    scene.keys("cmd-n");
    assert_eq!(scene.field(), "and tomorrow");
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
    // The chosen base is main. Staying now returns to the main checkout.
    assert_eq!(scene.desk(|d| d.kept.folder.clone()), folder);
    scene.press("branch");
    scene.press("line-1");
    assert_eq!(scene.desk(|d| d.kept.folder.clone()), linked);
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

#[gpui::test]
fn the_branch_list_starts_with_the_base_then_checkouts_and_limits_matches(cx: &mut TestAppContext) {
    use desk::menu::{Do, Line};
    let mut scene = Scene::with(cx, Head::default());
    scene.go(Page::New);
    let folder = scene.desk(|d| d.kept.folder.clone());
    let branches = |count| {
        Word::News(News::Branches {
            folder: folder.clone(),
            branches: (0..count)
                .map(|i| format!("cart-{i}"))
                .chain(["main".into(), "linked".into()])
                .collect(),
            trees: vec![
                Tree {
                    path: folder.clone(),
                    branch: Some("main".into()),
                },
                Tree {
                    path: "/w/linked".into(),
                    branch: Some("linked".into()),
                },
            ],
        })
    };
    let menu = |s: &mut Scene| s.model(|m| m.menu.as_ref().unwrap().lines.clone());
    let line = |name: &str, on| Line::pick(name, on, Do::Base(name.into())).with("git-branch");
    scene.hear(vec![branches(6)]);
    scene.press("branch");
    assert_eq!(menu(&mut scene).find, None);
    scene.keys("escape");
    scene.hear(vec![branches(7)]);
    scene.press("branch");
    assert!(menu(&mut scene).find.is_some());
    scene.keys("escape");
    scene.hear(vec![branches(83)]);
    scene.press("branch");
    let list = menu(&mut scene).all;
    assert_eq!(list.len(), 60);
    assert_eq!(list[0], line("main", true));
    assert_eq!(list[1], line("linked", false).tail("work tree"));
    assert_eq!(list[2], line("cart-0", false));
    scene.write("CART-82");
    assert_eq!(menu(&mut scene).all, [line("cart-82", false)]);
    scene.press("line-0");
    scene.press("branch");
    assert_eq!(menu(&mut scene).all[0], line("cart-82", true));
    scene.keys("escape");
}

#[gpui::test]
fn returning_from_a_new_work_tree_uses_the_checkout_of_the_chosen_branch(cx: &mut TestAppContext) {
    let mut scene = Scene::with(cx, Head::default());
    scene.go(Page::New);
    let folder = scene.desk(|d| d.kept.folder.clone());
    let dir = tempfile::tempdir().unwrap();
    let linked = dir.path().to_string_lossy().to_string();
    scene.hear(vec![Word::News(News::Branches {
        folder: folder.clone(),
        trees: vec![
            Tree {
                path: folder,
                branch: Some("main".into()),
            },
            Tree {
                path: linked.clone(),
                branch: Some("fix".into()),
            },
        ],
        branches: vec![],
    })]);
    scene.press("checkout");
    scene.press("line-1");
    scene.press("branch");
    scene.press("line-1");
    assert!(scene.sees("place: New work tree"));
    scene.press("checkout");
    scene.press("line-0");
    assert!(scene.sees("place: Current work tree"));
    assert_eq!(scene.desk(|d| d.kept.folder.clone()), linked);
    scene.press("checkout");
    scene.press("line-1");
    scene.write("check totals");
    scene.keys("enter");
    assert!(scene.asked().iter().any(
        |r| matches!(r, Request::Kit{command:Kit::New(new),..} if new.from.as_deref()==Some("fix"))
    ));
}

#[gpui::test]
fn the_main_checkout_stays_and_the_linked_one_follows_its_most_urgent_thread(
    cx: &mut TestAppContext,
) {
    use desk::{Line, Mark};
    let linked = |id: &str, status| Row {
        folder: "/w/fix".into(),
        project: "/w/shop".into(),
        checkout: "/w/fix".into(),
        branch: Some("fix".into()),
        ..row(id, 2, status)
    };
    let mut scene = Scene::new(
        cx,
        None,
        vec![
            row("a", 1, Status::Idle),
            linked("b", Status::Working),
            linked("c", Status::Blocked),
        ],
    );
    scene.go(Page::Chat("b".into()));
    scene.press("look-of-list");
    scene.press("look-orca");
    scene.keys("escape");
    let trees = |scene: &mut Scene| {
        scene.desk(|d| {
            let list = d.list();
            list.upper
                .into_iter()
                .chain(list.lower.into_iter().flatten())
                .filter_map(|line| match line {
                    Line::Checkout {
                        main,
                        branch,
                        mark,
                        used,
                        ..
                    } => Some((main, branch, mark, used)),
                    _ => None,
                })
                .collect::<Vec<_>>()
        })
    };
    let fix = "checkout-/w/shop-/w/fix";
    let main = "checkout-/w/shop-/w/shop";
    scene.hear(vec![Word::News(News::Projects(Projects {
        used: vec![("/w/shop".into(), feed::now())],
        ..Default::default()
    }))]);
    assert!(scene.sees(fix) && scene.sees(main));
    assert_eq!(
        trees(&mut scene)[1],
        (false, Some("fix".into()), Some(Mark::Asks), true)
    );
    scene.rows(vec![], &["a", "c"]);
    assert_eq!(
        trees(&mut scene),
        [
            (true, None, None, false),
            (false, Some("fix".into()), Some(Mark::Works), true)
        ]
    );
    scene.rows(
        vec![Row {
            unread: false,
            ..linked("b", Status::Idle)
        }],
        &[],
    );
    assert_eq!(
        trees(&mut scene)[1],
        (false, Some("fix".into()), None, true)
    );
    scene.press(main);
    scene.rows(vec![], &["b"]);
    assert_eq!(trees(&mut scene), [(true, None, None, false)]);
    scene.frame(400);
    assert!(!scene.sees(fix));
    assert!(scene.sees(main));
}

#[gpui::test]
fn refresh_after_one_minute_and_go_home_if_the_selected_checkout_vanished(cx: &mut TestAppContext) {
    let mut scene = Scene::with(cx, Head::default());
    scene.go(Page::New);
    let folder = scene.desk(|d| d.kept.folder.clone());
    let dir = tempfile::tempdir().unwrap();
    let linked = dir.path().to_string_lossy().to_string();
    let reply = || {
        Word::News(News::Branches {
            folder: folder.clone(),
            trees: vec![
                Tree {
                    path: folder.clone(),
                    branch: Some("main".into()),
                },
                Tree {
                    path: linked.clone(),
                    branch: Some("fix".into()),
                },
            ],
            branches: vec![],
        })
    };
    let count = |s: &mut Scene| {
        s.asked
            .take()
            .iter()
            .filter(|r| matches!(r, Request::Branches { .. }))
            .count()
    };
    scene.hear(vec![reply()]);
    count(&mut scene);
    scene.pass(59_999);
    scene.press("branch");
    assert_eq!(count(&mut scene), 0);
    scene.keys("escape");
    scene.pass(1);
    scene.press("branch");
    assert_eq!(count(&mut scene), 1);
    scene.hear(vec![reply()]);
    scene.press("line-1");
    assert!(scene.sees("place: Current work tree"));
    drop(dir);
    scene.press("checkout");
    assert_eq!(scene.desk(|d| d.kept.folder.clone()), folder);
    assert_eq!(count(&mut scene), 1);
    scene.hear(vec![reply()]);
    scene.keys("escape");
    assert!(scene.sees("place: Current checkout"));
}

#[gpui::test]
fn losing_the_link_returns_the_work_tree_draft_before_reconnect(cx: &mut TestAppContext) {
    let mut scene = choose(cx);
    scene.asked();
    scene.hear(vec![Word::Away("offline".into())]);
    assert_eq!(scene.field(), "Check totals\n\nand tomorrow");
    assert!(scene.sees("notice: Connection lost. Check the list before sending again."));
    scene.keys("enter");
    scene.hear(vec![
        Word::Away("still offline".into()),
        Word::Here,
        Word::News(News::Printed {
            result: Ok("b".into()),
        }),
    ]);
    assert_eq!(scene.desk(|d| d.page.clone()), Page::New);
    assert_eq!(scene.field(), "Check totals\n\nand tomorrow");
    assert!(
        !scene
            .asked()
            .iter()
            .any(|r| matches!(r, Request::Kit { .. }))
    );
}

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

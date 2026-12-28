//! Steps and late updates under a pointer in the same window.
use super::*;

fn working(cx: &mut TestAppContext, items: Vec<Item>) -> Scene {
    let mut scene = Scene::new(cx, Path::new("/w/shop"), items);
    scene.head(Head {
        status: Status::Working,
        ..Default::default()
    });
    scene
}

#[gpui::test]
fn the_two_latest_actions_move_under_a_group_the_reader_can_open(cx: &mut TestAppContext) {
    let call = |n| {
        item(
            &format!("cmd-{n}"),
            Body::Step(step(run(&format!("test {n}")), StepState::Done)),
        )
    };
    let mut items = vec![said("u", "check")];
    items.extend((1..=4).map(call));
    let mut scene = working(cx, items);
    assert!(scene.sees("line: test 1") && scene.sees("line: test 4"));
    for n in 5..=7 {
        scene.hear(Update {
            items: vec![(n, call(n))],
            ..Default::default()
        });
        assert!(scene.sees(&format!("line: {n} commands")));
        for i in 1..=n {
            assert_eq!(
                scene.sees(&format!("line: test {i}")),
                i + 2 > n,
                "step {i} of {n}"
            );
        }
    }
    scene.click("line: 7 commands");
    scene.click("line: test 1");
    assert!(scene.sees("says: No output"));
    scene.click("line: 7 commands");
    assert!(!scene.sees("line: test 1") && scene.sees("line: test 7"));
}

#[gpui::test]
fn the_command_stays_open_for_the_last_result_after_its_clock_stops(cx: &mut TestAppContext) {
    let task = |state: StepState, output: &str| {
        let mut call = step(
            Act::Run {
                command: "shop test".into(),
                about: "Check cart".into(),
            },
            state,
        );
        call.out = output.into();
        item("c", Body::Step(call))
    };
    let mut scene = working(
        cx,
        vec![said("u", "run"), task(StepState::Runs, "First\nSecond\n")],
    );
    assert!(scene.sees("news: Second"));
    scene.click("line: Check cart");
    assert!(scene.sees("step-output"));
    scene.tell(task(StepState::Done, ""));
    assert!(!scene.sees("news: Second") && !scene.sees("step-output"));
    scene.tell(task(StepState::Done, "cart passed"));
    assert!(scene.sees("step-output") && scene.sees("line: Check cart"));
    scene.click("line: Check cart");
    assert!(!scene.sees("step-output"));
    scene.tell(task(StepState::Stopped, ""));
    assert!(scene.sees("tail: stopped"));
}

#[gpui::test]
fn a_question_explains_each_choice_and_a_plan_omits_the_acknowledgement(cx: &mut TestAppContext) {
    let mut ask = step(
        Act::Ask {
            questions: vec!["Which?".into(), "Size?".into()],
            answers: vec![
                ("Size?".into(), "Large".into()),
                ("Which?".into(), "Blue".into()),
            ],
        },
        StepState::Done,
    );
    ask.out = "the raw response".into();
    let mut plan = step(Act::plan("# Send\n\nCheck **cart**"), StepState::Done);
    plan.out = "accepted".into();
    let mut scene = working(
        cx,
        vec![
            said("u", "plan"),
            item("q", Body::Step(ask)),
            item("p", Body::Step(plan)),
        ],
    );
    assert!(scene.sees("plan-detail") && !scene.sees("step-output"));
    scene.click("line: Questions: 2");
    assert!(scene.sees("answers: Which?\n→ Blue\n\nSize?\n→ Large"));
    assert!(!scene.sees("step-output"));
    scene.click("line: Plan");
    assert!(!scene.sees("plan-detail"));
}

#[gpui::test]
fn a_change_has_one_heading_per_file_and_only_shows_extra_output_for_errors(
    cx: &mut TestAppContext,
) {
    let change = |state| {
        let mut call = step(Act::Write { path: "a".into() }, state);
        call.edits = vec![Edit::of("a", "", "one"), Edit::of("b", "old", "new")];
        call.out = "details".into();
        item("c", Body::Step(call))
    };
    let mut scene = working(cx, vec![said("u", "update"), change(StepState::Done)]);
    let row = "line: Edited files: 2";
    assert!(scene.sees("tail: +2") && scene.sees("tail: −1"));
    scene.click(row);
    for path in ["a", "b"] {
        assert!(scene.sees(&format!("edit-file: {path}")));
    }
    assert!(!scene.sees("step-output"));
    scene.tell(change(StepState::Failed));
    assert!(scene.sees("step-output") && scene.sees("tail: failed"));
    scene.click("open-file");
    assert!(
        matches!(&scene.heard.take()[..],[FeedEvent::Open(place)] if place.path.ends_with("/a")||place.path=="a")
    );
}

#[gpui::test]
fn a_folded_image_and_the_eighth_picture_of_a_tool_can_be_opened(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let paths: Vec<_> = (0..8)
        .map(|i| {
            let path = dir.path().join(format!("{i}.png"));
            image::RgbaImage::from_pixel(32, 32, image::Rgba([0, 60, 90 + i, 255]))
                .save(&path)
                .unwrap();
            path.to_string_lossy().to_string()
        })
        .collect();
    let mut made = step(
        Act::Picture {
            prompt: String::new(),
        },
        StepState::Done,
    );
    made.pictures = paths[..1].to_vec();
    let mut scene = Scene::new(
        cx,
        dir.path(),
        vec![
            said("u", "draw"),
            item("p", Body::Step(made)),
            over(text("a", "done")),
        ],
    );
    assert!(!scene.sees("line: Picture"));
    scene.click("shot-0");
    assert!(scene.sees("large-picture"));
    scene.click("large-close");
    let mut tool = step(
        Act::Other {
            name: "shop · sample".into(),
            input: String::new(),
        },
        StepState::Done,
    );
    tool.pictures = paths;
    scene.tell(item("p", Body::Step(tool)));
    scene.click("worked: Worked for 2m 5s");
    scene.click("line: shop · sample");
    assert!(!scene.sees("says: No output"));
    assert!(!scene.sees("step-frame"));
    scene.click("shot-7");
    assert!(scene.sees("picture: 8 of 8"));
    scene.click("large-left");
    assert!(scene.sees("picture: 7 of 8"));
}

#[gpui::test]
fn narrow_code_wraps_without_changing_the_tabs_or_wide_letters_on_copy(cx: &mut TestAppContext) {
    let source = "\tlet price = shop.price() + total + extra + expenses + delivery + shipping;\nlet 漢 = 1;\nlet цена = 2;";
    let answer = text("a", &format!("```rust\n{source}\n```"));
    let mut scene = Scene::new(cx, Path::new("/w/shop"), vec![answer]);
    let height = |s: &Scene| {
        s.feed.read_with(&s.cx, |f, _| {
            f.list().bounds_for_item(0).unwrap().size.height
        })
    };
    let before = height(&scene);
    scene.cx.simulate_resize(gpui::size(px(390.), px(600.)));
    scene.rest();
    assert!(height(&scene) > before);
    scene.click("copy-a-code-8");
    assert_eq!(scene.copied(), source);
}

#[gpui::test]
fn more_work_after_a_finished_answer_has_its_own_footer(cx: &mut TestAppContext) {
    let acted = |id: &str| item(id, Body::Step(step(run(id), StepState::Done)));
    let mut scene = Scene::new(
        cx,
        Path::new("/w/shop"),
        vec![said("u", "check"), acted("check"), over(text("a", "One."))],
    );
    assert!(scene.sees("copy-u-answer"));
    scene.hear(Update {
        items: vec![(3, acted("verify"))],
        head: Some(Head {
            status: Status::Working,
            ..Default::default()
        }),
        ..Default::default()
    });
    assert!(scene.sees("copy-u-answer"));
    assert!(scene.sees("line: verify") && !scene.sees("line: check"));
    scene.hear(Update {
        items: vec![(4, over(text("b", "Two.")))],
        head: Some(Head::default()),
        ..Default::default()
    });
    assert!(!scene.sees("line: verify"));
    scene.click("copy-u-answer");
    assert_eq!(scene.copied(), "One.");
    scene.click("copy-verify-answer");
    assert_eq!(scene.copied(), "Two.");
}

#[gpui::test]
fn a_process_that_stops_names_the_agent_and_its_last_words(cx: &mut TestAppContext) {
    let fault = |message: &str| {
        item(
            "exit",
            Body::Error(Problem {
                why: Why::Gone,
                text: message.into(),
            }),
        )
    };
    let mut scene = Scene::new(cx, Path::new("/w/shop"), vec![said("u", "go"), fault("")]);
    assert!(scene.sees("fault: Claude Code has exited"));
    scene.tell(fault("missing command"));
    assert!(scene.sees("fault: Claude Code has exited – missing command"));
    scene.click("again: Try again");
    assert!(matches!(scene.heard.take().as_slice(),[FeedEvent::Again{text,..}] if text=="go"));
}

#[gpui::test]
fn picture_controls_wheel_and_pinch_stay_in_the_selected_image(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let picture = image::RgbaImage::from_pixel(350, 240, image::Rgba([36, 98, 152, 255]));
    for name in ["front.png", "back.png"] {
        picture.save(dir.path().join(name)).unwrap();
    }
    let mut scene = Scene::new(
        cx,
        dir.path(),
        vec![text("a", "![one](front.png) ![two](back.png)")],
    );
    scene.click("shot-0");
    assert!(scene.sees("picture: 100%"));
    scene.click("picture-plus");
    assert!(scene.sees("picture: 125%"));
    scene.click("picture-minus");
    assert!(scene.sees("picture: 100%"));
    let position = scene.cx.debug_bounds("large-picture").unwrap().center();
    scene.cx.simulate_event(gpui::PinchEvent {
        position,
        delta: 0.5,
        ..Default::default()
    });
    scene.rest();
    assert!(scene.sees("picture: 150%"));
    scene.cx.simulate_event(gpui::ScrollEvent {
        position,
        delta: gpui::ScrollDelta::Pixels(point(px(0.), px(90.))),
        modifiers: Modifiers {
            platform: true,
            ..Default::default()
        },
        ..Default::default()
    });
    scene.rest();
    assert!(scene.sees("picture: 247%"));
    scene.click("picture-actual");
    assert!(scene.sees("picture: 100%"));
    scene.click("picture-plus");
    scene.click("large-right");
    assert!(scene.sees("picture: 100%") && scene.sees("picture: 2 of 2"));
    scene.click("large-picture");
    assert!(scene.sees("picture: 200%"));
    scene.click("large-picture");
    assert!(scene.sees("picture: 100%"));
    scene.click("large-close");
    assert!(scene.sees("shot-0") && !scene.sees("zoom-frame"));
}

#[gpui::test]
fn picture_thumbnails_show_tools_only_on_hover_and_copy_keeps_the_gallery_open(
    cx: &mut TestAppContext,
) {
    let dir = tempfile::tempdir().unwrap();
    let make = |file: &str, w, h| {
        let path = dir.path().join(file);
        image::RgbaImage::from_pixel(w, h, image::Rgba([6, 7, 8, 90]))
            .save(&path)
            .unwrap();
        path.to_string_lossy().into_owned()
    };
    let big = make("shop.png", 180, 122);
    let tiny = make("small.png", 79, 41);
    let mut scene = Scene::new(
        cx,
        dir.path(),
        vec![text("a", "![big](shop.png) ![tiny](small.png)")],
    );
    let first = scene.cx.debug_bounds("shot-0").unwrap().center();
    let second = scene.cx.debug_bounds("shot-1").unwrap().center();
    scene
        .cx
        .simulate_mouse_move(second, None, Modifiers::default());
    scene.rest();
    assert!(!scene.sees("shot-copy-1") && !scene.sees("shot-copy-0"));
    scene
        .cx
        .simulate_mouse_move(first, None, Modifiers::default());
    scene.rest();
    scene.click("shot-copy-0");
    assert_eq!(
        scene.heard.take(),
        [FeedEvent::Picture(big.clone(), feed::PictureAction::Copy)]
    );
    assert!(!scene.sees("picture"));
    scene.click("shot-download-0");
    assert_eq!(
        scene.heard.take(),
        [FeedEvent::Picture(
            big.clone(),
            feed::PictureAction::Download
        )]
    );
    scene
        .cx
        .simulate_mouse_down(second, gpui::MouseButton::Right, Modifiers::default());
    scene
        .cx
        .simulate_mouse_up(second, gpui::MouseButton::Right, Modifiers::default());
    scene.rest();
    assert!(
        matches!(&scene.heard.take()[..],[FeedEvent::LinkMenu(_,feed::places::Leads::File(p),None)] if p.path==tiny)
    );
    scene.click("shot-0");
    scene.cx.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-c"
    } else {
        "ctrl-c"
    });
    scene.rest();
    assert_eq!(
        scene.heard.take(),
        [FeedEvent::Picture(big, feed::PictureAction::Copy)]
    );
    scene.click("large-right");
    scene.click("large-copy");
    assert_eq!(
        scene.heard.take(),
        [FeedEvent::Picture(tiny.clone(), feed::PictureAction::Copy)]
    );
    scene.click("large-download");
    assert_eq!(
        scene.heard.take(),
        [FeedEvent::Picture(
            tiny.clone(),
            feed::PictureAction::Download
        )]
    );
    scene.click("large-more");
    assert!(
        matches!(&scene.heard.take()[..],[FeedEvent::Picture(p,feed::PictureAction::Menu(_))] if p==&tiny)
    );
    assert!(scene.sees("picture: 2 of 2"));
}

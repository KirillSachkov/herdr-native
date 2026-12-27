//! The search in the conversation on the screen.

use super::*;

fn item(n: usize, body: Body) -> Item {
    Item {
        id: format!("i{n}"),
        at: 1,
        end: None,
        over: false,
        body,
    }
}

fn said(n: usize, text: &str) -> Item {
    let said = Said {
        transition: None,
        text: text.into(),
        files: vec![],
        mid: false,
        reached: Reached::Taken,
        turn: None,
    };
    item(n, Body::User(said))
}

/// A turn of three: a message, a command with this output, a long answer.
fn turn(n: usize, out: &str, last: &str) -> [Item; 3] {
    let mut step = Step::new(Act::Run {
        command: "npm test".into(),
        about: String::new(),
    });
    (step.state, step.out) = (StepState::Done, out.into());
    let text = format!("{}{last}", "A paragraph of the answer.\n\n".repeat(30));
    [
        said(n, "go on"),
        item(n + 1, Body::Step(step)),
        item(n + 2, Body::Text { text }),
    ]
}

/// Items 30 to 59 are here, the ones before are asked for.
fn scene(cx: &mut TestAppContext) -> Scene {
    let mut scene = Scene::new(cx, None, vec![row("a", 1, Status::Idle)]);
    scene.go(Page::Chat("a".into()));
    let items = (10..20).flat_map(|n| turn(n * 3, "twelve Passed", "The end."));
    scene.hear(vec![Word::News(News::Chat {
        chat: "a".into(),
        start: 30,
        items: items.collect(),
        head: Box::default(),
    })]);
    scene.asked();
    scene
}

impl Scene {
    fn seek(&mut self, words: &str) {
        self.keys("cmd-f");
        self.write(words);
        self.cx.executor().advance_clock(Duration::from_millis(150));
        self.cx.run_until_parked();
        let mut asked = self.asked();
        asked.retain(|r| !matches!(r, Request::Changes { .. }));
        let look = Request::Look {
            chat: "a".into(),
            words: words.into(),
        };
        assert_eq!(asked, [look]);
    }

    fn found(&mut self, words: &str, places: &[usize]) {
        self.hear(vec![Word::News(News::Looked {
            chat: "a".into(),
            words: words.into(),
            places: places.into(),
        })]);
    }

    /// What stands at the top: its place and its part.
    fn top(&self) -> (usize, String) {
        self.shell.read_with(&self.cx, |s, cx| {
            let feed = s.model.read(cx).here().unwrap().feed.read(cx);
            let row = feed
                .list_row(feed.list().logical_scroll_top().item_ix)
                .expect("a content row");
            let words = match row.part {
                feed::Part::Words { piece, .. } => {
                    feed.rows().words(row.place).unwrap().text(piece).to_owned()
                }
                feed::Part::Detail { task: None } => "Detail".into(),
                part => panic!("unexpected part at the top: {part:?}"),
            };
            (row.place, words)
        })
    }
}

#[gpui::test]
fn what_is_found_is_unfolded_and_brought_to_the_top(cx: &mut TestAppContext) {
    let mut scene = scene(cx);
    scene.seek("passed");
    // The newest first, out of the folded steps of its turn.
    scene.found("passed", &[31, 34, 55]);
    assert_eq!(scene.top(), (55, "Detail".into()));
    for (key, place) in [
        ("enter", 34),
        ("up", 31),
        ("enter", 55),
        ("down", 31),
        ("shift-enter", 34),
    ] {
        scene.keys(key);
        assert_eq!(scene.top(), (place, "Detail".into()), "{key}");
    }
    // Deep in a long answer it is the very paragraph.
    scene.keys("escape");
    scene.seek("the end");
    scene.found("the end", &[32]);
    assert_eq!(scene.top(), (32, "The end.".into()));
    assert_eq!(scene.asked(), []);
}

#[gpui::test]
fn earlier_items_come_for_what_is_found_in_them(cx: &mut TestAppContext) {
    let mut scene = scene(cx);
    scene.seek("Needle");
    // An answer to other words is late and no longer wanted.
    scene.found("Need", &[40]);
    scene.found("Needle", &[5]);
    let older = Request::Older {
        chat: "a".into(),
        before: 30,
        count: 45,
    };
    assert_eq!(scene.asked(), [older]);
    let items = (0..10).flat_map(|n| turn(n * 3, "ok", if n == 1 { "A needle." } else { "." }));
    scene.hear(vec![Word::News(News::Older {
        chat: "a".into(),
        start: 0,
        items: items.collect(),
    })]);
    assert_eq!(scene.top(), (5, "A needle.".into()));
}

#[gpui::test]
fn the_search_ends_with_escape_and_with_another_thread(cx: &mut TestAppContext) {
    let mut scene = scene(cx);
    scene.seek("x");
    scene.found("x", &[]);
    assert!(scene.sees("seek"));
    scene.keys("escape");
    assert!(!scene.sees("seek"));
    // The keyboard is in the field again.
    scene.write("hi");
    assert_eq!(scene.field(), "hi");
    scene.keys("cmd-f");
    assert!(scene.sees("seek"));
    scene.go(Page::New);
    assert!(!scene.sees("seek"));
}

/// The field has the keyboard all the while.
#[gpui::test]
fn selected_words_of_the_conversation_are_copied(cx: &mut TestAppContext) {
    let mut scene = scene(cx);
    scene.write("mine");
    let feed = scene.model(|m| m.here().unwrap().feed.clone());
    let bounds = feed.read_with(&scene.cx, |f, _| {
        let last = |n: &usize| {
            f.list_row(*n)
                .is_some_and(|row| matches!(row.part, feed::Part::Words { .. }))
        };
        let row = (0..f.list().item_count()).rev().find(last).unwrap();
        f.list().bounds_for_item(row).unwrap()
    });
    let y = bounds.top() + gpui::px(16.);
    let side = (bounds.size.width - gpui::px(feed::WIDTH)).max(gpui::px(0.)) / 2.;
    // Start in the gutter with a draft focused. Copy belongs to the feed.
    let from = bounds.left() + side + gpui::px(8.);
    let to = from + gpui::px(300.);
    let (left, none) = (gpui::MouseButton::Left, Modifiers::default());
    scene
        .cx
        .simulate_mouse_down(gpui::point(from, y), left, none);
    scene.cx.simulate_mouse_move(gpui::point(to, y), left, none);
    scene.cx.simulate_mouse_up(gpui::point(to, y), left, none);
    scene.cx.run_until_parked();
    scene.keys("cmd-c");
    let copied = scene.cx.read_from_clipboard().and_then(|c| c.text());
    assert_eq!(copied.as_deref(), Some("The end."));
    let right = gpui::MouseButton::Right;
    let at = gpui::point(from + gpui::px(10.), y);
    scene.cx.simulate_mouse_down(at, right, none);
    scene.cx.simulate_mouse_up(at, right, none);
    scene.cx.run_until_parked();
    scene
        .cx
        .write_to_clipboard(gpui::ClipboardItem::new_string("cleared".into()));
    scene.press("line-0");
    assert_eq!(
        scene
            .cx
            .read_from_clipboard()
            .and_then(|c| c.text())
            .as_deref(),
        Some("The end.")
    );
    scene.write("!");
    assert_eq!(scene.field(), "mine!");
}

pub(super) fn turns(from: usize, to: usize) -> Vec<Item> {
    (from..to)
        .flat_map(|n| {
            let prompt = said(2 * n, &format!("Order {n}"));
            let mut answer = item(
                2 * n + 1,
                Body::Text {
                    text: format!("Delivery day {n}."),
                },
            );
            answer.over = true;
            [prompt, answer]
        })
        .collect()
}

pub(super) fn history(cx: &mut TestAppContext, from: usize, to: usize) -> Scene {
    let mut scene = Scene::three(cx);
    scene.hear(vec![Word::News(News::Chat {
        chat: "a".into(),
        start: from * 2,
        items: turns(from, to),
        head: Box::default(),
    })]);
    scene.frame(500);
    scene.asked();
    scene
}

fn first(scene: &Scene) -> usize {
    scene.shell.read_with(&scene.cx, |s, cx| {
        let feed = s.model.read(cx).here().unwrap().feed.read(cx);
        feed.list_row(0).or_else(|| feed.list_row(1)).unwrap().place
    })
}

fn beginning(scene: &mut Scene) {
    for _ in 0..4 {
        scene.cx.simulate_event(gpui::ScrollEvent {
            position: gpui::point(gpui::px(530.), gpui::px(250.)),
            delta: gpui::ScrollDelta::Pixels(gpui::point(gpui::px(0.), gpui::px(3500.))),
            ..Default::default()
        });
        scene.frame(40);
    }
    assert!(scene.sees("show-earlier"));
}

#[gpui::test]
fn returning_shows_ten_turns_and_the_button_preserves_the_first_message(cx: &mut TestAppContext) {
    let mut scene = history(cx, 0, 31);
    assert_eq!(first(&scene), 42);
    assert!(scene.sees("said-i60"));
    beginning(&mut scene);
    assert!(scene.sees("to-end"));
    let y = |s: &mut Scene| {
        s.cx.debug_bounds("said-i42")
            .expect("visible first prompt")
            .top()
    };
    let was = y(&mut scene);
    scene.press("show-earlier");
    scene.frame(140);
    assert_eq!(first(&scene), 22);
    assert!((y(&mut scene) - was).abs() < gpui::px(1.));
    assert!(
        !scene
            .asked()
            .iter()
            .any(|r| matches!(r, Request::Older { .. }))
    );
    beginning(&mut scene);
    let id = scene.model(|m| m.here().unwrap().feed.entity_id());
    scene.press("row-b");
    scene.tell("b", Head::default());
    scene.press("row-a");
    scene.frame(230);
    assert_eq!(id, scene.model(|m| m.here().unwrap().feed.entity_id()));
    assert_eq!(first(&scene), 42);
    assert!(!scene.sees("to-end") && scene.sees("said-i60"));
    scene.write("reply");
    assert_eq!(scene.field(), "reply");
}

#[gpui::test]
fn an_earlier_page_asks_for_two_hundred_items_once_and_reveals_ten_turns(cx: &mut TestAppContext) {
    let mut scene = history(cx, 100, 110);
    scene.adapter(true);
    beginning(&mut scene);
    let y = |s: &mut Scene| s.cx.debug_bounds("said-i200").unwrap().top();
    let before = y(&mut scene);
    scene.control("Show earlier · 200");
    scene.press("show-earlier");
    scene.press("show-earlier");
    let requests: Vec<_> = scene
        .asked()
        .into_iter()
        .filter(|r| matches!(r, Request::Older { .. }))
        .collect();
    assert_eq!(
        requests,
        [Request::Older {
            chat: "a".into(),
            before: 200,
            count: 200
        }]
    );
    scene.hear(vec![Word::News(News::Older {
        chat: "a".into(),
        start: 0,
        items: turns(0, 100),
    })]);
    scene.frame(180);
    assert_eq!(first(&scene), 180);
    assert!((y(&mut scene) - before).abs() < gpui::px(1.));
    beginning(&mut scene);
    scene.control("Show earlier · 180");
    scene.press("to-end");
    scene.frame(200);
    assert_eq!(first(&scene), 200);
    assert!(scene.sees("said-i218"));
}

#[gpui::test]
fn updates_before_the_first_visible_turn_keep_the_page_bounded(cx: &mut TestAppContext) {
    let mut scene = history(cx, 0, 31);
    assert_eq!(first(&scene), 42);
    let mut early = turns(0, 1).pop().unwrap();
    early.body = Body::Text {
        text: "The day has changed.".into(),
    };
    let update = |update| {
        Word::News(News::Update {
            chat: "a".into(),
            update: Box::new(update),
        })
    };
    scene.hear(vec![update(Update {
        items: vec![(1, early)],
        ..Default::default()
    })]);
    scene.frame(120);
    assert_eq!(first(&scene), 42);
    assert!(scene.sees("said-i60"));
    scene.hear(vec![update(Update {
        cut: Some(24),
        ..Default::default()
    })]);
    scene.frame(200);
    assert_eq!(first(&scene), 4);
    assert!(scene.sees("said-i22"));
    scene.hear(vec![update(Update {
        cut: Some(0),
        ..Default::default()
    })]);
    scene.frame(120);
    assert!(scene.sees("blank: Write the first message"));
}

#[gpui::test]
fn a_search_match_above_the_shown_turns_is_revealed_from_memory(cx: &mut TestAppContext) {
    let mut scene = history(cx, 0, 22);
    scene.seek("Delivery day 3.");
    scene.found("Delivery day 3.", &[7]);
    scene.frame(150);
    assert_eq!(scene.top(), (7, "Delivery day 3.".to_owned()));
    assert!(
        !scene
            .asked()
            .iter()
            .any(|r| matches!(r, Request::Older { .. }))
    );
    scene.keys("escape");
    scene.press("to-end");
    scene.frame(60);
    assert_eq!(first(&scene), 24);
}

fn file_tail(cx: &mut TestAppContext, from: usize) -> Scene {
    let mut scene = Scene::three(cx);
    scene.hear(vec![Word::News(News::Chat {
        chat: "a".into(),
        start: 0,
        items: turns(from, 110),
        head: Box::new(Head {
            earlier: true,
            ..Head::default()
        }),
    })]);
    scene.frame(500);
    scene.asked();
    scene
}

fn counted() -> Word {
    Word::News(News::Counted {
        chat: "a".into(),
        added: 200,
    })
}

fn beginning_of_file() -> Word {
    Word::News(News::Older {
        chat: "a".into(),
        start: 0,
        items: turns(0, 100),
    })
}

#[gpui::test]
fn counting_the_file_preserves_the_visible_page_and_its_position(cx: &mut TestAppContext) {
    let mut scene = file_tail(cx, 100);
    scene.adapter(true);
    beginning(&mut scene);
    scene.control("Show earlier · 1");
    let y = |s: &mut Scene| s.cx.debug_bounds("said-i200").unwrap().top();
    let before = y(&mut scene);
    scene.press("show-earlier");
    assert_eq!(
        scene.asked(),
        [Request::Older {
            chat: "a".into(),
            before: 0,
            count: 200
        }]
    );
    scene.hear(vec![counted()]);
    scene.frame(160);
    scene.control("Show earlier · 200");
    assert_eq!(first(&scene), 200);
    assert!((y(&mut scene) - before).abs() < gpui::px(1.));
    scene.hear(vec![beginning_of_file()]);
    scene.frame(160);
    assert_eq!(first(&scene), 180);
    assert!((y(&mut scene) - before).abs() < gpui::px(1.));
    beginning(&mut scene);
    scene.control("Show earlier · 180");
}

#[gpui::test]
fn a_search_in_the_file_uses_places_from_its_real_beginning(cx: &mut TestAppContext) {
    let mut scene = file_tail(cx, 100);
    scene.seek("Delivery day 3.");
    scene.hear(vec![counted()]);
    scene.found("Delivery day 3.", &[7]);
    assert_eq!(
        scene.asked(),
        [Request::Older {
            chat: "a".into(),
            before: 200,
            count: 213
        }]
    );
    scene.hear(vec![beginning_of_file()]);
    scene.frame(150);
    assert_eq!(scene.top(), (7, "Delivery day 3.".to_owned()));
    scene.keys("escape");
    scene.press("to-end");
    scene.frame(160);
    assert_eq!(first(&scene), 200);
    assert!(scene.sees("said-i218"));
}

#[gpui::test]
fn counting_after_a_switch_only_moves_the_original_thread(cx: &mut TestAppContext) {
    let mut scene = file_tail(cx, 100);
    beginning(&mut scene);
    scene.press("show-earlier");
    scene.press("row-b");
    scene.tell("b", Head::default());
    scene.write("new order");
    scene.hear(vec![counted(), beginning_of_file()]);
    scene.frame(150);
    assert_eq!(scene.field(), "new order");
    assert!(!scene.sees("show-earlier"));
    scene.press("row-a");
    scene.frame(230);
    assert_eq!(first(&scene), 200);
    assert!(scene.sees("said-i218"));
}

#[gpui::test]
fn even_an_empty_tail_can_ask_for_the_preceding_record(cx: &mut TestAppContext) {
    let mut scene = file_tail(cx, 110);
    scene.press("show-earlier");
    assert_eq!(
        scene.asked(),
        [Request::Older {
            chat: "a".into(),
            before: 0,
            count: 200
        }]
    );
    scene.hear(vec![counted(), beginning_of_file()]);
    scene.frame(160);
    assert_eq!(first(&scene), 180);
}

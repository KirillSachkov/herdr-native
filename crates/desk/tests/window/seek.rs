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
            let row = feed.rows().get(feed.list().logical_scroll_top().item_ix);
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
        let last = |n: &usize| matches!(f.rows().get(*n).part, feed::Part::Words { .. });
        let row = (0..f.rows().len()).rev().find(last).unwrap();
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

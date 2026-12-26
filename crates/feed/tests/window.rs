//! The feed as the person meets it, in a window without a screen.

use feed::look::Look;
use feed::{Feed, FeedEvent, Rows};
use gpui::prelude::*;
use gpui::{Context, Entity, Modifiers, TestAppContext, VisualTestContext, Window, div, point, px};
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use talk::*;

struct Root(Entity<Feed>);

impl Render for Root {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .child(gpui_base::TextSelectionLayer)
            .child(self.0.clone())
    }
}

struct Scene {
    cx: VisualTestContext,
    feed: Entity<Feed>,
    heard: Rc<RefCell<Vec<FeedEvent>>>,
}

fn item(id: &str, body: Body) -> Item {
    Item {
        id: id.into(),
        at: 1_798_000_000_000,
        end: None,
        over: false,
        body,
    }
}

fn text(id: &str, text: &str) -> Item {
    item(id, Body::Text { text: text.into() })
}

impl Scene {
    fn new(cx: &mut TestAppContext, folder: &Path, items: Vec<Item>) -> Self {
        cx.update(|cx| {
            gpui_base::init(cx);
            feed::keys(cx);
            Look::light().install(cx);
        });
        let folder = folder.to_str().unwrap().to_owned();
        let head = Head::default();
        let window = cx.add_window(|_, cx| {
            let rows = Rows::new(0, items, &head);
            Root(cx.new(|cx| Feed::new(rows, head, &folder, "Claude Code", cx)))
        });
        let root = window.root(cx).unwrap();
        let feed = root.read_with(cx, |r, _| r.0.clone());
        let heard = Rc::new(RefCell::new(vec![]));
        let to = heard.clone();
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        cx.update(|_, cx| {
            let told = move |_: Entity<Feed>, event: &FeedEvent, _: &mut gpui::App| {
                to.borrow_mut().push(event.clone());
            };
            cx.subscribe(&feed, told).detach();
        });
        let mut scene = Self { cx, feed, heard };
        scene.rest();
        scene
    }

    /// What one frame asked for is there in the next.
    fn rest(&mut self) {
        for _ in 0..3 {
            self.cx.run_until_parked();
            self.cx.update(|window, cx| window.draw(cx).clear(cx));
        }
        self.cx.run_until_parked();
    }

    /// Presses so far from the corner of a row's words.
    fn press(&mut self, row: usize, right: f32, down: f32) {
        let at = self.at(row, right, down);
        self.cx.simulate_click(at, Modifiers::default());
        self.rest();
    }

    fn at(&mut self, row: usize, right: f32, down: f32) -> gpui::Point<gpui::Pixels> {
        let feed = &self.feed;
        let bounds = feed.read_with(&self.cx, |f, _| f.list().bounds_for_item(row));
        let bounds = bounds.expect("the row is on the screen");
        let column = bounds.size.width.min(px(feed::WIDTH));
        let left = bounds.left() + (bounds.size.width - column) / 2. + px(16.);
        point(left + px(right), bounds.top() + px(down))
    }
}

#[gpui::test]
fn a_path_in_an_answer_opens_the_file_at_its_line(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("cart.js"), "").unwrap();
    let answer = [
        text("a", "`cart.js:12` is done"),
        text("b", "`none.js:12` is not here"),
        text("c", "[Cart](cart.js#L7-L9) and more"),
        text("d", "[Run](javascript:alert) is no link"),
        text("e", "[Site](www.site.org) too"),
    ];
    let mut scene = Scene::new(cx, folder.path(), answer.into());
    for row in 0..5 {
        scene.press(row, 12., 16.);
    }
    let path = folder.path().join("cart.js").to_str().unwrap().to_owned();
    assert_eq!(
        scene.heard.take(),
        [
            FeedEvent::Open(path.clone(), Some((12, 12))),
            FeedEvent::Open(path, Some((7, 9))),
            FeedEvent::Link("https://www.site.org".into()),
        ]
    );
}

#[gpui::test]
fn a_step_that_read_a_file_opens_it(cx: &mut TestAppContext) {
    let path = "/w/shop/cart.js".to_owned();
    let mut step = Step::new(Act::Read { path: path.clone() });
    step.state = StepState::Done;
    let items = vec![item("a", Body::Step(step))];
    let mut scene = Scene::new(cx, Path::new("/w/shop"), items);
    let rows = |scene: &Scene| scene.feed.read_with(&scene.cx, |f, _| f.rows().len());
    let before = rows(&scene);
    scene.press(0, 30., 12.);
    assert_eq!(scene.heard.take(), [FeedEvent::Open(path, None)]);
    assert_eq!(rows(&scene), before);
}

#[gpui::test]
fn a_picture_is_shown_large_and_paged_through(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    for name in ["a.png", "b.png"] {
        let picture = image::RgbaImage::from_pixel(400, 300, image::Rgba([9, 9, 9, 255]));
        picture.save(folder.path().join(name)).unwrap();
    }
    let answer = text("a", "Before:\n![one](a.png) ![two](b.png)");
    let mut scene = Scene::new(cx, folder.path(), vec![answer]);
    let shown = |scene: &Scene| {
        scene.feed.read_with(&scene.cx, |f, _| {
            let shown = f.enlarged()?;
            Some(shown.0.rsplit('/').next()?.to_owned())
        })
    };
    let is = |name: &str| Some(name.to_owned());
    scene.press(0, 40., 80.);
    assert_eq!(shown(&scene), is("a.png"));
    // It does not go around at the ends.
    for (key, name) in [("left", "a.png"), ("right", "b.png"), ("right", "b.png")] {
        scene.cx.simulate_keystrokes(key);
        scene.rest();
        assert_eq!(shown(&scene), is(name), "{key}");
    }
    scene.cx.simulate_keystrokes("escape");
    scene.rest();
    assert_eq!(shown(&scene), None);
    // A press beside it closes it too.
    scene.press(0, 40., 80.);
    assert_eq!(shown(&scene), is("a.png"));
    scene.press(0, 2., 400.);
    assert_eq!((shown(&scene), scene.heard.take()), (None, vec![]));
}

#[gpui::test]
fn words_are_selected_over_paragraphs(cx: &mut TestAppContext) {
    let answer = vec![text("a", "One two.\n\nThree four.\n\nFive six.")];
    let mut scene = Scene::new(cx, Path::new("/w/shop"), answer);
    let (from, to) = (scene.at(0, 0., 16.), scene.at(2, 300., 16.));
    let (button, none) = (gpui::MouseButton::Left, Modifiers::default());
    scene.cx.simulate_mouse_down(from, button, none);
    scene.cx.simulate_mouse_move(to, button, none);
    scene.cx.simulate_mouse_up(to, button, none);
    scene.rest();
    let copy = match cfg!(target_os = "macos") {
        true => "cmd-c",
        false => "ctrl-c",
    };
    scene.cx.simulate_keystrokes(copy);
    let copied = scene.cx.read_from_clipboard().and_then(|c| c.text());
    let copied = copied.unwrap_or_default();
    let words: Vec<_> = copied.split_whitespace().collect();
    assert_eq!(words, ["One", "two.", "Three", "four.", "Five", "six."]);
}

//! Count measurements in the same list that hosts the feed. A 200px
//! viewport holds twenty rows and has a 32-row margin on each side.
use super::*;
use gpui::{ListAlignment, ListState, ScrollDelta, ScrollEvent, list};

struct Sample {
    list: ListState,
    frames: Rc<RefCell<Vec<Vec<usize>>>>,
}
impl Render for Sample {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.frames.borrow_mut().push(vec![]);
        let frames = self.frames.clone();
        list(self.list.clone(), move |index, _, _| {
            frames.borrow_mut().last_mut().unwrap().push(index);
            div().w_full().h(px(10.)).into_any_element()
        })
        .w(px(380.))
        .h(px(200.))
    }
}

fn wheel(cx: &mut VisualTestContext, dy: f32) {
    cx.simulate_event(ScrollEvent {
        position: point(px(120.), px(140.)),
        delta: ScrollDelta::Pixels(point(px(0.), px(dy))),
        ..Default::default()
    });
    rest(cx);
}

fn rest(cx: &mut VisualTestContext) {
    for _ in 0..4 {
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }
}

#[gpui::test]
fn the_margin_refills_in_portions_and_only_near_its_edge(cx: &mut TestAppContext) {
    for from_end in [true, false] {
        let list = ListState::new(1_000, ListAlignment::Top, px(0.)).with_paged_overdraw(
            1.6,
            0.6,
            20,
            std::time::Duration::from_secs(1),
        );
        if from_end {
            list.scroll_to_end();
        }
        let frames = Rc::new(RefCell::new(vec![]));
        let root = cx.add_window(|_, _| Sample {
            list: list.clone(),
            frames: frames.clone(),
        });
        let mut cx = VisualTestContext::from_window(root.into(), cx);
        rest(&mut cx);
        let draws = frames.take();
        let index = |i| if from_end { 999 - i } else { i };
        let direction = if from_end { 1. } else { -1. };
        let visible = |travel| if from_end { 980 - travel } else { travel };
        assert_eq!(list.item_count(), 1_000);
        assert_eq!(list.logical_scroll_top().item_ix, visible(0));
        let start = draws.iter().find(|f| !f.is_empty()).unwrap();
        assert_eq!(*start, (0..40).map(index).collect::<Vec<_>>());
        assert!(draws.iter().flatten().any(|&i| i == index(51)));
        assert!(!draws.iter().flatten().any(|&i| i == index(52)));
        assert_eq!(draws.last().unwrap().len(), 20);
        // 12 rows of the 32 remain, exactly the 0.6 screen reserve.
        wheel(&mut cx, direction * 200.);
        assert_eq!(list.logical_scroll_top().item_ix, visible(20));
        let draws = frames.take();
        assert!(draws.iter().all(|f| f.len() == 20), "{from_end} {draws:?}");
        // One more row triggers the next portion.
        wheel(&mut cx, direction * 10.);
        let draws = frames.take();
        assert_eq!(list.logical_scroll_top().item_ix, visible(21));
        assert_eq!(draws.iter().map(Vec::len).max(), Some(40));
        assert!(draws.iter().flatten().any(|&i| i == index(72)));
        assert!(!draws.iter().flatten().any(|&i| i == index(73)));
        // The measured stretch is still there after leaving and returning.
        let extent = list.max_offset_for_scrollbar().y;
        wheel(&mut cx, -direction * 210.);
        assert_eq!(list.logical_scroll_top().item_ix, visible(0));
        assert_eq!(list.max_offset_for_scrollbar().y, extent);
        assert_eq!(list.item_count(), 1_000);
        assert!(frames.take().iter().all(|f| f.len() == 20));
    }
}

#[gpui::test]
fn a_slow_row_leaves_the_rest_of_the_margin_for_the_next_frame(cx: &mut TestAppContext) {
    let list = ListState::new(1_000, ListAlignment::Top, px(0.)).with_paged_overdraw(
        1.6,
        0.6,
        20,
        std::time::Duration::ZERO,
    );
    let frames = Rc::new(RefCell::new(vec![]));
    let root = cx.add_window(|_, _| Sample {
        list,
        frames: frames.clone(),
    });
    let mut cx = VisualTestContext::from_window(root.into(), cx);
    rest(&mut cx);
    let draws = frames.take();
    assert!(draws.len() >= 4);
    for (n, frame) in draws.iter().filter(|v| !v.is_empty()).take(4).enumerate() {
        assert_eq!(frame.len(), 21);
        assert_eq!(frame[20], 20 + n);
    }
}

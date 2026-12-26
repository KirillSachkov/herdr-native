//! The pages of a PDF one under another. Those near the screen are drawn, away
//! from the window, as sharp as they are seen, and let go of when they are far.

use super::{foot, note};
use crate::changes::over;
use feed::lang::{n as many, t};
use feed::look::Look;
use feed::prints::bare;
use gpui::prelude::*;
use gpui::{Context, RenderImage, Task, Window, div, img, px, size};
use gpui_base::{Scrollbar, VirtualListScrollHandle, v_virtual_list};
use papers::Pages;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

const WIDE: f32 = 1_100.;
const PAD: f32 = 14.;
/// Between two pages.
const GAP: f32 = 12.;
/// A panel that is pulled wider does not draw all pages anew at each point.
const STEP: f32 = 200.;
/// So many pages on each side of those on the screen are ready.
const NEAR: usize = 1;

type Drawn = (u32, Option<Arc<RenderImage>>);

pub struct Leaves {
    pages: Pages,
    width: f32,
    drawn: HashMap<usize, Drawn>,
    wants: Vec<(usize, u32)>,
    scroll: VirtualListScrollHandle,
    _hears: Task<()>,
}

impl Leaves {
    pub fn new(mut pages: Pages, cx: &mut Context<Self>) -> Self {
        let _hears = Self::hear(&mut pages, cx);
        cx.on_release(|leaves, cx| {
            for image in leaves.drawn.drain().filter_map(|(_, d)| d.1) {
                cx.drop_image(image, None);
            }
        })
        .detach();
        Self {
            pages,
            width: 0.,
            drawn: HashMap::new(),
            wants: vec![],
            scroll: VirtualListScrollHandle::new(),
            _hears,
        }
    }

    fn hear(pages: &mut Pages, cx: &mut Context<Self>) -> Task<()> {
        let (tell, told) = async_channel::unbounded();
        pages.start(move |leaf| {
            let image = leaf.dots.map(|dots| bare(leaf.size, dots));
            _ = tell.try_send((leaf.page, (leaf.wide, image)));
        });
        cx.spawn(async move |leaves, cx| {
            while let Ok((page, drawn)) = told.recv().await {
                let took = leaves.update(cx, |leaves, cx| {
                    let old = leaves.drawn.insert(page, drawn);
                    if let Some(image) = old.and_then(|d| d.1) {
                        cx.drop_image(image, None);
                    }
                    cx.notify();
                });
                if took.is_err() {
                    return;
                }
            }
        })
    }

    /// The file has changed. The old pages stand until the new ones are drawn.
    pub fn take(&mut self, mut pages: Pages, cx: &mut Context<Self>) {
        self._hears = Self::hear(&mut pages, cx);
        self.pages = pages;
        self.wants.clear();
        for drawn in self.drawn.values_mut() {
            drawn.0 = 0;
        }
        cx.notify();
    }

    pub fn fit(&mut self, width: f32) {
        self.width = width;
    }

    /// How wide a page is, and in how many dots it is drawn.
    fn wide(&self) -> (f32, u32) {
        let wide = (self.width - PAD * 2.).clamp(40., WIDE);
        (wide, ((wide / STEP).ceil() * STEP * 2.) as u32)
    }

    fn seen(&self, sizes: &[gpui::Size<gpui::Pixels>]) -> Range<usize> {
        let place = self.scroll.base_handle();
        let top = -f32::from(place.offset().y);
        // Before the first frame: a page will be there.
        let bottom = top + f32::from(place.bounds().size.height).max(1.);
        let mut from = 0.;
        let shown = sizes.iter().map(|size| {
            let start = from;
            from += f32::from(size.height);
            from > top && start < bottom
        });
        let shown: Vec<bool> = shown.collect();
        let first = shown.iter().position(|s| *s).unwrap_or(0);
        first..first + shown[first..].iter().take_while(|s| **s).count()
    }

    fn see(&mut self, seen: Range<usize>, cx: &mut Context<Self>) {
        let dots = self.wide().1;
        let last = self.pages.sizes.len();
        let after = seen.end..(seen.end + NEAR).min(last);
        let before = seen.start.saturating_sub(NEAR)..seen.start;
        let near = before.start..after.end;
        let is_new = |n: &usize| self.drawn.get(n).is_none_or(|d| d.0 != dots);
        let wants = seen.chain(after).chain(before).filter(is_new);
        let wants: Vec<_> = wants.map(|n| (n, dots)).collect();
        if wants != self.wants {
            self.wants = wants.clone();
            self.pages.want(wants);
        }
        // A page takes some ten megabytes.
        let far: Vec<_> = self
            .drawn
            .keys()
            .filter(|n| !near.contains(n))
            .copied()
            .collect();
        for page in far {
            if let Some((_, Some(image))) = self.drawn.remove(&page) {
                cx.drop_image(image, None);
            }
        }
    }
}

impl Render for Leaves {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = Look::of(cx);
        let (wide, _) = self.wide();
        let high = |(w, h): &(f32, f32)| (h * wide / w.max(1.)).round();
        let sizes = self.pages.sizes.iter().map(high);
        let sizes = sizes.map(|high| size(px(0.), px(high + GAP)));
        let sizes: Rc<Vec<_>> = Rc::new(sizes.collect());
        let heights = sizes.clone();
        // The list draws its first page on every frame, too, to measure it: what
        // is on the screen is told by the scroll, not by what is asked to be drawn.
        self.see(self.seen(&sizes), cx);
        let list = v_virtual_list(
            cx.entity(),
            "leaves",
            sizes,
            move |leaves: &mut Self, range, _, _| {
                let leaf = |n: usize| {
                    let image = leaves.drawn.get(&n).map(|d| d.1.clone());
                    let page = div()
                        .debug_selector(|| {
                            let is = matches!(image, Some(Some(_)));
                            format!("page-{n}{}", if is { "" } else { "-waits" })
                        })
                        .w(px(wide))
                        .h(heights[n].height - px(GAP))
                        .rounded(px(4.))
                        .border_1()
                        .border_color(look.border)
                        .overflow_hidden()
                        .bg(look.hover)
                        .map(|page| match image {
                            Some(Some(image)) => page.child(img(image).size_full()),
                            Some(None) => page.p(px(PAD)).child(note(
                                t(
                                    "This page could not be drawn",
                                    "Эту страницу не удалось нарисовать",
                                )
                                .into(),
                                look,
                            )),
                            None => page,
                        });
                    div().w_full().flex().justify_center().child(page)
                };
                range.map(leaf).collect::<Vec<_>>()
            },
        );
        let count = many(
            self.pages.sizes.len() as u64,
            ["{} page", "{} pages"],
            ["{} страница", "{} страницы", "{} страниц"],
        );
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .debug_selector(|| "leaves".into())
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(list.track_scroll(&self.scroll).size_full())
                    .child(over(Scrollbar::vertical(&self.scroll))),
            )
            .child(foot(look).child(count))
    }
}

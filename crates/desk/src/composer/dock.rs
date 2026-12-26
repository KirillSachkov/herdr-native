//! The space taken above the field. Measure the contents at their natural
//! height even when the visible part is still growing. Outgoing controls
//! disappear immediately, so that a late press can never reach an old ask.

use feed::look::Look;
use gpui::prelude::*;
use gpui::{AnyElement, Div, Window, div, px};
use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

const MOVE: Duration = Duration::from_millis(190);

#[derive(Clone, Copy)]
struct Height {
    from: f32,
    to: f32,
    width: f32,
    began: Instant,
}

impl Height {
    fn at(self, now: Instant) -> f32 {
        let t = (now.duration_since(self.began).as_secs_f32() / MOVE.as_secs_f32()).min(1.);
        self.to + (self.from - self.to) * (1. - t).powi(3)
    }
}

#[derive(Default)]
struct Slot(Rc<Cell<Option<Height>>>);

impl Slot {
    fn measure(&self, to: f32, width: f32, now: Instant, window: &Window) {
        let mut from = to;
        if let Some(old) = self.0.get() {
            if old.to == to && old.width == width {
                return;
            }
            let shown = old.at(now);
            if shown != to {
                window.request_animation_frame();
            }
            // Follow a dragged divider without starting a new animation
            // for each width. A disappearing slot has no width to measure.
            if width == old.width || old.to == 0. || to == 0. {
                from = shown;
            }
        }
        self.0.set(Some(Height {
            from,
            to,
            width,
            began: now,
        }));
    }

    fn draw(
        &self,
        id: &'static str,
        content: Option<AnyElement>,
        look: Look,
        now: Instant,
        window: &Window,
    ) -> Option<Div> {
        if content.is_none() {
            self.measure(0., 0., now, window);
        }
        let current = self.0.get();
        let height = current.map(|h| h.at(now));
        if content.is_none() && height == Some(0.) {
            return None;
        }
        if current.is_some_and(|h| height != Some(h.to)) {
            window.request_animation_frame();
        }
        let state = Self(self.0.clone());
        let mut outer = div().w_full().flex_none().debug_selector(move || id.into());
        if let Some(h) = height {
            let frame = if id == "dock-card" { 2. } else { 0. };
            outer = outer.h(px(h + frame)).overflow_hidden();
        }
        if id == "dock-card" {
            outer = outer
                .mb(px(height.unwrap_or(8.).min(8.)))
                .border_1()
                .border_color(look.asks.opacity(0.4))
                .rounded(px(16.))
                .bg(look.back)
                .shadow_md();
        }
        if let Some(el) = content {
            outer = outer
                .flex()
                .flex_col()
                .child(div().w_full().flex_none().flex().flex_col().child(el))
                .on_children_prepainted(move |children, w, _| {
                    let size = children[0].size;
                    state.measure(size.height.into(), size.width.into(), now, w);
                });
        } else if id == "dock-tray" {
            outer = outer.child(div().mx(px(10.)).h_full().rounded_t(px(14.)).bg(look.side));
        }
        Some(outer)
    }
}

#[derive(Default)]
pub(super) struct Dock {
    chat: Option<String>,
    slots: [Slot; 5],
}

impl Dock {
    pub(super) fn draw(
        &mut self,
        chat: Option<&str>,
        parts: [Option<AnyElement>; 5],
        look: Look,
        window: &Window,
        cx: &gpui::App,
    ) -> Vec<Div> {
        let now = cx.background_executor().now();
        let active = chat.filter(|_| !cx.reduce_motion());
        if self.chat.as_deref() != active || active.is_none() {
            self.chat = active.map(String::from);
            for slot in &self.slots {
                slot.0.set(None);
            }
        }
        let names = [
            "dock-card",
            "dock-away",
            "dock-next",
            "dock-tray",
            "dock-issue",
        ];
        self.slots
            .iter()
            .zip(names)
            .zip(parts)
            .filter_map(|((slot, id), el)| slot.draw(id, el, look, now, window))
            .collect()
    }
}

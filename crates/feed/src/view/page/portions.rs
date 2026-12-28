//! Progressive display for Markdown files. Keep the whole source in the
//! sheet, so a link near the start can lead straight to its last heading.

use super::*;

const FRAME: usize = 60;
const STEP: usize = 300;

pub(super) struct Portions {
    shown: usize,
    limit: usize,
    scheduled: bool,
}

impl Portions {
    pub fn first() -> Self {
        Self {
            shown: FRAME,
            limit: STEP,
            scheduled: false,
        }
    }

    pub fn blocks(&self, total: usize) -> usize {
        total.min(self.shown)
    }

    fn remaining(&self, total: usize) -> Option<usize> {
        (self.shown == self.limit && self.limit < total).then(|| total - self.limit)
    }

    fn next(&mut self, total: usize) -> bool {
        if self.scheduled || self.shown >= self.limit.min(total) {
            return false;
        }
        self.scheduled = true;
        true
    }

    fn grow(&mut self) {
        self.shown = (self.shown + FRAME).min(self.limit);
        self.scheduled = false;
    }

    pub fn include(&mut self, index: usize) {
        let until = (index + 1).next_multiple_of(FRAME);
        self.shown = self.shown.max(until);
        self.limit = self.limit.max(until.next_multiple_of(STEP));
    }
}

impl Page {
    pub(super) fn length(&self, total: usize) -> usize {
        let Some(p) = &self.portions else {
            return total;
        };
        p.blocks(total) + usize::from(p.remaining(total).is_some())
    }

    pub(in crate::view) fn more(
        &self,
        index: usize,
        total: usize,
        look: Look,
        cx: &Context<Feed>,
    ) -> Option<AnyElement> {
        let p = self.portions.as_ref()?;
        if index != p.shown {
            return None;
        }
        let remaining = p.remaining(total)?;
        let count = tr::SHOW_MORE_OF.with(&STEP.min(remaining).to_string());
        let label = format!("{count} {remaining}");
        let button = div()
            .id("page-more")
            .debug_selector(|| "page-more".into())
            .role(gpui::Role::Button)
            .aria_label(label.clone())
            .cursor_pointer()
            .rounded(px(7.))
            .px(px(9.))
            .py(px(4.))
            .text_size(px(12.))
            .line_height(px(18.))
            .bg(look.raised)
            .text_color(look.muted)
            .hover(|s| s.bg(look.hover).text_color(look.text))
            .child(label)
            .on_click(cx.listener(|feed, _, _, cx| {
                feed.extend_page(|p| {
                    p.limit += STEP;
                    p.grow();
                });
                cx.notify();
            }));
        Some(
            div()
                .flex()
                .pl(px(LANE))
                .py(px(14.))
                .child(button)
                .into_any_element(),
        )
    }
}

impl Feed {
    pub(super) fn extend_page(&mut self, change: impl FnOnce(&mut Portions)) {
        let Some(page) = &mut self.page else { return };
        let total = self.rows.len();
        let before = page.length(total);
        let Some(p) = &mut page.portions else { return };
        let from = p.blocks(total);
        change(p);
        let after = page.length(total);
        if before != from || after != from {
            // The former continuation button is now a paragraph.
            if before != from {
                self.views.changed(from);
            }
            self.list.splice(from..before, after - from);
        }
    }

    pub(in crate::view) fn continue_page(&mut self, window: &mut Window, cx: &Context<Self>) {
        if let Some(p) = self.page.as_mut().and_then(|page| page.portions.as_mut())
            && p.next(self.rows.len())
        {
            cx.on_next_frame(window, |feed, _, cx| {
                feed.extend_page(Portions::grow);
                cx.notify();
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_portion_per_frame_until_the_next_button() {
        let mut p = Portions::first();
        for shown in [60, 120, 180, 240] {
            assert_eq!(p.blocks(628), shown);
            assert!(p.remaining(628).is_none());
            assert!(p.next(628));
            assert!(!p.next(628));
            p.grow();
        }
        assert_eq!(p.remaining(628), Some(328));
        assert!(!p.next(628));
        p.limit += STEP;
        while p.next(628) {
            p.grow()
        }
        assert_eq!(p.remaining(628), Some(28));
        assert_eq!(p.blocks(19), 19);
        assert!(p.remaining(19).is_none());
        assert!(!p.next(19));
    }

    #[test]
    fn a_distant_link_does_not_wait_for_intervening_frames() {
        let mut p = Portions::first();
        assert!(p.next(901));
        p.include(659);
        assert_eq!(p.blocks(901), 660);
        p.grow();
        assert_eq!(p.blocks(901), 720);
        while p.next(901) {
            p.grow()
        }
        assert_eq!(p.remaining(901), Some(1));
        p.include(0);
        assert_eq!(p.blocks(901), 900);
    }
}

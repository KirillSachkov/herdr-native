//! Words that are looked for in the conversation.

use super::*;
use gpui::{ListOffset, StyledText};
use std::ops::Range;

impl Feed {
    /// Marks these words wherever they are in sight. None: no more.
    pub fn seek(&mut self, phrase: Option<Phrase>, cx: &mut Context<Self>) {
        if self.sought != phrase {
            self.sought = phrase;
            cx.notify();
        }
    }

    /// Brings the item of a place that says them to the top, out of whatever
    /// hides it. False: it is before the first one here.
    pub fn show(&mut self, place: usize, cx: &mut Context<Self>) -> bool {
        if place < self.rows.start() {
            return false;
        }
        self.expose(place);
        let Some(phrase) = &self.sought else {
            return true;
        };
        self.rows.reading(true);
        let (changes, row) = self.rows.reveal(place, Some(phrase));
        changes.into_iter().for_each(|change| self.tell(change));
        if let Some(row) = row {
            self.list.scroll_to(ListOffset {
                item_ix: self.history.index(row),
                offset_in_item: px(0.),
            });
        }
        cx.notify();
        true
    }

    /// Brings a step to the top, unfolded with all that hides it. False: it is
    /// not among what was read.
    pub fn show_step(&mut self, id: &str, cx: &mut Context<Self>) -> bool {
        let Some(place) = self.rows.place_of(id) else {
            return false;
        };
        self.expose(place);
        self.list.pause_following_tail();
        self.rows.reading(true);
        let (changes, row) = self.rows.reveal(place, None);
        changes.into_iter().for_each(|change| self.tell(change));
        if let Some(row) = row {
            self.list.scroll_to(ListOffset {
                item_ix: self.history.index(row),
                offset_in_item: px(0.),
            });
        }
        cx.notify();
        true
    }

    /// The marked parts of a text.
    pub(super) fn lit(&self, text: &str, cx: &App) -> Vec<(Range<usize>, Hsla)> {
        let Some(phrase) = &self.sought else {
            return vec![];
        };
        let color = Look::of(cx).asks.opacity(0.35);
        phrase.all(text).map(|range| (range, color)).collect()
    }

    /// A plain text with its marked parts.
    pub(super) fn marked(&self, text: String, look: Look) -> AnyElement {
        let Some(phrase) = self.sought.as_ref().filter(|p| p.is_in(&text)) else {
            return text.into_any_element();
        };
        let style = gpui::HighlightStyle {
            background_color: Some(look.asks.opacity(0.35)),
            ..Default::default()
        };
        let all: Vec<_> = phrase.all(&text).map(|range| (range, style)).collect();
        StyledText::new(text)
            .with_highlights(all)
            .into_any_element()
    }
}

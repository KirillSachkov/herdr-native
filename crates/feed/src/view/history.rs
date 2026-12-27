//! A thread opens on ten turns. A click reveals another ten without
//! discarding measured rows or rebuilding layouts of the turns in view.
use super::*;
use gpui::ListOffset;

const TURNS: usize = 10;
const BUTTON: f32 = 42.;

#[derive(Default)]
pub(super) struct History {
    /// None for documents and a feed without pagination.
    limit: Option<usize>,
    /// Row and absolute item index at the start of the visible turns.
    first: usize,
    before: usize,
}

impl History {
    pub(super) fn paged(&self) -> bool {
        self.limit.is_some()
    }

    pub(super) fn hidden(&self, row: usize) -> bool {
        row < self.first
    }

    pub(super) fn header(&self) -> usize {
        usize::from(self.before > 0)
    }

    pub(super) fn index(&self, row: usize) -> usize {
        row - self.first + self.header()
    }

    pub(super) fn row(&self, index: usize) -> Option<usize> {
        Some(self.first + index.checked_sub(self.header())?)
    }

    // Only the prefix changes. GPUI keeps the heights that follow it.
    fn replace(&mut self, list: &ListState, first: usize, before: usize) {
        if self.first == first && (self.before > 0) == (before > 0) {
            self.before = before;
            return;
        }
        let common = first.max(self.first);
        let old = self.index(common);
        self.first = first;
        self.before = before;
        list.splice(0..old, self.index(common));
    }

    pub(super) fn recent(&mut self, list: &ListState, rows: &Rows) {
        if let Some(limit) = self.limit {
            let (first, before) = rows.recent(limit);
            self.replace(list, first, before + usize::from(rows.uncounted()));
        }
    }

    pub(super) fn clear(&mut self, list: &ListState) {
        self.replace(list, 0, 0);
    }

    pub(super) fn at_end(&mut self, list: &ListState, rows: &Rows) {
        if self.paged() {
            self.limit = Some(TURNS);
            self.recent(list, rows);
        }
    }

    /// At the button the anchor is the first actual row, one button
    /// height below the top edge. Keep its exact position too.
    fn anchor(&self, list: &ListState) -> ListOffset {
        let top = list.logical_scroll_top();
        if let Some(row) = self.row(top.item_ix) {
            ListOffset {
                item_ix: row,
                ..top
            }
        } else {
            ListOffset {
                item_ix: self.first,
                offset_in_item: top.offset_in_item - px(BUTTON),
            }
        }
    }

    fn restore(&self, list: &ListState, top: ListOffset) {
        if top.item_ix >= self.first {
            list.scroll_to(ListOffset {
                item_ix: self.index(top.item_ix),
                ..top
            });
        }
    }
}

impl Feed {
    pub fn thread(mut self) -> Self {
        self.rail.enabled = true;
        self.rail.refresh(&self.rows, self.rows.start());
        self.history.limit = Some(TURNS);
        self.history.recent(&self.list, &self.rows);
        self.list.scroll_to_end();
        self
    }

    /// The actual row of a visible item, excluding the earlier-turns button.
    pub fn list_row(&self, index: usize) -> Option<Row> {
        let at = self.history.row(index)?;
        (at < self.rows.len()).then(|| self.rows.get(at))
    }

    pub(super) fn button_for_history(&self, cx: &mut Context<Self>) -> AnyElement {
        let look = Look::of(cx);
        let words = format!("{} · {}", tr::SHOW_EARLIER.get(), self.history.before);
        div()
            .h(px(BUTTON))
            .w_full()
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .id("show-earlier")
                    .role(gpui::Role::Button)
                    .aria_label(words.clone())
                    .debug_selector(|| "show-earlier".into())
                    .flex()
                    .items_center()
                    .px(px(12.))
                    .h(px(28.))
                    .gap(px(6.))
                    .text_size(px(13.))
                    .text_color(look.muted)
                    .rounded(px(7.))
                    .when(self.asked, |d| d.child(spinner(14., look.works)))
                    .when(!self.asked, |d| {
                        d.cursor_pointer()
                            .hover(|d| d.bg(look.hover).text_color(look.text))
                            .child(icon("arrow-up", 14., look.muted))
                            .on_click(cx.listener(|feed, _, _, cx| feed.more(cx)))
                    })
                    .child(words),
            )
            .into_any_element()
    }

    fn more(&mut self, cx: &mut Context<Self>) {
        if self.asked || self.history.before == 0 {
            return;
        }
        self.last_scroll = None;
        self.list.pause_following_tail();
        let top = self.history.anchor(&self.list);
        let next = self
            .rows
            .turns_from(self.history.first)
            .saturating_add(TURNS);
        let was = self.history.first;
        self.history.limit = Some(next);
        self.history.recent(&self.list, &self.rows);
        if self.history.first != was {
            self.history.restore(&self.list, top);
        }
        if (self.rows.start() > 0 || self.rows.uncounted()) && self.rows.turns_from(0) < next {
            self.asked = true;
            cx.emit(FeedEvent::Older);
        }
        cx.notify();
    }

    pub(super) fn expose(&mut self, place: usize) {
        self.last_scroll = None;
        if place < self.history.before {
            self.history.limit = Some(self.rows.turns_from(0));
            self.history.recent(&self.list, &self.rows);
        }
    }

    /// The engine found the beginning of a long session. This can come
    /// from a different window, with no older page for this one.
    pub fn counted(&mut self, added: usize, cx: &mut Context<Self>) {
        self.head.earlier = false;
        self.rows.counted(added);
        self.rail.counted(added);
        self.arrival.counted(added);
        self.history.recent(&self.list, &self.rows);
        cx.notify();
    }

    /// A page can begin inside a turn. Find the same paragraph or fold
    /// after rebuilding that turn before translating back to a list index.
    pub fn older(&mut self, start: usize, items: Vec<Item>, cx: &mut Context<Self>) {
        self.asked = false;
        if start.checked_add(items.len()) != Some(self.rows.start()) {
            self.finish_jump(false, cx);
            cx.notify();
            return;
        }
        let top = self.history.anchor(&self.list);
        let reading = !self.list.is_following_tail();
        self.rows.reading(reading);
        let anchor = (reading && top.item_ix < self.rows.len()).then(|| self.rows.get(top.item_ix));
        self.history.clear(&self.list);
        let progress = !items.is_empty();
        let change = self.rows.older(start, items);
        self.rail.refresh(&self.rows, start);
        self.tell(change);
        let at = anchor.and_then(|old| {
            let (changes, index) = self.rows.anchor(old);
            for change in changes {
                self.tell(change);
            }
            index
        });
        if let (Some(row), Some(limit)) = (at, self.history.limit.as_mut()) {
            *limit = (*limit).max(self.rows.turns_from(row));
        }
        self.history.recent(&self.list, &self.rows);
        if let Some(item_ix) = at {
            self.history
                .restore(&self.list, ListOffset { item_ix, ..top });
        }
        self.finish_jump(progress, cx);
        cx.notify();
    }
}

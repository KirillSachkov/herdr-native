//! A Markdown file drawn as a page: read, selected and commented on by the
//! lines of the file. Its rows are those of a conversation with a lane beside
//! them, where the “+” stands, and with the comments under them.

use super::pictures::Shot;
use super::prose::{self, Bit};
use super::*;
use crate::sheet::{Sheet, Side as Aligned, cells, in_line};
use gpui::ListOffset;
use gpui_base::text::TextView;
use std::collections::BTreeMap;
use std::ops::Range;
use std::rc::Rc;

/// Beside the words: where the “+” stands, and after them.
pub(super) const LANE: f32 = 36.;
pub(super) const END: f32 = 20.;

/// Lines that are marked on a page, or only these words of one.
#[derive(Clone, Debug, PartialEq)]
pub struct PageMark {
    pub from: u32,
    pub to: u32,
    pub words: Option<String>,
}

/// What stands under the row whose lines these are: the first after those of the
/// row before, the last one of the file under the last row.
pub type Under = Rc<dyn Fn(Range<u32>, &mut Window, &mut App) -> Vec<AnyElement>>;

pub(super) struct Page {
    sheet: Sheet,
    marks: Vec<PageMark>,
    under: Option<Under>,
    /// Selected words by the byte they stand after. A selection over rows is told in parts.
    picked: BTreeMap<usize, Picked>,
    /// Nothing is offered beside the rows.
    quiet: bool,
}

impl Feed {
    /// `folder`: of the file; `root`: its project. `at`: another number for
    /// another version, so that its pictures are read again.
    pub fn page(
        mut sheet: Sheet,
        (folder, root): (&str, &str),
        at: Time,
        cx: &mut Context<Self>,
    ) -> Self {
        let rows = Rows::page(std::mem::take(&mut sheet.words), at);
        // Keep a first estimate even beyond the measured edge. A long
        // wheel stroke can then reach a paragraph in the next screen
        // while the list still prepares its margin in small portions.
        let list = ListState::new(rows.len(), ListAlignment::Top, px(0.))
            .with_paged_overdraw(AHEAD, RESERVE, PORTION, PREPARE)
            .with_estimated_height(px(TEXT * 1.6));
        let mut feed = Self::new(Rows::default(), Head::default(), folder, "", cx);
        let mut prose = prose::Prose::page(folder, root);
        prose.turn(std::mem::take(&mut sheet.named));
        (feed.rows, feed.list, feed.prose) = (rows, list, RefCell::new(prose));
        feed.page = Some(Page {
            sheet,
            marks: vec![],
            under: None,
            picked: BTreeMap::new(),
            quiet: false,
        });
        feed
    }

    /// Another text of the same file. What did not change stays where it is.
    pub fn turn_page(&mut self, mut sheet: Sheet, at: Time, cx: &mut Context<Self>) {
        let rows = Rows::page(std::mem::take(&mut sheet.words), at);
        let old = std::mem::replace(&mut self.rows, rows);
        let told = |rows: &Rows| -> Vec<String> {
            let words = rows.words(0).into_iter();
            let pieces = words.flat_map(|w| w.pieces().iter().map(|p| w.text(*p).to_owned()));
            pieces.collect()
        };
        let (was, now) = (told(&old), told(&self.rows));
        let alike = |(a, b): &(&String, &String)| a == b;
        let head = was.iter().zip(&now).take_while(alike).count();
        let ends = was[head..].iter().rev().zip(now[head..].iter().rev());
        let tail = ends.take_while(alike).count();
        self.tell(Change {
            old: head..was.len() - tail,
            new: now.len() - head - tail,
        });
        self.prose
            .borrow_mut()
            .turn(std::mem::take(&mut sheet.named));
        if let Some(page) = &mut self.page {
            (page.sheet, page.picked) = (sheet, BTreeMap::new());
        }
        cx.notify();
    }

    /// What is marked, what stands under the rows, and whether a comment is being
    /// written now.
    /// The owner says it while it draws itself, and so draws the page anew.
    pub fn dress(&mut self, marks: Vec<PageMark>, under: Under, quiet: bool) {
        if let Some(page) = &mut self.page {
            (page.marks, page.under, page.quiet) = (marks, Some(under), quiet);
        }
    }

    /// What is selected on the page.
    pub fn picked(&self) -> Option<Picked> {
        let all = &self.page.as_ref()?.picked;
        let (first, last) = (all.values().next()?, all.values().next_back()?);
        match all.len() {
            1 => Some(first.clone()),
            _ => Some(Picked {
                from: first.from,
                to: last.to.max(first.from),
                words: None,
            }),
        }
    }

    /// Another selection begins, or none is needed any more.
    pub fn unpick(&mut self) {
        if let Some(page) = &mut self.page {
            page.picked.clear();
        }
    }

    /// Brings a line of the file to the top, unless it is in sight.
    pub fn turn_to_line(&mut self, line: u32, cx: &mut Context<Self>) {
        let (Some(page), Some(words)) = (&self.page, self.rows.words(0)) else {
            return;
        };
        let mut pieces = words.pieces().iter();
        let at = pieces.position(|p| page.sheet.lines(words, *p).1 >= line);
        if let Some(at) = at {
            self.list.scroll_to_reveal_item(at);
            cx.notify();
        }
    }

    pub(super) fn turn_to_part(&mut self, name: &str, cx: &mut Context<Self>) {
        let (Some(page), Some(words)) = (&self.page, self.rows.words(0)) else {
            return;
        };
        if let Some(at) = page.sheet.part(words, &places::place(name).path) {
            self.list.scroll_to(ListOffset {
                item_ix: at,
                offset_in_item: px(0.),
            });
            cx.notify();
        }
    }

    /// Marks what is to be marked in the words that begin at a byte of the page,
    /// and hears what is selected there.
    pub(super) fn told_of(
        &self,
        view: TextView,
        text: &str,
        from: usize,
        cx: &mut Context<Self>,
    ) -> TextView {
        let Some(page) = &self.page else { return view };
        let first = page.sheet.line(from);
        let color = Look::of(cx).works.opacity(0.18);
        let marks = page.marks.iter().filter_map(|m| marked(text, first, m));
        let view = marks.fold(view, |view, range| {
            view.highlight_source_range(range, color)
        });
        let (feed, text) = (cx.entity().downgrade(), text.to_owned());
        view.on_selection_change(move |picked, window, cx| {
            let place = picked.and_then(|p| p.position);
            let picked = picked.map(|p| {
                let range = p.source_range.clone();
                let range = range.or_else(|| {
                    let at = text.find(&p.text)?;
                    Some(at..at + p.text.len())
                });
                lines(&text, first, range.unwrap_or(0..text.len()), &p.text)
            });
            // It may be told while the feed draws its rows.
            let feed = feed.clone();
            window.defer(cx, move |_, cx| {
                let _ = feed.update(cx, |feed, cx| {
                    let Some(page) = &mut feed.page else { return };
                    match picked {
                        Some(picked) => _ = page.picked.insert(from, picked),
                        None => _ = page.picked.remove(&from),
                    }
                    cx.emit(FeedEvent::Selected(place));
                });
            });
        })
    }

    /// A row of the page with its lane.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn leaf_row(
        &self,
        index: usize,
        page: &Page,
        piece: Piece,
        part: AnyElement,
        look: Look,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(words) = self.rows.words(0) else {
            return part;
        };
        let pieces = words.pieces();
        let (from, to) = page.sheet.lines(words, piece);
        let before = index.checked_sub(1).map(|n| pieces[n]);
        let before = before.map_or(0, |p| page.sheet.lines(words, p).1);
        let last = index + 1 == pieces.len();
        let under = page.under.clone().map(|under| {
            let end = if last { u32::MAX } else { to + 1 };
            under(before + 1..end, window, cx)
        });
        let under = under.unwrap_or_default().into_iter();
        let under = under.map(|e| div().w_full().pl(px(LANE)).pr(px(16.)).py(px(5.)).child(e));
        let group: SharedString = format!("part-{index}").into();
        let plus = (!page.quiet).then(|| {
            div()
                .id(("plus", index))
                .role(gpui::Role::Button)
                .aria_label(format!("{} {from}", tr::COMMENT_ON_LINE.get()))
                .tooltip(says(tr::COMMENT_ON_LINE.get().into()))
                .debug_selector(|| format!("plus-{from}"))
                .absolute()
                .left(px(10.))
                .top(px(match piece.of {
                    Some(crate::words::Of::List) => 5.,
                    _ => 9.,
                }))
                .flex()
                .items_center()
                .justify_center()
                .size(px(17.))
                .rounded(px(5.))
                .bg(look.works)
                .cursor_pointer()
                .invisible()
                .group_hover(group.clone(), |s| s.visible())
                .child(icon("plus", 12., look.back))
                .on_mouse_down(gpui::MouseButton::Left, |_, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                })
                .on_click(cx.listener(move |_, _, _, cx| {
                    let words = None;
                    cx.emit(FeedEvent::Note(Picked { from, to, words }));
                }))
        });
        let row = div()
            .id(("leaf", index))
            .debug_selector(|| format!("part-{from}"))
            .group(group)
            .relative()
            .w_full()
            .pl(px(LANE))
            .pr(px(END))
            .child(part)
            .children(plus);
        div()
            .w_full()
            .when(index == 0, |d| d.pt(px(4.)))
            .when(last, |d| d.pb(px(40.)))
            .child(row)
            .children(under)
            .into_any_element()
    }

    /// A row of a table. All of them share the frame and the columns.
    pub(super) fn table_row(
        &self,
        item: &Item,
        piece: Piece,
        text: &str,
        (place, table, n, last): (usize, u32, u32, bool),
        look: Look,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(words) = self.rows.words(place) else {
            return div().into_any_element();
        };
        let table = words.table(table);
        // The last column needs room for the copy button in the header.
        // Reserve it on every row so the column edges still line up.
        const COPY: f32 = 28.;
        let width = (self.column() - COPY).max(0.);
        let mut all = cells(text);
        all.resize(table.shares.len(), (text.len(), String::new()));
        let row = all.into_iter().enumerate().map(|(x, (at, cell))| {
            let share = table.shares[x];
            let from = piece.start() as usize + at;
            let extra = if x + 1 == table.shares.len() {
                COPY
            } else {
                0.
            };
            let room = share * width - 24. + if n == 0 { 0. } else { extra };
            let parts = self.cell(item, from, in_line(cell), room, cx);
            let body = div()
                .debug_selector(|| format!("content-{}-{}-{n}-{x}", item.id, table.text.start))
                .flex()
                .flex_col()
                .min_w_0()
                .map(|d| match table.sides[x] {
                    Aligned::Left => d,
                    Aligned::Middle => d.items_center().text_center(),
                    Aligned::Right => d.items_end().text_right(),
                })
                .children(parts);
            div()
                .debug_selector(|| format!("cell-{}-{}-{n}-{x}", item.id, table.text.start))
                .flex_grow(share * 100.)
                .flex_basis(px(22. + extra))
                .min_w_0()
                .pl(px(11.))
                .pr(px(11. + if n == 0 { extra } else { 0. }))
                .py(px(6.))
                .child(body)
        });
        let row: Vec<_> = row.collect();
        let copy = (n == 0).then(|| {
            let (key, span) = (
                format!("{}-table-{}", item.id, table.text.start),
                table.text.clone(),
            );
            let tip = tr::COPY_TABLE.get();
            let button = self.copy_button(key.into(), tip, look, cx, move |feed| {
                let all = feed.rows.words(place).map_or("", |w| w.all());
                all.get(span.clone()).unwrap_or("").trim().into()
            });
            div()
                .absolute()
                .top(px(4.))
                .right(px(4.))
                .rounded(px(7.))
                .bg(look.back)
                .when(self.page.is_some(), |d| {
                    d.invisible().group_hover("table", |s| s.visible())
                })
                .child(button)
        });
        let row = div()
            .relative()
            .group("table")
            .flex()
            .w_full()
            .items_stretch()
            .border_color(look.border)
            .border_x_1()
            .border_b_1()
            .line_height(relative(1.5))
            .when(n == 0, |d| {
                d.border_t_1()
                    .rounded_t(px(9.))
                    .when(self.page.is_some(), |d| {
                        d.bg(look.hover).font_weight(FontWeight::MEDIUM)
                    })
                    .when(self.page.is_none(), |d| d.font_weight(FontWeight::SEMIBOLD))
            })
            .when(last, |d| d.rounded_b(px(9.)))
            .children(row)
            .children(copy);
        div()
            .when(n == 0, |d| d.pt(px(6.)))
            .when(last, |d| d.pb(px(6.)))
            .child(row)
            .into_any_element()
    }

    fn cell(
        &self,
        item: &Item,
        from: usize,
        text: String,
        width: f32,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        if text.is_empty() {
            return vec![];
        }
        let bits = {
            let mut prose = self.prose.borrow_mut();
            prose.bits(&item.id, from as u32, text.len(), || text.into())
        };
        let parts = bits.iter().enumerate().map(|(n, bit)| match bit {
            Bit::Pictures(row) => {
                let row = row.iter().map(|p| Shot::in_text(p, &self.folder));
                self.shots_in(width.max(40.), row.collect(), item.at, 220., cx)
            }
            Bit::Words(text, at) => {
                let id = named(&item.id, &format!("cell{from}-{n}"));
                let view = self.markdown(id, text.clone(), cx);
                let view = if crate::sheet::plain_cell(text) {
                    view.literal_text()
                } else {
                    view
                };
                let view = self.selection_in(&item.id, view);
                self.told_of(view, text, from + at, cx).into_any_element()
            }
        });
        parts.collect()
    }
}

/// Where in a text, whose first line has this number, something is marked.
fn marked(text: &str, first: u32, mark: &PageMark) -> Option<Range<usize>> {
    let mut at = 0;
    let mut out: Option<Range<usize>> = None;
    for (n, line) in text.split('\n').enumerate() {
        let number = first + n as u32;
        let from = at;
        at += line.len() + 1;
        if !(mark.from..=mark.to).contains(&number) {
            continue;
        }
        let range = match &mark.words {
            None => from..from + line.len(),
            Some(words) => {
                let begin = from + line.find(words.as_str())?;
                begin..begin + words.len()
            }
        };
        out = Some(out.map_or(range.start, |o| o.start)..range.end);
    }
    out.filter(|r| !r.is_empty())
}

/// The lines that a range of a text covers.
fn lines(text: &str, first: u32, range: Range<usize>, picked: &str) -> Picked {
    let number = |at: usize| {
        let before = &text.as_bytes()[..at.min(text.len())];
        first + before.iter().filter(|b| **b == b'\n').count() as u32
    };
    let from = number(range.start);
    // One that ends where a line begins does not take that line.
    let to = number(range.end.max(range.start + 1) - 1).max(from);
    let words = picked.trim();
    Picked {
        from,
        to,
        words: (from == to && !words.is_empty()).then(|| words.to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_selection_is_told_by_its_lines() {
        let text = "One two\nthree four\nfive";
        let of = |range: Range<usize>| lines(text, 4, range.clone(), &text[range]);
        let picked = |from, to, words: Option<&str>| Picked {
            from,
            to,
            words: words.map(str::to_owned),
        };
        assert_eq!(of(4..7), picked(4, 4, Some("two")));
        assert_eq!(of(0..8), picked(4, 4, Some("One two")));
        assert_eq!(of(4..13), picked(4, 5, None));
        assert_eq!(of(19..23), picked(6, 6, Some("five")));
    }

    #[test]
    fn marks_are_found_in_the_part_that_has_them() {
        let text = "One two\nthree four\nfive";
        let mark = |from, to, words: Option<&str>| PageMark {
            from,
            to,
            words: words.map(str::to_owned),
        };
        assert_eq!(marked(text, 4, &mark(5, 5, Some("four"))), Some(14..18));
        assert_eq!(marked(text, 4, &mark(5, 9, None)), Some(8..23));
        assert_eq!(marked(text, 4, &mark(5, 5, Some("two"))), None);
        assert_eq!(marked(text, 4, &mark(1, 3, None)), None);
    }
}

use crate::acts;
use crate::icons::{icon, spinner};
use crate::lang::{running, t, took};
use crate::look::{Look, MONO, SMALL, TEXT};
use crate::rows::{Change, Part, Row, Rows, changed, time};
use gpui::prelude::*;
use gpui::{
    AnyElement, App, ClipboardItem, Context, ElementId, EventEmitter, FollowMode, FontWeight, Hsla,
    ListAlignment, ListState, SharedString, Stateful, StyleRefinement, Task, Window, div, img,
    list, px, relative,
};
use gpui_base::text::TextView;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use talk::*;

/// How far past the screen rows are made ready.
const AHEAD: f32 = 400.;
/// The widest a line of words gets.
pub const WIDTH: f32 = 760.;
/// Earlier items are asked for when so few rows are left above.
const NEAR: usize = 30;
/// So far from the end the way back to it is offered.
const AWAY: f32 = 40.;
/// Lines of an output that are shown from each of its ends.
const ENDS: usize = 30;
/// Lines of a change that are shown.
const LINES: usize = 60;
const COPIED: Duration = Duration::from_millis(1400);

/// What a press in the feed asks of the window.
#[derive(Clone, Debug, PartialEq)]
pub enum FeedEvent {
    /// A file, and the line in it.
    Open(String, Option<u32>),
    Link(String),
    /// Items before the first one here.
    Older,
    /// Go on after a turn that broke off: the same message when nothing came of
    /// it, else a word to continue.
    Again {
        text: String,
        files: Vec<String>,
    },
}

/// Draws a conversation and follows its end until the person scrolls away.
pub struct Feed {
    rows: Rows,
    list: ListState,
    folder: String,
    agent: String,
    head: Head,
    /// Messages for an agent that is only starting: one more row, after the rest.
    coming: Vec<Message>,
    /// What was copied just now: its button says so.
    copied: Option<(SharedString, Instant)>,
    /// Earlier items are on their way.
    asked: bool,
    ticks: Option<Task<()>>,
}

impl EventEmitter<FeedEvent> for Feed {}

pub fn now() -> Time {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    since.unwrap_or_default().as_millis() as u64
}

/// The time of day, with the date when it is not today.
pub fn clock(at: Time) -> String {
    let local = |at: Time| {
        let at = jiff::Timestamp::from_millisecond(at as i64).unwrap_or_default();
        jiff::ZonedDateTime::new(at, jiff::tz::TimeZone::system())
    };
    let (at, today) = (local(at), local(now()));
    let format = match at.date() == today.date() {
        true => "%H:%M",
        false => "%d.%m, %H:%M",
    };
    at.strftime(format).to_string()
}

impl Feed {
    /// `folder`: where the chat is. `agent`: how its agent is called.
    pub fn new(rows: Rows, head: Head, folder: &str, agent: &str, cx: &mut Context<Self>) -> Self {
        let coming = coming(&head);
        let count = rows.len() + !coming.is_empty() as usize;
        let list = ListState::new(count, ListAlignment::Top, px(AHEAD));
        list.set_follow_mode(FollowMode::Tail);
        list.scroll_to_end();
        let feed = cx.entity().downgrade();
        list.set_scroll_handler(move |event, _, cx| {
            let first = event.visible_range.start;
            let _ = feed.update(cx, |feed, cx| {
                if first < NEAR && feed.rows.start() > 0 && !feed.asked {
                    feed.asked = true;
                    cx.emit(FeedEvent::Older);
                }
                cx.notify();
            });
        });
        Self {
            rows,
            list,
            folder: folder.to_owned(),
            agent: agent.to_owned(),
            head,
            coming,
            copied: None,
            asked: false,
            ticks: None,
        }
    }

    pub fn list(&self) -> &ListState {
        &self.list
    }

    /// Nothing was said here, and nothing is on its way.
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty() && self.coming.is_empty()
    }

    pub fn rows(&self) -> &Rows {
        &self.rows
    }

    /// Brings the conversation up to date.
    pub fn hear(&mut self, update: Update, cx: &mut Context<Self>) {
        let head = update.head.clone();
        let change = self.rows.hear(update);
        self.tell(change);
        if let Some(head) = head {
            let (coming, at) = (coming(&head), self.rows.len());
            if coming != self.coming {
                let was = !self.coming.is_empty() as usize;
                self.list.splice(at..at + was, !coming.is_empty() as usize);
            }
            (self.head, self.coming) = (head, coming);
        }
        cx.notify();
    }

    pub fn older(&mut self, start: usize, items: Vec<Item>, cx: &mut Context<Self>) {
        self.asked = false;
        let change = self.rows.older(start, items);
        self.tell(change);
        cx.notify();
    }

    /// Goes back to the end and follows it.
    pub fn to_end(&mut self, cx: &mut Context<Self>) {
        self.list.set_follow_mode(FollowMode::Tail);
        self.list.scroll_to_end();
        cx.notify();
    }

    pub fn flip(&mut self, index: usize, cx: &mut Context<Self>) {
        // What was pressed stays under the pointer.
        self.list.pause_following_tail();
        let change = self.rows.flip(index);
        self.tell(change);
        cx.notify();
    }

    /// Tells the list which rows are others now.
    fn tell(&mut self, Change { old, new }: Change) {
        // A row that only grew keeps its place and its height until it is measured again.
        let same = old.len().min(new);
        if same > 0 {
            self.list.remeasure_items(old.start..old.start + same);
        }
        if old.len() != new {
            self.list.splice(old.start + same..old.end, new - same);
        }
    }

    /// Whether the end is out of sight.
    pub fn is_away(&self) -> bool {
        let (all, at) = (
            self.list.max_offset_for_scrollbar().y,
            self.list.scroll_px_offset_for_scrollbar().y,
        );
        !self.list.is_following_tail() && all + at > px(AWAY)
    }

    fn copy(&mut self, key: SharedString, text: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.copied = Some((key, Instant::now()));
        cx.notify();
        cx.spawn(async move |feed, cx| {
            cx.background_executor().timer(COPIED).await;
            let _ = feed.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }

    /// The clock of the turn moves once a second, while it is drawn.
    fn tick(&mut self, cx: &mut Context<Self>) {
        let runs = self.head.status == Status::Working;
        if !runs {
            self.ticks = None;
        } else if self.ticks.is_none() {
            self.ticks = Some(cx.spawn(async move |feed, cx| {
                loop {
                    cx.background_executor().timer(Duration::from_secs(1)).await;
                    if feed.update(cx, |_, cx| cx.notify()).is_err() {
                        return;
                    }
                }
            }));
        }
    }

    fn row(&self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let look = Look::of(cx);
        if index >= self.rows.len() {
            let said = self.coming.iter().map(|message| {
                let said = Said {
                    text: message.text.clone(),
                    files: message.files.clone(),
                    mid: false,
                    reached: Reached::Sent,
                    turn: None,
                };
                self.said(index, &message.id, &said, None, look, cx)
            });
            let wait = div().h(px(34.)).flex().items_center();
            let wait = wait.child(spinner(14., look.works));
            return wide(div().children(said).child(wait));
        }
        let row = self.rows.get(index);
        let item = self.rows.item(row.place);
        let part = match (row.part, item) {
            (Part::Working, _) => self.working(row, look),
            (_, None) => div().into_any_element(),
            (Part::Message { whole }, Some(item)) => self.message(index, item, whole, look, cx),
            (Part::Worked { open }, _) => self.worked(index, row, open, look, cx),
            (Part::Group { count, open }, _) => {
                let items = (row.place..row.place + count).filter_map(|n| self.rows.item(n));
                let mark = if open {
                    "chevron-down"
                } else {
                    "chevron-right"
                };
                let line = self.line(index, mark, acts::summary(items), false, look, cx);
                line.into_any_element()
            }
            (Part::Words { .. }, Some(item)) => self.words(item, row, look, cx),
            (Part::Step { open }, Some(item)) => self.step(index, item, open, look, cx),
            (Part::Detail, Some(item)) => self.detail(item, look, cx),
            (Part::Pictures, Some(item)) => pictures(item),
            (Part::Note, Some(item)) => note(item, look),
            (Part::Error, Some(item)) => self.error(row, item, look, cx),
            (Part::Files { all, .. }, _) => self.files(index, row, all, look, cx),
            (Part::Foot, Some(item)) => self.foot(row, item, look, cx),
        };
        wide(part)
    }

    fn message(
        &self,
        index: usize,
        item: &Item,
        whole: Option<bool>,
        look: Look,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match &item.body {
            Body::User(said) => self.said(index, &item.id, said, whole, look, cx),
            _ => div().into_any_element(),
        }
    }

    fn said(
        &self,
        index: usize,
        id: &str,
        said: &Said,
        whole: Option<bool>,
        look: Look,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let text = match whole {
            Some(false) => beginning(&said.text),
            _ => said.text.clone(),
        };
        let more = whole.map(|whole| {
            let words = match whole {
                true => t("Collapse", "Свернуть"),
                false => t("Show in full", "Показать целиком"),
            };
            quiet(("more", index), look)
                .child(words.to_owned())
                .on_click(cx.listener(move |feed, _, _, cx| feed.flip(index, cx)))
        });
        let files = said.files.iter().enumerate().map(|(n, path)| {
            let open = path.clone();
            chip(named(id, &format!("file-{n}")), acts::name(path), look).on_click(
                cx.listener(move |_, _, _, cx| cx.emit(FeedEvent::Open(open.clone(), None))),
            )
        });
        let late = (said.mid && said.reached == Reached::Sent).then(|| {
            let words = t("The agent hasn't read it yet", "Агент ещё не прочитал");
            small(look)
                .flex()
                .items_center()
                .gap(px(6.))
                .child(icon("clock", 12., look.dim))
                .child(words.to_owned())
        });
        let unsure = (said.reached == Reached::Unsure).then(|| {
            let words = t(
                "It is not known whether the agent got it",
                "Неизвестно, дошло ли до агента",
            );
            small(look).child(words.to_owned())
        });
        div()
            .flex()
            .flex_col()
            .items_end()
            .gap(px(7.))
            .pt(px(18.))
            .pb(px(10.))
            .when(!said.files.is_empty(), |d| {
                d.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .justify_end()
                        .gap_2()
                        .children(files),
                )
            })
            .when(!said.text.is_empty(), |d| {
                let words = TextView::markdown(named(id, "said"), hard_breaks(&text));
                d.child(
                    div()
                        .max_w(relative(0.82))
                        .px(px(14.))
                        .py(px(9.))
                        .rounded(px(16.))
                        .bg(look.raised)
                        .line_height(relative(1.5))
                        .child(words.selectable(true))
                        .children(more),
                )
            })
            .children(late)
            .children(unsure)
            .into_any_element()
    }

    fn worked(
        &self,
        index: usize,
        row: Row,
        open: bool,
        look: Look,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let words = match time(self.rows.turn(row.place)) {
            Some((ms, _)) if ms > 0 => {
                format!("{} {}", t("Worked for", "Работал"), took(ms))
            }
            _ => acts::summary(self.rows.turn(row.place)),
        };
        let mark = if open {
            "chevron-down"
        } else {
            "chevron-right"
        };
        let line = quiet(("worked", index), look)
            .flex()
            .items_center()
            .gap(px(5.))
            .h(px(26.))
            .child(words)
            .child(icon(mark, 12., look.dim))
            .on_click(cx.listener(move |feed, _, _, cx| feed.flip(index, cx)));
        div().flex().child(line).into_any_element()
    }

    /// An action in one line. `works`: it goes on.
    fn line(
        &self,
        index: usize,
        mark: &str,
        words: String,
        works: bool,
        look: Look,
        cx: &mut Context<Self>,
    ) -> Stateful<gpui::Div> {
        let mark = match works {
            true => spinner(13., look.works).into_any_element(),
            false => icon(mark, 13., look.dim).into_any_element(),
        };
        div()
            .id(("line", index))
            .flex()
            .items_center()
            .gap(px(8.))
            .h(px(26.))
            .mx(px(-6.))
            .px(px(6.))
            .rounded(px(7.))
            .cursor_pointer()
            .text_size(px(13.))
            .text_color(look.muted)
            .hover(|s| s.bg(look.hover).text_color(look.text))
            .child(mark)
            .child(div().min_w_0().truncate().child(words))
            .on_click(cx.listener(move |feed, _, _, cx| feed.flip(index, cx)))
    }

    fn step(
        &self,
        index: usize,
        item: &Item,
        _open: bool,
        look: Look,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Body::Step(step) = &item.body else {
            let words = t("Thinking", "Размышление").to_owned();
            return self
                .line(index, "brain", words, false, look, cx)
                .into_any_element();
        };
        let (mark, words) = acts::title(&step.act, &self.folder);
        let works = step.state == StepState::Runs && !step.back;
        let sum = |count: fn(&Edit) -> u32| step.edits.iter().map(count).sum::<u32>();
        let (added, removed) = (sum(|e| e.added), sum(|e| e.removed));
        let tail = |color: Hsla, words: String| {
            div()
                .flex_none()
                .text_size(px(SMALL))
                .text_color(color)
                .child(words)
        };
        let state = match step.state {
            StepState::Failed => Some((look.bad, t("failed", "не удалось"))),
            StepState::Stopped => Some((look.dim, t("stopped", "остановлено"))),
            StepState::Runs if step.back => Some((look.dim, t("in the background", "в фоне"))),
            _ => None,
        };
        let inner = matches!(step.act, Act::Agent { .. })
            .then(|| step.inner.last())
            .flatten()
            .filter(|_| step.state == StepState::Runs)
            .map(|inner| match &inner.what {
                InnerWhat::Says { text } => acts::line(text, 120),
                InnerWhat::Does(act) => acts::title(act, &self.folder).1,
            });
        self.line(index, mark, words, works, look, cx)
            .when(added > 0, |d| d.child(tail(look.good, format!("+{added}"))))
            .when(removed > 0, |d| {
                d.child(tail(look.bad, format!("−{removed}")))
            })
            .children(inner.map(|words| {
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(SMALL))
                    .text_color(look.dim)
                    .child(words)
            }))
            .children(state.map(|(color, words)| tail(color, words.to_owned())))
            .into_any_element()
    }

    fn detail(&self, item: &Item, look: Look, cx: &mut Context<Self>) -> AnyElement {
        let Body::Step(step) = &item.body else {
            return div().into_any_element();
        };
        let title = acts::title(&step.act, &self.folder).1;
        let asked = match &step.act {
            Act::Run { command, .. } if *command != title => Some(command.clone()),
            Act::Other { input, .. } if !input.is_empty() => Some(input.clone()),
            Act::Picture { prompt } if !prompt.is_empty() => Some(prompt.clone()),
            Act::Tell { text, .. } => Some(text.clone()),
            _ => None,
        };
        let page = match &step.act {
            Act::Plan { text } => Some(text.clone()),
            Act::Agent { prompt, .. } if !prompt.is_empty() => Some(prompt.clone()),
            _ => None,
        };
        let told = match &step.act {
            Act::Ask { questions, answers } => questions
                .iter()
                .map(|q| {
                    let answer = answers.iter().find(|a| a.0 == *q);
                    let answer = answer.map_or(String::new(), |a| format!("\n→ {}", a.1));
                    format!("{q}{answer}")
                })
                .collect::<Vec<_>>()
                .join("\n\n"),
            _ => String::new(),
        };
        let path = match &step.act {
            Act::Read { path } | Act::Edit { path } | Act::Write { path } => Some(path.clone()),
            _ => None,
        };
        let inner = step.inner.iter().map(|inner| {
            let (mark, words) = match &inner.what {
                InnerWhat::Says { text } => ("message-square", acts::line(text, 200)),
                InnerWhat::Does(act) => acts::title(act, &self.folder),
            };
            div()
                .flex()
                .items_center()
                .gap(px(7.))
                .text_color(look.muted)
                .child(icon(mark, 12., look.dim))
                .child(div().min_w_0().truncate().child(words))
        });
        let nothing = asked.is_none()
            && page.is_none()
            && told.is_empty()
            && path.is_none()
            && step.edits.is_empty()
            && step.out.is_empty()
            && step.inner.is_empty();
        let words = match (step.state, matches!(step.act, Act::Ask { .. })) {
            (_, true) | (_, false) if !nothing => None,
            (StepState::Runs, _) => Some(t("Still running", "Ещё идёт")),
            _ => Some(t("No output", "Вывода нет")),
        };
        let open = path.map(|path| {
            let words = t("Open the file", "Открыть файл").to_owned();
            quiet(named(&item.id, "open"), look)
                .child(words)
                .on_click(cx.listener(move |_, _, _, cx| {
                    cx.emit(FeedEvent::Open(path.clone(), None));
                }))
        });
        let frame = div()
            .p(px(11.))
            .flex()
            .flex_col()
            .gap(px(9.))
            .rounded(px(10.))
            .border_1()
            .border_color(look.border)
            .text_size(px(13.))
            .children(asked.map(|text| code(&text, look.text)))
            .children(
                page.map(|text| TextView::markdown(named(&item.id, "page"), text).selectable(true)),
            )
            .when(!told.is_empty(), |d| d.child(told))
            .children(step.edits.iter().map(|e| change(e, &self.folder, look)))
            .children(inner)
            .when(
                !step.out.is_empty() && !matches!(step.act, Act::Ask { .. }),
                |d| d.child(code(&ends(&step.out), look.muted)),
            )
            .children(words.map(|w| div().text_color(look.dim).child(w.to_owned())))
            .children(open.map(|open| div().flex().child(open)));
        div()
            .pl(px(21.))
            .pt(px(2.))
            .pb(px(8.))
            .child(frame)
            .when(!step.pictures.is_empty(), |d| d.child(pictures(item)))
            .into_any_element()
    }

    fn words(&self, item: &Item, row: Row, look: Look, cx: &mut Context<Self>) -> AnyElement {
        let (Part::Words { piece, thought }, Some(words)) = (row.part, self.rows.words(row.place))
        else {
            return div().into_any_element();
        };
        let key = |what: &str| named(&item.id, &format!("{what}{}", piece.start()));
        let links = cx.entity().downgrade();
        let press =
            move |url: &SharedString, _: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
                let url = url.to_string();
                let _ = links.update(cx, |_, cx| cx.emit(FeedEvent::Link(url)));
            };
        let text = words.text(piece);
        let Some((_, first, last)) = piece.code else {
            let view = TextView::markdown(key("w"), text.to_owned())
                .selectable(true)
                .on_link_click(press);
            return div()
                .py(px(if thought { 2. } else { 6. }))
                .line_height(relative(1.6))
                .when(thought, |d| {
                    d.pl(px(21.)).text_size(px(13.)).text_color(look.muted)
                })
                .child(view)
                .into_any_element();
        };
        // The pieces of a block share one frame, drawn here.
        let bare = StyleRefinement::default()
            .border_0()
            .px_0()
            .py_0()
            .bg(gpui::transparent_black());
        let style = Look::words(cx);
        let language = words.language(piece);
        // Longer than any fence in the code itself.
        let fence = "`".repeat(longest_run(text, '`').max(2) + 1);
        let source = format!("{fence}{language}\n{text}\n{fence}");
        let view = TextView::markdown(key("c"), source)
            .selectable(true)
            // The language stands in the frame's head, so not here as well.
            .code_block_actions(|_, _, _| gpui::Empty)
            .style(style.with_code_block(bare));
        let copy = first.then(|| {
            let all = words.code(piece).to_owned();
            let key: SharedString = format!("{}-code-{}", item.id, piece.start()).into();
            div()
                .flex()
                .items_center()
                .justify_between()
                .h(px(30.))
                .text_size(px(SMALL))
                .text_color(look.dim)
                .child(language.to_owned())
                .child(self.copy_button(key, t("Copy", "Копировать"), all, look, cx))
        });
        let frame = div()
            .bg(look.raised)
            .px(px(14.))
            .text_size(px(12.))
            .line_height(px(19.))
            .font_family(MONO)
            .when(first, |d| d.rounded_t(px(10.)))
            .when(last, |d| d.pb(px(12.)).rounded_b(px(10.)))
            .children(copy)
            .child(view);
        div()
            .when(first, |d| d.pt(px(6.)))
            .when(last, |d| d.pb(px(6.)))
            .child(frame)
            .into_any_element()
    }

    fn copy_button(
        &self,
        key: SharedString,
        tip: &str,
        text: String,
        look: Look,
        cx: &mut Context<Self>,
    ) -> Stateful<gpui::Div> {
        let done = self.copied.as_ref();
        let done = done.is_some_and(|c| c.0 == key && c.1.elapsed() < COPIED);
        let id = ElementId::Name(format!("copy-{key}").into());
        let tip = match done {
            true => t("Copied", "Скопировано"),
            false => tip,
        };
        button(id, if done { "check" } else { "copy" }, tip, look)
            .on_click(cx.listener(move |feed, _, _, cx| feed.copy(key.clone(), text.clone(), cx)))
    }

    fn working(&self, row: Row, look: Look) -> AnyElement {
        let line = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .h(px(34.))
            .text_size(px(SMALL))
            .text_color(look.dim);
        if self.head.status == Status::Blocked {
            let words = t("Waits for your answer", "Ждёт вашего ответа").to_owned();
            let mark = icon("circle-help", 14., look.asks);
            return line.child(mark).child(words).into_any_element();
        }
        if let Some(hold) = &self.head.hold {
            let words = acts::hold(hold, now());
            let color = match hold {
                Hold::Retry { .. } => look.bad,
                Hold::Compact => look.dim,
            };
            return line
                .child(spinner(14., color))
                .child(div().text_color(color).child(words))
                .into_any_element();
        }
        // From the message; an answer that began by itself, from its first step.
        let last = row.place.saturating_sub(1);
        let mut since = self.head.since;
        for place in (self.rows.start()..=last).rev() {
            let Some(item) = self.rows.item(place) else {
                break;
            };
            if item.over {
                break;
            }
            since = item.at;
            if matches!(item.body, Body::User(_)) {
                break;
            }
        }
        let ms = now().saturating_sub(since);
        line.child(spinner(14., look.works))
            .when(ms >= 2_000, |d| d.child(running(ms)))
            .into_any_element()
    }

    fn error(&self, row: Row, item: &Item, look: Look, cx: &mut Context<Self>) -> AnyElement {
        let Body::Error(problem) = &item.body else {
            return div().into_any_element();
        };
        let words = acts::problem(problem, &self.agent, clock);
        let last = self.rows.item(row.place + 1).is_none();
        let again = (last && self.head.status == Status::Idle).then(|| {
            let (mut said, mut worked) = (None, false);
            for item in self.rows.turn_of_item(row.place) {
                match &item.body {
                    Body::User(message) => said = Some(message),
                    Body::Text { .. } | Body::Step(_) => worked = true,
                    _ => {}
                }
            }
            let said = said.filter(|_| !worked);
            let words = match said {
                Some(_) => t("Try again", "Попробовать снова"),
                None => t("Continue", "Продолжить"),
            };
            let go_on = t("Go on from where you stopped", "Продолжи с места остановки");
            let again = FeedEvent::Again {
                text: said.map_or(go_on.to_owned(), |s| s.text.clone()),
                files: said.map_or(vec![], |s| s.files.clone()),
            };
            quiet(named(&item.id, "again"), look)
                .child(words.to_owned())
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(again.clone())))
        });
        div()
            .py(px(6.))
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(10.))
                    .p(px(12.))
                    .rounded(px(12.))
                    .border_1()
                    .border_color(look.bad.opacity(0.35))
                    .bg(look.bad.opacity(0.07))
                    .child(
                        div()
                            .pt(px(3.))
                            .child(icon("triangle-alert", 14., look.bad)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .items_start()
                            .gap(px(6.))
                            .child(words)
                            .children(again),
                    ),
            )
            .into_any_element()
    }

    fn files(
        &self,
        index: usize,
        row: Row,
        all: bool,
        look: Look,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let files = changed(self.rows.turn(row.place));
        let shown = if all { files.len() } else { files.len().min(4) };
        let rest = files.len() - shown;
        let count = |color: Hsla, mark: &str, n: u32| {
            (n > 0).then(|| div().text_color(color).child(format!("{mark}{n}")))
        };
        let chips = files[..shown].iter().map(|(path, added, removed)| {
            let open = (*path).to_owned();
            chip(
                ("changed", index * 1000 + added_id(path)).into(),
                acts::name(path),
                look,
            )
            .children(count(look.good, "+", *added))
            .children(count(look.bad, "−", *removed))
            .on_click(cx.listener(move |_, _, _, cx| {
                cx.emit(FeedEvent::Open(open.clone(), None));
            }))
        });
        let chips: Vec<_> = chips.collect();
        let more = (rest > 0).then(|| {
            quiet(("more-files", index), look)
                .child(format!("{} {rest}", t("More:", "Ещё:")))
                .on_click(cx.listener(move |feed, _, _, cx| feed.flip(index, cx)))
        });
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(6.))
            .py(px(6.))
            .children(chips)
            .children(more)
            .into_any_element()
    }

    fn foot(&self, row: Row, item: &Item, look: Look, cx: &mut Context<Self>) -> AnyElement {
        let mut words = vec![];
        for place in row.place.. {
            // The answer: what was said after the last step.
            match self.rows.item(place) {
                None => break,
                Some(i) if place > row.place && matches!(i.body, Body::User(_)) => break,
                Some(i) if matches!(i.body, Body::Step(_) | Body::Thought { .. }) => words.clear(),
                Some(i) if matches!(i.body, Body::Text { .. }) => {
                    words.extend(self.rows.words(place).map(|w| w.all()));
                    if i.over {
                        break;
                    }
                }
                _ => {}
            }
        }
        let text = words.join("\n\n");
        let key: SharedString = format!("{}-answer", item.id).into();
        let at = time(self.rows.turn(row.place)).map_or(0, |t| t.1);
        let tip = t("Copy the answer", "Копировать ответ");
        div()
            .flex()
            .items_center()
            .gap(px(4.))
            .h(px(30.))
            .ml(px(-6.))
            .when(!self.rows.is_last(row.place), |d| d.opacity(0.6))
            .child(self.copy_button(key, tip, text, look, cx))
            .child(small(look).child(clock(at)))
            .into_any_element()
    }
}

/// Apart from the others of one turn, whatever comes and goes before it.
fn added_id(path: &str) -> usize {
    path.bytes().fold(7, |n, b| (n * 31 + b as usize) % 997)
}

/// Messages that begin a turn as soon as their agent is there.
fn coming(head: &Head) -> Vec<Message> {
    let waits = head.status == Status::Idle;
    let first = head.queue.iter().take_while(|m| m.now && waits);
    first.cloned().collect()
}

/// A row in the middle of the window.
fn wide(part: impl IntoElement) -> AnyElement {
    div()
        .w_full()
        .flex()
        .justify_center()
        .child(div().w_full().max_w(px(WIDTH)).px_4().child(part))
        .into_any_element()
}

fn named(id: &str, what: &str) -> ElementId {
    ElementId::Name(format!("{id}-{what}").into())
}

fn small(look: Look) -> gpui::Div {
    div().text_size(px(SMALL)).text_color(look.dim)
}

/// Words that can be pressed.
fn quiet(id: impl Into<ElementId>, look: Look) -> Stateful<gpui::Div> {
    div()
        .id(id)
        .px(px(6.))
        .mx(px(-6.))
        .rounded(px(7.))
        .cursor_pointer()
        .text_size(px(12.))
        .text_color(look.dim)
        .hover(|s| s.bg(look.hover).text_color(look.text))
}

/// A small button of one icon.
pub fn button(id: ElementId, name: &str, tip: &str, look: Look) -> Stateful<gpui::Div> {
    let tip: SharedString = tip.to_owned().into();
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(26.))
        .rounded(px(7.))
        .cursor_pointer()
        .hover(|s| s.bg(look.hover))
        .child(icon(name, 13., look.dim))
        .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into())
}

/// A file in one word.
fn chip(id: ElementId, name: &str, look: Look) -> Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(7.))
        .h(px(27.))
        .max_w(px(280.))
        .px(px(9.))
        .rounded(px(8.))
        .border_1()
        .border_color(look.border)
        .cursor_pointer()
        .text_size(px(12.))
        .hover(|s| s.bg(look.hover))
        .child(icon("file-text", 12., look.dim))
        .child(div().min_w_0().truncate().child(name.to_owned()))
}

/// What a button says about itself.
pub struct Tip(pub SharedString);

impl Render for Tip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = Look::of(cx);
        div()
            .px(px(8.))
            .py(px(4.))
            .rounded(px(7.))
            .border_1()
            .border_color(look.border)
            .bg(look.over)
            .shadow_md()
            .text_size(px(SMALL))
            .text_color(look.text)
            .child(self.0.clone())
    }
}

fn note(item: &Item, look: Look) -> AnyElement {
    let Body::Note(note) = &item.body else {
        return div().into_any_element();
    };
    let rule = || div().flex_1().h(px(1.)).bg(look.border);
    small(look)
        .flex()
        .items_center()
        .gap(px(10.))
        .py(px(8.))
        .child(rule())
        .child(
            div()
                .max_w(relative(0.8))
                .text_center()
                .child(acts::note(note)),
        )
        .child(rule())
        .into_any_element()
}

fn pictures(item: &Item) -> AnyElement {
    let Body::Step(step) = &item.body else {
        return div().into_any_element();
    };
    let tall = if step.pictures.len() > 1 { 190. } else { 420. };
    let all = step.pictures.iter().map(|path| {
        img(PathBuf::from(path))
            .max_h(px(tall))
            .max_w_full()
            .rounded(px(9.))
    });
    div()
        .flex()
        .flex_wrap()
        .gap_2()
        .py(px(6.))
        .children(all)
        .into_any_element()
}

fn code(text: &str, color: Hsla) -> gpui::Div {
    div()
        .w_full()
        .min_w_0()
        .font_family(MONO)
        .text_size(px(SMALL))
        .line_height(px(18.))
        .text_color(color)
        .child(text.to_owned())
}

/// Changed lines of a file.
pub fn change(edit: &Edit, folder: &str, look: Look) -> gpui::Div {
    let lines = edit.lines.iter().take(LINES).map(|line| {
        let (mark, color) = match line.mark {
            Mark::Added => ("+", Some(look.good)),
            Mark::Removed => ("−", Some(look.bad)),
            Mark::Same => (" ", None),
            Mark::Gap => ("⋯", None),
        };
        div()
            .flex()
            .items_start()
            .px(px(5.))
            .when_some(color, |d, c| d.bg(c.opacity(0.12)))
            .child(
                div()
                    .w(px(14.))
                    .flex_none()
                    .text_color(color.unwrap_or(look.dim))
                    .child(mark),
            )
            .child(div().flex_1().min_w_0().child(line.text.clone()))
    });
    let rest = edit.lines.len().saturating_sub(LINES);
    div()
        .w_full()
        .font_family(MONO)
        .text_size(px(SMALL))
        .line_height(px(18.))
        .child(
            div()
                .pb(px(4.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(look.dim)
                .child(acts::short(&edit.path, folder)),
        )
        .children(lines)
        .when(rest > 0, |d| {
            let words = t("More lines:", "Ещё строк:");
            d.child(div().text_color(look.dim).child(format!("{words} {rest}")))
        })
}

/// A long output from both its ends.
fn ends(text: &str) -> String {
    let lines: Vec<&str> = text.trim_end().lines().collect();
    let Some(left) = lines.len().checked_sub(2 * ENDS).filter(|n| *n > 0) else {
        return lines.join("\n");
    };
    let words = format!("… {left} {} …", t("more", "ещё"));
    [
        &lines[..ENDS],
        &[words.as_str()],
        &lines[lines.len() - ENDS..],
    ]
    .concat()
    .join("\n")
}

/// The part of a long message that is shown at first.
fn beginning(text: &str) -> String {
    let lines: Vec<&str> = text.lines().take(12).collect();
    let some: String = lines.join("\n").chars().take(800).collect();
    format!("{}…", some.trim_end())
}

/// One new line is a new line in a message of the person, not a space.
fn hard_breaks(text: &str) -> String {
    let (mut out, mut code) = (String::new(), false);
    let mut lines = text.lines().peekable();
    while let Some(line) = lines.next() {
        let fence = line.trim_start().starts_with("```");
        code ^= fence;
        out.push_str(line);
        let Some(next) = lines.peek() else { break };
        if !code && !fence && !line.trim().is_empty() && !next.trim().is_empty() {
            out.push_str("  ");
        }
        out.push('\n');
    }
    out
}

fn longest_run(text: &str, mark: char) -> usize {
    let runs = text.split(|c| c != mark).map(|run| run.chars().count());
    runs.max().unwrap_or(0)
}

impl Render for Feed {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.tick(cx);
        let look = Look::of(cx);
        let feed = cx.entity();
        let back = self.is_away().then(|| {
            div()
                .absolute()
                .bottom(px(10.))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(
                    div()
                        .id("to-end")
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(32.))
                        .rounded_full()
                        .border_1()
                        .border_color(look.border)
                        .bg(look.over)
                        .shadow_md()
                        .cursor_pointer()
                        .child(icon("arrow-down", 15., look.muted))
                        .tooltip(|_, cx| {
                            let words = t("To the last message", "К последнему сообщению");
                            cx.new(|_| Tip(words.to_owned().into())).into()
                        })
                        .on_click(cx.listener(|feed, _, _, cx| feed.to_end(cx))),
                )
        });
        div()
            .size_full()
            .relative()
            .bg(look.back)
            .text_color(look.text)
            .text_size(px(TEXT))
            .child(
                list(self.list.clone(), move |index, _, cx| {
                    feed.update(cx, |feed, cx| feed.row(index, cx))
                })
                .size_full(),
            )
            .children(back)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_line_stays_one_in_a_message() {
        assert_eq!(hard_breaks("a\nb\n\nc"), "a  \nb\n\nc");
        assert_eq!(
            hard_breaks("a\n```\nx\ny\n```\nb"),
            "a  \n```\nx\ny\n```\nb"
        );
    }

    #[test]
    fn a_long_output_is_shown_from_both_ends() {
        let text: String = (0..100).map(|n| format!("{n}\n")).collect();
        let shown = ends(&text);
        let lines: Vec<&str> = shown.lines().collect();
        assert_eq!(
            (lines.len(), lines[30], lines[60]),
            (61, "… 40 more …", "99")
        );
        assert_eq!(ends("a\nb\n"), "a\nb");
        assert_eq!(longest_run("a `` b ```` c", '`'), 4);
        assert_eq!(beginning(&"line\n".repeat(20)).lines().count(), 12);
    }
}

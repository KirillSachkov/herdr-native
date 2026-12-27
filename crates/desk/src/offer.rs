//! The list of commands and files beside a field, with what the engine told in it.

use crate::hints::{self, Hint, Kind, List, State};
use crate::menu::Side;
use crate::model::Model;
use crate::words::name;
use feed::icons::{icon, spinner};
use feed::lang::t;
use feed::look::{Look, SMALL};
use gpui::prelude::*;
use gpui::{AnyElement, App, Entity, MouseButton, ScrollHandle, Window, deferred, div, px};
use gpui_base::input::TextareaState;

pub struct Offer {
    field: Entity<TextareaState>,
    /// The field is only a part of what is sent: nothing in it stands at the
    /// start of a message.
    inner: bool,
    list: Option<List>,
    scroll: ScrollHandle,
}

impl Offer {
    pub fn new(field: Entity<TextareaState>, inner: bool) -> Self {
        Self {
            field,
            inner,
            list: None,
            scroll: ScrollHandle::new(),
        }
    }

    /// The arrows and Enter are the list's.
    pub fn is_open(&self) -> bool {
        self.list.as_ref().is_some_and(List::is_open)
    }

    pub fn close(&mut self) {
        self.list = None;
    }

    pub fn step(&mut self, by: isize) {
        if let Some(list) = &mut self.list {
            list.step(by);
            self.scroll.scroll_to_item(list.at);
        }
    }

    /// What the word before the cursor asks for now.
    pub fn look(&mut self, model: &Entity<Model>, cx: &mut App) {
        let mark = model.read(cx).desk.agent_here();
        let mark = mark.map_or('/', |a| a.can.mark);
        let field = self.field.read(cx);
        let cursor = field.selected_range().start;
        let was = self.list.take();
        let Some(mut wanted) = hints::wanted(&field.value(), cursor, mark) else {
            return;
        };
        wanted.first &= !self.inner;
        let list = List::new(wanted, mark, was);
        let is_new = !list.is_seen();
        let words = list.wanted.words.clone();
        match list.wanted.kind {
            Kind::Command if is_new => model.update(cx, |model, _| model.ask_commands()),
            Kind::Command => {}
            Kind::File => _ = model.read(cx).ask_files(&words),
        }
        self.list = Some(list);
        self.fill(model.read(cx));
    }

    /// Puts what the engine has told into the open list.
    pub fn fill(&mut self, model: &Model) {
        let Some(list) = &mut self.list else { return };
        let rows = match list.wanted.kind {
            Kind::File => model.files(&list.wanted.words).map(hints::files),
            Kind::Command => match model.commands() {
                Some(Some(all)) => Some(hints::offered(all, &list.wanted)),
                Some(None) => {
                    list.state = State::Fell;
                    None
                }
                None => {
                    list.state = State::Waits;
                    None
                }
            },
        };
        if let Some(rows) = rows {
            list.put(rows);
        }
    }

    /// Puts a row, or the chosen one, in place of the letters. False: there is none.
    pub fn take(&mut self, row: Option<usize>, window: &mut Window, cx: &mut App) -> bool {
        let Some(list) = self.list.take() else {
            return false;
        };
        let range = list.wanted.range.clone();
        let value = self.field.read(cx).value();
        let rest = value.get(range.end..).unwrap_or("");
        let Some(text) = list.text(row.unwrap_or(list.at), rest) else {
            return false;
        };
        self.field.update(cx, |field, cx| {
            field.set_selected_range(range, cx);
            field.replace(text, window, cx);
        });
        true
    }

    pub fn draw(
        &self,
        (side, room): (Side, f32),
        model: &Model,
        look: Look,
        take: impl Fn(usize, &mut Window, &mut App) + Clone + 'static,
        close: impl Fn(&mut App) + 'static,
    ) -> Option<AnyElement> {
        let list = self.list.as_ref().filter(|l| l.is_seen())?;
        let line = |id: usize| {
            div()
                .id(("hint", id))
                .debug_selector(|| format!("hint-{id}"))
                .flex()
                .flex_none()
                .items_center()
                .gap(px(9.))
                .h(px(30.))
                .px(px(9.))
                .rounded(px(7.))
        };
        let say = |mark: AnyElement, words: &'static str| {
            vec![line(0).text_color(look.dim).child(mark).child(words)]
        };
        let rows = match list.state {
            State::Waits => say(
                spinner(13., look.dim).into_any_element(),
                t("Reading the commands…", "Читаю команды…"),
            ),
            State::Fell => say(
                icon("x", 13., look.dim).into_any_element(),
                t(
                    "Couldn't get the agent's commands",
                    "Не удалось получить команды агента",
                ),
            ),
            State::Ready => {
                let agent = model.desk.agent_here();
                let mark = agent.map_or('/', |a| a.can.mark);
                let kind = list.wanted.kind;
                let row = |(n, hint): (usize, &Hint)| {
                    let (mark, called, about) = match kind {
                        Kind::File => {
                            let folder = hint.name.rsplit_once('/').map_or("", |x| x.0);
                            let mark = icon("file-text", 13., look.dim).into_any_element();
                            (mark, name(&hint.name), folder)
                        }
                        Kind::Command => {
                            let mark = div().text_color(look.dim).child(mark.to_string());
                            (mark.into_any_element(), &hint.name[..], &hint.about[..])
                        }
                    };
                    line(n)
                        .role(gpui::Role::ListBoxOption)
                        .aria_label(called.to_owned())
                        .aria_description(about.to_owned())
                        .aria_selected(n == list.at)
                        .cursor_pointer()
                        .when(n == list.at, |d| d.bg(look.selected))
                        .hover(|s| s.bg(look.hover))
                        .child(div().flex_none().child(mark))
                        .child(
                            div()
                                .flex_none()
                                .max_w(gpui::relative(0.5))
                                .truncate()
                                .child(called.to_owned()),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_size(px(SMALL))
                                .text_color(look.dim)
                                .child(about.to_owned()),
                        )
                        .on_click({
                            let take = take.clone();
                            move |_, window, cx| take(n, window, cx)
                        })
                };
                list.rows.iter().enumerate().map(row).collect()
            }
        };
        let card = div()
            .id("hints")
            .debug_selector(|| "hints".into())
            .occlude()
            .flex()
            .flex_col()
            .max_h(px(room.min(296.)))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .p(px(5.))
            .rounded(px(12.))
            .border_1()
            .border_color(look.border)
            .bg(look.over)
            .shadow_lg()
            .text_size(px(13.))
            // A press on a row leaves the keyboard in the field.
            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .on_mouse_down_out(move |_, _, cx| close(cx))
            .children(rows);
        let place = div().absolute().left_0().right_0();
        let place = match side {
            Side::Over => place.bottom_full().pb(px(7.)),
            Side::Under => place.top_full().pt(px(5.)),
        };
        let layer = deferred(card).with_priority(1);
        Some(place.child(layer).into_any_element())
    }
}

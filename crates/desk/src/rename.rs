//! The name of a thread, in one field over the window.

use crate::model::Model;
use crate::over;
use crate::words::called;
use feed::lang::t;
use feed::look::{Look, SMALL, TEXT};
use gpui::prelude::*;
use gpui::{Context, Entity, Focusable, Window, div, px};
use gpui_base::input::{Enter, Input, InputEvent, InputState};
use talk::wire::Request;

pub struct Rename {
    model: Entity<Model>,
    chat: String,
    field: Entity<InputState>,
}

impl Rename {
    pub fn new(
        model: Entity<Model>,
        chat: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let title = model.read(cx).desk.row(&chat).map(|r| called(&r.title));
        let title = title.unwrap_or_default();
        let field = cx.new(|cx| InputState::new(window, cx));
        field.update(cx, |field, cx| {
            let end = title.len();
            field.set_value(title, window, cx);
            field.set_selected_range(0..end, cx);
        });
        field.focus_handle(cx).focus(window, cx);
        cx.subscribe_in(&field, window, |rename: &mut Self, _, event, window, cx| {
            if let InputEvent::PressEnter { .. } = event {
                rename.done(window, cx);
            }
        })
        .detach();
        Self { model, chat, field }
    }

    /// An empty name changes nothing.
    fn done(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.field.read(cx).value().trim().to_owned();
        let chat = self.chat.clone();
        self.model.update(cx, |model, _| {
            let had = model.desk.row(&chat).map(|r| called(&r.title));
            if !name.is_empty() && had.is_some_and(|had| had != name) {
                model.ask(Request::Rename { chat, name });
            }
        });
        over::close(&self.model, window, cx);
    }
}

impl Render for Rename {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = Look::of(cx);
        div()
            .id("rename")
            .w(px(420.))
            .p(px(14.))
            .flex()
            .flex_col()
            .gap(px(9.))
            .child(
                div()
                    .text_size(px(SMALL))
                    .text_color(look.muted)
                    .child(t("The name of the thread", "Название треда").to_owned()),
            )
            .child(
                div()
                    .px(px(10.))
                    .py(px(7.))
                    .rounded(px(9.))
                    .border_1()
                    .border_color(look.border)
                    .bg(look.back)
                    .text_size(px(TEXT))
                    .on_action(|_: &Enter, _, _| {})
                    .child(Input::new(&self.field)),
            )
    }
}

//! The name of a thread, in one field over the window.

use crate::model::Model;
use crate::words::called;
use feed::lang::t;
use feed::look::{Look, SMALL, TEXT};
use gpui::prelude::*;
use gpui::{Context, Entity, FocusHandle, Focusable, MouseButton, Window, div, px};
use gpui_base::input::{Enter, Escape, Input, InputEvent, InputState};
use talk::wire::Request;

pub struct Rename {
    model: Entity<Model>,
    chat: String,
    field: Entity<InputState>,
    back: Option<FocusHandle>,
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
        let back = window.focused(cx);
        let field = cx.new(|cx| InputState::new(window, cx));
        field.update(cx, |field, cx| {
            let end = title.len();
            field.set_value(title, window, cx);
            field.set_selected_range(0..end, cx);
        });
        field.focus_handle(cx).focus(window, cx);
        cx.subscribe_in(&field, window, |rename: &mut Self, _, event, window, cx| {
            if let InputEvent::PressEnter { .. } = event {
                rename.done(true, window, cx);
            }
        })
        .detach();
        Self {
            model,
            chat,
            field,
            back,
        }
    }

    /// Gives the keyboard back. An empty name changes nothing.
    pub fn done(&mut self, keep: bool, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.field.read(cx).value().trim().to_owned();
        let chat = self.chat.clone();
        if let Some(back) = self.back.take() {
            back.focus(window, cx);
        }
        self.model.update(cx, |model, cx| {
            let had = model.desk.row(&chat).map(|r| called(&r.title));
            if keep && !name.is_empty() && had.is_some_and(|had| had != name) {
                model.ask(Request::Rename { chat, name });
            }
            model.renaming = None;
            cx.notify();
        });
    }
}

impl Render for Rename {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = Look::of(cx);
        div()
            .id("rename")
            .debug_selector(|| "rename".into())
            .occlude()
            .w(px(420.))
            .p(px(14.))
            .rounded(px(14.))
            .border_1()
            .border_color(look.border)
            .bg(look.over)
            .shadow_lg()
            .flex()
            .flex_col()
            .gap(px(9.))
            .text_color(look.text)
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
            .on_action(cx.listener(|rename, _: &Escape, window, cx| {
                rename.done(false, window, cx);
            }))
            .on_mouse_down_out(cx.listener(|rename, _, window, cx| {
                rename.done(false, window, cx);
            }))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
    }
}

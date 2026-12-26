//! The name of a thread, in one field over the window.

use crate::Happened;
use crate::model::Model;
use crate::over;
use crate::words::called;
use feed::lang::t;
use feed::look::{Look, SMALL, TEXT};
use gpui::prelude::*;
use gpui::{Context, Entity, Focusable, Window, div, px};
use gpui_base::input::{Enter, Input, InputEvent, InputState};

pub struct Rename {
    model: Entity<Model>,
    chat: String,
    field: Entity<InputState>,
    pending: Option<(u64, String)>,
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
        cx.subscribe_in(&model, window, |rename: &mut Self, _, event, window, cx| {
            let Happened::RenameResult(to, ok) = event else {
                return;
            };
            let Some((_, sent)) = rename.pending.take_if(|(id, _)| id == to) else {
                return;
            };
            if *ok && rename.field.read(cx).value().trim() == sent {
                over::close(&rename.model, window, cx);
            }
        })
        .detach();
        Self {
            model,
            chat,
            field,
            pending: None,
        }
    }

    /// An empty name changes nothing.
    fn done(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pending.is_some() {
            return;
        }
        let name = self.field.read(cx).value().trim().to_owned();
        let had = self
            .model
            .read(cx)
            .desk
            .row(&self.chat)
            .map(|r| called(&r.title));
        if name.is_empty() || had.is_none_or(|old| old == name) {
            over::close(&self.model, window, cx);
            return;
        }
        let id = self
            .model
            .update(cx, |m, _| m.rename_request(self.chat.clone(), name.clone()));
        self.pending = Some((id, name));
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

//! The list of the keys, as they are set now.

use crate::keys;
use feed::lang::t;
use feed::look::{Look, SMALL};
use gpui::prelude::*;
use gpui::{Context, FontWeight, Window, div, px};

pub struct Sheet(pub Vec<(String, Vec<String>)>);

impl Render for Sheet {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = Look::of(cx);
        let key = |words: &String| {
            div()
                .flex_none()
                .px(px(6.))
                .rounded(px(5.))
                .border_1()
                .border_color(look.border)
                .bg(look.hover)
                .text_size(px(SMALL))
                .line_height(px(19.))
                .child(words.clone())
        };
        let row = |(words, keys): &(String, Vec<String>)| {
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .min_h(px(28.))
                .child(div().flex_1().min_w_0().truncate().child(words.clone()))
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .gap(px(5.))
                        .children(keys.iter().map(key)),
                )
        };
        let part = |(title, rows): &(&'static str, Vec<_>)| {
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .h(px(28.))
                        .text_size(px(SMALL))
                        .text_color(look.dim)
                        .child(*title),
                )
                .children(rows.iter().map(row))
        };
        let mut parts = keys::sheet()
            .into_iter()
            .map(|(name, rows)| {
                (
                    name,
                    rows.into_iter()
                        .map(|(label, keys)| (label.to_owned(), keys))
                        .collect::<Vec<_>>(),
                )
            })
            .collect::<Vec<_>>();
        if !self.0.is_empty() {
            parts.push((t("Installed tabs", "Установленные вкладки"), self.0.clone()));
        }
        let column = || div().flex().flex_col().flex_1().min_w_0().gap(px(14.));
        // Two columns of about the same height, the threads alone in the first.
        let (first, second) = parts.split_at(1.min(parts.len()));
        let room = f32::from(window.viewport_size().height) - 120.;
        div()
            .id("sheet")
            .w(px(720_f32.min(
                (f32::from(window.viewport_size().width) - 24.).max(1.),
            )))
            .max_h(px(room))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .text_size(px(13.))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .h(px(46.))
                    .px(px(18.))
                    .border_b_1()
                    .border_color(look.border)
                    .font_weight(FontWeight::MEDIUM)
                    .child(t("Keyboard shortcuts", "Горячие клавиши").to_owned()),
            )
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(28.))
                    .px(px(18.))
                    .py(px(12.))
                    .child(column().children(first.iter().map(part)))
                    .child(column().children(second.iter().map(part))),
            )
    }
}

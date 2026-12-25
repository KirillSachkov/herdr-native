//! The list of threads.

use crate::desk::{Engine, Mark, Page, mark};
use crate::menu::{self, Do, Line};
use crate::model::Model;
use crate::words::{ago, name};
use feed::icons::{icon, spinner};
use feed::lang::t;
use feed::look::{Look, SMALL};
use feed::{button, now};
use gpui::prelude::*;
use gpui::{
    AnyElement, Context, Entity, FontWeight, MouseButton, MouseDownEvent, Task,
    UniformListScrollHandle, Window, div, px, uniform_list,
};
use std::time::Duration;
use talk::wire::Row;

pub const WIDTH: f32 = 272.;
/// The bar on top, as high as the one over the conversation.
pub const BAR: f32 = 44.;
/// The buttons of a Mac's window stand here.
pub const LIGHTS: f32 = if cfg!(target_os = "macos") { 78. } else { 8. };
const ROW: f32 = 50.;

pub struct Side {
    model: Entity<Model>,
    scroll: UniformListScrollHandle,
    _ages: Task<()>,
}

impl Side {
    pub fn new(model: Entity<Model>, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        // The times in the rows age by themselves.
        let ages = cx.spawn(async move |side, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_secs(60))
                    .await;
                if side.update(cx, |_, cx| cx.notify()).is_err() {
                    return;
                }
            }
        });
        Self {
            model,
            scroll: UniformListScrollHandle::new(),
            _ages: ages,
        }
    }

    fn row(&self, n: usize, cx: &mut Context<Self>) -> AnyElement {
        let look = Look::of(cx);
        let model = self.model.read(cx);
        let Some(row) = model.desk.rows().get(n) else {
            return div().into_any_element();
        };
        let here = model.desk.page.chat() == Some(row.chat.as_str());
        let chat = row.chat.clone();
        let (open, menu_of, closing) = (chat.clone(), chat.clone(), chat.clone());
        let folder = row.folder.clone();
        let group = format!("row-{chat}");
        let title = match row.title.is_empty() {
            true => t("New thread", "Новый тред").to_owned(),
            false => row.title.clone(),
        };
        let place = name(&row.folder).to_owned();
        let under = match row.line.is_empty() {
            true => place,
            false => format!("{place} · {}", row.line),
        };
        let cross = button(
            gpui::ElementId::Name(format!("close-{chat}").into()),
            "x",
            t("Close", "Закрыть"),
            look,
        )
        .size(px(20.))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |side, _, _, cx| {
            cx.stop_propagation();
            side.model.update(cx, |model, cx| model.close(&closing, cx));
        }));
        let head = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .when(row.unread, |d| d.font_weight(FontWeight::MEDIUM))
                    .child(title),
            )
            .child(
                div()
                    .relative()
                    .flex_none()
                    .h(px(20.))
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(look.dim)
                            .group_hover(group.clone(), |s| s.invisible())
                            .child(ago(row.updated, now())),
                    )
                    .child(
                        div()
                            .absolute()
                            .right_0()
                            .invisible()
                            .group_hover(group.clone(), |s| s.visible())
                            .child(cross),
                    ),
            );
        let named = group.clone();
        let card = div()
            .debug_selector(|| named)
            .id(gpui::ElementId::Name(group.clone().into()))
            .group(group)
            .relative()
            .flex()
            .items_center()
            .gap(px(10.))
            .h(px(ROW - 2.))
            .mx(px(8.))
            .px(px(9.))
            .rounded(px(10.))
            .cursor_pointer()
            .when(here, |d| d.bg(look.selected))
            .when(!here, |d| d.hover(|s| s.bg(look.hover)))
            .child(sign(row, look))
            .child(
                div().flex_1().min_w_0().child(head).child(
                    div()
                        .truncate()
                        .text_size(px(11.5))
                        .text_color(look.dim)
                        .child(under),
                ),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |side, _, window, cx| {
                    window.prevent_default();
                    side.model
                        .update(cx, |model, cx| model.go(Page::Chat(open.clone()), cx));
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |side, event: &MouseDownEvent, window, cx| {
                    // Or the press would take the keyboard from the menu.
                    window.prevent_default();
                    cx.stop_propagation();
                    let lines = vec![
                        Line::pick(
                            t("Copy the path", "Скопировать путь"),
                            false,
                            Do::CopyFolder(folder.clone()),
                        )
                        .with("copy"),
                        Line::Rule,
                        Line::pick(t("Close", "Закрыть"), false, Do::Close(menu_of.clone()))
                            .with("x"),
                    ];
                    menu::open(&side.model, "row", lines, Some(event.position), window, cx);
                }),
            );
        div().h(px(ROW)).w_full().child(card).into_any_element()
    }
}

/// The mark of a thread, or its agent when there is nothing to say.
fn sign(row: &Row, look: Look) -> AnyElement {
    let mark = match mark(row) {
        Some(Mark::Asks) => icon("circle-help", 16., look.asks).into_any_element(),
        Some(Mark::Works) => spinner(16., look.works).into_any_element(),
        Some(Mark::Failed) => icon("triangle-alert", 15., look.bad).into_any_element(),
        Some(Mark::Done) => icon("check", 16., look.good).into_any_element(),
        Some(Mark::Waits) => icon("clock", 15., look.works).into_any_element(),
        None => icon(&row.agent, 15., look.dim).into_any_element(),
    };
    div()
        .flex()
        .flex_none()
        .size(px(18.))
        .items_center()
        .justify_center()
        .child(mark)
        .into_any_element()
}

/// A bar that moves the window.
pub fn bar() -> gpui::Stateful<gpui::Div> {
    div()
        .id("bar")
        .flex()
        .flex_none()
        .items_center()
        .h(px(BAR))
        .w_full()
        .on_mouse_down(MouseButton::Left, |event, window, _| {
            match event.click_count {
                2 => window.titlebar_double_click(),
                _ => window.start_window_move(),
            }
        })
}

/// A button of a bar: it must not move the window.
pub fn in_bar(button: gpui::Stateful<gpui::Div>) -> gpui::Stateful<gpui::Div> {
    button.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

impl Render for Side {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = Look::of(cx);
        let model = self.model.read(cx);
        let count = model.desk.rows().len();
        let new_here = model.desk.page == Page::New;
        let lights = if window.is_fullscreen() { 8. } else { LIGHTS };
        let hide = button(
            "hide-list".into(),
            "panel-left",
            t("Hide the list  ⌘B", "Скрыть список  ⌘B"),
            look,
        )
        .on_click(cx.listener(|side, _, _, cx| side.model.update(cx, hide_list)));
        let new = div()
            .id("new-thread")
            .flex()
            .items_center()
            .gap(px(10.))
            .h(px(34.))
            .mx(px(8.))
            .mb(px(6.))
            .px(px(10.))
            .rounded(px(10.))
            .cursor_pointer()
            .when(new_here, |d| d.bg(look.selected))
            .hover(|s| s.bg(look.hover))
            .child(icon("square-pen", 15., look.muted))
            .child(
                div()
                    .flex_1()
                    .child(t("New thread", "Новый тред").to_owned()),
            )
            .child(div().text_size(px(11.)).text_color(look.dim).child("⌘N"))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|side, _, window, cx| {
                    window.prevent_default();
                    side.model.update(cx, |model, cx| model.go(Page::New, cx));
                }),
            );
        let empty = (count == 0).then(|| {
            let words = match &model.desk.engine {
                Engine::Connecting => t("Connecting…", "Подключаюсь…").to_owned(),
                Engine::Away(why) => why.clone(),
                Engine::Here => t(
                    "Nothing here yet. Start a new thread",
                    "Здесь пока пусто. Начните новый тред",
                )
                .to_owned(),
            };
            div()
                .px(px(18.))
                .pt(px(10.))
                .text_size(px(SMALL))
                .text_color(look.dim)
                .child(words)
        });
        let side = cx.entity();
        let rows = uniform_list("threads", count, move |range, _, cx| {
            side.update(cx, |side, cx| {
                range.map(|n| side.row(n, cx)).collect::<Vec<_>>()
            })
        });
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(look.side)
            .text_color(look.text)
            .text_size(px(13.))
            .child(
                bar()
                    .pl(px(lights))
                    .pr(px(8.))
                    .child(div().flex_1())
                    .child(in_bar(hide)),
            )
            .child(new)
            .children(empty)
            .child(rows.track_scroll(&self.scroll).flex_1())
            .children(menu::draw("row", &self.model, cx))
    }
}

pub fn hide_list(model: &mut Model, cx: &mut Context<Model>) {
    model.desk.kept.list_hidden ^= true;
    model.save(cx);
    cx.notify();
}

//! The list of threads.

use crate::desk::{Engine, Entry, Mark, Page, closable, mark};
use crate::limits::{self, Limits};
use crate::menu::{self, Do, Line};
use crate::model::{Happened, Model};
use crate::over::{self, Place};
use crate::words::{ago, called, name};
use feed::icons::{icon, spinner};
use feed::lang::t;
use feed::look::{Look, SMALL};
use feed::{button, now};
use gpui::prelude::*;
use gpui::{
    AnyElement, Context, Entity, FontWeight, MouseButton, MouseDownEvent, ScrollStrategy, Task,
    Window, div, px, size,
};
use gpui_base::{VirtualListScrollHandle, v_virtual_list};
use std::rc::Rc;
use std::time::Duration;
use talk::wire::Row;

pub const WIDTH: f32 = 272.;
/// The bar on top, as high as the one over the conversation.
pub const BAR: f32 = 44.;
/// The buttons of a Mac's window stand here.
pub const LIGHTS: f32 = if cfg!(target_os = "macos") { 78. } else { 8. };
/// The line under the list.
pub const FOOT: f32 = 40.;
const ROW: f32 = 50.;
const HEAD: f32 = 27.;

pub struct Side {
    model: Entity<Model>,
    scroll: VirtualListScrollHandle,
    _ages: Task<()>,
}

impl Side {
    pub fn new(model: Entity<Model>, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        cx.subscribe(&model, |side: &mut Self, model, event, cx| {
            // A thread that a key has led to is in sight.
            if matches!(event, Happened::Page) {
                let desk = &model.read(cx).desk;
                let here = |e: &Entry| match e {
                    Entry::Thread(n) => desk.page.chat() == Some(desk.rows()[*n].chat.as_str()),
                    _ => false,
                };
                if let Some(at) = desk.entries().iter().position(here) {
                    side.scroll.scroll_to_item(at, ScrollStrategy::Nearest);
                }
            }
        })
        .detach();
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
            scroll: VirtualListScrollHandle::new(),
            _ages: ages,
        }
    }

    fn entry(&self, entry: &Entry, cx: &mut Context<Self>) -> AnyElement {
        let words = match entry {
            Entry::Thread(n) => return self.row(*n, cx),
            Entry::Pinned => t("Pinned", "Закреплённые"),
            Entry::Others => t("Threads", "Треды"),
        };
        div()
            .h(px(HEAD))
            .px(px(18.))
            .pt(px(7.))
            .text_size(px(11.))
            .text_color(Look::of(cx).dim)
            .child(words.to_owned())
            .into_any_element()
    }

    /// What is left of the plans; a press opens the rest of it.
    fn foot(&self, look: Look, cx: &mut Context<Self>) -> impl IntoElement {
        let model = self.model.read(cx);
        let is_open = model.over.as_ref().is_some_and(|o| o.of == "limits");
        let line = limits::line(model, look);
        let button = div()
            .id("limits-line")
            .debug_selector(|| "limits-line".into())
            .role(gpui::Role::Button)
            .aria_label(t("Limits", "Лимиты"))
            .flex()
            .items_center()
            .gap(px(11.))
            .h(px(28.))
            .px(px(10.))
            .rounded(px(8.))
            .cursor_pointer()
            .when(is_open, |d| d.bg(look.selected))
            .hover(|s| s.bg(look.hover))
            .child(t("Left", "Осталось"))
            .children(line)
            .children(model.asks_plans.then(|| spinner(12., look.dim)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |side, _, window, cx| {
                    window.prevent_default();
                    // A press beside the menu has closed it: this one was on its button.
                    if !is_open {
                        let of = side.model.clone();
                        over::open(&side.model, "limits", Place::Corner, window, cx, |_, cx| {
                            Limits::new(of, cx)
                        });
                    }
                }),
            );
        div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(FOOT))
            .px(px(8.))
            .border_t_1()
            .border_color(look.border)
            .text_size(px(SMALL))
            .text_color(look.dim)
            .child(button)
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
        let title = called(&row.title);
        let place = name(&row.folder).to_owned();
        let under = match row.line.is_empty() {
            true => place,
            false => format!("{place} · {}", row.line),
        };
        let (pinned, idle) = (row.pinned > 0, closable(row));
        let named = format!("pin-{chat}");
        let to_pin = chat.clone();
        let pin = button(
            gpui::ElementId::Name(named.clone().into()),
            if pinned { "pin-off" } else { "pin" },
            pin_words(pinned),
            look,
        )
        .debug_selector(|| named)
        .size(px(20.))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |side, _, _, cx| {
            cx.stop_propagation();
            side.model
                .update(cx, |model, _| model.pin(to_pin.clone(), !pinned));
        }));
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
                            .flex()
                            .gap(px(2.))
                            .group_hover(group.clone(), |s| s.visible())
                            .child(pin)
                            // An agent in the middle of something is stopped first.
                            .children(idle.then_some(cross)),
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
                    let line = |words, act| Line::pick(words, false, act);
                    let mut lines = vec![
                        line(pin_words(pinned), Do::Pin(menu_of.clone(), !pinned))
                            .with(if pinned { "pin-off" } else { "pin" }),
                        line(t("Rename", "Переименовать"), Do::Rename(menu_of.clone()))
                            .with("pencil"),
                    ];
                    if idle {
                        let words = t("Mark as unread", "Отметить непрочитанным");
                        lines.push(line(words, Do::Unread(menu_of.clone())).with("check"));
                    }
                    let words = t("Copy the path", "Скопировать путь");
                    lines.push(line(words, Do::CopyFolder(folder.clone())).with("copy"));
                    if idle {
                        lines.push(Line::Rule);
                        let close = line(t("Close", "Закрыть"), Do::Close(menu_of.clone()));
                        lines.push(close.with("x"));
                    }
                    menu::open(&side.model, "row", lines, Some(event.position), window, cx);
                }),
            );
        div().h(px(ROW)).w_full().child(card).into_any_element()
    }
}

fn pin_words(pinned: bool) -> &'static str {
    match pinned {
        true => t("Unpin", "Открепить"),
        false => t("Pin", "Закрепить"),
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
        let entries = Rc::new(model.desk.entries());
        let height = |e: &Entry| match e {
            Entry::Thread(_) => ROW,
            _ => HEAD,
        };
        let sizes = entries.iter().map(|e| size(px(WIDTH), px(height(e))));
        let sizes = Rc::new(sizes.collect::<Vec<_>>());
        let rows = v_virtual_list(side, "threads", sizes, move |side, range, _, cx| {
            let shown = entries.get(range).unwrap_or_default().iter();
            shown.map(|e| side.entry(e, cx)).collect::<Vec<_>>()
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
            .child(self.foot(look, cx))
            .children(menu::draw("row", &self.model, cx))
    }
}

pub fn hide_list(model: &mut Model, cx: &mut Context<Model>) {
    model.desk.kept.list_hidden ^= true;
    model.save(cx);
    cx.notify();
}

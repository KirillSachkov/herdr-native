//! The window as a whole: the list, the page beside it, the keys.

use crate::composer::{Composer, heading};
use crate::desk::{Engine, Page};
use crate::menu::CloseMenu;
use crate::model::{Happened, Model};
use crate::side::{self, Side, bar, in_bar};
use crate::words::name;
use feed::button;
use feed::lang::t;
use feed::look::{Look, SANS, SMALL, TEXT};
use gpui::prelude::*;
use gpui::{
    AnyElement, App, Context, Entity, ExternalPaths, FocusHandle, FontWeight, KeyBinding,
    KeyDownEvent, StyleRefinement, Window, actions, div, px,
};
use std::sync::atomic::{AtomicU64, Ordering};

actions!(
    desk,
    [
        NewThread,
        CloseThread,
        NextThread,
        PreviousThread,
        NeedsYou,
        ToggleList,
        ToField,
        StopTurn,
        Quit
    ]
);

#[derive(Clone, PartialEq, gpui::Action)]
#[action(namespace = desk, no_json)]
pub struct Nth(pub usize);

/// ⌘ on a Mac, Ctrl elsewhere.
macro_rules! main {
    ($key:literal) => {
        if cfg!(target_os = "macos") {
            concat!("cmd-", $key)
        } else {
            concat!("ctrl-", $key)
        }
    };
}

/// The keys of a Mac; the others have them with Ctrl.
pub fn keys(cx: &mut App) {
    let context = Some("Desk");
    let mut keys = vec![
        KeyBinding::new(main!("n"), NewThread, context),
        KeyBinding::new(main!("w"), CloseThread, context),
        KeyBinding::new("ctrl-tab", NextThread, context),
        KeyBinding::new("ctrl-shift-tab", PreviousThread, context),
        KeyBinding::new(main!("]"), NextThread, context),
        KeyBinding::new(main!("["), PreviousThread, context),
        KeyBinding::new(main!("shift-u"), NeedsYou, context),
        KeyBinding::new(main!("b"), ToggleList, context),
        KeyBinding::new(main!("l"), ToField, context),
        KeyBinding::new("escape", StopTurn, context),
        KeyBinding::new(main!("q"), Quit, None),
    ];
    keys.push(KeyBinding::new("escape", CloseMenu, Some("Desk > Menu")));
    // The field has some of these for itself: the window comes first.
    keys.extend([
        KeyBinding::new(main!("]"), NextThread, Some("Desk > Input")),
        KeyBinding::new(main!("["), PreviousThread, Some("Desk > Input")),
    ]);
    let digits = [
        main!("1"),
        main!("2"),
        main!("3"),
        main!("4"),
        main!("5"),
        main!("6"),
        main!("7"),
        main!("8"),
        main!("9"),
    ];
    let digits = digits.iter().enumerate();
    keys.extend(digits.map(|(n, key)| KeyBinding::new(key, Nth(n + 1), context)));
    cx.bind_keys(keys);
}

/// Frames of the window so far, for a measure from outside.
pub static DRAWN: AtomicU64 = AtomicU64::new(0);

pub struct Shell {
    pub model: Entity<Model>,
    side: Entity<Side>,
    pub composer: Entity<Composer>,
    focus: FocusHandle,
}

impl Shell {
    pub fn new(model: Entity<Model>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let side = cx.new(|cx| Side::new(model.clone(), cx));
        let composer = cx.new(|cx| Composer::new(model.clone(), window, cx));
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        cx.subscribe(&model, |_, _, event, cx| {
            if matches!(event, Happened::Page) {
                cx.notify();
            }
        })
        .detach();
        cx.observe_window_activation(window, |shell, window, cx| {
            let front = window.is_window_active();
            shell
                .model
                .update(cx, |model, cx| model.in_front(front, cx));
        })
        .detach();
        composer.update(cx, |composer, cx| composer.focus(window, cx));
        Self {
            model,
            side,
            composer,
            focus: cx.focus_handle(),
        }
    }

    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        self.model.update(cx, |model, cx| {
            if let Some(page) = model.desk.step(by) {
                model.go(page, cx);
            }
        });
    }

    fn top(
        &self,
        window: &Window,
        look: Look,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let model = self.model.read(cx);
        let hidden = model.desk.kept.list_hidden;
        let left = match (hidden, window.is_fullscreen()) {
            (true, false) => side::LIGHTS,
            (true, true) => 8.,
            _ => 18.,
        };
        let show = hidden.then(|| {
            in_bar(button(
                "show-list".into(),
                "panel-left",
                t("Show the list  ⌘B", "Показать список  ⌘B"),
                look,
            ))
            .mr(px(8.))
            .on_click(cx.listener(|shell, _, _, cx| shell.model.update(cx, side::hide_list)))
        });
        let row = model.desk.open();
        let title = row.map(|r| r.title.clone()).filter(|t| !t.is_empty());
        let folder = row.map(|r| name(&r.folder).to_owned());
        bar()
            .pl(px(left))
            .pr(px(18.))
            .gap(px(7.))
            .text_size(px(13.))
            .children(show)
            .children(folder.map(|f| div().flex_none().text_color(look.dim).child(f)))
            .children(title.map(|title| {
                div()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .child(title)
            }))
    }

    fn page(&self, look: Look, cx: &mut Context<Self>) -> AnyElement {
        let model = self.model.read(cx);
        let column = || div().w_full().max_w(px(feed::WIDTH)).px_4();
        if model.desk.page == Page::New {
            let folder = &model.desk.kept.folder;
            let words = match folder.is_empty() {
                true => t("What shall we do?", "Что сделаем?").to_owned(),
                false => format!(
                    "{} {}?",
                    t("What shall we do in", "Что сделаем в"),
                    name(folder)
                ),
            };
            return div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(22.))
                .pb(px(90.))
                .child(heading(words, look))
                .child(column().child(self.composer.clone()))
                .into_any_element();
        }
        let middle = match model.here() {
            Some(open) => {
                let empty = open.feed.read(cx).is_empty();
                let words = t("Write the first message", "Напишите первое сообщение");
                match empty {
                    true => blank(words.to_owned(), look),
                    // It draws itself again only for its own changes.
                    false => gpui::AnyView::from(open.feed.clone())
                        .cached(StyleRefinement::default().size_full())
                        .into_any_element(),
                }
            }
            None => match &model.desk.engine {
                Engine::Away(why) => blank(why.clone(), look),
                Engine::Connecting => blank(t("Connecting…", "Подключаюсь…").to_owned(), look),
                Engine::Here => div().into_any_element(),
            },
        };
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .items_center()
            .child(div().flex_1().min_h_0().w_full().child(middle))
            .child(column().pt(px(10.)).child(self.composer.clone()))
            .into_any_element()
    }
}

fn blank(words: String, look: Look) -> AnyElement {
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .p(px(24.))
        .text_color(look.dim)
        .child(words)
        .into_any_element()
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        DRAWN.fetch_add(1, Ordering::Relaxed);
        let look = Look::of(cx);
        let model = self.model.read(cx);
        let list = (!model.desk.kept.list_hidden).then(|| {
            let side = gpui::AnyView::from(self.side.clone())
                .cached(StyleRefinement::default().size_full());
            div()
                .h_full()
                .w(px(side::WIDTH))
                .flex_none()
                .border_r_1()
                .border_color(look.border)
                .child(side)
        });
        let away = match (&model.desk.engine, model.here()) {
            // The conversation is there to read, but nothing goes to the agent.
            (Engine::Away(why), Some(_)) => Some(why.clone()),
            _ => None,
        };
        let notice = model.notice.clone().or(away).map(|words| {
            div()
                .absolute()
                .top(px(side::BAR + 6.))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(
                    div()
                        .max_w(px(520.))
                        .px(px(14.))
                        .py(px(9.))
                        .rounded(px(11.))
                        .border_1()
                        .border_color(look.border)
                        .bg(look.over)
                        .shadow_lg()
                        .text_size(px(SMALL))
                        .child(words),
                )
        });
        div()
            .id("desk")
            .key_context("Desk")
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .bg(look.back)
            .text_color(look.text)
            .text_size(px(TEXT))
            .font_family(SANS)
            .on_action(cx.listener(|shell, _: &NewThread, _, cx| {
                shell.model.update(cx, |model, cx| model.go(Page::New, cx))
            }))
            .on_action(cx.listener(|shell, _: &CloseThread, _, cx| {
                shell.model.update(cx, |model, cx| {
                    match model.desk.page.chat().map(str::to_owned) {
                        Some(chat) => model.close(&chat, cx),
                        None => {
                            if let Some(page) = model.desk.step(1) {
                                model.go(page, cx);
                            }
                        }
                    }
                })
            }))
            .on_action(cx.listener(|shell, _: &NextThread, _, cx| shell.step(1, cx)))
            .on_action(cx.listener(|shell, _: &PreviousThread, _, cx| shell.step(-1, cx)))
            .on_action(cx.listener(|shell, _: &NeedsYou, _, cx| {
                shell.model.update(cx, |model, cx| {
                    if let Some(page) = model.desk.needs() {
                        model.go(page, cx);
                    }
                })
            }))
            .on_action(
                cx.listener(|shell, _: &ToggleList, _, cx| shell.model.update(cx, side::hide_list)),
            )
            .on_action(cx.listener(|shell, _: &ToField, window, cx| {
                shell
                    .composer
                    .update(cx, |composer, cx| composer.focus(window, cx))
            }))
            .on_action(cx.listener(|shell, _: &StopTurn, _, cx| {
                shell.model.update(cx, |model, _| model.stop());
            }))
            .on_action(cx.listener(|shell, nth: &Nth, _, cx| {
                shell.model.update(cx, |model, cx| {
                    let row = model.desk.rows().get(nth.0 - 1).map(|r| r.chat.clone());
                    if let Some(chat) = row {
                        model.go(Page::Chat(chat), cx);
                    }
                })
            }))
            // Letters typed over the conversation are meant for the field.
            .on_key_down(cx.listener(|shell, event: &KeyDownEvent, window, cx| {
                let keys = &event.keystroke;
                let letter = keys
                    .key_char
                    .as_deref()
                    .filter(|c| !c.chars().any(char::is_control));
                let plain =
                    !keys.modifiers.platform && !keys.modifiers.control && !keys.modifiers.function;
                if let Some(letter) =
                    letter.filter(|_| plain && shell.model.read(cx).menu.is_none())
                {
                    let letter = letter.to_owned();
                    shell
                        .composer
                        .update(cx, |composer, cx| composer.type_in(&letter, window, cx));
                    cx.stop_propagation();
                }
            }))
            .on_drop(cx.listener(|shell, paths: &ExternalPaths, _, cx| {
                shell
                    .composer
                    .update(cx, |composer, cx| composer.attach(paths.paths(), cx))
            }))
            .children(list)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_col()
                    .child(self.top(window, look, cx))
                    .child(self.page(look, cx))
                    .children(notice),
            )
    }
}

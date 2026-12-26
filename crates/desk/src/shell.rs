//! The window as a whole: the list, the page beside it, the keys.

use crate::composer::{Composer, heading};
use crate::desk::{Engine, Page};
use crate::menu;
use crate::model::{Happened, Model};
use crate::over::{self, Place};
use crate::projects::of;
use crate::seek::Bar;
use crate::shape::ready;
use crate::sheet::Sheet;
use crate::side::{self, Side, bar, in_bar};
use crate::words::{called, name};
use feed::button;
use feed::lang::t;
use feed::look::{Look, SANS, SMALL, TEXT};
use gpui::prelude::*;
use gpui::{
    AnyElement, Context, Entity, ExternalPaths, FocusHandle, FontWeight, KeyDownEvent,
    ModifiersChangedEvent, StyleRefinement, Task, Window, actions, div, px,
};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// Presses of the closing key nearer to each other are one: it is held down.
const HELD: Duration = Duration::from_millis(250);
/// ⌘ alone, held for so long, shows the digits of the first threads.
const DIGITS: Duration = Duration::from_millis(350);

actions!(
    desk,
    [
        NewThread,
        /// What is open over the thread, then the thread.
        CloseTop,
        /// The thread, whatever is open over it.
        CloseThread,
        ReopenThread,
        RenameThread,
        NextThread,
        PreviousThread,
        NeedsYou,
        ToggleList,
        ToField,
        StopTurn,
        Find,
        /// In the conversation on the screen.
        Seek,
        ListKeys,
        /// Of the list.
        NextLook,
        Quit
    ]
);

#[derive(Clone, PartialEq, gpui::Action)]
#[action(namespace = desk, no_json)]
pub struct Nth(pub usize);

/// Frames of the window so far, for a measure from outside.
pub static DRAWN: AtomicU64 = AtomicU64::new(0);

pub struct Shell {
    pub model: Entity<Model>,
    side: Entity<Side>,
    pub composer: Entity<Composer>,
    focus: FocusHandle,
    /// When the key that closes was pressed last.
    closed: Option<Instant>,
    digits: Option<Task<()>>,
    seek: Option<Entity<Bar>>,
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
            if !front {
                shell.digits = None;
                shell.show_digits(false, cx);
            }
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
            closed: None,
            digits: None,
            seek: None,
        }
    }

    /// The first nine threads say which digit opens them while the key that goes
    /// with it is held alone.
    fn hold(&mut self, event: &ModifiersChangedEvent, window: &Window, cx: &mut Context<Self>) {
        let mut wanted = gpui::Modifiers::default();
        match cfg!(target_os = "macos") {
            true => wanted.platform = true,
            false => wanted.control = true,
        }
        if event.modifiers != wanted || !window.is_window_active() {
            self.digits = None;
            return self.show_digits(false, cx);
        }
        self.digits = Some(cx.spawn(async move |shell, cx| {
            cx.background_executor().timer(DIGITS).await;
            let _ = shell.update(cx, |shell, cx| shell.show_digits(true, cx));
        }));
    }

    fn seek(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let model = self.model.clone();
        if model.read(cx).here().is_none() {
            return;
        }
        if self.seek.is_none() || model.read(cx).seeks.is_none() {
            model.update(cx, |model, cx| {
                model.seeks = Some(Default::default());
                cx.notify();
            });
            self.seek = Some(cx.new(|cx| Bar::new(model, window, cx)));
        }
        if let Some(bar) = &self.seek {
            bar.update(cx, |bar, cx| bar.focus(window, cx));
        }
    }

    fn show_digits(&mut self, on: bool, cx: &mut Context<Self>) {
        self.model.update(cx, |model, cx| {
            if model.digits != on {
                model.digits = on;
                cx.notify();
            }
        });
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        self.model.update(cx, |model, cx| {
            match model.desk.page.chat().map(str::to_owned) {
                Some(chat) => model.close(&chat, cx),
                None => {
                    if let Some(page) = model.desk.step(1) {
                        model.go(page, cx);
                    }
                }
            }
        })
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
                &crate::keys::tip(t("Show the list", "Показать список"), "list"),
                look,
            ))
            .mr(px(8.))
            .on_click(cx.listener(|shell, _, _, cx| shell.model.update(cx, side::hide_list)))
        });
        let row = model.desk.open();
        let title = row.map(|r| called(&r.title));
        let folder = row.map(|r| name(of(r)).to_owned());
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
                let words = match model.desk.open().is_some_and(|r| r.reading) {
                    true => t("Reading the conversation…", "Читаю разговор…"),
                    false => t("Write the first message", "Напишите первое сообщение"),
                };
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
            .children(self.seek.clone().filter(|_| model.seeks.is_some()))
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
        let over = over::draw(&self.model, cx);
        div()
            .id("desk")
            .relative()
            // Words are selected over the rows of the feed in one go.
            .child(gpui_base::TextSelectionLayer)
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
            .on_action(cx.listener(|shell, _: &CloseTop, window, cx| {
                // Held down it closes one thing, not all of them.
                let now = Instant::now();
                let held = shell.closed.replace(now);
                if held.is_some_and(|before| now - before < HELD) {
                    return;
                }
                let model = shell.model.read(cx);
                if model.menu.is_some() {
                    menu::close(&shell.model, window, cx);
                } else if model.over.is_some() {
                    over::close(&shell.model, window, cx);
                } else {
                    shell.close(cx);
                }
            }))
            .on_action(cx.listener(|shell, _: &CloseThread, _, cx| shell.close(cx)))
            .on_action(cx.listener(|shell, _: &ReopenThread, _, cx| {
                shell.model.update(cx, |model, cx| model.reopen(cx));
            }))
            .on_action(cx.listener(|shell, _: &RenameThread, window, cx| {
                shell.model.update(cx, |model, cx| {
                    if let Some(chat) = model.desk.page.chat().map(str::to_owned) {
                        model.rename(chat, window, cx);
                    }
                });
            }))
            .on_action(cx.listener(|shell, _: &Find, window, cx| {
                crate::find::open(&shell.model, window, cx);
            }))
            .on_action(cx.listener(|shell, _: &Seek, window, cx| shell.seek(window, cx)))
            .on_action(cx.listener(|shell, _: &ListKeys, window, cx| {
                over::open(&shell.model, "keys", Place::Top(60.), window, cx, |_, _| {
                    Sheet
                });
            }))
            .on_action(cx.listener(|shell, _: &NextLook, _, cx| {
                shell.model.update(cx, |model, cx| {
                    model.change_list(
                        |desk| {
                            let shape = &mut desk.kept.list.shape;
                            let all = ready();
                            let at = all.iter().position(|r| r.is(shape));
                            let next = at.map_or(0, |at| (at + 1) % all.len());
                            *shape = all[next].of(*shape);
                        },
                        cx,
                    )
                })
            }))
            .on_modifiers_changed(cx.listener(|shell, event, window, cx| {
                shell.hold(event, window, cx);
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
                    if let Some(page) = model.desk.at(nth.0 - 1) {
                        model.go(page, cx);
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
                let seeks = shell
                    .seek
                    .as_ref()
                    .is_some_and(|s| s.read(cx).is_focused(window, cx));
                let free = plain && !seeks && shell.model.read(cx).is_bare();
                if let Some(letter) = letter.filter(|_| free) {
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
            .children(over)
    }
}

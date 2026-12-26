//! The window as a whole: the list, the page beside it, the keys.

use crate::composer::{
    Composer, HintClose, HintDown, HintTake, HintUp, RecallBack, RecallOn, heading,
};
use crate::desk::{Engine, Page};
use crate::menu::{self, CloseMenu};
use crate::model::{Happened, Model};
use crate::side::{self, Side, bar, in_bar};
use crate::words::{called, name};
use feed::button;
use feed::lang::t;
use feed::look::{Look, SANS, SMALL, TEXT};
use gpui::prelude::*;
use gpui::{
    Action, AnyElement, App, Context, Entity, ExternalPaths, FocusHandle, FontWeight, KeyBinding,
    KeyBindingContextPredicate, KeyDownEvent, StyleRefinement, Window, actions, div, px,
};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// Presses of the closing key nearer to each other are one: it is held down.
const HELD: Duration = Duration::from_millis(250);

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
        Quit
    ]
);

#[derive(Clone, PartialEq, gpui::Action)]
#[action(namespace = desk, no_json)]
pub struct Nth(pub usize);

/// The keys of a command: of a Mac, and of the other systems, where a plain Ctrl
/// with a letter belongs to the program in a terminal and so has a second one.
fn table(mac: bool) -> Vec<(&'static str, Box<dyn Action>)> {
    let mut all: Vec<(&str, Box<dyn Action>)> = vec![];
    let mut put = |of_mac: &[&'static str], others: &[&'static str], act: &dyn Action| {
        let keys = if mac { of_mac } else { others };
        all.extend(keys.iter().map(|k| (*k, act.boxed_clone())));
    };
    put(&["cmd-n"], &["ctrl-shift-n", "ctrl-n"], &NewThread);
    put(&["cmd-w"], &["ctrl-shift-w", "ctrl-w"], &CloseTop);
    put(
        &["cmd-shift-backspace"],
        &["ctrl-shift-backspace"],
        &CloseThread,
    );
    put(&["cmd-shift-t"], &["alt-shift-t"], &ReopenThread);
    put(&["f2"], &["f2"], &RenameThread);
    // With Shift a key may come as the sign it types.
    put(
        &["ctrl-tab", "cmd-]", "cmd-shift-]", "cmd-}", "cmd-alt-down"],
        &["alt-down", "ctrl-tab", "ctrl-pagedown", "alt-]"],
        &NextThread,
    );
    put(
        &[
            "ctrl-shift-tab",
            "cmd-[",
            "cmd-shift-[",
            "cmd-{",
            "cmd-alt-up",
        ],
        &["alt-up", "ctrl-shift-tab", "ctrl-pageup", "alt-["],
        &PreviousThread,
    );
    put(&["cmd-shift-u"], &["ctrl-shift-a"], &NeedsYou);
    put(&["cmd-b"], &["ctrl-shift-b", "ctrl-b"], &ToggleList);
    put(&["cmd-l"], &["ctrl-shift-i", "ctrl-l"], &ToField);
    put(&["cmd-q"], &["ctrl-q"], &Quit);
    let digits = [
        ("cmd-1", "ctrl-1"),
        ("cmd-2", "ctrl-2"),
        ("cmd-3", "ctrl-3"),
        ("cmd-4", "ctrl-4"),
        ("cmd-5", "ctrl-5"),
        ("cmd-6", "ctrl-6"),
        ("cmd-7", "ctrl-7"),
        ("cmd-8", "ctrl-8"),
        ("cmd-9", "ctrl-9"),
    ];
    for (n, (of_mac, other)) in digits.into_iter().enumerate() {
        put(&[of_mac], &[other], &Nth(n + 1));
    }
    all
}

pub fn keys(cx: &mut App) {
    // A field has some of these for itself: the window comes first.
    for context in ["Desk", "Desk > Input"] {
        let context = KeyBindingContextPredicate::parse(context).expect("a context");
        let context = Rc::new(context);
        let bind = |(key, act): (&str, Box<dyn Action>)| {
            KeyBinding::load(key, act, Some(context.clone()), false, None, cx).expect("a key")
        };
        let all = table(cfg!(target_os = "macos")).into_iter().map(bind);
        let all: Vec<_> = all.collect();
        cx.bind_keys(all);
    }
    cx.bind_keys([
        KeyBinding::new("escape", StopTurn, Some("Desk")),
        KeyBinding::new("escape", CloseMenu, Some("Desk > Menu")),
        // Before the field, which has the same keys for its cursor.
        KeyBinding::new("up", HintUp, Some("Hints > Input")),
        KeyBinding::new("down", HintDown, Some("Hints > Input")),
        KeyBinding::new("enter", HintTake, Some("Hints > Input")),
        KeyBinding::new("tab", HintTake, Some("Hints > Input")),
        KeyBinding::new("escape", HintClose, Some("Hints > Input")),
        KeyBinding::new("up", RecallBack, Some("Recall > Input")),
        KeyBinding::new("down", RecallOn, Some("Recall > Input")),
    ]);
}

/// Frames of the window so far, for a measure from outside.
pub static DRAWN: AtomicU64 = AtomicU64::new(0);

pub struct Shell {
    pub model: Entity<Model>,
    side: Entity<Side>,
    pub composer: Entity<Composer>,
    focus: FocusHandle,
    /// When the key that closes was pressed last.
    closed: Option<Instant>,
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
            closed: None,
        }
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
                t("Show the list  ⌘B", "Показать список  ⌘B"),
                look,
            ))
            .mr(px(8.))
            .on_click(cx.listener(|shell, _, _, cx| shell.model.update(cx, side::hide_list)))
        });
        let row = model.desk.open();
        let title = row.map(|r| called(&r.title));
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
        let renaming = model.renaming.clone().map(|renaming| {
            div()
                .absolute()
                .inset_0()
                .flex()
                .justify_center()
                .pt(px(140.))
                .child(div().child(renaming))
        });
        div()
            .id("desk")
            .relative()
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
                } else if let Some(renaming) = model.renaming.clone() {
                    renaming.update(cx, |renaming, cx| renaming.done(false, window, cx));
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
                if let Some(letter) = letter.filter(|_| plain && shell.model.read(cx).is_bare()) {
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
            .children(renaming)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_systems_have_the_same_commands_and_no_key_twice() {
        let names = |mac| {
            let all = table(mac);
            let mut names: Vec<String> = all.iter().map(|(_, a)| format!("{a:?}")).collect();
            names.sort();
            names.dedup();
            let mut keys: Vec<&str> = all.iter().map(|k| k.0).collect();
            let count = keys.len();
            keys.sort();
            keys.dedup();
            assert_eq!(keys.len(), count);
            for key in keys {
                // Option types letters on a Mac, Ctrl with Alt does elsewhere.
                let own = ["f2", "ctrl-tab", "ctrl-shift-tab"].contains(&key);
                match mac {
                    true => assert!(own || key.starts_with("cmd-"), "{key}"),
                    false => assert!(!(key.contains("ctrl-") && key.contains("alt-")), "{key}"),
                }
            }
            names
        };
        assert_eq!(names(true), names(false));
    }
}

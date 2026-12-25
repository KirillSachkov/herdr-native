//! One menu at a time. It opens where its button is, takes the keyboard and
//! gives it back.

use crate::model::Model;
use feed::icons::icon;
use feed::look::{Look, SMALL};
use gpui::prelude::*;
use gpui::{
    Anchor, AnyElement, App, Entity, FocusHandle, KeyDownEvent, MouseButton, Pixels, Point,
    SharedString, Stateful, Window, anchored, deferred, div, px,
};
use talk::Access;

gpui::actions!(desk, [CloseMenu]);

/// What a line of a menu does.
#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    Agent(String),
    Model(Option<String>),
    Effort(Option<String>),
    Speed(Option<String>),
    Access(Option<Access>),
    Folder(String),
    AddFolder,
    Close(String),
    Rename(String),
    Pin(String, bool),
    Unread(String),
    CopyFolder(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Line {
    Head(String),
    Pick {
        icon: Option<&'static str>,
        name: String,
        about: String,
        on: bool,
        act: Do,
    },
    /// Side by side, one of them chosen.
    Buttons(Vec<(String, bool, Do)>),
    Rule,
    /// Words only.
    Say(String),
}

impl Line {
    pub fn pick(name: impl Into<String>, on: bool, act: Do) -> Self {
        Line::Pick {
            icon: None,
            name: name.into(),
            about: String::new(),
            on,
            act,
        }
    }

    pub fn with(self, new: &'static str) -> Self {
        match self {
            Line::Pick {
                name,
                about,
                on,
                act,
                ..
            } => Line::Pick {
                icon: Some(new),
                name,
                about,
                on,
                act,
            },
            line => line,
        }
    }

    pub fn about(self, words: impl Into<String>) -> Self {
        match self {
            Line::Pick {
                icon,
                name,
                on,
                act,
                ..
            } => Line::Pick {
                icon,
                name,
                about: words.into(),
                on,
                act,
            },
            line => line,
        }
    }
}

pub struct Menu {
    /// Whose it is: the name of its button.
    pub of: SharedString,
    pub lines: Vec<Line>,
    /// Where the pointer was, for a menu without a button.
    at: Option<Point<Pixels>>,
    chosen: Option<usize>,
    focus: FocusHandle,
    back: Option<FocusHandle>,
}

impl Menu {
    fn picks(&self) -> Vec<usize> {
        let pick = |l: &(usize, &Line)| matches!(l.1, Line::Pick { .. });
        self.lines
            .iter()
            .enumerate()
            .filter(pick)
            .map(|l| l.0)
            .collect()
    }

    /// The next line that can be chosen; around the ends.
    fn step(&mut self, by: isize) {
        let picks = self.picks();
        if picks.is_empty() {
            return;
        }
        let at = self.chosen.and_then(|c| picks.iter().position(|p| *p == c));
        let next = match at {
            Some(at) => (at as isize + by).rem_euclid(picks.len() as isize) as usize,
            None if by > 0 => 0,
            None => picks.len() - 1,
        };
        self.chosen = Some(picks[next]);
    }
}

pub fn open(
    model: &Entity<Model>,
    of: impl Into<SharedString>,
    lines: Vec<Line>,
    at: Option<Point<Pixels>>,
    window: &mut Window,
    cx: &mut App,
) {
    let focus = cx.focus_handle();
    let back = model
        .read(cx)
        .menu
        .as_ref()
        .map_or_else(|| window.focused(cx), |m| m.back.clone());
    focus.focus(window, cx);
    let on = |l: &Line| matches!(l, Line::Pick { on: true, .. });
    let menu = Menu {
        of: of.into(),
        chosen: lines.iter().position(on),
        lines,
        at,
        focus,
        back,
    };
    model.update(cx, |model, cx| {
        model.menu = Some(menu);
        cx.notify();
    });
}

pub fn close(model: &Entity<Model>, window: &mut Window, cx: &mut App) {
    let menu = model.update(cx, |model, cx| {
        cx.notify();
        model.menu.take()
    });
    if let Some(back) = menu.and_then(|m| m.back) {
        back.focus(window, cx);
    }
}

/// Makes a button open a menu, and draws the menu when it is open.
pub fn on_button(
    button: Stateful<gpui::Div>,
    of: &'static str,
    model: &Entity<Model>,
    lines: impl Fn(&Model) -> Vec<Line> + 'static,
    cx: &App,
) -> gpui::Div {
    let is_open = model.read(cx).menu.as_ref().is_some_and(|m| m.of == of);
    let to = model.clone();
    let look = Look::of(cx);
    let button = button.when(is_open, |d| d.bg(look.selected)).on_mouse_down(
        MouseButton::Left,
        move |_, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
            // A press beside the menu has closed it: this one was on its button.
            if !is_open {
                let lines = lines(to.read(cx));
                open(&to, of, lines, None, window, cx);
            }
        },
    );
    div()
        .relative()
        .flex_none()
        .child(button)
        .children(draw(of, model, cx))
}

/// The menu, when it is the one of this name.
pub fn draw(of: &str, model: &Entity<Model>, cx: &App) -> Option<AnyElement> {
    let look = Look::of(cx);
    let menu = model.read(cx).menu.as_ref().filter(|m| m.of == of)?;
    let all = menu.lines.iter().enumerate().map(|(n, line)| {
        let chosen = menu.chosen == Some(n);
        draw_line(n, line, chosen, model, look)
    });
    let (keys, out, esc) = (model.clone(), model.clone(), model.clone());
    let card = div()
        .id("menu")
        .occlude()
        .track_focus(&menu.focus)
        .key_context("Menu")
        .min_w(px(220.))
        .max_w(px(340.))
        .max_h(px(420.))
        .overflow_y_scroll()
        .p(px(5.))
        .rounded(px(12.))
        .border_1()
        .border_color(look.border)
        .bg(look.over)
        .shadow_lg()
        .text_size(px(13.))
        .text_color(look.text)
        .children(all)
        .on_key_down(move |event: &KeyDownEvent, window, cx| {
            let by = match event.keystroke.key.as_str() {
                "down" => 1,
                "up" => -1,
                "enter" => {
                    cx.stop_propagation();
                    let menu = keys.read(cx).menu.as_ref();
                    let line = menu.and_then(|m| m.lines.get(m.chosen?).cloned());
                    if let Some(Line::Pick { act, .. }) = line {
                        close(&keys, window, cx);
                        keys.update(cx, |model, cx| model.run(act, window, cx));
                    }
                    return;
                }
                _ => return,
            };
            cx.stop_propagation();
            keys.update(cx, |model, cx| {
                model.menu.iter_mut().for_each(|m| m.step(by));
                cx.notify();
            });
        })
        // Bound to a key of its own, or Esc would reach the turn that goes on.
        .on_action(move |_: &CloseMenu, window, cx| close(&esc, window, cx))
        .on_mouse_down_out(move |_, window, cx| close(&out, window, cx));
    let place = match menu.at {
        Some(at) => anchored().position(at).anchor(Anchor::TopLeft),
        // Over its button: the field is at the bottom of the window.
        None => anchored()
            .anchor(Anchor::BottomLeft)
            .offset(gpui::point(px(0.), px(-6.))),
    };
    let place = place.snap_to_window_with_margin(px(8.)).child(card);
    let layer = deferred(place).with_priority(1);
    let layer = match menu.at {
        Some(_) => div().absolute().child(layer),
        None => div().absolute().top_0().left_0().child(layer),
    };
    Some(layer.into_any_element())
}

fn draw_line(n: usize, line: &Line, chosen: bool, model: &Entity<Model>, look: Look) -> AnyElement {
    let press = |act: &Do| {
        let (model, act) = (model.clone(), act.clone());
        move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
            close(&model, window, cx);
            model.update(cx, |model, cx| model.run(act.clone(), window, cx));
        }
    };
    match line {
        Line::Head(words) => div()
            .px(px(8.))
            .pt(px(7.))
            .pb(px(4.))
            .text_size(px(11.))
            .text_color(look.dim)
            .child(words.clone())
            .into_any_element(),
        Line::Say(words) => div()
            .px(px(8.))
            .py(px(6.))
            .text_size(px(SMALL))
            .text_color(look.muted)
            .child(words.clone())
            .into_any_element(),
        Line::Rule => div()
            .h(px(1.))
            .my(px(5.))
            .bg(look.border)
            .into_any_element(),
        Line::Buttons(all) => {
            let all = all.iter().enumerate().map(|(k, (name, on, act))| {
                div()
                    .id(("choice", n * 100 + k))
                    .px(px(8.))
                    .py(px(4.))
                    .rounded(px(7.))
                    .cursor_pointer()
                    .text_size(px(SMALL))
                    .text_color(if *on { look.text } else { look.muted })
                    .when(*on, |d| d.bg(look.selected))
                    .hover(|s| s.bg(look.hover))
                    .child(name.clone())
                    .on_click(press(act))
            });
            div()
                .flex()
                .flex_wrap()
                .gap(px(2.))
                .px(px(3.))
                .pb(px(3.))
                .children(all)
                .into_any_element()
        }
        Line::Pick {
            icon: mark,
            name,
            about,
            on,
            act,
        } => div()
            .id(("line", n))
            .debug_selector(|| format!("line-{n}"))
            .flex()
            .items_center()
            .gap(px(9.))
            .px(px(8.))
            .py(px(6.))
            .rounded(px(8.))
            .cursor_pointer()
            .when(chosen, |d| d.bg(look.hover))
            .hover(|s| s.bg(look.hover))
            .children(mark.map(|m| icon(m, 14., look.muted)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().child(name.clone()))
                    .when(!about.is_empty(), |d| {
                        d.child(
                            div()
                                .text_size(px(11.5))
                                .text_color(look.dim)
                                .child(about.clone()),
                        )
                    }),
            )
            .children(on.then(|| icon("check", 13., look.text)))
            .on_click(press(act))
            .into_any_element(),
    }
}

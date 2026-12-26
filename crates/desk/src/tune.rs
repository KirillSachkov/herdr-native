//! How the list looks: a small window of choices, each seen at once behind it.

use crate::model::Model;
use crate::shape::{LARGEST, SMALLEST, Setting, Shape, ready, settings};
use crate::side::{BAR, SEARCH};
use feed::icons::icon;
use feed::lang::t;
use feed::look::{Look, SMALL};
use feed::{Tip, button};
use gpui::prelude::*;
use gpui::{AnyElement, Context, Entity, SharedString, Window, div, px};

const WIDTH: f32 = 336.;
/// Percents, for one press.
const STEP: u32 = 5;

pub struct Tune {
    model: Entity<Model>,
    /// All settings are shown, not the first two alone.
    all: bool,
}

impl Tune {
    pub fn new(model: Entity<Model>, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        Self { model, all: false }
    }

    fn change(&self, change: impl FnOnce(&mut Shape), cx: &mut Context<Self>) {
        self.model.update(cx, |model, cx| {
            model.change_list(|desk| change(&mut desk.kept.list.shape), cx)
        });
    }

    fn looks(&self, shape: &Shape, look: Look, cx: &mut Context<Self>) -> AnyElement {
        let all = ready();
        let now = all.iter().find(|r| r.is(shape));
        let own = now.is_none();
        let about = now.map_or(
            t(
                "A look of your own, made of the settings below",
                "Ваш собственный вид из настроек ниже",
            ),
            |r| r.about,
        );
        let now = now.map(|r| r.id);
        let pill = |id: &'static str, words: &str, on: bool| {
            div()
                .id(id)
                .debug_selector(|| format!("look-{id}"))
                .flex()
                .items_center()
                .h(px(26.))
                .px(px(10.))
                .rounded(px(8.))
                .border_1()
                .border_color(if on { look.focus } else { look.border })
                .text_color(if on { look.text } else { look.muted })
                .when(on, |d| d.bg(look.selected))
                .child(words.to_owned())
        };
        let looks = all.iter().enumerate().map(|(n, r)| {
            let tip = SharedString::from(r.about);
            pill(r.id, r.name, now == Some(r.id))
                .cursor_pointer()
                .hover(|s| s.text_color(look.text))
                .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into())
                .on_click(cx.listener(move |tune, _, _, cx| {
                    tune.change(|shape| *shape = ready()[n].of(*shape), cx);
                }))
        });
        let looks: Vec<_> = looks.collect();
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(5.))
                    .children(looks)
                    .children(own.then(|| pill("own", t("Your own", "Свой"), true))),
            )
            .child(div().text_color(look.dim).child(about))
            .into_any_element()
    }

    fn setting(
        &self,
        setting: &Setting,
        part: usize,
        look: Look,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = setting.id;
        let choices = setting.choices.iter().enumerate().map(|(n, words)| {
            let on = setting.at == Some(n);
            div()
                .id(gpui::ElementId::Name(format!("{id}-{n}").into()))
                .debug_selector(|| format!("{id}-{n}"))
                .role(gpui::Role::RadioButton)
                .aria_label(format!("{}: {words}", setting.name))
                .flex()
                .flex_auto()
                .items_center()
                .justify_center()
                .h(px(22.))
                .px(px(4.))
                .rounded(px(6.))
                .cursor_pointer()
                .text_color(if on { look.text } else { look.dim })
                .when(on, |d| d.bg(look.selected))
                .hover(|s| s.text_color(look.text))
                .child(words.to_string())
                .on_click(cx.listener(move |tune, _, _, cx| {
                    tune.change(
                        |shape| {
                            let all = settings(&shape.sound());
                            if let Some(setting) = all[part].iter().find(|s| s.id == id) {
                                (setting.set)(shape, n);
                            }
                        },
                        cx,
                    );
                }))
        });
        let choices: Vec<_> = choices.collect();
        let about = setting.about;
        div()
            .flex()
            .items_center()
            .h(px(30.))
            .child(
                div()
                    .id(gpui::ElementId::Name(format!("of-{id}").into()))
                    .w(px(82.))
                    .flex_none()
                    .text_color(look.muted)
                    .child(setting.name)
                    .when_some(about, |d, about| {
                        d.tooltip(move |_, cx| cx.new(|_| Tip(about.into())).into())
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .p(px(2.))
                    .gap(px(1.))
                    .rounded(px(8.))
                    .bg(look.hover)
                    .children(choices),
            )
            .into_any_element()
    }

    fn language(&self, look: Look, cx: &mut Context<Self>) -> AnyElement {
        let now = self.model.read(cx).desk.kept.language.as_deref();
        let choices = [
            ("auto", t("System", "Система")),
            ("ru", "Русский"),
            ("en", "English"),
        ];
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.))
            .py(px(6.))
            .child(
                div()
                    .flex_1()
                    .text_color(look.muted)
                    .child(t("Language", "Язык")),
            )
            .children(choices.into_iter().map(|(id, label)| {
                let selected = now.unwrap_or("auto") == id;
                div()
                    .id(id)
                    .debug_selector(move || format!("language-{id}"))
                    .cursor_pointer()
                    .rounded(px(6.))
                    .px(px(6.))
                    .py(px(5.))
                    .when(selected, |d| d.bg(look.selected))
                    .hover(|s| s.bg(look.hover))
                    .child(label)
                    .on_click(cx.listener(move |tune, _, _, cx| {
                        let lang = (id != "auto").then_some(id);
                        crate::launch::speak(lang);
                        tune.model.update(cx, |m, cx| {
                            m.desk.kept.language = lang.map(String::from);
                            m.save(cx);
                            cx.notify();
                        });
                        cx.refresh_windows();
                    }))
            }))
            .into_any_element()
    }

    fn foot(&self, shape: &Shape, look: Look, cx: &mut Context<Self>) -> AnyElement {
        let size = |id: &'static str, glyph, tip, to: u32| {
            button(id.into(), glyph, tip, look)
                .debug_selector(|| id.into())
                .on_click(cx.listener(move |tune, _, _, cx| {
                    tune.change(|shape| shape.scale = to, cx);
                }))
        };
        let less = shape.scale.saturating_sub(STEP).max(SMALLEST);
        let more = (shape.scale + STEP).min(LARGEST);
        div()
            .flex()
            .items_center()
            .h(px(38.))
            .mt(px(6.))
            .pt(px(6.))
            .border_t_1()
            .border_color(look.border)
            .child(
                div()
                    .w(px(78.))
                    .text_color(look.muted)
                    .child(t("Size", "Размер").to_owned()),
            )
            .child(size("smaller", "minus", t("Smaller", "Меньше"), less))
            .child(
                div()
                    .w(px(44.))
                    .text_center()
                    .child(format!("{}%", shape.scale)),
            )
            .child(size("larger", "plus", t("Larger", "Больше"), more))
            .child(div().flex_1())
            .child(
                div()
                    .id("look-reset")
                    .debug_selector(|| "look-reset".into())
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .h(px(26.))
                    .px(px(8.))
                    .rounded(px(7.))
                    .cursor_pointer()
                    .text_color(look.dim)
                    .hover(|s| s.bg(look.hover).text_color(look.text))
                    .child(icon("undo-2", 12., look.dim))
                    .child(t("Reset", "Сбросить").to_owned())
                    .on_click(cx.listener(|tune, _, _, cx| {
                        tune.change(|shape| *shape = Shape::default(), cx);
                    })),
            )
            .into_any_element()
    }
}

impl Render for Tune {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = Look::of(cx);
        let shape = self.model.read(cx).desk.kept.list.shape;
        let looks = self.looks(&shape, look, cx);
        let titles = ["", t("Threads", "Треды"), t("Projects", "Проекты")];
        let mut lines: Vec<AnyElement> = vec![];
        let parts = settings(&shape.sound());
        let shown = if self.all { 3 } else { 1 };
        for (n, part) in parts.iter().enumerate().take(shown) {
            if part.is_empty() {
                continue;
            }
            if n > 0 {
                let title = div().pt(px(8.)).pb(px(3.)).text_color(look.dim);
                lines.push(title.child(titles[n]).into_any_element());
            }
            for setting in part {
                lines.push(self.setting(setting, n, look, cx));
            }
        }
        let (words, glyph) = match self.all {
            true => (t("Fewer settings", "Меньше настроек"), "chevron-down"),
            false => (t("All settings", "Все настройки"), "chevron-right"),
        };
        let all = div()
            .id("look-all")
            .debug_selector(|| "look-all".into())
            .flex()
            .items_center()
            .gap(px(5.))
            .h(px(28.))
            .cursor_pointer()
            .text_color(look.dim)
            .hover(|s| s.text_color(look.text))
            .child(words.to_owned())
            .child(icon(glyph, 11., look.dim))
            .on_click(cx.listener(|tune, _, _, cx| {
                tune.all ^= true;
                cx.notify();
            }));
        // No taller than the room under its button.
        let room = f32::from(window.viewport_size().height) - BAR - SEARCH - 14.;
        div()
            .id("tune")
            .w(px(WIDTH))
            .max_h(px(room))
            .overflow_y_scroll()
            .p(px(13.))
            .flex()
            .flex_col()
            .text_size(px(SMALL))
            .when(self.model.read(cx).terminal, |d| {
                d.child(
                    div()
                        .id("themes")
                        .debug_selector(|| "window-themes".into())
                        .flex()
                        .flex_none()
                        .items_center()
                        .h(px(28.))
                        .gap(px(6.))
                        .cursor_pointer()
                        .rounded(px(6.))
                        .hover(|s| s.bg(look.hover))
                        .child(div().flex_1().child(t("Window theme", "Тема окна")))
                        .child(t(
                            if look.dark { "Dark" } else { "Light" },
                            if look.dark {
                                "Тёмная"
                            } else {
                                "Светлая"
                            },
                        ))
                        .child(icon("chevron-right", 12., look.dim))
                        .on_click(cx.listener(|tune, _, _, cx| {
                            tune.model
                                .update(cx, |_, cx| cx.emit(crate::Happened::Themes))
                        })),
                )
            })
            .child(self.language(look, cx))
            .children(self.model.read(cx).save_error.as_ref().map(|reason| {
                div()
                    .flex_none()
                    .debug_selector(|| "settings-save-error".into())
                    .py(px(4.))
                    .text_color(look.bad)
                    .child(reason.clone())
            }))
            .child(looks)
            .child(div().h(px(6.)))
            .children(lines)
            .child(all)
            .child(self.foot(&shape, look, cx))
    }
}

//! Window preferences and the separate live preview of sidebar layouts.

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

pub(crate) fn open_settings(model: &Entity<Model>, window: &mut Window, cx: &mut gpui::App) {
    crate::over::open(
        model,
        "app-settings",
        crate::over::Place::Center,
        window,
        cx,
        |_, cx| {
            let mut settings = Tune::new(model.clone(), cx);
            settings.app = true;
            settings
        },
    );
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
    List,
    Fonts,
    Language,
}

pub struct Tune {
    section: Section,
    model: Entity<Model>,
    app: bool,
    /// All settings are shown, not the first two alone.
    all: bool,
}

impl Tune {
    pub fn new(model: Entity<Model>, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        Self {
            model,
            section: Section::List,
            all: false,
            app: false,
        }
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
                "Свой вид из настроек ниже",
            ),
            |r| r.about,
        );
        let now = now.map(|r| r.id);
        let pill = |id: &'static str, words: &str, on: bool| {
            div()
                .id(id)
                .debug_selector(|| format!("look-{id}"))
                .role(gpui::Role::Button)
                .aria_label(words.to_owned())
                .aria_selected(on)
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
                    .children(choices)
                    .map(|d| crate::pill::track(d, id, setting.at, look.selected)),
            )
            .into_any_element()
    }

    fn preferences(&self, window: &Window, look: Look, cx: &mut Context<Self>) -> AnyElement {
        let zoom = window.content_zoom();
        let control = |id: &'static str, step: i32, label: String| {
            let tip = match step {
                -1 => t("Zoom out", "Уменьшить масштаб"),
                1 => t("Zoom in", "Увеличить масштаб"),
                _ => t("Actual size", "Исходный масштаб"),
            };
            div()
                .id(id)
                .debug_selector(|| id.into())
                .role(gpui::Role::Button)
                .aria_label(tip)
                .tooltip(feed::says(tip.into()))
                .flex()
                .items_center()
                .justify_center()
                .h(px(28.))
                .min_w(px(28.))
                .px(px(6.))
                .rounded(px(7.))
                .bg(look.hover)
                .hover(|s| s.bg(look.selected))
                .cursor_pointer()
                .child(label)
                .on_click(cx.listener(move |_, _, window, cx| {
                    window.dispatch_action(Box::new(crate::shell::Zoom(step)), cx);
                    cx.notify();
                }))
        };
        let row = |id: &'static str, title: &'static str| {
            div()
                .id(id)
                .debug_selector(|| id.into())
                .flex()
                .flex_none()
                .h(px(32.))
                .items_center()
                .gap(px(8.))
                .cursor_pointer()
                .rounded(px(7.))
                .hover(|s| s.bg(look.hover))
                .child(div().flex_1().child(title))
        };
        let panel = &self.model.read(cx).desk.kept.panel;
        let switches = [
            (
                "settings-tree",
                t("Changed files as a tree", "Дерево изменённых файлов"),
                panel.tree,
            ),
            (
                "settings-all",
                t("Show all diffs", "Показывать все изменения"),
                panel.row,
            ),
            (
                "settings-preview",
                t("Markdown preview", "Предпросмотр Markdown"),
                !panel.source,
            ),
        ];
        div()
            .flex()
            .flex_col()
            .flex_none()
            .child(
                div()
                    .flex()
                    .items_center()
                    .h(px(36.))
                    .gap(px(5.))
                    .child(div().flex_1().child(t("Window zoom", "Масштаб окна")))
                    .child(control("settings-smaller", -1, "−".into()))
                    .child(control("settings-reset", 0, format!("{:.0}%", zoom * 100.)))
                    .child(control("settings-larger", 1, "+".into())),
            )
            .child(
                row("settings-keys", t("Keyboard shortcuts", "Горячие клавиши"))
                    .child(crate::keys::hint("keys"))
                    .child(icon("chevron-right", 12., look.dim))
                    .on_click(cx.listener(|_, _, window, cx| {
                        window.dispatch_action(Box::new(crate::shell::ListKeys), cx)
                    })),
            )
            .child(
                row("settings-list", t("Look of the list", "Вид списка"))
                    .child(icon("chevron-right", 12., look.dim))
                    .on_click(cx.listener(|tune, _, window, cx| {
                        let model = tune.model.clone();
                        crate::over::open(
                            &model,
                            "look",
                            crate::over::Place::List,
                            window,
                            cx,
                            |_, cx| Tune::new(model.clone(), cx),
                        );
                    })),
            )
            .child(
                div()
                    .mt(px(10.))
                    .border_t_1()
                    .border_color(look.border)
                    .pt(px(12.))
                    .pb(px(5.))
                    .text_color(look.muted)
                    .child(t("Files and changes", "Файлы и изменения")),
            )
            .children(switches.into_iter().map(|(id, title, on)| {
                row(id, title)
                    .role(gpui::Role::Button)
                    .aria_label(title)
                    .child(
                        div()
                            .flex()
                            .justify_center()
                            .items_center()
                            .size(px(17.))
                            .border_1()
                            .border_color(if on { look.focus } else { look.dim })
                            .rounded(px(5.))
                            .when(on, |d| {
                                d.bg(look.selected).child(icon("check", 13., look.text))
                            }),
                    )
                    .on_click(cx.listener(move |tune, _, _, cx| {
                        tune.model.update(cx, |m, cx| match id {
                            "settings-tree" => m.change_panel(|p| p.tree = !p.tree, cx),
                            "settings-all" => m.change_panel(|p| p.row = !p.row, cx),
                            _ => m.fit_panel(|p| p.source = !p.source, cx),
                        })
                    }))
            }))
            .into_any_element()
    }

    fn tabs(&self, look: Look, cx: &mut Context<Self>) -> AnyElement {
        let sections = [
            (Section::List, "look-list", t("List", "Список")),
            (Section::Fonts, "look-fonts", t("Fonts", "Шрифты")),
            (Section::Language, "look-language", t("Language", "Язык")),
        ];
        let fonts = self.model.read(cx).font_options.is_some();
        let keys = t("Keys", "Клавиши");
        let selected = sections
            .iter()
            .filter(|(tab, _, _)| fonts || *tab != Section::Fonts)
            .position(|(tab, _, _)| *tab == self.section);
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(2.))
            .pb(px(8.))
            .map(|d| crate::pill::track(d, "setting-tabs", selected, look.selected))
            .children(
                sections
                    .into_iter()
                    .filter(|(tab, _, _)| fonts || *tab != Section::Fonts)
                    .map(|(tab, id, label)| {
                        let active = tab == self.section;
                        div()
                            .id(id)
                            .debug_selector(|| id.into())
                            .role(gpui::Role::Button)
                            .aria_label(label)
                            .cursor_pointer()
                            .rounded(px(7.))
                            .px(px(7.))
                            .py(px(5.))
                            .text_color(look.dim)
                            .when(active, |d| d.text_color(look.text))
                            .hover(|s| s.text_color(look.text))
                            .child(label)
                            .on_click(cx.listener(move |view, _, _, cx| {
                                view.section = tab;
                                cx.notify();
                            }))
                    }),
            )
            .child(div().flex_1())
            .child(
                div()
                    .id("look-keys")
                    .debug_selector(|| "look-keys".into())
                    .role(gpui::Role::Button)
                    .aria_label(t("Keyboard shortcuts", "Горячие клавиши"))
                    .text_color(look.dim)
                    .hover(|s| s.text_color(look.text))
                    .cursor_pointer()
                    .px(px(5.))
                    .py(px(5.))
                    .child(keys)
                    .tooltip(|_, cx| {
                        cx.new(|_| {
                            Tip(crate::keys::tip(
                                t("Keyboard shortcuts", "Горячие клавиши"),
                                "keys",
                            )
                            .into())
                        })
                        .into()
                    })
                    .on_click(cx.listener(|_, _, window, cx| {
                        window.dispatch_action(Box::new(crate::shell::ListKeys), cx)
                    })),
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
            .map(|d| {
                crate::pill::track(
                    d,
                    "language-track",
                    choices
                        .iter()
                        .position(|(id, _)| *id == now.unwrap_or("auto"))
                        .map(|i| i + 1),
                    look.selected,
                )
            })
            .children(choices.into_iter().map(|(id, label)| {
                div()
                    .id(id)
                    .debug_selector(move || format!("language-{id}"))
                    .cursor_pointer()
                    .rounded(px(6.))
                    .px(px(6.))
                    .py(px(5.))
                    .hover(|s| s.text_color(look.text))
                    .child(label)
                    .on_click(cx.listener(move |tune, _, _, cx| {
                        let lang = (id != "auto").then_some(id);
                        tune.model.update(cx, |m, cx| {
                            m.set_language(lang, cx);
                            m.sync_language(false);
                        });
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
            .child(size("smaller", "minus", t("Smaller", "Мельче"), less))
            .child(
                div()
                    .w(px(44.))
                    .text_center()
                    .child(format!("{}%", shape.scale)),
            )
            .child(size("larger", "plus", t("Larger", "Крупнее"), more))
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
        // No taller than the room under its button.
        let room = f32::from(window.viewport_size().height) - BAR - SEARCH - 14.;
        div()
            .id("tune")
            .w(px((if self.app { 390. } else { WIDTH }).min(
                (f32::from(window.viewport_size().width) - 20.).max(1.),
            )))
            .max_h(px(room.max(1.)))
            .p(px(13.))
            .flex()
            .flex_col()
            .text_size(px(SMALL))
            .when(self.app, |d| {
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .flex_none()
                        .pb(px(12.))
                        .child(
                            div()
                                .flex_1()
                                .text_size(px(16.))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .child(t("Settings", "Настройки")),
                        )
                        .child(
                            button("close-settings".into(), "x", t("Close", "Закрыть"), look)
                                .on_click(cx.listener(|tune, _, window, cx| {
                                    crate::over::close(&tune.model, window, cx)
                                })),
                        ),
                )
            })
            .when(!self.app, |d| d.child(self.tabs(look, cx)))
            .child(
                div()
                    .id(match self.section {
                        Section::List => "tune-list",
                        Section::Fonts => "tune-fonts",
                        Section::Language => "tune-language",
                    })
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .overflow_y_scroll()
                    .when(
                        self.section == Section::List && self.model.read(cx).terminal,
                        |d| {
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
                        },
                    )
                    .when(self.app && self.model.read(cx).terminal, |d| {
                        d.child(
                            div()
                                .id("fonts")
                                .debug_selector(|| "window-fonts".into())
                                .flex()
                                .flex_none()
                                .items_center()
                                .h(px(28.))
                                .gap(px(6.))
                                .cursor_pointer()
                                .rounded(px(6.))
                                .hover(|s| s.bg(look.hover))
                                .child(div().flex_1().child(t("Fonts", "Шрифты")))
                                .child(if feed::look::sans().as_ref() == feed::look::SANS {
                                    gpui::SharedString::from(t("System", "Системный"))
                                } else {
                                    feed::look::sans()
                                })
                                .child(icon("chevron-right", 12., look.dim))
                                .on_click(cx.listener(|tune, _, _, cx| {
                                    tune.model
                                        .update(cx, |_, cx| cx.emit(crate::Happened::Fonts))
                                })),
                        )
                    })
                    .when(self.app || self.section == Section::Language, |d| {
                        d.child(self.language(look, cx))
                    })
                    .when(self.section == Section::Language, |d| {
                        d.child(div().text_color(look.dim).py(px(6.)).child(t(
                            "Earlier messages keep their original language.",
                            "Прежние сообщения останутся на исходном языке.",
                        )))
                    })
                    .when(self.section == Section::Fonts, |d| {
                        d.children(self.model.read(cx).font_options.clone())
                    })
                    .children(self.model.read(cx).save_error.as_ref().map(|reason| {
                        div()
                            .flex_none()
                            .debug_selector(|| "settings-save-error".into())
                            .py(px(4.))
                            .text_color(look.bad)
                            .child(reason.clone())
                    }))
                    .when(self.app, |d| d.child(self.preferences(window, look, cx)))
                    .when(!self.app && self.section == Section::List, |d| {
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
                        d.child(looks)
                            .child(div().h(px(6.)))
                            .children(lines)
                            .child(all)
                            .child(self.foot(&shape, look, cx))
                    }),
            )
    }
}

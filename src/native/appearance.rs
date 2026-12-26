//! A pair of Herdr themes, chosen independently for light and dark windows.
use super::*;
use feed::lang::t;
use gpui::{IntoElement, Render, div, px};
use settings::Appearance;

pub(super) fn resolve(layout: &Value, appearance: WindowAppearance) -> Look {
    let dark = matches!(
        appearance,
        WindowAppearance::Dark | WindowAppearance::VibrantDark
    );
    let style: layout::Look = serde_json::from_value(layout.clone()).unwrap_or_default();
    let person = settings::load_person().unwrap_or_default();
    // The entire window is scaled once by GPUI, including the terminal and mods.
    let mut resolved = settings::Settings::compose(&person, &style, dark);
    resolved.zoom = 1.0;
    settings::set(resolved);
    let dark = !settings::theme_is_light(&settings::get().theme);
    let ui = mods::shared("kit.font")
        .and_then(|v| v["ui"].as_str().map(String::from))
        .unwrap_or_else(|| settings::get().ui_font_family.clone());
    feed::look::use_font(ui);
    let c = settings::color;
    Look {
        dark,
        back: c("chrome"),
        side: c("background"),
        raised: c("raised"),
        over: c("popover"),
        hover: c("hover"),
        selected: c("selected"),
        border: c("border"),
        focus: c("ring"),
        text: c("foreground"),
        muted: c("muted"),
        dim: c("dim"),
        works: c("accent"),
        background_job: c("ansi3"),
        asks: c("working"),
        bad: c("blocked"),
        good: c("ansi2"),
    }
}

struct Choice {
    name: String,
    dark: bool,
    swatches: Vec<gpui::Hsla>,
}
struct Themes {
    layout: Value,
    mode: Appearance,
    light: String,
    dark: String,
    choices: Vec<Choice>,
    error: Option<String>,
}

pub(super) fn open(model: &Entity<desk::Model>, layout: Value, window: &mut Window, cx: &mut App) {
    let person = match settings::load_person() {
        Ok(p) => p,
        Err(e) => return model.update(cx, |m, cx| m.say(e, cx)),
    };
    let current = settings::get();
    let mut light = current.theme_light.clone();
    let mut dark = current.theme_dark.clone();
    if settings::theme_is_light(&dark) {
        dark = settings::DEFAULT_DARK.into();
    }
    if !settings::theme_is_light(&light) {
        light = settings::DEFAULT_LIGHT.into();
    }
    let choices = settings::themes()
        .into_iter()
        .map(|(name, colors)| {
            let swatches = ["background", "foreground", "accent", "working", "blocked"]
                .iter()
                .filter_map(|key| colors.get(*key).and_then(|v| settings::parse_hex(v)))
                .collect();
            Choice {
                dark: !settings::theme_is_light(&name),
                name,
                swatches,
            }
        })
        .collect();
    over::open(
        model,
        "themes",
        over::Place::Center,
        window,
        cx,
        move |_, _| Themes {
            layout,
            mode: person.appearance,
            light,
            dark,
            choices,
            error: None,
        },
    );
}
impl Themes {
    fn choose(
        &mut self,
        mode: Appearance,
        index: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (mut light, mut dark) = (self.light.clone(), self.dark.clone());
        if let Some(choice) = index.and_then(|i| self.choices.get(i)) {
            if choice.dark {
                dark = choice.name.clone();
            } else {
                light = choice.name.clone();
            }
        }
        let theme = layout::ThemeChoice::Pair {
            light: light.clone(),
            dark: dark.clone(),
        };
        if let Err(e) = settings::remember_native_theme(mode, &theme) {
            self.error = Some(e.to_string());
            cx.notify();
            return;
        }
        self.mode = mode;
        self.light = light;
        self.dark = dark;
        self.error = None;
        resolve(&self.layout, window.appearance()).install(cx);
        cx.refresh_windows();
        cx.notify();
    }
}

impl Render for Themes {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = Look::of(cx);
        let mode = [
            ("system", t("System", "Система"), Appearance::System),
            ("light", t("Light", "Светлая"), Appearance::Light),
            ("dark", t("Dark", "Тёмная"), Appearance::Dark),
        ];
        let room = window.viewport_size();
        let mut body = div()
            .id("theme-options")
            .flex()
            .flex_col()
            .p(px(14.))
            .gap(px(5.))
            .w(px((f32::from(room.width) - 32.).clamp(120., 380.)))
            .max_h(px((f32::from(room.height) - 48.).max(100.)))
            .overflow_y_scroll()
            .text_size(px(13.))
            .text_color(look.text)
            .child(div().pb(px(6.)).child(t("Window theme", "Тема окна")))
            .child(div().flex().flex_none().gap(px(4.)).children(mode.map(
                |(key, label, value)| {
                    div()
                        .id(key)
                        .debug_selector(move || format!("appearance-{key}"))
                        .flex()
                        .flex_1()
                        .justify_center()
                        .rounded(px(7.))
                        .py(px(6.))
                        .when(self.mode == value, |d| d.bg(look.selected))
                        .cursor_pointer()
                        .hover(|s| s.bg(look.hover))
                        .child(label)
                        .on_click(
                            cx.listener(move |this, _, w, cx| this.choose(value, None, w, cx)),
                        )
                },
            )))
            .children(
                self.error
                    .as_ref()
                    .map(|e| div().text_color(look.bad).child(e.clone())),
            );
        for dark in [false, true] {
            let title = if dark {
                t("Dark themes", "Тёмные темы")
            } else {
                t("Light themes", "Светлые темы")
            };
            body = body.child(
                div()
                    .flex_none()
                    .pt(px(8.))
                    .text_color(look.muted)
                    .child(title),
            );
            for (index, choice) in self
                .choices
                .iter()
                .enumerate()
                .filter(|(_, c)| c.dark == dark)
            {
                let selected = if dark { &self.dark } else { &self.light };
                let on = &choice.name == selected;
                let id = format!("theme-{}", choice.name);
                body = body.child(
                    div()
                        .id(("theme", index))
                        .debug_selector(move || id)
                        .flex()
                        .flex_none()
                        .items_center()
                        .h(px(32.))
                        .gap(px(5.))
                        .px(px(6.))
                        .rounded(px(6.))
                        .hover(|s| s.bg(look.hover))
                        .cursor_pointer()
                        .child(div().flex_1().truncate().child(choice.name.clone()))
                        .children(choice.swatches.iter().map(|c| {
                            div()
                                .size(px(14.))
                                .rounded_full()
                                .border_1()
                                .border_color(look.border)
                                .bg(*c)
                        }))
                        .child(
                            div()
                                .w(px(17.))
                                .when(on, |d| d.child(feed::icons::icon("check", 13., look.works))),
                        )
                        .on_click(cx.listener(move |this, _, w, cx| {
                            let mode = if dark {
                                Appearance::Dark
                            } else {
                                Appearance::Light
                            };
                            this.choose(mode, Some(index), w, cx)
                        })),
                );
            }
        }
        body
    }
}

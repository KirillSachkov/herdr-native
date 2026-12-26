//! The icons of the window, built into it. Lucide 1.96.0 (`icons/LICENSE`),
//! the marks of the agents from Herdr's `defaults/icons` (LobeHub, MIT),
//! `spinner` drawn here.

use gpui::{
    AssetSource, Hsla, IntoElement, Result, SharedString, Styled, Svg, TimedTransformation,
    Transformation, px, svg,
};
use std::borrow::Cow;
use std::time::Duration;

macro_rules! icons {
    ($($name:literal,)*) => {
        const ICONS: &[(&str, &[u8])] = &[
            ("settings.svg", include_bytes!("../../../defaults/mods/workspace-chrome/settings.svg")),
            ("copilot.svg", include_bytes!("../../../defaults/icons/copilot.svg")),
            ("cursor.svg", include_bytes!("../../../defaults/icons/cursor.svg")),
            ("gemini.svg", include_bytes!("../../../defaults/icons/gemini.svg")),
            ("goose.svg", include_bytes!("../../../defaults/icons/goose.svg")),
            ("grok.svg", include_bytes!("../../../defaults/icons/grok.svg")),
            ("kimi.svg", include_bytes!("../../../defaults/icons/kimi.svg")),
            ("omp.svg", include_bytes!("../../../defaults/icons/omp.svg")),
            ("opencode.svg", include_bytes!("../../../defaults/icons/opencode.svg")),
            $((concat!($name, ".svg"), include_bytes!(concat!("../icons/", $name, ".svg")))),*
        ];
    };
}

icons![
    "arrow-down",
    "arrow-left",
    "arrow-right",
    "arrow-up",
    "bot",
    "brain",
    "check",
    "chevron-down",
    "chevron-left",
    "chevron-right",
    "circle-help",
    "circle-stop",
    "claude",
    "clock",
    "code",
    "codex",
    "copy",
    "corner-down-right",
    "cpu",
    "external-link",
    "file-text",
    "files",
    "folder",
    "folder-open",
    "folder-plus",
    "gauge",
    "git-branch",
    "git-compare",
    "globe",
    "image",
    "layers",
    "list-todo",
    "list-tree",
    "map",
    "message-square",
    "message-square-plus",
    "minus",
    "panel-left",
    "pencil",
    "pin",
    "pin-off",
    "play",
    "plus",
    "save",
    "search",
    "shield",
    "sliders-horizontal",
    "sparkles",
    "spinner",
    "square",
    "square-pen",
    "table-2",
    "terminal",
    "trash-2",
    "triangle-alert",
    "undo-2",
    "wrench",
    "x",
];

/// Gives GPUI the icons; the app is started with it.
pub struct Icons;

impl AssetSource for Icons {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let icon = ICONS.iter().find(|i| i.0 == path);
        Ok(icon.map(|i| Cow::Borrowed(i.1)))
    }

    fn list(&self, _: &str) -> Result<Vec<SharedString>> {
        Ok(ICONS.iter().map(|i| i.0.into()).collect())
    }
}

pub fn agent_mark(id: &str) -> &'static str {
    ICONS
        .iter()
        .find_map(|(name, _)| name.strip_suffix(".svg").filter(|s| *s == id))
        .unwrap_or("cpu")
}

pub fn icon(name: &str, size: f32, color: Hsla) -> Svg {
    let name = match name {
        "dsh" | "qwen" | "kilo" | "droid" | "auggie" | "cline" => "cpu",
        _ => name,
    };
    svg()
        .path(SharedString::from(format!("{name}.svg")))
        .size(px(size))
        .flex_none()
        .text_color(color)
}

/// Turns in the scene that is already there: the window is not drawn anew for it.
pub fn spinner(size: f32, color: Hsla) -> impl IntoElement {
    let turn =
        TimedTransformation::rotation(Duration::from_millis(1100), Transformation::default())
            // Enough for the eye; at the full rate of the screen it costs more than the words.
            .with_max_fps(20.);
    icon("spinner", size, color).with_timed_transformation(turn)
}

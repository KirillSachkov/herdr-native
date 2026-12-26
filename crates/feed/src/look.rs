//! Colours and sizes, the same for every part of the window.

use crate::code::Tone;
use gpui::{App, FontWeight, Global, Hsla, StyleRefinement, Styled, px, rems, rgb, rgba};
use gpui_base::text::{TextViewDefaults, TextViewStyle};
use gpui_base::{ScrollbarStyles, ScrollbarTheme, ScrollbarThumbStyle, Theme, ThemeAppearance};

/// The fonts of words and of code. On a Mac code is in the system's own SF
/// Mono: Geist Mono costs CoreText five times more a line, over a frame's budget.
pub const SANS: &str = ".SystemUIFont";
static UI: std::sync::OnceLock<String> = std::sync::OnceLock::new();
pub fn use_font(name: String) {
    if !name.trim().is_empty() {
        let _ = UI.set(name);
    }
}
pub fn sans() -> &'static str {
    UI.get().map_or(SANS, String::as_str)
}
#[cfg(target_os = "macos")]
pub const MONO: &str = ".AppleSystemUIFontMonospaced";
#[cfg(not(target_os = "macos"))]
pub const MONO: &str = "Geist Mono";

/// Makes the font of code known where the system has none; once for the application.
#[cfg(target_os = "macos")]
pub fn fonts(_: &App) {}
#[cfg(not(target_os = "macos"))]
pub fn fonts(cx: &App) {
    const FILE: &[u8] = include_bytes!("../../../assets/fonts/GeistMono-Variable.ttf");
    if let Err(e) = cx.text_system().add_fonts(vec![FILE.into()]) {
        eprintln!("the font of code: {e}");
    }
}

/// Text of a conversation, and what stands beside it.
pub const TEXT: f32 = 14.;
pub const SMALL: f32 = 12.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub dark: bool,
    pub back: Hsla,
    /// The list beside the conversation.
    pub side: Hsla,
    /// Messages, cards, the field.
    pub raised: Hsla,
    /// Menus and tooltips.
    pub over: Hsla,
    pub hover: Hsla,
    pub selected: Hsla,
    pub border: Hsla,
    /// The border of a field that has the keyboard.
    pub focus: Hsla,
    pub text: Hsla,
    pub muted: Hsla,
    pub dim: Hsla,
    pub works: Hsla,
    pub background_job: Hsla,
    pub asks: Hsla,
    pub bad: Hsla,
    pub good: Hsla,
}

impl Global for Look {}

struct Style(TextViewStyle);

impl Global for Style {}

impl Look {
    pub fn dark() -> Self {
        Self {
            dark: true,
            back: rgb(0x111113).into(),
            side: rgb(0x18181b).into(),
            raised: rgb(0x1e1e22).into(),
            over: rgb(0x242429).into(),
            hover: rgba(0xffffff0d).into(),
            selected: rgba(0xffffff17).into(),
            border: rgba(0xffffff17).into(),
            focus: rgba(0xffffff3d).into(),
            text: rgb(0xe9e9ec).into(),
            muted: rgb(0xa5a5ae).into(),
            dim: rgb(0x777781).into(),
            works: rgb(0x5b9dff).into(),
            background_job: rgb(0xe8833a).into(),
            asks: rgb(0xe6b450).into(),
            bad: rgb(0xf47c7c).into(),
            good: rgb(0x7fc98a).into(),
        }
    }

    pub fn light() -> Self {
        Self {
            dark: false,
            back: rgb(0xffffff).into(),
            side: rgb(0xf6f6f7).into(),
            raised: rgb(0xf4f4f5).into(),
            over: rgb(0xffffff).into(),
            hover: rgba(0x0000000a).into(),
            selected: rgba(0x00000013).into(),
            border: rgba(0x00000019).into(),
            focus: rgba(0x00000047).into(),
            text: rgb(0x1a1a1e).into(),
            muted: rgb(0x5d5d67).into(),
            dim: rgb(0x868690).into(),
            works: rgb(0x2a6be0).into(),
            background_job: rgb(0xe8833a).into(),
            asks: rgb(0xa86f00).into(),
            bad: rgb(0xc93636).into(),
            good: rgb(0x2b8a43).into(),
        }
    }

    /// What tells projects apart beside each other.
    pub fn hues(&self) -> [Hsla; 8] {
        let all = match self.dark {
            true => [
                0x5b9dff, 0xc08bf0, 0x7fc98a, 0xe6b450, 0x5cc6cf, 0xf47c7c, 0xe3814f, 0xd9649a,
            ],
            false => [
                0x2a6be0, 0x8a4fd0, 0x2b8a43, 0xa86f00, 0x0e7f8c, 0xc93636, 0xc2571e, 0xb93d78,
            ],
        };
        all.map(|c| rgb(c).into())
    }

    /// The colour of a part of code.
    pub fn tone(&self, tone: Tone) -> Hsla {
        match tone {
            Tone::Word => self.hues()[1],
            Tone::Text | Tone::Added => self.good,
            Tone::Number => self.hues()[6],
            Tone::Note => self.dim,
            Tone::Kind => self.asks,
            Tone::Call => self.works,
            Tone::Name => self.hues()[4],
            Tone::Removed => self.bad,
        }
    }

    pub fn of(cx: &App) -> Self {
        *cx.global::<Self>()
    }

    /// Makes it the look of the window, also for the parts that GPUI Kit draws.
    pub fn install(self, cx: &mut App) {
        cx.set_global(self);
        let theme = Theme::global_mut(cx);
        theme.appearance = match self.dark {
            true => ThemeAppearance::Dark,
            false => ThemeAppearance::Light,
        };
        let colors = &mut theme.tokens.colors;
        (colors.background, colors.foreground) = (self.back, self.text);
        (colors.surface, colors.surface_foreground) = (self.over, self.text);
        (colors.muted, colors.muted_foreground) = (self.raised, self.muted);
        (colors.accent, colors.accent_foreground) = (self.selected, self.text);
        (colors.border, colors.input, colors.ring) = (self.border, self.border, self.focus);
        // Links are drawn in it.
        colors.primary = self.works;
        colors.primary_foreground = self.back;
        colors.destructive = self.bad;
        (theme.tokens.typography.sans, theme.tokens.typography.mono) = (sans().into(), MONO.into());
        let thumb = |color: Hsla| {
            move |s: ScrollbarThumbStyle| s.width(px(6.)).inset(px(3.)).radius(px(3.)).bg(color)
        };
        let bars = ScrollbarStyles::default()
            .thumb(thumb(self.dim.opacity(0.4)))
            .thumb_hover(thumb(self.dim.opacity(0.7)))
            .thumb_active(thumb(self.dim));
        theme.scrollbar = ScrollbarTheme::new().with_styles(bars);
        let style = self.style(theme);
        cx.set_global(Style(style.clone()));
        TextViewDefaults::new().with_style(style).install(cx);
    }

    /// How the agent's words are drawn.
    pub fn words(cx: &App) -> TextViewStyle {
        cx.global::<Style>().0.clone()
    }

    fn style(self, theme: &Theme) -> TextViewStyle {
        let plain = StyleRefinement::default;
        let cell = plain().px_3().py(px(7.)).border_color(self.border);
        TextViewStyle::from_theme(theme)
            .with_paragraph_gap(rems(0.6))
            .with_heading(|level| {
                let size = match level {
                    1 => 20.,
                    2 => 17.,
                    3 => 15.5,
                    _ => TEXT,
                };
                StyleRefinement::default()
                    .text_size(px(size))
                    .font_weight(FontWeight::SEMIBOLD)
            })
            .with_code_background(self.selected)
            // The head's style is its row's: the cells bring the spaces themselves.
            .with_table_head(
                plain()
                    .bg(self.hover)
                    .border_color(self.border)
                    .font_weight(FontWeight::MEDIUM),
            )
            .with_table_cell(cell)
    }
}

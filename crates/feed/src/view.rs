use crate::{Change, Row, Rows};
use gpui::{
    AnyElement, App, Context, FollowMode, IntoElement, ListAlignment, ListState, ParentElement,
    Render, SharedString, StyleRefinement, Styled, Window, div, list, prelude::FluentBuilder, px,
    relative,
};
use gpui_base::{TextView, TextViewStyle, Theme};

/// How far past the screen rows are made ready.
const AHEAD: f32 = 400.;
/// The widest a line of words gets.
const WIDTH: f32 = 740.;

/// Draws a conversation and follows its end until the person scrolls away.
pub struct Feed {
    rows: Rows,
    list: ListState,
}

impl Feed {
    pub fn new(rows: Rows) -> Self {
        let list = ListState::new(rows.len(), ListAlignment::Top, px(AHEAD));
        list.set_follow_mode(FollowMode::Tail);
        list.scroll_to_end();
        Self { rows, list }
    }

    pub fn list(&self) -> &ListState {
        &self.list
    }

    pub fn rows(&self) -> &Rows {
        &self.rows
    }

    /// Lets something happen in the conversation and tells the list which rows it touched.
    pub fn change(&mut self, cx: &mut Context<Self>, happen: impl FnOnce(&mut Rows) -> Change) {
        let Change { old, new } = happen(&mut self.rows);
        // A row that only grew keeps its place and its height until it is measured again.
        let same = old.len().min(new);
        if same > 0 {
            self.list.remeasure_items(old.start..old.start + same);
        }
        if old.len() != new {
            self.list.splice(old.start + same..old.end, new - same);
        }
        cx.notify();
    }

    fn row(&self, index: usize, cx: &App) -> AnyElement {
        let theme = Theme::global(cx);
        let colors = theme.tokens.colors;
        let row = match self.rows.get(index) {
            Row::Message(text) => div().flex().justify_end().py_2().child(
                div()
                    .max_w(relative(0.8))
                    .px_3()
                    .py_2()
                    .rounded_lg()
                    .bg(colors.muted)
                    .child(SharedString::from(text)),
            ),
            Row::Prose(text) => div()
                .py(px(6.))
                .line_height(relative(1.6))
                .child(TextView::markdown(("block", index), text)),
            Row::Code {
                language,
                lines,
                first,
                last,
            } => {
                // The pieces of a block share one frame, drawn here.
                let bare = StyleRefinement::default().border_0().px_0().pb_0();
                let bare = if *first { bare } else { bare.pt_0() };
                let language = if *first { language } else { "" };
                let text =
                    TextView::markdown(("code", index), format!("```{language}\n{lines}\n```"))
                        .style(TextViewStyle::from_theme(&theme).with_code_block(bare));
                let frame = div()
                    .bg(colors.muted)
                    .px_4()
                    .when(*first, |d| d.rounded_t_lg())
                    .when(*last, |d| d.pb(px(14.)).rounded_b_lg());
                div()
                    .when(*first, |d| d.pt(px(6.)))
                    .when(*last, |d| d.pb(px(6.)))
                    .child(frame.child(text))
            }
            Row::Step { name, about } => div()
                .flex()
                .gap_2()
                .py_1()
                .text_sm()
                .text_color(colors.muted_foreground)
                .child(SharedString::from(name))
                .child(div().truncate().child(SharedString::from(about))),
        };
        div()
            .w_full()
            .flex()
            .justify_center()
            .child(div().w_full().max_w(px(WIDTH)).px_4().child(row))
            .into_any_element()
    }
}

impl Render for Feed {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let feed = cx.entity();
        let colors = Theme::global(cx).tokens.colors;
        div()
            .size_full()
            .bg(colors.background)
            .text_color(colors.foreground)
            .child(
                list(self.list.clone(), move |index, _, cx| {
                    feed.read(cx).row(index, cx)
                })
                .size_full(),
            )
    }
}

//! What the person said.

use super::bits::*;
use super::pictures::Shot;
use super::*;

impl Feed {
    pub(super) fn said(
        &self,
        index: usize,
        id: &str,
        at: Time,
        said: &Said,
        whole: Option<bool>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = Look::of(cx);
        let more = whole.map(|whole| {
            let words = match whole {
                true => t("Collapse", "Свернуть"),
                false => t("Show in full", "Показать целиком"),
            };
            quiet(("more", index), look)
                .child(words.to_owned())
                .on_click(cx.listener(move |feed, _, _, cx| feed.flip(index, cx)))
        });
        let (pictures, files): (Vec<_>, Vec<_>) =
            said.files.iter().partition(|f| places::is_picture(f));
        let tall = if pictures.len() > 1 { 140. } else { 220. };
        let pictures = (!pictures.is_empty()).then(|| {
            let row = pictures.into_iter().map(|p| Shot::of(p)).collect();
            self.shots(row, at, tall, cx)
        });
        let files: Vec<_> = files
            .into_iter()
            .enumerate()
            .map(|(n, path)| {
                let open = path.clone();
                chip(named(id, &format!("file-{n}")), acts::name(path), look)
                    .on_click(cx.listener(move |feed, _, _, cx| feed.open(&open, cx)))
            })
            .collect();
        let late = (said.mid && said.reached == Reached::Sent).then(|| {
            let words = t("The agent hasn't read it yet", "Агент ещё не прочитал");
            let why = t(
                "It reads between its steps: a long command holds it up",
                "Он читает между шагами: долгая команда его задерживает",
            );
            small(look)
                .id(named(id, "late"))
                .debug_selector(|| format!("late-{id}"))
                .flex()
                .items_center()
                .gap(px(6.))
                .tooltip(says(why.to_owned()))
                .child(icon("clock", 12., look.dim))
                .child(words.to_owned())
        });
        let unsure = (said.reached == Reached::Unsure).then(|| {
            let words = t(
                "It is not known whether the agent got it",
                "Неизвестно, дошло ли до агента",
            );
            small(look).child(words.to_owned())
        });
        // One on its way can only be taken back from the queue.
        let acts = (said.reached != Reached::Sent).then(|| {
            let words = said.text.clone();
            let tip = t("Copy", "Копировать");
            let copy = (!words.is_empty()).then(|| {
                let key: SharedString = format!("{id}-said").into();
                self.copy_button(key, tip, look, cx, move |_| words.clone())
            });
            let anew =
                (self.goes_back && said.turn.is_some()).then(|| {
                    let message = Message {
                        id: id.to_owned(),
                        text: said.text.clone(),
                        files: said.files.clone(),
                        now: false,
                    };
                    let tip = t("Edit and start from here", "Изменить и начать отсюда");
                    button(named(id, "rewrite"), "pencil", tip, look)
                        .debug_selector(|| format!("rewrite-{}", message.id))
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.emit(FeedEvent::Rewrite(message.clone()))
                        }))
                });
            div()
                .flex()
                .gap(px(2.))
                .h(px(26.))
                .mt(px(-4.))
                .mb(px(-4.))
                .invisible()
                .group_hover("said", |s| s.visible())
                .children(copy)
                .children(anew)
        });
        div()
            .group("said")
            .debug_selector(|| format!("said-{id}"))
            .flex()
            .flex_col()
            .items_end()
            .gap(px(7.))
            .pt(px(18.))
            .pb(px(if acts.is_some() { 0. } else { 10. }))
            .children(pictures)
            .when(!files.is_empty(), |d| {
                d.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .justify_end()
                        .gap_2()
                        .children(files),
                )
            })
            .when(!said.text.is_empty(), |d| {
                let words = self.told(id, &said.text, whole, cx);
                d.child(
                    div()
                        .max_w(relative(0.82))
                        .px(px(14.))
                        .py(px(9.))
                        .rounded(px(16.))
                        .bg(look.raised)
                        .line_height(relative(1.5))
                        .child(words)
                        .children(more),
                )
            })
            .children(late)
            .children(unsure)
            .children(acts)
            .into_any_element()
    }
}

/// One new line is a new line in a message of the person, not a space.
pub(super) fn hard_breaks(text: &str) -> String {
    let (mut out, mut code) = (String::new(), false);
    let mut lines = text.lines().peekable();
    while let Some(line) = lines.next() {
        let fence = line.trim_start().starts_with("```");
        code ^= fence;
        out.push_str(line);
        let Some(next) = lines.peek() else { break };
        if !code && !fence && !line.trim().is_empty() && !next.trim().is_empty() {
            out.push_str("  ");
        }
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_line_stays_one_in_a_message() {
        assert_eq!(hard_breaks("a\nb\n\nc"), "a  \nb\n\nc");
        assert_eq!(
            hard_breaks("a\n```\nx\ny\n```\nb"),
            "a  \n```\nx\ny\n```\nb"
        );
    }
}

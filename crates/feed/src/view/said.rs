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
            small(look)
                .flex()
                .items_center()
                .gap(px(6.))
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
        div()
            .flex()
            .flex_col()
            .items_end()
            .gap(px(7.))
            .pt(px(18.))
            .pb(px(10.))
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
            .into_any_element()
    }
}

/// The part of a long message that is shown at first.
pub(super) fn beginning(text: &str) -> String {
    let lines: Vec<&str> = text.lines().take(12).collect();
    let some: String = lines.join("\n").chars().take(800).collect();
    format!("{}…", some.trim_end())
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

    #[test]
    fn a_long_message_shows_its_beginning() {
        assert_eq!(beginning(&"line\n".repeat(20)).lines().count(), 12);
    }
}

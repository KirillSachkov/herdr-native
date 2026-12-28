//! Stable run header, links to failed steps and conservative command names.
// Behaviour adapted from KirillSachkov/herdr-kit@89fb043aebce6fcac42a947766b7d8710bc76cc5
// (herdr/mods/kit/talk.js and turn.js, MIT, licenses/herdr-kit-MIT.txt).
use super::*;
use crate::rows::Activity;

/// A saved description always wins. Only familiar, single commands get
/// a short purpose, with their original first line still alongside.
pub(super) fn purpose(act: &Act) -> Option<&'static str> {
    let Act::Run { command, about } = act else {
        return None;
    };
    if (!about.is_empty() && about != command)
        || command.contains([';', '&', '|', '`', '$', '<', '>', '\n', '\r'])
    {
        return None;
    }
    let mut parts = command.split_whitespace();
    let name = parts.next()?;
    let verb = parts.next();
    let action = if verb == Some("run") {
        parts.next()
    } else {
        verb
    };
    Some(
        match (name, action) {
            ("npm" | "bun" | "pnpm" | "yarn" | "cargo" | "go", Some("test")) | ("pytest", _) => {
                tr::RUN_TESTS
            }
            ("npm" | "bun" | "pnpm" | "yarn" | "cargo", Some("build")) => tr::BUILD_PROJECT,
            ("rg" | "grep", _) if verb.is_some() => tr::SEARCH_FILES,
            ("git", _) if matches!(verb, Some("diff" | "status")) => tr::CHECK_CHANGES,
            ("git", _) if verb == Some("log") => tr::READ_COMMIT_HISTORY,
            _ => return None,
        }
        .get(),
    )
}

impl Feed {
    pub(in crate::view) fn group(
        &self,
        index: usize,
        row: Row,
        open: bool,
        look: Look,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let info = self.rows.activity(row);
        let current = self.rows.current_step(row, &info);
        let (title, tip) = match current.map(|i| &i.body) {
            Some(Body::Step(step)) => {
                let raw = acts::title(&step.act, &self.folder).1;
                (purpose(&step.act).unwrap_or(&raw).to_owned(), raw)
            }
            Some(_) => (tr::THINKING.get().into(), info.label.clone()),
            None => (info.label.clone(), info.label.clone()),
        };
        let count = current.map(|_| tr::STEPS_COUNT.show(info.count));
        let mark = if open {
            "chevron-down"
        } else {
            "chevron-right"
        };
        let label = count
            .as_ref()
            .map_or_else(|| title.clone(), |n| format!("{title} · {n}"));
        let toggle = quiet(("group", index), look)
            .aria_label(label)
            .aria_expanded(open)
            .debug_selector(|| format!("line: {title}"))
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .h(px(26.))
            .gap(px(7.))
            .text_size(px(13.))
            .text_color(look.muted)
            .tooltip(says(tip))
            .on_click(cx.listener(move |feed, _, _, cx| feed.flip(index, cx)))
            .child(icon(mark, 12., look.dim))
            .when(info.running.is_some(), |line| {
                line.child(spinner(12., look.works))
            })
            .child(div().min_w_0().truncate().child(self.marked(title, look)))
            .children(count.map(|n| {
                small(look)
                    .flex_none()
                    .debug_selector(|| format!("steps: {n}"))
                    .child(n)
            }));
        let line = div().flex().gap(px(12.)).items_center().child(toggle);
        line.when(!open, |line| {
            line.children(self.failure(index, &info, look, cx))
        })
        .into_any_element()
    }

    pub(super) fn failure(
        &self,
        index: usize,
        info: &Activity,
        look: Look,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<gpui::Div>> {
        let item = self.rows.item(info.target?)?;
        let Body::Step(step) = &item.body else {
            return None;
        };
        let id = item.id.clone();
        let label = if info.retried {
            tr::RETRY_PASSED.get().to_owned()
        } else {
            tr::FAILURES_COUNT.show(info.failed)
        };
        let title = acts::title(&step.act, &self.folder).1;
        let hint = format!("{} · {title}", tr::OPEN_FAILED_STEP.get());
        let (mark, color) = if info.retried {
            ("check", look.muted)
        } else {
            ("triangle-alert", look.bad)
        };
        Some(
            quiet(("failure", index), look)
                .aria_label(format!("{label} · {hint}"))
                .debug_selector(|| format!("failure: {label}"))
                .tooltip(says(hint))
                .flex()
                .flex_none()
                .items_center()
                .gap(px(4.))
                .h(px(24.))
                .text_color(color)
                .on_click(cx.listener(move |feed, _, _, cx| {
                    feed.show_step(&id, cx);
                }))
                .child(icon(mark, 12., color))
                .child(label)
                .child(icon("chevron-right", 11., color)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_simple_undescribed_command_gets_a_purpose() {
        let command = |command: &str, about: &str| Act::Run {
            command: command.into(),
            about: about.into(),
        };
        let cases = [
            ("npm run test -- --watch", "Run tests"),
            ("bun test src/cart.ts", "Run tests"),
            ("go test ./...", "Run tests"),
            ("pytest", "Run tests"),
            ("rg cart", "Search files"),
            ("grep -Fi shop", "Search files"),
            ("git status --short", "Check changes"),
            ("git diff --stat", "Check changes"),
            ("git log -2", "Read commit history"),
            ("cargo build", "Build project"),
            ("pnpm run build", "Build project"),
        ];
        for (raw, expected) in cases {
            assert_eq!(purpose(&command(raw, "")), Some(expected));
            assert_eq!(purpose(&command(raw, "Verify shopping cart")), None);
        }
        for raw in [
            "go build",
            "git run diff",
            "rg",
            "npm run pretest",
            "shop test",
            "git status | head",
            "npm test && npm run build",
            "cargo test\ncd ..",
            "pytest $FILES",
            "git diff > patch",
            "go test; echo done",
        ] {
            assert_eq!(purpose(&command(raw, "")), None, "{raw}");
        }
        lang::using(true, || {
            assert_eq!(
                purpose(&command("git diff", "")),
                Some("Проверка изменений")
            );
        });
    }
}

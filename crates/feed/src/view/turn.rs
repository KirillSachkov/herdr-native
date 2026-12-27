//! What stands around the work of a turn: how it goes, how it ended, what it changed.

use super::bits::*;
use super::*;

impl Feed {
    pub(super) fn working(&self, row: Row, look: Look) -> AnyElement {
        let line = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .h(px(34.))
            .text_size(px(SMALL))
            .text_color(look.dim);
        if self.head.status == Status::Blocked {
            let words = t("Needs you", "Ждёт тебя");
            return line
                .id("waiting-for-answer")
                .role(gpui::Role::Status)
                .aria_label(words)
                .debug_selector(|| "works: asks".into())
                .child(icon("is-blocked", 15., look.asks))
                .tooltip(says(words.into()))
                .into_any_element();
        }
        if let Some(hold) = &self.head.hold {
            let words = acts::hold(hold, now());
            let color = match hold {
                Hold::Retry { .. } | Hold::Silent => look.bad,
                Hold::Compact => look.dim,
            };
            let tip = match hold {
                Hold::Retry { why, detail, .. } => {
                    detail.as_deref().unwrap_or_else(|| acts::retry_reason(why))
                }
                _ => &words,
            };
            let mark = match hold {
                Hold::Retry { .. } => icon("is-failed", 15., color).into_any_element(),
                _ => spinner(15., color).into_any_element(),
            };
            return line
                .id("turn-hold")
                .role(gpui::Role::Status)
                .aria_label(words.clone())
                .aria_description(tip.to_owned())
                .tooltip(says(tip.to_owned()))
                .debug_selector(|| format!("works: {words}"))
                .child(mark)
                .child(div().min_w_0().truncate().text_color(color).child(words))
                .into_any_element();
        }
        // From the message; an answer that began by itself, from its first step.
        let last = row.place.saturating_sub(1);
        let mut since = self.head.since;
        for place in (self.rows.start()..=last).rev() {
            let Some(item) = self.rows.item(place) else {
                break;
            };
            if item.over {
                break;
            }
            since = item.at;
            if matches!(item.body, Body::User(_)) {
                break;
            }
        }
        let ms = now().saturating_sub(since);
        let words = (ms >= 2_000).then(|| running(ms));
        line.debug_selector(|| format!("works: {}", words.as_deref().unwrap_or("")))
            .id("turn-progress")
            .role(gpui::Role::Status)
            .aria_label(t("Working", "Работает"))
            .child(spinner(15., look.works))
            .children(words)
            .into_any_element()
    }

    pub(super) fn error(
        &self,
        row: Row,
        item: &Item,
        look: Look,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Body::Error(problem) = &item.body else {
            return div().into_any_element();
        };
        let words = acts::problem(problem, &self.agent, clock);
        let last = self.rows.item(row.place + 1).is_none();
        let again = (last && self.head.status == Status::Idle).then(|| {
            let (mut said, mut worked) = (None, false);
            for item in self.rows.turn_of_item(row.place) {
                match &item.body {
                    Body::User(message) => said = Some((&item.id, message)),
                    Body::Text { .. } | Body::Step(_) => worked = true,
                    _ => {}
                }
            }
            let said = said.filter(|_| !worked);
            let words = match said {
                Some(_) => t("Try again", "Повторить"),
                None => t("Continue", "Продолжить"),
            };
            let go_on = t(
                "Go on from where you stopped",
                "Продолжай с того места, где остановился",
            );
            let again = FeedEvent::Again {
                instead: said
                    .filter(|(_, said)| self.can_forget(row, said))
                    .map(|s| s.0.to_owned()),
                text: said.map_or(go_on.to_owned(), |(_, s)| s.text.clone()),
                files: said.map_or(vec![], |(_, s)| s.files.clone()),
            };
            let another = self.alternative.as_ref().map(|(id, name)| {
                let target = id.clone();
                let event = FeedEvent::ContinueWith {
                    agent: id.clone(),
                    text: said.map_or_else(|| go_on.to_owned(), |(_, s)| s.text.clone()),
                    files: said.map_or_else(Vec::new, |(_, s)| s.files.clone()),
                };
                let label = format!("{} {name}", t("Continue with", "Продолжить с"));
                quiet(named(&item.id, "continue"), look)
                    .aria_label(label.clone())
                    .debug_selector(move || format!("continue-with-{target}"))
                    .child(crate::icons::glyph(
                        crate::icons::agent_mark(id),
                        14.,
                        look.muted,
                        look,
                    ))
                    .child(label)
                    .on_click(cx.listener(move |_, _, _, cx| cx.emit(event.clone())))
            });
            div()
                .flex()
                .flex_wrap()
                .gap(px(5.))
                .child(
                    quiet(named(&item.id, "again"), look)
                        .aria_label(words)
                        .debug_selector(|| format!("again: {words}"))
                        .child(words.to_owned())
                        .on_click(cx.listener(move |_, _, _, cx| cx.emit(again.clone()))),
                )
                .when_some(
                    match &problem.why {
                        Why::SignIn { agent, .. } if self.terminal => Some(agent.clone()),
                        _ => None,
                    },
                    |d, agent| {
                        d.child(
                            quiet(named(&item.id, "login"), look)
                                .aria_label(t("Log in", "Войти"))
                                .debug_selector(|| "agent-login".into())
                                .child(icon("terminal", 14., look.muted))
                                .child(t("Log in", "Войти"))
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    cx.emit(FeedEvent::Login(agent.clone()))
                                })),
                        )
                    },
                )
                .children(another)
        });
        div()
            .debug_selector(|| format!("fault: {words}"))
            .py(px(6.))
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(10.))
                    .p(px(12.))
                    .rounded(px(12.))
                    .border_1()
                    .border_color(look.bad.opacity(0.35))
                    .bg(look.bad.opacity(0.07))
                    .child(div().pt(px(3.)).child(icon("is-failed", 14., look.bad)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .items_start()
                            .gap(px(6.))
                            .child(words)
                            .children(again),
                    ),
            )
            .into_any_element()
    }

    /// Whether the agent can go on as if a message had not been sent: it knows
    /// the turn, or has heard nothing before it.
    fn can_forget(&self, row: Row, said: &Said) -> bool {
        let first = row.place + 1 - self.rows.turn_of_item(row.place).count();
        let heard = |place| {
            self.rows.item(place).is_some_and(|i| match &i.body {
                Body::User(said) => said.reached == Reached::Taken,
                body => !matches!(body, Body::Error(_) | Body::Note(_)),
            })
        };
        let is_first = self.rows.start() == 0 && !(0..first).any(heard);
        self.goes_back && (said.turn.is_some() || is_first)
    }

    pub(super) fn files(
        &self,
        index: usize,
        row: Row,
        all: bool,
        look: Look,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let files = changed(self.rows.turn(row.place));
        let shown = if all { files.len() } else { files.len().min(4) };
        let rest = files.len() - shown;
        let count = |color: Hsla, mark: &str, n: u32| {
            (n > 0).then(|| div().text_color(color).child(format!("{mark}{n}")))
        };
        let chips = files[..shown].iter().map(|(path, added, removed)| {
            let open = (*path).to_owned();
            chip(
                ("changed", index * 1000 + added_id(path)).into(),
                acts::name(path),
                look,
            )
            .children(count(look.good, "+", *added))
            .children(count(look.bad, "−", *removed))
            .debug_selector(|| format!("changed: {path} +{added} −{removed}"))
            .on_mouse_up(gpui::MouseButton::Right, Self::file_menu(open.clone(), cx))
            .on_click(cx.listener(move |feed, _, _, cx| {
                let path = places::resolve(&feed.folder, &open);
                cx.emit(FeedEvent::Change(path));
            }))
        });
        let chips: Vec<_> = chips.collect();
        let more = (rest > 0).then(|| {
            let label = format!("{} {rest}", t("More:", "Ещё:"));
            quiet(("more-files", index), look)
                .aria_label(label.clone())
                .debug_selector(|| "more-files".into())
                .child(label)
                .on_click(cx.listener(move |feed, _, _, cx| feed.flip(index, cx)))
        });
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(6.))
            .py(px(6.))
            .children(chips)
            .children(more)
            .into_any_element()
    }

    /// The words after the last step of the turn that begins at a place.
    pub(super) fn answer(&self, from: usize) -> String {
        let mut words = vec![];
        for place in from.. {
            // The answer: what was said after the last step.
            match self.rows.item(place) {
                None => break,
                Some(i) if place > from && matches!(i.body, Body::User(_)) => break,
                Some(i) if matches!(i.body, Body::Step(_) | Body::Thought { .. }) => words.clear(),
                Some(i) if matches!(i.body, Body::Text { .. }) => {
                    words.extend(self.rows.words(place).map(|w| w.all()));
                    if i.over {
                        break;
                    }
                }
                _ => {}
            }
        }
        words.join("\n\n")
    }

    pub(super) fn foot(
        &self,
        row: Row,
        item: &Item,
        look: Look,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let key: SharedString = format!("{}-answer", item.id).into();
        let at = time(self.rows.turn(row.place)).map_or(0, |t| t.1);
        let from = row.place;
        // A copy ends where the next turn begins; a message on the way began none.
        let next = self.rows.item(from + self.rows.turn(from).count());
        let before = match next.map(|i| (&i.id, &i.body)) {
            None => Some(None),
            Some((id, Body::User(said))) if said.turn.is_some() => Some(Some(id.clone())),
            Some(_) => None,
        };
        let copy = before.filter(|_| self.goes_back).map(|before| {
            let tip = match before {
                None => t("Continue in a copy", "Продолжить в копии"),
                Some(_) => t("Continue from here in a copy", "Продолжить отсюда в копии"),
            };
            button(named(&item.id, "branch"), "git-branch", tip, look)
                .debug_selector(|| format!("copy-{}", item.id))
                .on_click(cx.listener(move |_, _, _, cx| {
                    cx.emit(FeedEvent::Copy {
                        before: before.clone(),
                    })
                }))
        });
        let tip = t("Copy the answer", "Скопировать ответ");
        div()
            .flex()
            .items_center()
            .gap(px(4.))
            // As high as the row that says the agent works: its end moves nothing.
            .h(px(34.))
            .ml(px(-6.))
            .when(!self.rows.is_last(row.place), |d| d.opacity(0.6))
            .debug_selector(|| format!("foot-{}: {}", item.id, clock(at)))
            .child(self.copy_button(key, tip, look, cx, move |feed| feed.answer(from)))
            .children(copy)
            .child(small(look).child(clock(at)))
            .into_any_element()
    }
}

/// Apart from the others of one turn, whatever comes and goes before it.
pub(super) fn added_id(path: &str) -> usize {
    path.bytes().fold(7, |n, b| (n * 31 + b as usize) % 997)
}

pub(super) fn note(item: &Item, look: Look) -> AnyElement {
    let Body::Note(note) = &item.body else {
        return div().into_any_element();
    };
    let rule = || div().flex_1().h(px(1.)).bg(look.border);
    small(look)
        .debug_selector(|| format!("note: {}", acts::note(note)))
        .flex()
        .items_center()
        .gap(px(10.))
        .py(px(8.))
        .child(rule())
        .child(
            div()
                .max_w(relative(0.8))
                .text_center()
                .child(acts::note(note)),
        )
        .child(rule())
        .into_any_element()
}

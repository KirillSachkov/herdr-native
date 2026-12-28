//! Work settings share the limits popover. Merely asking for a plan or
//! refreshing its percentage can never schedule an agent turn.
use super::*;
use crate::menu::Press as _;
use gpui::{App, Div, KeyDownEvent, Role, Stateful};
use talk::wire::{LargeCommand, Request, WorkSettings};

fn memory(info: &LargeCommand) -> String {
    format!("{} · {} {}", info.name, info.mib, tr::WORK_MIB.get())
}

pub(super) fn badge(model: &Model, look: Look) -> Option<AnyElement> {
    let (label, glyph, color) = if let Some(warning) = &model.work.warning {
        (memory(warning), "triangle-alert", look.bad)
    } else if !model.work.resumes.is_empty() {
        (
            format!("{} – {}", tr::WORK_CLOCK.get(), model.work.resumes.len()),
            "clock",
            look.works,
        )
    } else {
        return None;
    };
    Some(
        div()
            .id("work-badge")
            .debug_selector(|| "work-badge".into())
            .aria_label(label.clone())
            .child(icon(glyph, 13., color))
            .tooltip(move |_, cx| cx.new(|_| Tip(label.clone().into())).into())
            .into_any_element(),
    )
}

fn button(
    id: &'static str,
    label: &str,
    look: Look,
    activate: impl Fn(&mut Window, &mut App) + Clone + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .debug_selector(|| id.into())
        .tab_index(0)
        .role(Role::Button)
        .aria_label(label.to_owned())
        .flex()
        .items_center()
        .justify_center()
        .min_h(px(26.))
        .px(px(4.))
        .rounded(px(7.))
        .cursor_pointer()
        .text_color(look.text)
        .hover(|style| style.bg(look.hover))
        .focus_visible(|style| style.bg(look.focus).text_color(look.over))
        .child(label.to_owned())
        .on_press(activate.clone())
        .on_key_down(move |event: &KeyDownEvent, window, cx| {
            if matches!(event.keystroke.key.as_str(), "enter" | "space") && !event.is_held {
                window.prevent_default();
                cx.stop_propagation();
                activate(window, cx);
            }
        })
}

impl Limits {
    fn choice(&self, id: &'static str, label: &str, look: Look, request: Request) -> Stateful<Div> {
        let model = self.model.clone();
        button(id, label, look, move |_, cx| {
            let model = model.read(cx);
            if !model.restarting() {
                model.ask(request.clone());
            }
        })
    }

    fn warning(&self, info: &LargeCommand, look: Look, cx: &Context<Self>) -> AnyElement {
        let name = self
            .model
            .read(cx)
            .desk
            .row(&info.chat)
            .map(|r| crate::words::called(&r.title))
            .unwrap_or_default();
        let here = cx.weak_entity();
        let mut line = div().flex().items_center().gap(px(5.));
        let confirm = self.confirming.as_ref() == Some(&info.token);
        if confirm {
            let request = Request::StopLarge {
                chat: info.chat.clone(),
                token: info.token.clone(),
            };
            line = line
                .child(button(
                    "work-cancel-stop",
                    tr::CANCEL.get(),
                    look,
                    move |_, cx| {
                        let _ = here.update(cx, |limits, cx| {
                            limits.confirming = None;
                            cx.notify();
                        });
                    },
                ))
                .child(
                    self.choice("work-confirm-stop", tr::STOP.get(), look, request)
                        .text_color(look.bad),
                );
        } else {
            let token = info.token.clone();
            line = line.child(button(
                "work-ask-stop",
                tr::WORK_STOP.get(),
                look,
                move |_, cx| {
                    let _ = here.update(cx, |limits, cx| {
                        limits.confirming = Some(token.clone());
                        cx.notify();
                    });
                },
            ));
        }
        div()
            .flex()
            .flex_none()
            .flex_col()
            .gap(px(3.))
            .child(div().truncate().text_color(look.bad).child(memory(info)))
            .child(div().truncate().child(name))
            .when(confirm, |d| d.child(tr::WORK_CONFIRM.get()))
            .child(line)
            .into_any_element()
    }

    fn continuation(&self, look: Look, cx: &Context<Self>) -> Option<AnyElement> {
        let model = self.model.read(cx);
        let open = model.here()?;
        let row = model.desk.row(&open.chat)?;
        let expected = Box::new(row.interruption()?);
        let armed = model.work.resumes.get(&open.chat).copied();
        let (id, label, until) = if let Some(at) = armed {
            (
                "work-cancel-resume",
                format!("{} · {}", tr::WORK_CANCEL.get(), moment(at)),
                None,
            )
        } else {
            let head = &open.head;
            if !head.queue.is_empty()
                || !head.jobs.is_empty()
                || !head.asks.is_empty()
                || head.hold.is_some()
            {
                return None;
            }
            let rows = open.feed.read(cx).latest();
            let at = talk::wire::limit_until(rows.item(rows.end().checked_sub(1)?)?)?;
            if at <= now() {
                return None;
            }
            (
                "work-resume",
                format!("{} {}", tr::WORK_AFTER_LIMIT.get(), moment(at)),
                Some(at),
            )
        };
        let request = Request::ContinueAfterLimit {
            chat: open.chat.clone(),
            expected,
            until,
            russian: feed::lang::is_russian(),
        };
        Some(
            div()
                .flex()
                .flex_none()
                .flex_col()
                .gap(px(3.))
                .child(self.choice(id, &label, look, request).bg(look.selected))
                .child(tr::WORK_LIMIT_HINT.get())
                .into_any_element(),
        )
    }

    fn memory_choices(&self, before: WorkSettings, look: Look) -> AnyElement {
        let choices = [
            ("work-memory-off", None),
            ("work-memory-512", Some(512)),
            ("work-memory-1024", Some(1024)),
            ("work-memory-2048", Some(2048)),
            ("work-memory-4096", Some(4096)),
            ("work-memory-8192", Some(8192)),
        ];
        let buttons = choices.into_iter().map(|(id, guard_mib)| {
            let after = WorkSettings {
                guard_mib,
                ..before
            };
            let on = before == after;
            let name =
                guard_mib.map_or_else(|| tr::WORK_OFF.get().to_owned(), |value| value.to_string());
            let full = format!(
                "{} – {} {}",
                tr::WORK_MEMORY.get(),
                name,
                if guard_mib.is_some() {
                    tr::WORK_MIB.get()
                } else {
                    ""
                }
            );
            self.choice(id, &name, look, Request::WorkSettings { before, after })
                .flex_1()
                .min_w_0()
                .role(Role::RadioButton)
                .aria_label(full)
                .aria_toggled(on.into())
                .when(on, |d| d.bg(look.selected))
        });
        div()
            .flex()
            .flex_none()
            .flex_col()
            .gap(px(4.))
            .child(format!("{} ({})", tr::WORK_GUARD.get(), tr::WORK_MIB.get()))
            .child(div().flex().items_center().gap(px(2.)).children(buttons))
            .into_any_element()
    }

    pub(super) fn work(&self, look: Look, cx: &Context<Self>) -> Vec<AnyElement> {
        let model = self.model.read(cx);
        let work = &model.work;
        let mut controls = vec![];
        if let Some(info) = &work.warning {
            controls.push(self.warning(info, look, cx));
        }
        controls.extend(self.continuation(look, cx));
        let before = work.settings;
        if work.can_keep_awake {
            let after = WorkSettings {
                keep_awake: !before.keep_awake,
                ..before
            };
            let label = tr::WORK_AWAKE.get();
            let toggle = self
                .choice(
                    "work-awake",
                    label,
                    look,
                    Request::WorkSettings { before, after },
                )
                .role(Role::CheckBox)
                .aria_toggled(before.keep_awake.into())
                .flex_none()
                .gap(px(5.))
                .when(before.keep_awake, |d| {
                    d.bg(look.selected).child(icon("check", 11., look.text))
                });
            controls.push(toggle.into_any_element());
            if work.awake_failed {
                controls.push(
                    div()
                        .text_color(look.bad)
                        .child(tr::WORK_AWAKE_FAILED.get())
                        .into_any_element(),
                );
            }
        }
        if work.can_guard {
            controls.push(self.memory_choices(before, look));
        }
        controls
    }
}

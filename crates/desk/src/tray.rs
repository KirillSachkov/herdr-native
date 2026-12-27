//! What stands on the message field: the tasks of the agent, its work in the
//! background, the messages that wait.

use crate::card;
use crate::composer::Composer;
use crate::keys::plain;
use crate::words::in_program;
use feed::icons::{icon, spinner};
use feed::lang::{n, running, t};
use feed::look::{Look, SMALL, mono};
use feed::{acts, button};
use gpui::prelude::*;
use gpui::{AnyElement, Context, ElementId, div, px};
use talk::*;

/// Lines shown of what a command has printed.
const PRINTED: usize = 14;

impl Composer {
    pub(crate) fn tasks(&self, look: Look, cx: &mut Context<Self>) -> Option<AnyElement> {
        let model = self.model.read(cx);
        let open = model.here()?;
        let head = &open.head;
        let done = head
            .tasks
            .iter()
            .filter(|t| t.state == TaskState::Done)
            .count();
        let rests = head.status == Status::Idle;
        let off = self.tasks_off.as_ref();
        let is_off = off.is_some_and(|o| o.0 == open.chat && o.1 == head.tasks);
        if head.tasks.is_empty() || rests && (is_off || done == head.tasks.len()) {
            return None;
        }
        let hide = rests.then(|| {
            let off = (open.chat.clone(), head.tasks.clone());
            button("tasks-off".into(), "x", t("Hide", "Скрыть"), look)
                .debug_selector(|| "tasks-off".into())
                .on_click(cx.listener(move |composer, _, _, cx| {
                    cx.stop_propagation();
                    composer.tasks_off = Some(off.clone());
                    cx.notify();
                }))
        });
        let now = head.tasks.iter().find(|t| t.state == TaskState::Now);
        let words = format!(
            "{} {done} {} {}",
            t("Tasks", "Задачи"),
            t("of", "из"),
            head.tasks.len()
        );
        let all = self.tasks_open.then(|| {
            let task = |task: &Task| {
                let mark = match task.state {
                    TaskState::Done => icon("check", 13., look.good).into_any_element(),
                    TaskState::Now => spinner(13., look.works).into_any_element(),
                    TaskState::Todo => div()
                        .size(px(11.))
                        .m(px(1.))
                        .rounded_full()
                        .border_1()
                        .border_color(look.dim)
                        .into_any_element(),
                };
                let color = if task.state == TaskState::Done {
                    look.dim
                } else {
                    look.text
                };
                let words = format!("task: {:?} {}", task.state, task.text);
                div()
                    .debug_selector(|| words)
                    .flex()
                    .items_start()
                    .gap(px(9.))
                    .py(px(3.))
                    .child(div().pt(px(3.)).child(mark))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_color(color)
                            .child(task.text.clone()),
                    )
            };
            div()
                .id("all-tasks")
                .max_h(px(260.))
                .overflow_y_scroll()
                .px(px(14.))
                .pb(px(9.))
                .children(head.tasks.iter().map(task))
        });
        let told = words.clone();
        let line = div()
            .id("tasks")
            .role(gpui::Role::Button)
            .aria_label(words.clone())
            .aria_expanded(self.tasks_open)
            .debug_selector(|| told)
            .flex()
            .items_center()
            .gap(px(8.))
            .h(px(34.))
            .pl(px(12.))
            .pr(px(if hide.is_some() { 6. } else { 12. }))
            .cursor_pointer()
            .child(icon("list-todo", 14., look.muted))
            .child(div().flex_none().child(words))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(look.dim)
                    .children(now.map(|t| t.text.clone())),
            )
            .child(icon(
                if self.tasks_open {
                    "chevron-down"
                } else {
                    "chevron-right"
                },
                13.,
                look.dim,
            ))
            .children(hide)
            .on_click(cx.listener(|composer, _, _, cx| {
                composer.tasks_open ^= true;
                cx.notify();
            }));
        Some(div().child(line).children(all).into_any_element())
    }

    /// Work that goes on beside the turn: a line, and the list of it.
    pub(crate) fn jobs(&self, look: Look, cx: &mut Context<Self>) -> Option<AnyElement> {
        let model = self.model.read(cx);
        let open = model.here()?;
        let (agents, commands): (Vec<&Job>, Vec<&Job>) = open
            .head
            .jobs
            .iter()
            .filter(|j| j.back)
            .partition(|j| j.agent);
        if agents.is_empty() && commands.is_empty() {
            return None;
        }
        let words = behind(agents.len(), commands.len());
        let told = words.clone();
        let line = div()
            .id("jobs")
            .role(gpui::Role::Button)
            .aria_label(words.clone())
            .aria_expanded(self.jobs_open)
            .debug_selector(|| told)
            .flex()
            .items_center()
            .gap(px(8.))
            .h(px(34.))
            .px(px(12.))
            .cursor_pointer()
            .child(spinner(13., look.background_job))
            .child(div().flex_1().min_w_0().truncate().child(words))
            .child(fold(self.jobs_open, look))
            .on_click(cx.listener(|composer, _, _, cx| {
                composer.jobs_open ^= true;
                composer.watch_job(None, cx);
            }));
        let list = self.jobs_open.then(|| {
            // The agent selected for the next turn does not own these jobs.
            let owner = model
                .desk
                .open()
                .and_then(|row| model.desk.agent(&row.agent));
            let can_stop = owner.is_some_and(|a| a.can.stop_job);
            let heads = [
                (t("Subagents", "Субагенты"), agents),
                (t("Commands", "Команды"), commands),
            ];
            let mut lines = vec![];
            if owner.is_some_and(|a| a.acp.is_some() && !a.can.stop_job) {
                lines.push(
                    div()
                        .px(px(12.))
                        .py(px(4.))
                        .text_size(px(SMALL))
                        .text_color(look.muted)
                        .debug_selector(|| "whole-agent".into())
                        .child(t(
                            "This agent can only be stopped as a whole",
                            "Этого агента можно остановить только целиком",
                        ))
                        .into_any_element(),
                );
            }
            for (head, jobs) in heads {
                if jobs.is_empty() {
                    continue;
                }
                let head = div()
                    .px(px(12.))
                    .pt(px(4.))
                    .pb(px(2.))
                    .text_size(px(11.))
                    .text_color(look.dim)
                    .child(head);
                lines.push(head.into_any_element());
                for job in jobs {
                    lines.push(self.job(job, can_stop, look, cx));
                    if self.job.as_ref() == Some(&job.id) {
                        lines.push(printed(model.printed.as_ref(), &job.id, look));
                    }
                }
            }
            div()
                .id("all-jobs")
                .max_h(px(260.))
                .overflow_y_scroll()
                .pb(px(6.))
                .children(lines)
        });
        Some(div().child(line).children(list).into_any_element())
    }

    fn job(&self, job: &Job, can_stop: bool, look: Look, cx: &Context<Self>) -> AnyElement {
        let stop = can_stop.then(|| {
            let (id, name) = (job.id.clone(), format!("stop: {}", job.title));
            button(
                ElementId::Name(format!("stop-{id}").into()),
                "square",
                t("Stop it", "Остановить"),
                look,
            )
            .debug_selector(|| name)
            .on_click(cx.listener(move |composer, _, _, cx| {
                cx.stop_propagation();
                composer
                    .model
                    .update(cx, |model, _| model.stop_job(id.clone()))
            }))
        });
        let (id, item, agent) = (job.id.clone(), job.item.clone(), job.agent);
        let ms = feed::now().saturating_sub(job.since);
        let name = format!("job: {}", job.title);
        tray_line(look)
            .id(ElementId::Name(format!("job-{id}").into()))
            .role(gpui::Role::Button)
            .aria_label(job.title.clone())
            .aria_expanded(self.job.as_ref() == Some(&id))
            .debug_selector(|| name)
            .cursor_pointer()
            .hover(|s| s.bg(look.hover))
            .child(spinner(13., look.background_job))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(acts::line(&job.title, 120)),
            )
            .child(
                div()
                    .flex_none()
                    .text_size(px(SMALL))
                    .text_color(look.dim)
                    .child(running(ms)),
            )
            .children(stop)
            .on_click(cx.listener(move |composer, _, _, cx| {
                if agent {
                    // Its row in the conversation tells what it does.
                    composer.jobs_open = false;
                    composer.watch_job(None, cx);
                    let feed = composer.model.read(cx).here().map(|o| o.feed.clone());
                    if let Some(feed) = feed {
                        feed.update(cx, |feed, cx| feed.show_step(&item, cx));
                    }
                } else {
                    let job = (composer.job.as_ref() != Some(&id)).then(|| id.clone());
                    composer.watch_job(job, cx);
                }
            }))
            .into_any_element()
    }

    /// Another program has the conversation: nothing is said into it from here.
    pub(crate) fn elsewhere(&self, look: Look, cx: &mut Context<Self>) -> Option<AnyElement> {
        let model = self.model.read(cx);
        let row = model.desk.open().filter(|r| r.status == Status::Idle)?;
        let (live, chat) = (row.live.as_ref()?, row.chat.clone());
        let words = format!(
            "{} {}. {}",
            t("The conversation is open", "Разговор открыт"),
            in_program(&live.app),
            t(
                "Close it there to continue here",
                "Закройте его там, чтобы продолжить здесь"
            )
        );
        let can = model.desk.agent_here().is_some_and(|a| a.can.go_back);
        let copy = can.then(|| {
            let copy = t("Continue in a copy", "Продолжить в копии");
            card::action("away-copy", copy, false, look).on_click(cx.listener(
                move |composer, _, _, cx| {
                    let model = composer.model.clone();
                    model.update(cx, |model, cx| model.copy(&chat, None, cx));
                },
            ))
        });
        let card = div()
            .debug_selector(|| "away".into())
            .mb(px(8.))
            .px(px(14.))
            .py(px(9.))
            .flex()
            .items_center()
            .gap(px(10.))
            .rounded(px(12.))
            .border_1()
            .border_color(look.border)
            .bg(look.over)
            .text_size(px(13.))
            .text_color(look.muted)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .debug_selector({
                        let words = words.clone();
                        move || format!("away: {words}")
                    })
                    .child(words),
            )
            .children(copy);
        Some(card.into_any_element())
    }

    /// What happens to the conversation when the words in the field are sent.
    pub(crate) fn edited(&self, look: Look, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.edits.as_ref()?;
        let words = t(
            "You are editing a message. The conversation after it starts anew, files stay as they are",
            "Правишь сообщение. Разговор после него начнётся заново, файлы останутся как есть",
        );
        let tip = format!("{}  {}", t("Don't edit", "Не править"), plain("escape"));
        let off = button("end-edit".into(), "x", &tip, look)
            .debug_selector(|| "end-edit".into())
            .on_click(cx.listener(|composer, _, window, cx| {
                composer.fill(window, cx);
                composer.focus(window, cx);
            }));
        let line = tray_line(look)
            .child(icon("pencil", 13., look.dim))
            .child(div().flex_1().min_w_0().truncate().child(words))
            .child(off);
        Some(line.into_any_element())
    }

    pub(crate) fn queue(&self, look: Look, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(open) = self.model.read(cx).here() else {
            return vec![];
        };
        let waits: Vec<Message> = open.head.queue.iter().filter(|m| !m.now).cloned().collect();
        let lines = waits.into_iter().enumerate().map(|(n, message)| {
            let words = match message.text.trim().is_empty() {
                true => format!("{}, {}", t("files", "файлы"), message.files.len()),
                false => acts::line(talk::kit::Letter::visible(&message.text), 200),
            };
            let first = match n {
                0 => t("Up next:", "Следующее:"),
                _ => t("Then:", "Потом:"),
            };
            let act = |what: &str, mark: &str, tip: &str| {
                let name = format!("{what}-{n}");
                button(ElementId::Name(name.clone().into()), mark, tip, look)
                    .debug_selector(|| name)
            };
            let recipient = self
                .model
                .read(cx)
                .desk
                .open()
                .and_then(|r| r.recipients.get(&message.id));
            let tip = if recipient.is_some() && open.head.status != Status::Idle {
                t(
                    "Send now – the current work stops",
                    "Отправить сейчас – текущая работа остановится",
                )
            } else {
                t("Send now", "Отправить сейчас")
            };
            let words = match recipient {
                Some(agent) => format!("{agent} · {words}"),
                None => words,
            };
            let (now, edit, drop) = (message.clone(), message.clone(), message);
            tray_line(look)
                .debug_selector(|| format!("queued-{n}"))
                .child(icon("clock", 13., look.dim))
                .child(
                    div()
                        .flex_none()
                        .text_color(look.dim)
                        .child(first.to_owned()),
                )
                .child(
                    div()
                        .debug_selector(|| tip.into())
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(words),
                )
                .child(
                    act("now", "arrow-up", tip).on_click(cx.listener(move |c, _, _, cx| {
                        c.model.update(cx, |model, _| model.send_queued(&now))
                    })),
                )
                .child(
                    act("edit", "pencil", t("Edit", "Изменить")).on_click(cx.listener(
                        move |c, _, _, cx| {
                            c.model
                                .update(cx, |model, cx| model.unqueue(&edit, true, cx))
                        },
                    )),
                )
                .child(
                    act("drop", "x", t("Remove", "Убрать")).on_click(cx.listener(
                        move |c, _, _, cx| {
                            c.model
                                .update(cx, |model, cx| model.unqueue(&drop, false, cx))
                        },
                    )),
                )
                .into_any_element()
        });
        lines.collect()
    }
}

/// “1 subagent · 2 commands”.
pub(crate) fn behind(agents: usize, commands: usize) -> String {
    let subagents = n(
        agents as u64,
        ["{} subagent", "{} subagents"],
        ["{} субагент", "{} субагента", "{} субагентов"],
    );
    let ran = n(
        commands as u64,
        ["{} command", "{} commands"],
        ["{} команда", "{} команды", "{} команд"],
    );
    match (agents, commands) {
        (0, _) => format!("{ran} {}", t("in the background", "в фоне")),
        (_, 0) => subagents,
        _ => format!("{subagents} · {ran}"),
    }
}

fn fold(open: bool, look: Look) -> gpui::Svg {
    let mark = if open {
        "chevron-down"
    } else {
        "chevron-right"
    };
    icon(mark, 13., look.dim)
}

/// The end of what a command has printed.
fn printed(told: Option<&(String, Option<String>)>, job: &str, look: Look) -> AnyElement {
    let told = told.filter(|t| t.0 == job).map(|t| t.1.as_deref());
    let words = match told {
        // The first answer comes in a moment.
        None => String::new(),
        Some(None) => t(
            "The agent shows the output when the command ends",
            "Агент покажет вывод, когда команда закончится",
        )
        .into(),
        Some(Some(text)) if text.trim().is_empty() => {
            t("No output yet", "Пока ничего не вывела").into()
        }
        Some(Some(text)) => acts::tail(text, PRINTED).to_owned(),
    };
    let told = words.clone();
    div()
        .debug_selector(|| format!("printed: {told}"))
        .mx(px(12.))
        .mb(px(6.))
        .p(px(9.))
        .rounded(px(9.))
        .bg(look.raised)
        .font_family(mono())
        .text_size(px(feed::look::code_size()))
        .line_height(px(feed::look::code_size() + 5.))
        .text_color(look.muted)
        .child(words)
        .into_any_element()
}

fn tray_line(look: Look) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .h(px(34.))
        .pl(px(12.))
        .pr(px(6.))
        .text_size(px(13.))
        .text_color(look.text)
}

#[cfg(test)]
mod tests {
    #[test]
    fn work_in_the_background_is_told_in_a_few_words() {
        let of = super::behind;
        assert_eq!(of(0, 2), "2 commands in the background");
        assert_eq!(of(1, 0), "1 subagent");
        assert_eq!(of(1, 2), "1 subagent · 2 commands");
    }
}

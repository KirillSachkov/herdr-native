//! The source is captured at the time the chooser opens. The result belongs
//! to that thread even when the person has moved elsewhere.
use crate::{Model, Page, over, words::called};
use feed::{
    lang::t,
    look::{Look, SMALL, TEXT},
};
use gpui::prelude::*;
use gpui::{
    AnyElement, App, ClipboardItem, Context, Entity, Focusable, FontWeight, Window, div, px,
};
use gpui_base::input::{Textarea, TextareaState};
use talk::{
    kit::{Kit, Mode},
    wire::{Request, Row, VERSION},
};

const MODES: [Mode; 5] = [
    Mode::Latest,
    Mode::Full,
    Mode::Ask,
    Mode::Task,
    Mode::Independent,
];
pub fn available(row: &Row) -> bool {
    MODES.into_iter().any(|mode| mode.offered(row))
}

pub struct Pending {
    chat: String,
    copy: bool,
    follow: bool,
    at: talk::Time,
}

impl Pending {
    pub fn finish(
        self,
        model: &mut Model,
        result: Result<String, String>,
        cx: &mut Context<Model>,
    ) {
        match result {
            Err(reason) => model.say(reason, cx),
            Ok(words) if self.copy => {
                cx.write_to_clipboard(ClipboardItem::new_string(words));
                model.say(t("Brief copied", "Сводка скопирована").into(), cx);
            }
            Ok(next) if next.is_empty() => {
                if self.follow && model.desk.page.chat() == Some(&self.chat) {
                    model.waiting_handoff = Some((self.chat, self.at));
                }
                model.say(t("Asked for a brief", "Запросили сводку").into(), cx)
            }
            Ok(next)
                if self.follow
                    && model.desk.page.chat() == Some(&self.chat)
                    && model.desk.row(&next).is_some() =>
            {
                model.go(Page::Chat(next), cx)
            }
            Ok(_) => model.say(t("Thread started", "Тред запущен").into(), cx),
        }
    }
}

struct Choose {
    model: Entity<Model>,
    chat: String,
    mode: Mode,
    agent: String,
    worktree: bool,
    field: Entity<TextareaState>,
}

pub fn open(model: Entity<Model>, chat: String, window: &mut Window, cx: &mut App) {
    window.defer(cx, move |window, cx| {
        let state = model.read(cx);
        if state.transfer.is_some() || state.places.starting() {
            return;
        }
        let Some(row) = state.desk.row(&chat) else {
            return;
        };
        let Some(mode) = MODES.into_iter().find(|mode| mode.offered(row)) else {
            return;
        };
        let installed = state.desk.agents.iter().filter(|a| a.installed);
        let Some(agent) = installed
            .min_by_key(|a| a.agent != row.agent)
            .map(|a| a.agent.clone())
        else {
            model.update(cx, |m, cx| {
                m.say(
                    t("No agent installed", "Нет установленных агентов").into(),
                    cx,
                )
            });
            return;
        };
        over::open(
            &model,
            "assign",
            over::Place::Top(76.),
            window,
            cx,
            |window, cx| {
                let field = cx.new(|cx| TextareaState::new(window, cx).auto_grow(2, 5));
                field.focus_handle(cx).focus(window, cx);
                cx.observe(&model, |_, _, cx| cx.notify()).detach();
                cx.observe(&field, |_, _, cx| cx.notify()).detach();
                Choose {
                    model: model.clone(),
                    chat,
                    mode,
                    agent,
                    worktree: false,
                    field,
                }
            },
        );
    });
}

fn option(id: String, label: String, on: bool, look: Look) -> gpui::Stateful<gpui::Div> {
    div()
        .id(gpui::SharedString::from(id.clone()))
        .debug_selector(|| id)
        .flex_none()
        .rounded(px(7.))
        .px(px(10.))
        .py(px(6.))
        .text_size(px(SMALL))
        .cursor_pointer()
        .on_mouse_down(gpui::MouseButton::Left, |_, w, _| w.prevent_default())
        .text_color(if on { look.text } else { look.muted })
        .bg(if on { look.selected } else { look.raised })
        .hover(|s| s.bg(look.hover))
        .child(label)
}

impl Choose {
    fn submit(&mut self, copy: bool, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.field.read(cx).value().trim().to_owned();
        if self.mode == Mode::Ask && !text.is_empty() {
            return;
        }
        if self.mode.task() && text.is_empty() {
            self.field.focus_handle(cx).focus(window, cx);
            return;
        }
        let sent = self.model.update(cx, |m, cx| {
            if m.transfer.is_some() || m.places.starting() {
                return false;
            }
            let Some(row) = m.desk.row(&self.chat).filter(|r| self.mode.offered(r)) else {
                return false;
            };
            let command = Kit::Transfer {
                agent: self.agent.clone(),
                mode: self.mode,
                text,
                copy,
                worktree: self.worktree && self.mode.task(),
            };
            let request = Request::Kit {
                version: VERSION,
                command,
                caller: Some(self.chat.clone()),
                folder: row.folder.clone(),
            };
            m.waiting_handoff = None;
            m.transfer = Some(Pending {
                at: feed::now(),
                chat: self.chat.clone(),
                copy,
                follow: !self.mode.task(),
            });
            m.ask(request);
            cx.notify();
            true
        });
        if sent && !copy {
            over::close(&self.model, window, cx);
        }
    }
}

impl Render for Choose {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = Look::of(cx);
        let model = self.model.read(cx);
        let row = model.desk.row(&self.chat);
        let name = row.map(|r| called(&r.title)).unwrap_or_default();
        let busy = model.transfer.is_some();
        let modes = MODES
            .into_iter()
            .filter(|mode| row.is_some_and(|r| mode.offered(r)))
            .collect::<Vec<_>>();
        if !modes.contains(&self.mode)
            && let Some(first) = modes.first()
        {
            self.mode = *first;
        }
        let agents = model
            .desk
            .agents
            .iter()
            .filter(|a| a.installed)
            .map(|a| {
                let id = a.agent.clone();
                option(format!("to-{id}"), a.name.clone(), self.agent == id, look).on_click(
                    cx.listener(move |v, _, _, cx| {
                        v.agent = id.clone();
                        cx.notify();
                    }),
                )
            })
            .collect::<Vec<_>>();
        let blank = self.field.read(cx).value().trim().is_empty();
        let choices = modes
            .iter()
            .copied()
            .map(|mode| {
                let text = match mode {
                    Mode::Latest => t("Latest status", "Текущее состояние"),
                    Mode::Full => t("Read full history", "Вся история"),
                    Mode::Ask => t("Ask for a brief", "Запросить сводку"),
                    Mode::Task => t("Get a reply", "Получить ответ"),
                    Mode::Independent => t("Independent", "Самостоятельно"),
                };
                option(
                    format!("mode-{mode:?}"),
                    text.into(),
                    self.mode == mode,
                    look,
                )
                .when(mode == Mode::Ask && !blank, |button| {
                    button.opacity(0.45).cursor_default()
                })
                .on_click(cx.listener(move |v, _, _, cx| {
                    if mode == Mode::Ask && !v.field.read(cx).value().trim().is_empty() {
                        return;
                    }
                    v.mode = mode;
                    cx.notify();
                }))
            })
            .collect::<Vec<_>>();
        let heading = match self.mode {
            Mode::Task => t(
                "The reply will return to this thread.",
                "Ответ придёт в этот тред.",
            ),
            Mode::Independent => t(
                "Start a separate thread without a reply.",
                "Начать отдельный тред без ответа в исходный.",
            ),
            Mode::Latest => t(
                "Send the first request, current tasks and latest steps.",
                "Передать первый запрос, текущие задачи и последние шаги.",
            ),
            Mode::Full => t(
                "Ask the next agent to read the entire conversation.",
                "Попросить следующего агента прочитать весь разговор.",
            ),
            Mode::Ask if row.is_some_and(|r| r.ended == talk::Ended::Broken) => t(
                "The agent stopped. The new thread will receive the error and the end of the conversation.",
                "Агент прервался. В новый тред попадут ошибка и конец разговора.",
            ),
            Mode::Ask => t(
                "The current agent will prepare the brief and start the next thread.",
                "Текущий агент подготовит сводку и запустит новый тред.",
            ),
        };
        let submit = if self.mode.task() {
            t("Assign task", "Поручить задачу")
        } else if self.mode == Mode::Ask {
            t("Ask for a brief", "Запросить сводку")
        } else {
            t("Hand off", "Передать работу")
        };
        let mut actions: Vec<AnyElement> = vec![];
        if self.mode.direct() {
            actions.push(
                option(
                    "copy-brief".into(),
                    t("Copy brief", "Скопировать сводку").into(),
                    false,
                    look,
                )
                .on_click(cx.listener(|v, _, w, cx| v.submit(true, w, cx)))
                .into_any_element(),
            );
        }
        if self.mode.task() {
            let label = t("New worktree", "Новая рабочая копия");
            let check = if self.worktree { "✓ " } else { "" };
            actions.push(
                option(
                    "task-tree".into(),
                    format!("{check}{label}"),
                    self.worktree,
                    look,
                )
                .on_click(cx.listener(|v, _, _, cx| {
                    v.worktree = !v.worktree;
                    cx.notify();
                }))
                .into_any_element(),
            );
        }
        div()
            .p(px(18.))
            .w(px(530.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .text_size(px(TEXT))
            .child(
                div()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(name),
            )
            .child(div().flex().flex_wrap().gap(px(5.)).children(agents))
            .child(div().flex().flex_wrap().gap(px(5.)).children(choices))
            .child(
                div()
                    .text_size(px(SMALL))
                    .text_color(look.muted)
                    .child(heading),
            )
            .when(self.mode != Mode::Ask, |d| {
                d.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .child(div().text_size(px(SMALL)).child(if self.mode.task() {
                            t("Task", "Задача")
                        } else {
                            t(
                                "Next instruction (optional)",
                                "Следующий шаг (необязательно)",
                            )
                        }))
                        .child(
                            div()
                                .p(px(10.))
                                .bg(look.back)
                                .rounded(px(8.))
                                .border_1()
                                .border_color(look.border)
                                .child(Textarea::new(&self.field)),
                        ),
                )
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .children(actions)
                    .child(div().flex_1())
                    .child(
                        option(
                            "assign-go".into(),
                            if busy {
                                t("Please wait…", "Подождите…")
                            } else {
                                submit
                            }
                            .into(),
                            true,
                            look,
                        )
                        .on_click(cx.listener(|v, _, w, cx| v.submit(false, w, cx))),
                    ),
            )
    }
}

//! The message field with all that stands over it: what is asked, what waits
//! for the end of the turn, the tasks of the agent.

use crate::card;
use crate::desk::{Draft, Page, Press, press};
use crate::hints::{self, Hint, Kind, List, Recall, State};
use crate::keys::plain;
use crate::menu::{Do, Line, Lines, on_button};
use crate::model::{Happened, Model};
use crate::walk::{Walk, refuse};
use crate::words::{access, effort, name, tilde};
use feed::acts;
use feed::icons::{icon, spinner};
use feed::lang::t;
use feed::look::{Look, SMALL, TEXT};
use feed::{Tip, button};
use gpui::prelude::*;
use gpui::{
    AnyElement, App, Context, ElementId, Entity, ExternalPaths, Focusable, FontWeight, KeyBinding,
    MouseButton, PathPromptOptions, ScrollHandle, SharedString, Stateful, Window, actions,
    deferred, div, img, px,
};
use gpui_base::input::{Enter, InputEvent, Textarea, TextareaState};
use std::path::PathBuf;
use std::time::Instant;
use talk::wire::Turn;
use talk::*;

/// Lines the field grows to before it scrolls.
const LINES: usize = 12;
/// A paste of so many letters becomes a file.
const LONG: usize = 20_000;
/// Models that the menu shows at first.
const FEW: usize = 8;
/// With so much of the context used the bar turns red.
const FULL: f32 = 0.85;

actions!(
    field,
    [
        HintUp, HintDown, HintTake, HintClose, RecallBack, RecallOn, EndEdit
    ]
);

pub struct Composer {
    pub(crate) model: Entity<Model>,
    field: Entity<TextareaState>,
    files: Vec<String>,
    /// The way through the ask on the screen.
    pub(crate) walk: Option<Walk>,
    tasks_open: bool,
    /// The field holds the draft of another page until it was filled anew.
    filling: bool,
    /// The words before the last change.
    was: String,
    /// The list of commands or files over the field.
    hints: Option<List>,
    hints_scroll: ScrollHandle,
    recall: Recall,
    /// The message that the words in the field are to replace. The draft that
    /// was there before stays the draft of the page.
    edits: Option<String>,
}

pub fn keys(cx: &mut App) {
    // Before the field, which has the same keys for its cursor.
    cx.bind_keys([
        KeyBinding::new("up", HintUp, Some("Hints > Input")),
        KeyBinding::new("down", HintDown, Some("Hints > Input")),
        KeyBinding::new("enter", HintTake, Some("Hints > Input")),
        KeyBinding::new("tab", HintTake, Some("Hints > Input")),
        KeyBinding::new("escape", HintClose, Some("Hints > Input")),
        KeyBinding::new("escape", EndEdit, Some("Edit")),
        KeyBinding::new("up", RecallBack, Some("Recall > Input")),
        KeyBinding::new("down", RecallOn, Some("Recall > Input")),
    ]);
}

impl Composer {
    pub fn new(model: Entity<Model>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let field = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(1, LINES)
                .submit_on_enter(true)
        });
        cx.subscribe_in(
            &field,
            window,
            |composer: &mut Self, _, event, window, cx| match event {
                InputEvent::PressEnter { shift: true, .. } => {}
                InputEvent::PressEnter { secondary, .. } => composer.enter(*secondary, window, cx),
                InputEvent::Change => composer.typed(window, cx),
                _ => cx.notify(),
            },
        )
        .detach();
        cx.subscribe_in(
            &model,
            window,
            |composer: &mut Self, _, event, window, cx| match event {
                Happened::Page => composer.fill(window, cx),
                Happened::Field => composer.focus(window, cx),
                Happened::Rewrite(message) => {
                    let draft = Draft {
                        text: message.text.clone(),
                        files: message.files.clone(),
                    };
                    composer.edits = Some(message.id.clone());
                    composer.put(draft, window, cx);
                    composer.focus(window, cx);
                }
                Happened::Words(draft) => {
                    let mut new = draft.clone();
                    let old = composer.draft(cx);
                    if !old.text.trim().is_empty() {
                        new.text = format!("{}\n\n{}", new.text, old.text);
                    }
                    new.attach(old.files);
                    composer.put(new, window, cx);
                    composer.focus(window, cx);
                }
            },
        )
        .detach();
        cx.observe(&model, |composer: &mut Self, _, cx| {
            composer.look(cx);
            composer.fill_hints(cx);
        })
        .detach();
        let mut composer = Self {
            model,
            field,
            files: vec![],
            walk: None,
            tasks_open: false,
            filling: false,
            was: String::new(),
            hints: None,
            hints_scroll: ScrollHandle::new(),
            recall: Recall::default(),
            edits: None,
        };
        composer.fill(window, cx);
        composer
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.field.focus_handle(cx).focus(window, cx);
    }

    pub fn has_focus(&self, window: &Window, cx: &gpui::App) -> bool {
        self.field.focus_handle(cx).is_focused(window)
    }

    /// A letter that was typed elsewhere in the window.
    pub fn type_in(&mut self, letter: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.focus(window, cx);
        self.field
            .update(cx, |field, cx| field.insert(letter.to_owned(), window, cx));
    }

    pub fn draft(&self, cx: &gpui::App) -> Draft {
        Draft {
            text: self.field.read(cx).value().to_string(),
            files: self.files.clone(),
        }
    }

    /// Puts words into the field, with the cursor after them.
    fn put(&mut self, draft: Draft, window: &mut Window, cx: &mut Context<Self>) {
        self.files = draft.files;
        (self.was, self.hints) = (draft.text.clone(), None);
        self.field.update(cx, |field, cx| {
            let end = draft.text.len();
            field.set_value(draft.text, window, cx);
            field.set_selected_range(end..end, cx);
        });
        self.changed(cx);
    }

    /// The draft of the page that is on the screen now.
    fn fill(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.edits = None;
        let draft = self.model.read(cx).desk.draft();
        self.filling = true;
        self.put(draft, window, cx);
        self.filling = false;
        self.tasks_open = false;
        self.look(cx);
    }

    /// After every change of the words, by the keyboard, a paste or an undo.
    fn typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = self.field.read(cx).value().to_string();
        let was = std::mem::replace(&mut self.was, now.clone());
        if was == now {
            return;
        }
        self.recall.changed(&now);
        if let Some(range) = hints::pasted(&was, &now, LONG)
            && let Some(file) = self
                .model
                .update(cx, |model, cx| model.keep_paste(&now[range.clone()], cx))
        {
            let mut draft = self.draft(cx);
            draft.text.replace_range(range.clone(), "");
            draft.attach([file]);
            self.put(draft, window, cx);
            let at = range.start..range.start;
            return self
                .field
                .update(cx, |field, cx| field.set_selected_range(at, cx));
        }
        self.changed(cx);
        self.look_for_hints(cx);
    }

    /// What the word before the cursor asks for now.
    fn look_for_hints(&mut self, cx: &mut Context<Self>) {
        let mark = self.model.read(cx).desk.agent_here();
        let mark = mark.map_or('/', |a| a.can.mark);
        let field = self.field.read(cx);
        let cursor = field.selected_range().start;
        let was = self.hints.take();
        let Some(wanted) = hints::wanted(&field.value(), cursor, mark) else {
            return;
        };
        let list = List::new(wanted, was);
        let is_new = !list.is_seen();
        let words = list.wanted.words.clone();
        match list.wanted.kind {
            Kind::Command if is_new => self.model.update(cx, |model, _| model.ask_commands()),
            Kind::Command => {}
            Kind::File => _ = self.model.read(cx).ask_files(&words),
        }
        self.hints = Some(list);
        self.fill_hints(cx);
    }

    /// Puts what the engine has told into the open list.
    fn fill_hints(&mut self, cx: &mut Context<Self>) {
        let Some(list) = &mut self.hints else { return };
        let model = self.model.read(cx);
        let rows = match list.wanted.kind {
            Kind::File => model.files(&list.wanted.words).map(hints::files),
            Kind::Command => match model.commands() {
                Some(Some(all)) => Some(hints::offered(all, &list.wanted)),
                Some(None) => {
                    list.state = State::Fell;
                    None
                }
                None => {
                    list.state = State::Waits;
                    None
                }
            },
        };
        if let Some(rows) = rows {
            list.put(rows);
        }
        cx.notify();
    }

    fn step_hint(&mut self, by: isize, cx: &mut Context<Self>) {
        if let Some(list) = &mut self.hints {
            list.step(by);
            self.hints_scroll.scroll_to_item(list.at);
            cx.notify();
        }
    }

    fn take_hint(&mut self, row: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(list) = self.hints.take() else {
            return;
        };
        let mark = self.model.read(cx).desk.agent_here();
        let mark = mark.map_or('/', |a| a.can.mark);
        let range = list.wanted.range.clone();
        let value = self.field.read(cx).value();
        let rest = value.get(range.end..).unwrap_or("");
        if let Some(text) = list.text(row.unwrap_or(list.at), mark, rest) {
            self.field.update(cx, |field, cx| {
                field.set_selected_range(range, cx);
                field.replace(text, window, cx);
            });
            self.typed(window, cx);
        }
        self.focus(window, cx);
        cx.notify();
    }

    /// The arrows go through what the person said here.
    fn recall(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        let words = {
            let here = self.model.read(cx).here();
            let feed = here.map(|o| o.feed.read(cx));
            let said: Vec<&str> = feed.iter().flat_map(|f| f.rows().said()).collect();
            self.recall.step(back, &said)
        };
        if let Some(text) = words {
            let files = self.files.clone();
            self.put(Draft { text, files }, window, cx);
        }
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        if !self.filling && self.edits.is_none() {
            let draft = self.draft(cx);
            self.model.update(cx, |model, cx| {
                if model.desk.draft() != draft {
                    model.desk.keep_draft(draft);
                    model.save(cx);
                }
            });
        }
        cx.notify();
    }

    /// Follows what is asked: another ask begins from its first question.
    fn look(&mut self, cx: &mut Context<Self>) {
        let asks = self.model.read(cx).here().map(|o| &o.head.asks);
        let on_screen = |a: &&Ask| self.walk.as_ref().is_some_and(|w| w.ask == a.id);
        // The one on the screen stays, whoever asks next; the agent itself
        // comes before those that work for it.
        let ask = asks.and_then(|asks| {
            let own = || asks.iter().find(|a| a.from.is_none());
            asks.iter().find(on_screen).or_else(own).or(asks.first())
        });
        let same = match (ask, &self.walk) {
            (Some(ask), Some(walk)) => ask.id == walk.ask,
            (None, None) => true,
            _ => false,
        };
        if !same {
            self.walk = ask.map(|ask| Walk::new(ask, Instant::now()));
        }
        cx.notify();
    }

    pub(crate) fn ask<'a>(&self, cx: &'a gpui::App) -> Option<&'a Ask> {
        let walk = self.walk.as_ref()?;
        let asks = &self.model.read(cx).here()?.head.asks;
        asks.iter().find(|a| a.id == walk.ask)
    }

    fn status(&self, cx: &gpui::App) -> Status {
        // The row knows of a message that still waits for its agent to start.
        let row = self.model.read(cx).desk.open();
        row.map_or(Status::Idle, |r| r.status)
    }

    fn press(&self, cx: &gpui::App) -> Press {
        let draft = self.draft(cx);
        // Words with files are a message, not an answer.
        let asks = self.walk.is_some() && draft.files.is_empty();
        if self.edits.is_some() {
            return match draft.is_empty() {
                true => Press::Nothing,
                false => Press::Send,
            };
        }
        press(draft.is_empty(), self.status(cx), asks)
    }

    /// Enter in the field, or a press on the round button. `now`: into the turn that goes on.
    pub fn enter(&mut self, now: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(instead) = self.edits.clone() {
            let draft = self.draft(cx);
            if !draft.is_empty() {
                self.fill(window, cx);
                self.model
                    .update(cx, |model, cx| model.rewrite(instead, draft, cx));
            }
            return;
        }
        if now && self.draft(cx).is_empty() {
            // The first of those that wait goes at once.
            let first = self.model.read(cx).here();
            let first = first.and_then(|o| o.head.queue.iter().find(|m| !m.now).cloned());
            if let Some(first) = first {
                self.model.update(cx, |model, _| model.send_queued(&first));
            }
            return;
        }
        match self.press(cx) {
            Press::Reply => return self.reply(window, cx),
            Press::Nothing | Press::Stop => return,
            Press::Send | Press::Later => {}
        }
        let draft = self.draft(cx);
        // Taken out first: with a new thread the page changes under it.
        self.model
            .update(cx, |model, _| model.desk.keep_draft(Draft::default()));
        if self
            .model
            .update(cx, |model, cx| model.send(draft.clone(), now, cx))
        {
            self.put(Draft::default(), window, cx);
        } else {
            self.model
                .update(cx, |model, _| model.desk.keep_draft(draft));
        }
    }

    /// The words in the field answer what is asked.
    fn reply(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let words = self.draft(cx).text.trim().to_owned();
        let Some(ask) = self.ask(cx).cloned() else {
            return;
        };
        let answer = match &ask.what {
            AskWhat::Questions { questions } => {
                let walk = self.walk.as_mut().expect("there is an ask");
                walk.next(questions, Some(&words), Instant::now())
            }
            _ => Some(refuse(&words)),
        };
        self.put(Draft::default(), window, cx);
        self.answer(ask.id, answer, cx);
    }

    /// A press on the card. One right after it appeared was meant for another.
    pub(crate) fn pick(&mut self, option: Option<usize>, cx: &mut Context<Self>) {
        let now = Instant::now();
        let Some(ask) = self.ask(cx).cloned() else {
            return;
        };
        let AskWhat::Questions { questions } = &ask.what else {
            return;
        };
        let walk = self.walk.as_mut().filter(|w| w.is_ready(now));
        let Some(walk) = walk else { return };
        let answer = match option {
            Some(option) => walk.pick(questions, option, now),
            None => walk.next(questions, None, now),
        };
        self.answer(ask.id, answer, cx);
    }

    pub(crate) fn say(&mut self, answer: Answer, cx: &mut Context<Self>) {
        let walk = self.walk.as_ref().filter(|w| w.is_ready(Instant::now()));
        if let Some(ask) = walk.map(|w| w.ask.clone()) {
            self.answer(ask, Some(answer), cx);
        }
    }

    fn answer(&mut self, ask: String, answer: Option<Answer>, cx: &mut Context<Self>) {
        if let Some(answer) = answer {
            self.model
                .update(cx, |model, cx| model.answer(ask, answer, cx));
        }
        cx.notify();
    }

    pub fn attach(&mut self, paths: &[PathBuf], cx: &mut Context<Self>) {
        let mut draft = Draft {
            text: String::new(),
            files: std::mem::take(&mut self.files),
        };
        draft.attach(paths.iter().map(|p| p.to_string_lossy().into_owned()));
        self.files = draft.files;
        self.changed(cx);
    }

    fn choose_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: None,
        });
        cx.spawn_in(window, async move |composer, cx| {
            if let Ok(Ok(Some(paths))) = paths.await {
                let _ = composer.update_in(cx, |composer, window, cx| {
                    composer.attach(&paths, cx);
                    composer.focus(window, cx);
                });
            }
        })
        .detach();
    }

    // What is drawn.

    fn tasks(&self, look: Look, cx: &mut Context<Self>) -> Option<AnyElement> {
        let model = self.model.read(cx);
        let head = &model.here()?.head;
        let done = head
            .tasks
            .iter()
            .filter(|t| t.state == TaskState::Done)
            .count();
        if head.tasks.is_empty() || head.status == Status::Idle && done == head.tasks.len() {
            return None;
        }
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
                div()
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
        let line = div()
            .id("tasks")
            .flex()
            .items_center()
            .gap(px(8.))
            .h(px(34.))
            .px(px(12.))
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
            .on_click(cx.listener(|composer, _, _, cx| {
                composer.tasks_open ^= true;
                cx.notify();
            }));
        Some(div().child(line).children(all).into_any_element())
    }

    /// Work that goes on beside the turn.
    fn jobs(&self, look: Look, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let model = self.model.read(cx);
        let Some(open) = model.here() else {
            return vec![];
        };
        let can_stop = model.desk.agent_here().is_some_and(|a| a.can.stop_job);
        let jobs: Vec<Job> = open.head.jobs.iter().filter(|j| j.back).cloned().collect();
        let jobs = jobs.into_iter().enumerate().map(|(n, job)| {
            let stop = can_stop.then(|| {
                let id = job.id.clone();
                button(
                    ("stop-job", n).into(),
                    "square",
                    t("Stop it", "Остановить"),
                    look,
                )
                .on_click(cx.listener(move |composer, _, _, cx| {
                    composer
                        .model
                        .update(cx, |model, _| model.stop_job(id.clone()))
                }))
            });
            let mark = if job.agent { "bot" } else { "terminal" };
            tray_line(look)
                .child(icon(mark, 14., look.muted))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(acts::line(&job.title, 120)),
                )
                .child(spinner(13., look.works))
                .children(stop)
                .into_any_element()
        });
        jobs.collect()
    }

    /// What happens to the conversation when the words in the field are sent.
    fn edited(&self, look: Look, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.edits.as_ref()?;
        let words = t(
            "You are editing a message. The conversation after it starts anew, files stay as they are",
            "Правите сообщение. Разговор после него пойдёт заново, файлы останутся как есть",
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

    fn queue(&self, look: Look, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(open) = self.model.read(cx).here() else {
            return vec![];
        };
        let waits: Vec<Message> = open.head.queue.iter().filter(|m| !m.now).cloned().collect();
        let lines = waits.into_iter().enumerate().map(|(n, message)| {
            let words = match message.text.trim().is_empty() {
                true => format!("{}, {}", t("files", "файлы"), message.files.len()),
                false => acts::line(&message.text, 200),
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
                .child(div().flex_1().min_w_0().truncate().child(words))
                .child(
                    act("now", "arrow-up", t("Send now", "Отправить сейчас")).on_click(
                        cx.listener(move |c, _, _, cx| {
                            c.model.update(cx, |model, _| model.send_queued(&now))
                        }),
                    ),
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

    fn files(&self, look: Look, cx: &mut Context<Self>) -> Option<AnyElement> {
        let chips = self.files.iter().enumerate().map(|(n, path)| {
            let off = button(("off", n).into(), "x", t("Remove", "Убрать"), look)
                .size(px(18.))
                .on_click(cx.listener(move |composer, _, _, cx| {
                    composer.files.remove(n);
                    composer.changed(cx);
                }));
            let whole: SharedString = tilde(path).into();
            let chip = div()
                .id(("file", n))
                .flex()
                .items_center()
                .gap(px(7.))
                .rounded(px(9.))
                .border_1()
                .border_color(look.border)
                .text_size(px(SMALL))
                .tooltip(move |_, cx| cx.new(|_| Tip(whole.clone())).into());
            let chip = match is_picture(path) {
                true => chip.child(img(PathBuf::from(path)).size(px(54.)).rounded(px(8.))),
                false => chip
                    .h(px(30.))
                    .pl(px(9.))
                    .max_w(px(260.))
                    .child(icon("file-text", 13., look.dim))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .child(acts::name(path).to_owned()),
                    ),
            };
            chip.pr(px(5.)).child(off)
        });
        let chips: Vec<_> = chips.collect();
        (!chips.is_empty()).then(|| {
            div()
                .flex()
                .flex_wrap()
                .items_end()
                .gap(px(6.))
                .px(px(12.))
                .pt(px(10.))
                .children(chips)
                .into_any_element()
        })
    }

    fn round(&self, look: Look, cx: &mut Context<Self>) -> Stateful<gpui::Div> {
        let press = self.press(cx);
        let (mark, tip, key) = match press {
            Press::Nothing | Press::Send => ("arrow-up", t("Send", "Отправить"), "enter"),
            Press::Reply => ("arrow-up", t("Reply", "Ответить"), "enter"),
            Press::Later => {
                let words = t("Send when it finishes", "Отправить, когда закончит");
                ("clock", words, "enter")
            }
            Press::Stop => ("square", t("Stop", "Остановить"), "escape"),
        };
        let off = press == Press::Nothing;
        let tip: SharedString = format!("{tip}  {}", plain(key)).into();
        div()
            .id("send")
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(30.))
            .rounded_full()
            .bg(if off { look.selected } else { look.text })
            .when(!off, |d| d.cursor_pointer().hover(|s| s.opacity(0.85)))
            .map(|d| match press {
                Press::Stop => d.child(div().size(px(10.)).rounded(px(2.5)).bg(look.back)),
                _ => d.child(icon(mark, 15., if off { look.dim } else { look.back })),
            })
            .debug_selector(|| "send".into())
            .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into())
            .on_click(
                cx.listener(|composer, _, window, cx| match composer.press(cx) {
                    Press::Stop => _ = composer.model.update(cx, |model, _| model.stop()),
                    _ => composer.enter(false, window, cx),
                }),
            )
    }

    /// Beside the clock: into the turn that goes on.
    fn at_once(&self, look: Look, cx: &mut Context<Self>) -> Option<Stateful<gpui::Div>> {
        let steers = self
            .model
            .read(cx)
            .desk
            .agent_here()
            .is_some_and(|a| a.can.steer);
        (self.press(cx) == Press::Later && steers).then(|| {
            button(
                "at-once".into(),
                "arrow-up",
                &format!(
                    "{}  {}",
                    t("Send now", "Отправить сейчас"),
                    plain("secondary-enter")
                ),
                look,
            )
            .on_click(cx.listener(|composer, _, window, cx| composer.enter(true, window, cx)))
        })
    }

    fn controls(&self, look: Look, cx: &mut Context<Self>) -> gpui::Div {
        let model = self.model.read(cx);
        let settings = model.desk.settings();
        let agent = model.desk.agent_here();
        let told = model.here().and_then(|o| o.head.model.clone());
        let known = model.desk.model(told.as_deref());
        let named = known.map(|m| acts::model(&m.name));
        let named = named.or_else(|| told.as_deref().map(acts::model));
        let named = named.unwrap_or_else(|| t("Model", "Модель").to_owned());
        let mark = agent.map_or("cpu".to_owned(), |a| a.agent.clone());
        let fast = settings.speed.is_some();
        let model_button = pill("model", look)
            .child(icon(&mark, 13., look.muted))
            .child(div().max_w(px(200.)).truncate().child(named))
            .children(
                settings
                    .effort
                    .as_deref()
                    .map(|e| div().text_color(look.dim).child(effort(e))),
            )
            .when(fast, |d| d.child(icon("gauge", 12., look.asks)));
        let way = settings.access.map(|a| access(a).0);
        let way = way.unwrap_or(t("As configured", "Как настроено"));
        let access_button = pill("access", look)
            .child(icon(
                "shield",
                13.,
                if settings.access == Some(Access::Full) {
                    look.asks
                } else {
                    look.muted
                },
            ))
            .child(way.to_owned());
        let used = model
            .here()
            .and_then(|o| o.head.context)
            .filter(|c| c.1 > 0);
        let used = used.map(|(used, most)| {
            let tip: SharedString = room(used, most).into();
            let share = (used as f32 / most as f32).min(1.);
            div()
                .id("context")
                .debug_selector(|| "context".into())
                .role(gpui::Role::Meter)
                .aria_label(tip.clone())
                .flex()
                .items_center()
                .h(px(26.))
                .px(px(6.))
                .child(
                    div()
                        .w(px(30.))
                        .h(px(4.))
                        .rounded_full()
                        .bg(look.border)
                        .child(
                            div()
                                .h_full()
                                .rounded_full()
                                .w(gpui::relative(share))
                                .bg(if share > FULL { look.bad } else { look.dim }),
                        ),
                )
                .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into())
        });
        div()
            .flex()
            .items_center()
            .gap(px(3.))
            .px(px(8.))
            .pb(px(8.))
            .child(
                button(
                    "attach".into(),
                    "plus",
                    t("Attach files", "Прикрепить файлы"),
                    look,
                )
                .size(px(28.))
                .on_click(cx.listener(|composer, _, window, cx| composer.choose_files(window, cx))),
            )
            .child(on_button(
                model_button,
                "model",
                &self.model,
                |m, _| model_lines(m).into(),
                cx,
            ))
            .child(on_button(
                access_button,
                "access",
                &self.model,
                |m, _| access_lines(m).into(),
                cx,
            ))
            .child(div().flex_1())
            .children(used)
            .children(self.at_once(look, cx))
            .child(self.round(look, cx))
    }

    /// Where the agent works; of a new thread it is chosen here.
    fn place(&self, look: Look, cx: &mut Context<Self>) -> AnyElement {
        let model = self.model.read(cx);
        let line = div()
            .flex()
            .items_center()
            .gap(px(4.))
            .h(px(30.))
            .px(px(8.))
            .text_size(px(SMALL))
            .text_color(look.dim);
        if let Some(row) = model.desk.open() {
            return line
                .child(icon("folder", 12., look.dim))
                .child(div().pl(px(3.)).truncate().child(tilde(&row.folder)))
                .into_any_element();
        }
        let folder = &model.desk.kept.folder;
        let words = match folder.is_empty() {
            true => t("Choose a project", "Выберите проект").to_owned(),
            false => name(folder).to_owned(),
        };
        let folder_button = pill("folder", look)
            .child(icon("folder", 13., look.muted))
            .child(div().max_w(px(260.)).truncate().child(words))
            .child(icon("chevron-down", 11., look.dim));
        let agent = model.desk.agent_here();
        let (mark, called) = agent.map_or(
            ("cpu".into(), t("No agent", "Нет агента").to_owned()),
            |a| (a.agent.clone(), a.name.clone()),
        );
        let agent_button = pill("agent", look)
            .child(icon(&mark, 13., look.muted))
            .child(called)
            .child(icon("chevron-down", 11., look.dim));
        line.child(on_button(
            folder_button,
            "folder",
            &self.model,
            project_lines,
            cx,
        ))
        .child(on_button(
            agent_button,
            "agent",
            &self.model,
            |m, _| agent_lines(m).into(),
            cx,
        ))
        .into_any_element()
    }

    /// Over the field, where the letters are.
    fn hints(&self, look: Look, cx: &mut Context<Self>) -> Option<AnyElement> {
        let list = self.hints.as_ref().filter(|l| l.is_seen())?;
        let line = |id: usize| {
            div()
                .id(("hint", id))
                .debug_selector(|| format!("hint-{id}"))
                .flex()
                .flex_none()
                .items_center()
                .gap(px(9.))
                .h(px(30.))
                .px(px(9.))
                .rounded(px(7.))
        };
        let say = |mark: AnyElement, words: &'static str| {
            vec![line(0).text_color(look.dim).child(mark).child(words)]
        };
        let rows = match list.state {
            State::Waits => say(
                spinner(13., look.dim).into_any_element(),
                t("Reading the commands…", "Читаю команды…"),
            ),
            State::Fell => say(
                icon("x", 13., look.dim).into_any_element(),
                t(
                    "Couldn't get the agent's commands",
                    "Не удалось получить команды агента",
                ),
            ),
            State::Ready => {
                let agent = self.model.read(cx).desk.agent_here();
                let mark = agent.map_or('/', |a| a.can.mark);
                let kind = list.wanted.kind;
                let row = |(n, hint): (usize, &Hint)| {
                    let (mark, called, about) = match kind {
                        Kind::File => {
                            let folder = hint.name.rsplit_once('/').map_or("", |x| x.0);
                            let mark = icon("file-text", 13., look.dim).into_any_element();
                            (mark, name(&hint.name), folder)
                        }
                        Kind::Command => {
                            let mark = div().text_color(look.dim).child(mark.to_string());
                            (mark.into_any_element(), &hint.name[..], &hint.about[..])
                        }
                    };
                    line(n)
                        .cursor_pointer()
                        .when(n == list.at, |d| d.bg(look.selected))
                        .hover(|s| s.bg(look.hover))
                        .child(div().flex_none().child(mark))
                        .child(
                            div()
                                .flex_none()
                                .max_w(gpui::relative(0.5))
                                .truncate()
                                .child(called.to_owned()),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_size(px(SMALL))
                                .text_color(look.dim)
                                .child(about.to_owned()),
                        )
                        .on_click(cx.listener(move |composer, _, window, cx| {
                            composer.take_hint(Some(n), window, cx)
                        }))
                };
                list.rows.iter().enumerate().map(row).collect()
            }
        };
        let card = div()
            .id("hints")
            .debug_selector(|| "hints".into())
            .occlude()
            .flex()
            .flex_col()
            .max_h(px(296.))
            .overflow_y_scroll()
            .track_scroll(&self.hints_scroll)
            .p(px(5.))
            .rounded(px(12.))
            .border_1()
            .border_color(look.border)
            .bg(look.over)
            .shadow_lg()
            .text_size(px(13.))
            // A press on a row leaves the keyboard in the field.
            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .on_mouse_down_out(cx.listener(|composer, _, _, cx| {
                composer.hints = None;
                cx.notify();
            }))
            .children(rows);
        let place = div().absolute().bottom_full().left_0().right_0();
        let layer = deferred(card).with_priority(1);
        Some(place.pb(px(7.)).child(layer).into_any_element())
    }

    fn placeholder(&self, cx: &gpui::App) -> &'static str {
        match self.ask(cx).map(|a| &a.what) {
            Some(AskWhat::Questions { .. }) => {
                t("Or write your own answer", "Или напишите свой ответ")
            }
            Some(_) => t(
                "Or write what to do instead",
                "Или напишите, что сделать вместо этого",
            ),
            None if self.model.read(cx).desk.page == Page::New => {
                match self.model.read(cx).desk.agent_here() {
                    Some(agent) if agent.can.mark == '$' => t(
                        "Describe the task. @ for files, $ for skills",
                        "Опишите задачу. @ – файлы, $ – скиллы",
                    ),
                    _ => t(
                        "Describe the task. @ for files, / for commands",
                        "Опишите задачу. @ – файлы, / – команды",
                    ),
                }
            }
            None => t("Message", "Сообщение"),
        }
    }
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

/// How full the memory of the agent is, in words.
fn room(used: u64, most: u64) -> String {
    let thousands = |n: u64| format!("{}K", (n + 500) / 1000);
    format!(
        "{}: {} {} {}, {}%",
        t("Context", "Контекст"),
        thousands(used),
        t("of", "из"),
        thousands(most),
        (used * 100 / most.max(1)).min(100)
    )
}

/// A small button with words.
fn pill(id: &'static str, look: Look) -> Stateful<gpui::Div> {
    div()
        .id(id)
        .debug_selector(|| id.into())
        .flex()
        .items_center()
        .gap(px(6.))
        .h(px(28.))
        .px(px(8.))
        .rounded(px(8.))
        .cursor_pointer()
        .text_size(px(SMALL))
        .text_color(look.muted)
        .hover(|s| s.bg(look.hover))
}

fn model_lines(model: &Model) -> Vec<Line> {
    let Some(agent) = model.desk.agent_here() else {
        return vec![Line::Say(
            t("No agent is installed", "Не установлен ни один агент").into(),
        )];
    };
    let settings = model.desk.settings();
    let told = model.here().and_then(|o| o.head.model.clone());
    let known = model.desk.model(told.as_deref());
    let mut lines = vec![Line::Head(agent.name.clone())];
    if agent.models.is_empty() {
        let words = t(
            "The models are listed once the agent has started",
            "Список моделей появится, когда агент запустится",
        );
        lines.push(Line::Say(words.into()));
    }
    let on = |m: &Model_| known.is_some_and(|k| k.id == m.id);
    let shown = agent
        .models
        .iter()
        .enumerate()
        .filter(|(n, m)| *n < FEW || on(m));
    for (_, m) in shown {
        lines.push(Line::pick(
            acts::model(&m.name),
            on(m),
            Do::Model(Some(m.id.clone())),
        ));
    }
    if let Some(known) = known {
        if !known.efforts.is_empty() {
            lines.push(Line::Rule);
            lines.push(Line::Head(t("Effort", "Усилие").into()));
            let usual = (
                t("Usual", "Обычное").to_owned(),
                settings.effort.is_none(),
                Do::Effort(None),
            );
            let all = known.efforts.iter().map(|e| {
                let on = settings.effort.as_ref() == Some(e);
                (effort(e), on, Do::Effort(Some(e.clone())))
            });
            lines.push(Line::Buttons([usual].into_iter().chain(all).collect()));
        }
        if !known.speeds.is_empty() {
            lines.push(Line::Head(t("Speed", "Скорость").into()));
            let usual = (
                t("Standard", "Обычная").to_owned(),
                settings.speed.is_none(),
                Do::Speed(None),
            );
            let all = known.speeds.iter().map(|(id, name)| {
                let on = settings.speed.as_ref() == Some(id);
                (name.clone(), on, Do::Speed(Some(id.clone())))
            });
            lines.push(Line::Buttons([usual].into_iter().chain(all).collect()));
            let words = t(
                "A faster answer uses the limits up sooner",
                "Быстрый ответ раньше расходует лимиты",
            );
            lines.push(Line::Say(words.into()));
        }
    }
    lines
}

type Model_ = talk::Model;

fn access_lines(model: &Model) -> Vec<Line> {
    let now = model.desk.settings().access;
    let usual = Line::pick(
        t("As configured", "Как настроено"),
        now.is_none(),
        Do::Access(None),
    )
    .about(t(
        "What the agent's own settings say",
        "Как в настройках самого агента",
    ));
    let all = [Access::Ask, Access::Edits, Access::Plan, Access::Full].map(|a| {
        let (name, about) = access(a);
        Line::pick(name, now == Some(a), Do::Access(Some(a))).about(about)
    });
    [usual].into_iter().chain(all).collect()
}

/// Projects that are shown at first; more are found by their name.
const PROJECTS: usize = 40;
/// Those taken out of the list, found by their name.
const REMOVED: usize = 5;

fn project_lines(model: &Model, words: &str) -> Lines {
    let desk = &model.desk;
    let words = words.to_lowercase();
    let fits = |name: &str| name.to_lowercase().contains(&words);
    let projects = desk.projects();
    let out = t("Remove from the list", "Убрать из списка");
    let found = projects.iter().filter(|p| fits(&p.name)).take(PROJECTS);
    let found = found.map(|p| {
        let line = Line::pick(
            p.name.clone(),
            p.path == desk.kept.folder,
            Do::Folder(p.path.clone()),
        );
        line.tail(p.hint.clone().unwrap_or_default())
            .with("folder")
            .cross(out, Do::Project(p.path.clone(), Turn::Hide))
    });
    let hidden = &desk.projects.hidden;
    let gone = hidden.iter().filter(|p| !words.is_empty() && fits(name(p)));
    let gone = gone.take(REMOVED).map(|p| {
        Line::pick(name(p), false, Do::TakeBack(p.clone()))
            .tail(t("removed", "убран"))
            .with("folder")
    });
    let mut all: Vec<Line> = found.chain(gone).collect();
    if all.is_empty() && !words.is_empty() {
        let none = t("There is no such project", "Такого проекта нет");
        all.push(Line::Say(none.into()));
    }
    let add = Line::pick(t("Add a folder…", "Добавить папку…"), false, Do::AddFolder);
    let rule = (!all.is_empty()).then_some(Line::Rule);
    let long = projects.len() > 8 || !hidden.is_empty();
    Lines {
        all,
        foot: rule.into_iter().chain([add.with("folder-plus")]).collect(),
        find: long.then(|| t("Find a project", "Найти проект")),
    }
}

fn agent_lines(model: &Model) -> Vec<Line> {
    let here = model.desk.agent_here().map(|a| a.agent.clone());
    let agents = model.desk.agents.iter().filter(|a| a.installed);
    let lines = agents.map(|a| {
        let mark = if a.agent == "claude" {
            "claude"
        } else {
            "codex"
        };
        Line::pick(
            a.name.clone(),
            here.as_ref() == Some(&a.agent),
            Do::Agent(a.agent.clone()),
        )
        .with(mark)
    });
    lines.collect()
}

impl Render for Composer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = Look::of(cx);
        let words = self.placeholder(cx);
        if self.field.read(cx).presentation().placeholder() != words {
            self.field
                .update(cx, |field, cx| field.set_placeholder(words, window, cx));
        }
        let card = card::draw(self, look, window, cx);
        let mut tray: Vec<AnyElement> = self.tasks(look, cx).into_iter().collect();
        tray.extend(self.jobs(look, cx));
        tray.extend(self.queue(look, cx));
        // Next to the field it speaks of.
        tray.extend(self.edited(look, cx));
        let tray = (!tray.is_empty()).then(|| {
            div()
                .id("tray")
                .mx(px(10.))
                .max_h(px(330.))
                .overflow_y_scroll()
                .rounded_t(px(14.))
                .border_1()
                .border_b_0()
                .border_color(look.border)
                .bg(look.side)
                .text_size(px(13.))
                .children(tray)
        });
        let focused = self.field.focus_handle(cx).is_focused(window);
        let tall = if self.model.read(cx).desk.page == Page::New {
            44.
        } else {
            22.
        };
        let text = self.field.read(cx).value();
        let context = match &self.hints {
            Some(list) if list.is_open() => "Hints",
            _ if self.recall.is_on(&text) => "Recall",
            _ => "Words",
        };
        let hints = self.hints(look, cx);
        let field =
            div()
                .id("field")
                .key_context(context)
                .on_action(cx.listener(|composer, _: &HintUp, _, cx| composer.step_hint(-1, cx)))
                .on_action(cx.listener(|composer, _: &HintDown, _, cx| composer.step_hint(1, cx)))
                .on_action(cx.listener(|composer, _: &HintTake, window, cx| {
                    composer.take_hint(None, window, cx)
                }))
                .on_action(cx.listener(|composer, _: &HintClose, _, cx| {
                    composer.hints = None;
                    cx.notify();
                }))
                .on_action(cx.listener(|composer, _: &RecallBack, window, cx| {
                    composer.recall(true, window, cx)
                }))
                .on_action(cx.listener(|composer, _: &RecallOn, window, cx| {
                    composer.recall(false, window, cx)
                }))
                .relative()
                .children(hints)
                .rounded(px(16.))
                .border_1()
                .border_color(if focused { look.focus } else { look.border })
                .bg(look.over)
                .shadow_sm()
                .cursor_text()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|composer, _, window, cx| {
                        // The empty part of the card is the field, too.
                        window.prevent_default();
                        composer.focus(window, cx);
                    }),
                )
                .children(self.files(look, cx))
                .child(
                    div()
                        .px(px(14.))
                        .pt(px(12.))
                        .pb(px(8.))
                        .min_h(px(tall + 20.))
                        .text_size(px(TEXT))
                        .line_height(px(22.))
                        // The field lets it go on when it is a wish to send, and it
                        // would come back as a new line.
                        .on_action(|_: &Enter, _, _| {})
                        .child(Textarea::new(&self.field)),
                )
                .child(self.controls(look, cx));
        div()
            .w_full()
            .when(self.edits.is_some(), |d| d.key_context("Edit"))
            .on_action(cx.listener(|composer, _: &EndEdit, window, cx| composer.fill(window, cx)))
            .text_color(look.text)
            .on_drop(cx.listener(|composer, paths: &ExternalPaths, _, cx| {
                composer.attach(paths.paths(), cx)
            }))
            .children(card)
            .children(tray)
            .child(field)
            .child(self.place(look, cx))
    }
}

/// A title over the field.
pub fn heading(words: String, look: Look) -> gpui::Div {
    div()
        .text_size(px(24.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(look.text)
        .child(words)
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_context_is_told_in_thousands() {
        assert_eq!(super::room(120_000, 200_000), "Context: 120K of 200K, 60%");
        assert_eq!(super::room(210_400, 200_000), "Context: 210K of 200K, 100%");
    }
}

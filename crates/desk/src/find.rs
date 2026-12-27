//! The search for a thread or a project: all conversations of this computer,
//! whoever began them. The engine answers every letter from memory.

use crate::desk::{Engine, Mark, Page, mark};
use crate::model::Model;
use crate::over::{self, Place};
use crate::projects::Project;
use crate::side::sign;
use crate::words::{ago, called, in_program, name};
use feed::icons::{icon, spinner};
use feed::lang::t;
use feed::look::{Look, SMALL, TEXT};
use feed::now;
use gpui::prelude::*;
use gpui::{App, Context, Entity, Focusable, KeyBinding, ScrollHandle, Window, actions, div, px};
use gpui_base::input::{Input, InputEvent, InputState};
use talk::{Past, Sought, Time, Title};

actions!(find, [Up, Down, Take]);

/// Projects over the threads.
const PROJECTS: usize = 5;
const THREADS: usize = 60;
const WIDTH: f32 = 560.;
const HEIGHT: f32 = 394.;

pub fn keys(cx: &mut App) {
    // Before the field, which has the same keys for its cursor.
    cx.bind_keys([
        KeyBinding::new("up", Up, Some("Find > Input")),
        KeyBinding::new("down", Down, Some("Find > Input")),
        KeyBinding::new("enter", Take, Some("Find > Input")),
    ]);
}

pub fn open(model: &Entity<Model>, window: &mut Window, cx: &mut App) {
    let of = model.clone();
    over::open(model, "find", Place::Top(90.), window, cx, |window, cx| {
        Find::new(of, None, window, cx)
    });
}

struct Entry {
    label: String,
    words: String,
    key: String,
    action: Box<dyn gpui::Action>,
}

/// Commands are local. Typing here never asks the engine for old sessions.
pub(super) fn palette(
    model: &Entity<Model>,
    tabs: &crate::guest::Tabs,
    window: &mut Window,
    cx: &mut App,
) {
    let mut entries: Vec<_> = crate::keys::commands()
        .into_iter()
        .filter(|command| command.id != "palette")
        .filter_map(|command| {
            let (en, ru) = crate::keys::titles(command.id)?;
            Some(Entry {
                label: t(en, ru).to_owned(),
                words: format!("{en} {ru} {}", command.id),
                key: crate::keys::hint(command.id),
                action: command.act,
            })
        })
        .collect();
    for tab in &tabs.guests {
        if tab.id == "terminal" {
            continue;
        }
        let title = &tab.props["tab"]["title"];
        entries.push(Entry {
            label: tab.label(),
            words: format!(
                "{} {} {} {} {}",
                tab.name,
                tab.id,
                tab.title,
                title["en"].as_str().unwrap_or_default(),
                title["ru"].as_str().unwrap_or_default()
            ),
            key: tabs
                .shortcuts
                .get(&tab.id)
                .and_then(|keys| keys.first())
                .cloned()
                .unwrap_or_default(),
            action: Box::new(crate::Visit(tab.id.clone())),
        });
    }
    let of = model.clone();
    over::open(
        model,
        "palette",
        Place::Top(90.),
        window,
        cx,
        move |window, cx| Find::new(of, Some(entries), window, cx),
    );
}

/// A line of what was found.
enum Found {
    Command(usize),
    Project(Project),
    /// With the mark of its thread, when it is open here.
    Thread(Past, Option<Mark>),
}

#[derive(Clone, PartialEq)]
enum Target {
    Command(usize),
    Project(String),
    Chat(String),
    Session(String, String),
}

impl Found {
    fn matches(&self, target: &Target) -> bool {
        match (self, target) {
            (Self::Command(i), Target::Command(j)) => i == j,
            (Self::Project(p), Target::Project(path)) => &p.path == path,
            (Self::Thread(p, _), Target::Chat(chat)) => p.chat.as_ref() == Some(chat),
            (Self::Thread(p, _), Target::Session(agent, session)) => {
                &p.agent == agent && &p.session == session
            }
            _ => false,
        }
    }

    fn target(&self) -> Target {
        match self {
            Self::Command(n) => Target::Command(*n),
            Self::Project(p) => Target::Project(p.path.clone()),
            Self::Thread(p, _) => match &p.chat {
                Some(id) => Target::Chat(id.clone()),
                None => Target::Session(p.agent.clone(), p.session.clone()),
            },
        }
    }
}

pub struct Find {
    picked: Option<Target>,
    entries: Option<Vec<Entry>>,
    model: Entity<Model>,
    field: Entity<InputState>,
    at: usize,
    scroll: ScrollHandle,
}

impl Find {
    fn new(
        model: Entity<Model>,
        entries: Option<Vec<Entry>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let field = cx.new(|cx| {
            let words = if entries.is_some() {
                t("Find a command", "Найти команду")
            } else {
                t("Name of a thread or project", "Название треда или проекта")
            };
            let mut field = InputState::new(window, cx);
            field.set_placeholder(words, window, cx);
            field
        });
        field.focus_handle(cx).focus(window, cx);
        cx.subscribe(&field, |find: &mut Self, _, event, cx| {
            if let InputEvent::Change = event {
                find.at = 0;
                find.picked = None;
                find.scroll.scroll_to_item(0);
                find.ask(cx);
                cx.notify();
            }
        })
        .detach();
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        let find = Self {
            picked: None,
            entries,
            model,
            field,
            at: 0,
            scroll: ScrollHandle::new(),
        };
        find.ask(cx);
        // Keep only an open, visible history search live. The command palette
        // does not access agent files. Each provider has its own rate limit.
        if find.entries.is_none() && find.model.read(cx).snapshot().is_none() {
            cx.spawn(async move |view, cx| {
                loop {
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(2500))
                        .await;
                    if view
                        .update(cx, |v, cx| {
                            let m = v.model.read(cx);
                            if m.front && matches!(m.desk.engine, Engine::Here) {
                                m.ask(talk::wire::Request::Past { words: v.words(cx) });
                            }
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            })
            .detach();
        }
        find
    }

    fn words(&self, cx: &App) -> String {
        self.field.read(cx).value().trim().to_owned()
    }

    fn ask(&self, cx: &mut Context<Self>) {
        if self.entries.is_some() {
            return;
        }
        let words = self.words(cx);
        self.model.update(cx, |model, _| model.ask_past(&words));
    }

    /// Projects first, once words are typed, then the threads, the newest on top.
    fn found(&self, cx: &App) -> Vec<Found> {
        let words = self.words(cx);
        let sought = Sought::new(&words);
        if let Some(entries) = &self.entries {
            return entries
                .iter()
                .enumerate()
                .filter(|(_, entry)| sought.in_any(&[&entry.words, &entry.label, &entry.key]))
                .map(|(index, _)| Found::Command(index))
                .collect();
        }
        let model = self.model.read(cx);
        let desk = &model.desk;
        let projects = match words.is_empty() {
            true => vec![],
            false => desk.projects(),
        };
        let projects = projects.into_iter();
        let projects = projects.filter(|p| sought.in_any(&[&p.name]));
        let projects = projects.take(PROJECTS).map(Found::Project);
        let threads = threads(model, &sought).into_iter().map(|past| {
            let row = desk
                .consoles
                .iter()
                .find(|r| r.agent == past.agent && r.session.as_deref() == Some(&past.session))
                .or_else(|| past.chat.as_ref().and_then(|c| desk.row(c)));
            let mark = row.and_then(mark);
            Found::Thread(past, mark)
        });
        projects.chain(threads).collect()
    }

    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        let rows = self.found(cx);
        let count = rows.len() as isize;
        if count > 0 {
            self.at = (self.at as isize + by).rem_euclid(count) as usize;
            self.picked = Some(rows[self.at].target());
            self.scroll.scroll_to_item(self.at);
            cx.notify();
        }
    }

    fn take(&mut self, target: Option<Target>, window: &mut Window, cx: &mut Context<Self>) {
        let rows = self.found(cx);
        let Some(found) = rows
            .into_iter()
            .find(|r| target.as_ref().is_none_or(|t| r.matches(t)))
        else {
            // The chosen session disappeared between rendering and Enter.
            self.picked = None;
            self.at = 0;
            cx.notify();
            return;
        };
        over::close(&self.model, window, cx);
        match found {
            Found::Command(n) => {
                if let Some(entry) = self.entries.as_ref().and_then(|entries| entries.get(n)) {
                    window.dispatch_action(entry.action.boxed_clone(), cx);
                }
            }
            Found::Project(project) => self.model.update(cx, |model, cx| {
                model.choose_project(project.path, cx);
                model.go(Page::New, cx);
            }),
            Found::Thread(past, _) => self.model.update(cx, |model, cx| model.open_past(past, cx)),
        }
    }

    fn line(
        &self,
        n: usize,
        found: &Found,
        now: Time,
        look: Look,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let (glyph, title, about, mark) = match found {
            Found::Command(n) => {
                let entry = &self.entries.as_ref().expect("a command in the palette")[*n];
                (
                    icon("sliders-horizontal", 14., look.dim).into_any_element(),
                    entry.label.clone(),
                    entry.key.clone(),
                    None,
                )
            }
            Found::Project(p) => {
                let hint = p.hint.as_ref().map(|h| format!("{h} · "));
                let words = t("new thread in the project", "новый тред в проекте");
                let about = hint.unwrap_or_default() + words;
                (
                    icon("folder", 14., look.muted).into_any_element(),
                    p.name.clone(),
                    about,
                    None,
                )
            }
            Found::Thread(past, mark) => {
                let live = if past.chat.as_deref().is_some_and(talk::snapshot::is_view) {
                    Some(t("Snapshot", "Снимок").to_owned())
                } else {
                    past.live.as_ref().map(|live| in_program(&live.app))
                };
                let parts = [
                    live,
                    Some(name(&past.project).to_owned()),
                    Some(ago(past.updated, now)),
                ];
                let about: Vec<String> = parts.into_iter().flatten().collect();
                let title = match past.title.is_empty() {
                    true => called(&Title::None),
                    false => past.title.clone(),
                };
                let glyph =
                    feed::icons::glyph(feed::icons::agent_mark(&past.agent), 14., look.dim, look);
                (glyph, title, about.join(" · "), *mark)
            }
        };
        let target = found.target();
        let other = target.clone();
        div()
            .id(("found", n))
            .debug_selector(|| format!("found-{n}"))
            .role(gpui::Role::ListItem)
            .aria_label(title.clone())
            .aria_description(about.clone())
            .aria_selected(n == self.at)
            .flex()
            .flex_none()
            .items_center()
            .gap(px(9.))
            .h(px(34.))
            .px(px(9.))
            .rounded(px(7.))
            .cursor_pointer()
            .when(n == self.at, |d| d.bg(look.selected))
            .hover(|s| s.bg(look.hover))
            .child(glyph)
            .child(div().flex_1().min_w_0().truncate().child(title))
            .child(
                div()
                    .flex_none()
                    .max_w(px(240.))
                    .truncate()
                    .text_size(px(11.5))
                    .text_color(look.dim)
                    .child(about),
            )
            .children(mark.map(|m| sign(m, 14., look)))
            .on_mouse_down(
                gpui::MouseButton::Right,
                cx.listener(move |find, event: &gpui::MouseDownEvent, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                    let Some(Found::Thread(past, _)) =
                        find.found(cx).into_iter().find(|r| r.matches(&other))
                    else {
                        return;
                    };
                    let lines = actions_for(find.model.read(cx), &past);
                    if !lines.is_empty() {
                        crate::menu::open(
                            &find.model,
                            "found",
                            move |_, _| lines.clone().into(),
                            Some(event.position),
                            window,
                            cx,
                        )
                    }
                }),
            )
            .on_click(
                cx.listener(move |find, _, window, cx| find.take(Some(target.clone()), window, cx)),
            )
    }
}

fn actions_for(model: &Model, past: &Past) -> Vec<crate::menu::Line> {
    use crate::menu::{Do, Line};
    if let Some(row) = model
        .desk
        .consoles
        .iter()
        .find(|r| r.agent == past.agent && r.session.as_deref() == Some(&past.session))
    {
        return crate::side::console_actions(model, &row.chat);
    }
    if let Some(chat) = &past.chat
        && model.desk.row(chat).is_some()
    {
        return crate::side::thread_actions(model, chat);
    }
    if past.session.is_empty() || past.chat.as_deref().is_some_and(talk::snapshot::is_view) {
        return vec![];
    }
    let mut lines = vec![
        Line::pick(
            t("Pin", "Закрепить"),
            false,
            Do::PinPast(Box::new(past.clone())),
        )
        .with("pin"),
        Line::pick(
            t("Rename", "Переименовать"),
            false,
            Do::RenamePast(Box::new(past.clone())),
        )
        .with("pencil"),
    ];
    if model.terminal && std::path::Path::new(&past.folder).is_absolute() {
        lines.push(
            Line::pick(
                t("Terminal in this folder", "Терминал в этой папке"),
                false,
                Do::Launch(crate::Launch::In(past.folder.clone().into())),
            )
            .with("terminal"),
        );
    }
    lines.push(
        Line::pick(
            t("Copy the path", "Скопировать путь"),
            false,
            Do::Clipboard(past.folder.clone()),
        )
        .with("copy"),
    );
    lines.push(
        Line::pick(
            t("Copy session ID", "Скопировать ID сессии"),
            false,
            Do::Clipboard(past.session.clone()),
        )
        .with("copy"),
    );
    if let Some(chat) = &past.chat {
        lines.push(
            Line::pick(
                t("Copy thread ID", "Скопировать ID треда"),
                false,
                Do::Clipboard(chat.clone()),
            )
            .with("copy"),
        );
    }
    lines
}

/// What the engine has found, else what the window knows itself: the open
/// threads are there before the first answer.
fn threads(model: &Model, sought: &Sought) -> Vec<Past> {
    let desk = &model.desk;
    if let Some(found) = &model.past().found {
        // An answer to the words before may not fit any more.
        let fits = |p: &&Past| {
            let row = p.chat.as_ref().and_then(|c| desk.row(c));
            let named = row.map(|r| called(&r.title)).unwrap_or_default();
            !model.past().is_old()
                || sought.in_any(&[
                    &p.title,
                    &named,
                    name(&p.project),
                    &p.session,
                    p.chat.as_deref().unwrap_or_default(),
                ])
        };
        return found.iter().filter(fits).take(THREADS).cloned().collect();
    }
    let rows = desk
        .rows()
        .iter()
        .filter(|r| !talk::snapshot::is_view(&r.chat))
        .chain(
            desk.consoles
                .iter()
                .filter(|r| r.session.is_some() && model.original_chat(&r.chat).is_none()),
        )
        .chain(model.archived())
        .map(|r| Past {
            agent: r.agent.clone(),
            session: r.session.clone().unwrap_or_default(),
            folder: r.folder.clone(),
            project: r.project.clone(),
            title: called(&r.title),
            branch: r.branch.clone(),
            created: r.opened,
            updated: r.updated,
            chat: (!desk.kept.consoles.contains_key(&r.chat)).then(|| r.chat.clone()),
            live: r.live.clone(),
        });
    let rows = rows.filter(|p| {
        sought.in_any(&[
            &p.title,
            &p.agent,
            p.branch.as_deref().unwrap_or_default(),
            name(&p.project),
            &p.session,
            p.chat.as_deref().unwrap_or_default(),
        ])
    });
    let mut rows: Vec<Past> = rows.collect();
    rows.sort_by_key(|p| std::cmp::Reverse(p.updated));
    rows
}

impl Render for Find {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = Look::of(cx);
        let found = self.found(cx);
        if let Some(target) = &self.picked {
            let at = found.iter().position(|row| row.matches(target));
            if let Some(at) = at {
                if self.at != at {
                    self.at = at;
                    self.scroll.scroll_to_item(at);
                }
            } else {
                // Invalidate a vanished selection. The next Enter only clears it.
                self.at = 0;
            }
        }
        self.at = self.at.min(found.len().saturating_sub(1));
        let model = self.model.read(cx);
        let away = match &model.desk.engine {
            _ if self.entries.is_some() || model.snapshot().is_some() => None,
            Engine::Away(why) => Some(why.clone()),
            _ => None,
        };
        let looking = self.entries.is_none() && model.past().looking && away.is_none();
        let quiet = || {
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(9.))
                .h(px(34.))
                .px(px(9.))
                .text_size(px(SMALL))
                .text_color(look.dim)
        };
        let end = match (looking, away) {
            (true, _) => {
                let words = t("Searching old threads too", "Ищу и в старых тредах");
                Some(quiet().child(spinner(13., look.dim)).child(words))
            }
            (false, Some(why)) => {
                Some(quiet().child(crate::words::engine_unavailable("find-away", why)))
            }
            (false, None) if found.is_empty() => {
                Some(quiet().child(t("Nothing found", "Ничего не нашлось")))
            }
            _ => None,
        };
        let now = now();
        let lines = found.iter().enumerate();
        let lines = lines.map(|(n, f)| self.line(n, f, now, look, cx).into_any_element());
        let lines: Vec<_> = lines.collect();
        div()
            .id("find")
            .key_context("Find")
            .w(px(WIDTH))
            .h(px(46. + HEIGHT))
            .flex()
            .flex_col()
            .text_size(px(13.))
            .on_action(cx.listener(|find, _: &Up, _, cx| find.step(-1, cx)))
            .on_action(cx.listener(|find, _: &Down, _, cx| find.step(1, cx)))
            .on_action(
                cx.listener(|find, _: &Take, window, cx| {
                    find.take(find.picked.clone(), window, cx)
                }),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(10.))
                    .h(px(46.))
                    .px(px(15.))
                    .border_b_1()
                    .border_color(look.border)
                    .text_size(px(TEXT))
                    .child(icon("search", 15., look.dim))
                    .child(div().flex_1().child(Input::new(&self.field))),
            )
            .child(
                div()
                    .id("found")
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .p(px(6.))
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .children(lines)
                    .children(end),
            )
    }
}

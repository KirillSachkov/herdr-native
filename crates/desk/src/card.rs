//! The card over the field: what the agent asks of the person.

use crate::composer::Composer;
use feed::icons::icon;
use feed::lang::t;
use feed::look::{Look, SMALL};
use feed::{acts, change};
use gpui::prelude::*;
use gpui::{AnyElement, Context, ElementId, FontWeight, Stateful, Window, div, px, relative};
use gpui_base::text::TextView;
use talk::*;

/// Changed lines that a card shows.
const LINES: usize = 200;

pub fn draw(
    composer: &Composer,
    look: Look,
    window: &mut Window,
    cx: &mut Context<Composer>,
) -> Option<AnyElement> {
    let ask = composer.ask(cx)?.clone();
    let model = composer.model.read(cx);
    let open = model.here()?;
    let child = composer.child.as_ref().and_then(|id| model.desk.row(id));
    let folder = child
        .or_else(|| model.desk.open())
        .map(|r| r.folder.clone())
        .unwrap_or_default();
    let more = child
        .map_or(open.head.asks.len(), |r| r.child_asks.len())
        .saturating_sub(1);
    let link = |row: &talk::wire::Row, id: &'static str, words: String| {
        let chat = row.chat.clone();
        div()
            .id(id)
            .debug_selector(|| id.into())
            .role(gpui::Role::Link)
            .aria_label(words.clone())
            .cursor_pointer()
            .text_size(px(SMALL))
            .text_color(look.muted)
            .hover(|s| s.underline())
            .truncate()
            .child(words)
            .on_click(cx.listener(move |composer, _, _, cx| {
                composer
                    .model
                    .update(cx, |m, cx| m.go(crate::Page::Chat(chat.clone()), cx))
            }))
    };
    let from = ask.from.as_ref().map(|job| {
        let job = open
            .head
            .jobs
            .iter()
            .find(|j| child.is_none() && j.id == *job);
        job.map_or(t("A subagent", "Субагент").to_owned(), |j| {
            acts::line(&j.title, 60)
        })
    });
    let source = child.map(|row| {
        link(
            row,
            "child-title",
            format!(
                "{} {}",
                t("A child thread asks:", "Спрашивает дочерний:"),
                crate::words::called(&row.title)
            ),
        )
    });
    let reply_in_child = child.map(|row| {
        link(
            row,
            "child-words",
            t(
                "Answer in words in its thread",
                "Ответить словами в его треде",
            )
            .to_owned(),
        )
    });
    let (title, body, buttons) = match &ask.what {
        AskWhat::Leave {
            act,
            edits,
            why,
            always,
            only_no,
            choices,
            rights,
        } => {
            let (_, name) = acts::title(act, &folder);
            let title = match act {
                Act::Run { .. } => t("Run this command?", "Выполнить команду?").to_owned(),
                _ => format!("{}?", name),
            };
            let mut body = vec![];
            if let Act::Run { command, .. } = act {
                body.push(mono(command, look));
            }
            if let Act::Other { input, .. } = act {
                body.push(mono(input, look));
            }
            let mut left = LINES;
            for edit in edits {
                body.push(
                    change(edit, &folder, look, left)
                        .flex_none()
                        .into_any_element(),
                );
                left = left.saturating_sub(edit.lines.len());
            }
            if !why.is_empty() {
                body.push(small(why, look));
            }
            body.extend(rights.iter().map(|r| small(&right(r), look)));
            let mut buttons = vec![];
            if !choices.is_empty() {
                for (i, (key, label)) in choices.iter().enumerate() {
                    let answer = Answer::Chosen([("permission".into(), vec![key.clone()])].into());
                    buttons.push(say(format!("grant-{i}"), label, i == 0, answer, look, cx));
                }
            } else if !only_no {
                buttons.push(say(
                    "allow",
                    t("Allow", "Разрешить"),
                    true,
                    Answer::Allow,
                    look,
                    cx,
                ));
                if let Some(grants) = always {
                    body.extend(always_words(grants).map(|w| small(&w, look)));
                    let words = match grants.iter().all(|g| g.span == Span::Session) {
                        true => t("For the whole session", "На всю сессию"),
                        false => t("Always", "Всегда"),
                    };
                    buttons.push(say("always", words, false, Answer::Always, look, cx));
                }
            }
            buttons.push(say(
                "deny",
                t("Deny", "Запретить"),
                false,
                Answer::Deny(String::new()),
                look,
                cx,
            ));
            (title, body, buttons)
        }
        AskWhat::Rights { rights, why } => {
            let mut body: Vec<AnyElement> = rights.iter().map(|r| small(&right(r), look)).collect();
            if !why.is_empty() {
                body.insert(0, small(why, look));
            }
            let buttons = vec![
                say(
                    "allow",
                    t("Allow", "Разрешить"),
                    true,
                    Answer::Allow,
                    look,
                    cx,
                ),
                say(
                    "always",
                    t("For the whole session", "На всю сессию"),
                    false,
                    Answer::Always,
                    look,
                    cx,
                ),
                say(
                    "deny",
                    t("Deny", "Запретить"),
                    false,
                    Answer::Deny(String::new()),
                    look,
                    cx,
                ),
            ];
            (
                t("Give more access?", "Дать больше прав?").to_owned(),
                body,
                buttons,
            )
        }
        AskWhat::Plan { text } => {
            let id = ElementId::Name(format!("plan-{}", ask.id).into());
            let plan = TextView::markdown(id, text.clone())
                .selectable(true)
                .into_any_element();
            let buttons = vec![
                say(
                    "accept",
                    t("Accept the plan", "Принять план"),
                    true,
                    Answer::Allow,
                    look,
                    cx,
                ),
                say(
                    "plan-on",
                    t("Keep planning", "Планировать дальше"),
                    false,
                    Answer::Deny(String::new()),
                    look,
                    cx,
                ),
            ];
            (
                t("The plan is ready", "План готов").to_owned(),
                vec![plan],
                buttons,
            )
        }
        AskWhat::Questions { questions } => question(composer, questions, look, cx)?,
    };
    let head = div()
        .id("prompt-title")
        .role(gpui::Role::Heading)
        .aria_label(title.clone())
        .flex()
        .items_start()
        .gap(px(9.))
        .child(div().pt(px(2.)).child(icon("is-blocked", 14., look.asks)))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .debug_selector(|| format!("asks: {title}"))
                .font_weight(FontWeight::MEDIUM)
                .child(title.clone())
                .children(from.map(|f| small(&f, look))),
        )
        .when(more > 0, |d| {
            let words = format!("{} {more}", t("and more:", "и ещё:"));
            let more = div().debug_selector(|| format!("asks: {words}"));
            d.child(more.text_size(px(SMALL)).text_color(look.dim).child(words))
        });
    let tall = window.viewport_size().height * 0.34;
    // A scroll position belongs to just one page of this question.
    let walk = composer.walk.as_ref()?;
    let page = format!("asked-{}-{}-{}", walk.chat, walk.ask, walk.at);
    let card = div()
        .p(px(14.))
        .flex()
        .flex_col()
        .gap(px(10.))
        .text_size(px(13.5))
        .children(source)
        .child(head)
        .when(!body.is_empty(), |d| {
            d.child(
                div()
                    .id(ElementId::Name(page.into()))
                    .debug_selector(|| "asked".into())
                    .max_h(tall)
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(px(7.))
                    .children(body),
            )
        })
        .children(reply_in_child)
        .when(!buttons.is_empty(), |d| {
            d.child(div().flex().flex_wrap().gap(px(7.)).children(buttons))
        });
    Some(card.into_any_element())
}

type Parts = (String, Vec<AnyElement>, Vec<Stateful<gpui::Div>>);

fn question(
    composer: &Composer,
    questions: &[Question],
    look: Look,
    cx: &mut Context<Composer>,
) -> Option<Parts> {
    let walk = composer.walk.as_ref()?;
    let question = questions.get(walk.at)?;
    let mut body = vec![];
    if questions.len() > 1 {
        let words = format!("{} {} {}", walk.at + 1, t("of", "из"), questions.len());
        let words = match question.header.is_empty() {
            true => words,
            false => format!("{} · {words}", question.header),
        };
        body.push(small(&words, look));
    } else if !question.header.is_empty() && question.header != question.text {
        body.push(small(&question.header, look));
    }
    for (n, option) in question.options.iter().enumerate() {
        let on = walk.ticked.contains(&n);
        let mark = match question.many {
            true => div()
                .size(px(15.))
                .mt(px(2.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(4.))
                .border_1()
                .border_color(if on { look.text } else { look.dim })
                .when(on, |d| d.bg(look.text).child(icon("check", 11., look.back))),
            false => div()
                .size(px(19.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(6.))
                .bg(look.selected)
                .text_size(px(11.))
                .text_color(look.muted)
                .child((n + 1).to_string()),
        };
        body.push(
            div()
                .id(("option", walk.at * 100 + n))
                .role(if question.many {
                    gpui::Role::CheckBox
                } else {
                    gpui::Role::RadioButton
                })
                .aria_label(option.label.clone())
                .aria_toggled(if on {
                    gpui::Toggled::True
                } else {
                    gpui::Toggled::False
                })
                .when(!option.about.is_empty(), |d| {
                    d.aria_description(option.about.clone())
                })
                .debug_selector(|| format!("option-{n}"))
                .flex()
                .flex_none()
                .items_start()
                .gap(px(10.))
                .px(px(9.))
                .py(px(7.))
                .rounded(px(10.))
                .border_1()
                .border_color(if on { look.focus } else { look.border })
                .cursor_pointer()
                .hover(|s| s.bg(look.hover))
                .child(mark.flex_none())
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(option.label.clone())
                        .when(!option.about.is_empty(), |d| {
                            d.child(small(&option.about, look))
                        }),
                )
                .on_click(cx.listener(move |composer, _, _, cx| composer.pick(Some(n), cx)))
                .into_any_element(),
        );
    }
    let buttons = question.many.then(|| {
        let words = match walk.at + 1 == questions.len() {
            true => t("Reply", "Ответить"),
            false => t("Next", "Дальше"),
        };
        let ready = !walk.ticked.is_empty();
        action("next", words, true, look)
            .when(!ready, |d| d.opacity(0.45))
            .on_click(cx.listener(|composer, _, _, cx| composer.pick(None, cx)))
    });
    Some((question.text.clone(), body, buttons.into_iter().collect()))
}

fn say(
    id: impl Into<gpui::SharedString>,
    words: &str,
    first: bool,
    answer: Answer,
    look: Look,
    cx: &mut Context<Composer>,
) -> Stateful<gpui::Div> {
    action(id, words, first, look)
        .on_click(cx.listener(move |composer, _, _, cx| composer.say(answer.clone(), cx)))
}

pub fn action(
    id: impl Into<gpui::SharedString>,
    words: &str,
    first: bool,
    look: Look,
) -> Stateful<gpui::Div> {
    let id = id.into();
    div()
        .id(id.clone())
        .role(gpui::Role::Button)
        .aria_label(words.to_owned())
        .debug_selector(|| id.to_string())
        .flex()
        .items_center()
        .h(px(30.))
        .px(px(13.))
        .rounded(px(9.))
        .cursor_pointer()
        .text_size(px(13.))
        .map(|d| match first {
            true => d
                .bg(look.text)
                .text_color(look.back)
                .hover(|s| s.opacity(0.88)),
            false => d
                .border_1()
                .border_color(look.border)
                .hover(|s| s.bg(look.hover)),
        })
        .child(words.to_owned())
}

fn mono(text: &str, look: Look) -> AnyElement {
    div()
        .flex_none()
        .w_full()
        .p(px(10.))
        .rounded(px(9.))
        .bg(look.raised)
        .debug_selector(|| format!("asked: {text}"))
        .font_family(feed::look::mono())
        .text_size(px(feed::look::code_size()))
        .line_height(px(feed::look::code_size() + 6.))
        .child(text.to_owned())
        .into_any_element()
}

fn small(text: &str, look: Look) -> AnyElement {
    div()
        .flex_none()
        .debug_selector(|| format!("asked: {text}"))
        .text_size(px(SMALL))
        .line_height(relative(1.45))
        .font_weight(FontWeight::NORMAL)
        .text_color(look.muted)
        .child(text.to_owned())
        .into_any_element()
}

fn right(right: &Right) -> String {
    match right {
        Right::Network => t("The network", "Сеть").into(),
        Right::Host(host) => format!("{} {host}", t("The network:", "Сеть:")),
        Right::Read(path) => format!("{} {path}", t("Read:", "Чтение:")),
        Right::Write(path) => format!("{} {path}", t("Write:", "Запись:")),
        Right::Other(words) => words.clone(),
    }
}

/// What “always” would allow, and for how long.
fn always_words(grants: &[Grant]) -> impl Iterator<Item = String> {
    grants.iter().map(|grant| {
        let what = match &grant.what {
            Granted::Rule(rule) => rule.clone(),
            Granted::Tool(tool) => format!("{} {tool}", t("any call of", "любой вызов")),
            Granted::Folder(folder) => format!("{} {folder}", t("the folder", "папка")),
            Granted::Access(access) => crate::words::access(*access).0.to_owned(),
            Granted::Same => t("the same rights", "те же права").to_owned(),
        };
        let span = match grant.span {
            Span::Session => t("until the session ends", "до конца сессии"),
            Span::Project => t("in this project", "в этом проекте"),
            Span::ProjectForAll => t("in this project, for everyone", "в этом проекте, для всех"),
            Span::Everywhere => t("in all projects", "во всех проектах"),
        };
        format!("{} {what}, {span}", t("Always:", "Всегда:"))
    })
}

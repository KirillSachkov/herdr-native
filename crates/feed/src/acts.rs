//! What an agent did, in words of the person.

use crate::lang::{n, t, tokens};
use talk::*;

/// Characters of a command that stand in the line of its step.
const TITLE: usize = 120;

/// The icon and the line of a step. `folder`: where the chat is, its paths are told from there.
pub fn title(act: &Act, folder: &str) -> (&'static str, String) {
    let path = |path: &str| short(path, folder);
    match act {
        Act::Run { command, about } => {
            let words = if about.is_empty() { command } else { about };
            ("terminal", line(words, TITLE))
        }
        Act::Read { path: p } => ("file-text", format!("{} {}", t("Read", "Чтение"), path(p))),
        Act::Edit { path: p } => ("pencil", format!("{} {}", t("Edit", "Правка"), path(p))),
        Act::Write { path: p } => ("pencil", format!("{} {}", t("Write", "Запись"), path(p))),
        Act::Search { what, place } => {
            let what = line(what, TITLE);
            let words = if place.is_empty() || place == folder {
                format!("{}: {what}", t("Search", "Поиск"))
            } else {
                let place = path(place);
                format!("{}: {what} – {place}", t("Search", "Поиск"))
            };
            ("search", words)
        }
        Act::Web { what } => {
            let is_page = what.starts_with("http://") || what.starts_with("https://");
            let words = match is_page {
                true => line(what, TITLE),
                false => format!("{}: {}", t("Web search", "Поиск в сети"), line(what, TITLE)),
            };
            ("globe", words)
        }
        Act::Agent { about, .. } => ("bot", line(about, TITLE)),
        Act::Tell { about, .. } => (
            "bot",
            format!(
                "{} {}",
                t("To the subagent:", "Субагенту:"),
                line(about, TITLE)
            ),
        ),
        Act::Ask { questions, .. } => {
            let first = questions.first().map_or("", |q| q);
            ("circle-help", line(first, TITLE))
        }
        Act::Plan { .. } => ("map", t("Plan", "План").to_owned()),
        Act::Tasks => ("list-todo", t("Tasks", "Задачи").to_owned()),
        Act::Skill { name } => ("sparkles", format!("{} {name}", t("Skill", "Скилл"))),
        Act::Picture { .. } => ("image", t("Picture", "Картинка").to_owned()),
        Act::Other { name, .. } if name == "TaskStop" => {
            let words = t("Stop a background task", "Остановка фоновой задачи");
            ("wrench", words.to_owned())
        }
        Act::Other { name, .. } => ("wrench", line(name, TITLE)),
    }
}

/// The first line of a text, not longer than this.
pub fn line(text: &str, max: usize) -> String {
    let text = text.trim();
    let first = text.lines().next().unwrap_or("");
    let cut: String = first.chars().take(max).collect();
    if cut.len() < text.len() {
        return cut + "…";
    }
    cut
}

/// The last lines of a text.
pub fn tail(text: &str, lines: usize) -> &str {
    let text = text.trim_end();
    let mut ends = text.rmatch_indices('\n');
    ends.nth(lines - 1).map_or(text, |(at, _)| &text[at + 1..])
}

/// A path from the folder of the chat, or from the home folder.
pub fn short(path: &str, folder: &str) -> String {
    let inside = |root: &str| {
        let rest = path.strip_prefix(root.trim_end_matches('/'))?;
        rest.strip_prefix('/').filter(|r| !r.is_empty())
    };
    if let Some(rest) = inside(folder) {
        return rest.to_owned();
    }
    let home = std::env::var("HOME").unwrap_or_default();
    match inside(&home).filter(|_| home.len() > 1) {
        Some(rest) => format!("~/{rest}"),
        None => path.to_owned(),
    }
}

pub fn name(path: &str) -> &str {
    let name = path.trim_end_matches('/').rsplit('/').next();
    name.filter(|n| !n.is_empty()).unwrap_or(path)
}

/// “3 edits, 2 commands, 1 file read”.
pub fn summary<'a>(items: impl Iterator<Item = &'a Item>) -> String {
    let mut count = [0u64; 6];
    for item in items {
        let Body::Step(step) = &item.body else {
            continue;
        };
        count[match step.act {
            Act::Edit { .. } | Act::Write { .. } => 0,
            Act::Run { .. } => 1,
            Act::Read { .. } => 2,
            Act::Search { .. } | Act::Web { .. } => 3,
            Act::Agent { .. } => 4,
            Act::Tasks => continue,
            _ => 5,
        }] += 1;
    }
    let words = [
        (
            ["{} edit", "{} edits"],
            ["{} правка", "{} правки", "{} правок"],
        ),
        (
            ["{} command", "{} commands"],
            ["{} команда", "{} команды", "{} команд"],
        ),
        (
            ["{} file read", "{} files read"],
            [
                "прочитан {} файл",
                "прочитано {} файла",
                "прочитано {} файлов",
            ],
        ),
        (
            ["{} search", "{} searches"],
            ["{} поиск", "{} поиска", "{} поисков"],
        ),
        (
            ["{} subagent", "{} subagents"],
            ["{} субагент", "{} субагента", "{} субагентов"],
        ),
        (
            ["{} action", "{} actions"],
            ["{} действие", "{} действия", "{} действий"],
        ),
    ];
    let all = count.iter().zip(words).filter(|(c, _)| **c > 0);
    let all: Vec<String> = all.map(|(c, (en, ru))| n(*c, en, ru)).collect();
    match all.is_empty() {
        true => t("Thinking", "Размышление").to_owned(),
        false => all.join(", "),
    }
}

/// What a note of the app says.
pub fn note(note: &Note) -> String {
    match note {
        Note::Stopped => t("Stopped", "Остановлен").into(),
        Note::Compacted { from, to } => {
            let words = t("Context compacted", "Контекст сжат");
            match (from, to) {
                (Some(a), Some(b)) => format!("{words}: {} → {}", tokens(*a), tokens(*b)),
                _ => words.into(),
            }
        }
        Note::CompactFailed { why } => {
            let words = t("Couldn't compact the context", "Не удалось сжать контекст");
            joined(words, why)
        }
        Note::SessionUnavailable { agent, missing } => {
            let words = if *missing {
                t(
                    "Session not found. The transcript is here. Retry to start a new session.",
                    "Сессия не найдена. Переписка сохранена. Повторите отправку, чтобы начать новую сессию.",
                )
            } else {
                t(
                    "Cannot read the session. The transcript is here. Check access before retrying.",
                    "Не удалось прочитать сессию. Переписка сохранена. Проверьте доступ перед повторной отправкой.",
                )
            };
            format!("{agent} – {words}")
        }
        Note::ServerFailed { name } => {
            format!(
                "{} {name}",
                t("Didn't start: MCP server", "Не запустился MCP-сервер")
            )
        }
        Note::Model { from, to } => format!(
            "{}: {} → {}",
            t("The model has changed", "Модель сменилась"),
            model(from),
            model(to)
        ),
        Note::FastOff { why } => {
            let words = t("Fast mode is off", "Быстрый режим выключен");
            joined(
                words,
                match why {
                    FastOff::Cooldown => {
                        t("its limit is used up for now", "его лимит пока исчерпан")
                    }
                    FastOff::NoCredits => t(
                        "usage credits are off. Answers use standard speed. Enable credits at claude.ai in Settings → Usage",
                        "кредиты отключены. Ответы идут с обычной скоростью. Включить кредиты можно на claude.ai в Settings → Usage",
                    ),
                    FastOff::Other(why) => why,
                },
            )
        }
        Note::TerminalHistory { agent } => format!(
            "{agent} {}",
            t(
                "doesn't show what was said in the terminal",
                "не показывает, о чём говорили в терминале",
            )
        ),
        Note::Cleared => t(
            "The conversation starts anew. The previous one is in the search",
            "Разговор начат заново. Предыдущий можно найти в поиске",
        )
        .into(),
        Note::Warning { text } => line(text, 600),
    }
}

fn joined(words: &str, why: &str) -> String {
    match why.is_empty() {
        true => words.to_owned(),
        false => format!("{words}: {why}"),
    }
}

/// Why an answer broke off. `clock`: how a time is written.
pub fn problem(problem: &Problem, agent: &str, clock: impl Fn(Time) -> String) -> String {
    let own = |words: String| match problem.text.is_empty() {
        true => words,
        false => problem.text.clone(),
    };
    match &problem.why {
        Why::SignIn {
            name,
            command,
            interactive,
            ..
        } => {
            let start = t("Sign in to", "Войдите в");
            let run = t("Run in a terminal", "Выполните в терминале");
            let prompt = if *interactive {
                t(
                    ". The program will offer to sign in",
                    ". Программа предложит войти",
                )
            } else {
                ""
            };
            format!("{start} {name}. {run}: {command}{prompt}")
        }
        Why::LoggedOut => format!(
            "{agent} {}",
            t(
                "has logged out. Sign in again in a terminal",
                "разлогинился. Войдите заново в терминале"
            )
        ),
        Why::Limit { until } => {
            let words = match t("en", "ru") {
                "ru" => format!("Лимит {agent} исчерпан."),
                _ => format!("The limit of {agent} is used up."),
            };
            match until {
                Some(at) => {
                    let resets = t("It resets at", "Сбросится в");
                    format!("{words} {resets} {}", clock(*at))
                }
                None => own(words),
            }
        }
        Why::Gone => {
            let mut reason = format!("{agent} {}", t("has exited", "завершился"));
            if !problem.text.is_empty() {
                reason.push_str(" – ");
                reason.push_str(&problem.text);
            }
            reason
        }
        Why::InTerminal => t(
            "This conversation is open in a terminal. Close it there and the chat will go on",
            "Этот разговор открыт в терминале. Закройте его там, и чат продолжится",
        )
        .into(),
        Why::NotInstalled => match problem.text.split_once(" isn't installed. To install: ") {
            Some((name, command)) => format!(
                "{name} {} {command}",
                t(
                    "isn't installed. To install:",
                    "не установлен. Команда установки:"
                )
            ),
            None => own(format!(
                "{agent} {}",
                t(
                    "is not installed on this computer",
                    "не установлен на этом компьютере"
                )
            )),
        },
        Why::NoFolder => format!(
            "{} {}",
            t("The folder is gone:", "Папки больше нет:"),
            problem.text
        ),
        Why::NoReturn => format!(
            "{agent} {}",
            t(
                "no longer has the conversation as it was there",
                "больше не хранит разговор таким, каким он был в этом месте"
            )
        ),
        Why::Other => match problem.text.as_str() {
            "Codex didn't answer" => t("Codex didn't answer", "Codex не ответил").into(),
            "The agent didn't answer" => t("The agent didn't answer", "Агент не ответил").into(),
            "The model refused to answer" => {
                t("The model refused to answer", "Модель отказалась отвечать").into()
            }
            "The answer was cut off because it reached the model's length limit" => t(
                "The answer was cut off because it reached the model's length limit",
                "Ответ обрезан – модель достигла лимита длины ответа",
            )
            .into(),
            "The agent reached the step limit for this turn" => t(
                "The agent reached the step limit for this turn",
                "Агент исчерпал лимит шагов на этот ход",
            )
            .into(),
            _ => own(t("The turn ended with an error", "Ход закончился ошибкой").into()),
        },
    }
}

/// What the agent said about a retry, for the tooltip.
pub fn retry_reason(why: &RetryWhy) -> &str {
    match why {
        RetryWhy::Offline => t("No connection", "Нет связи"),
        RetryWhy::TooMany => t("Too many requests", "Слишком много запросов"),
        RetryWhy::Overloaded => t("The server is overloaded", "Сервер перегружен"),
        RetryWhy::Failed => t("The request failed", "Запрос не удался"),
        RetryWhy::Words(words) => words,
    }
}

/// What keeps the agent from going on, with a countdown where possible.
pub fn hold(hold: &Hold, now: Time) -> String {
    let (why, count, max, until) = match hold {
        Hold::Compact => return t("Compacting the context", "Сжимаю контекст").into(),
        Hold::Silent => {
            return t(
                "The agent has been silent since your message. It may have it or not: wait, or stop and send it again",
                "Агент молчит с вашего сообщения. Оно могло дойти, а могло и нет: подождите или остановите и отправьте снова",
            )
            .into();
        }
        Hold::Retry {
            why,
            count,
            max,
            until,
            ..
        } => (why, count, max, until),
    };
    // A retry without a numbered schedule can include a multiline log.
    // Keep that for the tooltip so the status stays on one line.
    let mut words = match why {
        RetryWhy::Words(_) if count.is_none() => retry_reason(&RetryWhy::Offline),
        _ => retry_reason(why),
    }
    .to_owned();
    words += ". ";
    words += &match (count, max) {
        (Some(n), Some(max)) => format!("{} {n} {} {max}", t("Attempt", "Попытка"), t("of", "из")),
        _ => t("Trying again", "Пробую снова").to_owned(),
    };
    if let Some(left) = until.and_then(|u| u.checked_sub(now)).filter(|l| *l > 0) {
        words += &format!(
            " {} {}",
            t("in", "через"),
            crate::lang::running(left.saturating_add(999))
        );
    }
    words
}

/// Short aliases follow the name in this CLI's current catalogue.
pub fn model_label(entry: &talk::Model) -> String {
    let name = entry.name.trim();
    model(if name.is_empty() { &entry.id } else { name })
}

/// “claude-opus-5-6[1m]” and a dated name are “Opus 5.6”.
pub fn model(id: &str) -> String {
    let bare = id.split('[').next().unwrap_or(id);
    let Some(rest) = bare.strip_prefix("claude-") else {
        return bare
            .trim_start_matches("GPT-")
            .trim_start_matches("gpt-")
            .to_owned();
    };
    let mut parts = rest.split('-');
    let family = parts.next().unwrap_or("");
    let numbers: Vec<&str> = parts
        .take_while(|p| p.len() < 3 && p.parse::<u32>().is_ok())
        .collect();
    let mut letters = family.chars();
    let family: String = letters
        .next()
        .into_iter()
        .flat_map(char::to_uppercase)
        .chain(letters)
        .collect();
    match numbers.is_empty() {
        true => family,
        false => format!("{family} {}", numbers.join(".")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_is_told_in_one_line() {
        let run = |command: &str, about: &str| Act::Run {
            command: command.into(),
            about: about.into(),
        };
        let title = |act: Act| title(&act, "/w/shop").1;
        assert_eq!(title(run("npm test\nnpm run x", "")), "npm test…");
        assert_eq!(title(run("npm test", "Run the tests")), "Run the tests");
        let path = "/w/shop/src/a.js".to_owned();
        assert_eq!(title(Act::Read { path }), "Read src/a.js");
        let path = "/w/shopping/a.js".to_owned();
        assert_eq!(title(Act::Edit { path }), "Edit /w/shopping/a.js");
        let search = |place: &str| Act::Search {
            what: "login".into(),
            place: place.into(),
        };
        assert_eq!(title(search("/w/shop")), "Search: login");
        assert_eq!(title(search("/w/shop/src")), "Search: login – src");
        assert_eq!(line(&"ж".repeat(130), 120).chars().count(), 121);
        let web = |what: &str| title(Act::Web { what: what.into() });
        assert_eq!(web("https://site.org/a"), "https://site.org/a");
        assert_eq!(web("rust lists"), "Web search: rust lists");
        let name = "review".to_owned();
        assert_eq!(title(Act::Skill { name }), "Skill review");
        let (name, input) = ("TaskStop".to_owned(), String::new());
        assert_eq!(title(Act::Other { name, input }), "Stop a background task");
        let (about, text) = ("look again".to_owned(), String::new());
        assert_eq!(
            title(Act::Tell { about, text }),
            "To the subagent: look again"
        );
    }

    #[test]
    fn a_summary_counts_by_kind() {
        let step = |act: Act| Item {
            id: String::new(),
            at: 0,
            end: None,
            over: false,
            body: Body::Step(Step::new(act)),
        };
        let edit = || Act::Edit { path: "a".into() };
        let write = Act::Write { path: "b".into() };
        let read = Act::Read { path: "a".into() };
        let what = || "x".to_owned();
        let web = Act::Web { what: what() };
        let place = what();
        let search = Act::Search {
            what: what(),
            place,
        };
        let items = [edit(), write, read, web, search, Act::Tasks, edit()].map(step);
        assert_eq!(summary(items.iter()), "3 edits, 1 file read, 2 searches");
        assert_eq!(summary([].iter()), "Thinking");
    }

    #[test]
    fn a_used_up_limit_says_whose_it_is_and_when_it_is_back() {
        let of = |until, text: &str| {
            let why = Why::Limit { until };
            let text = text.to_owned();
            problem(&Problem { why, text }, "Codex", |_| "14:05".into())
        };
        let words = "The limit of Codex is used up.";
        assert_eq!(of(None, ""), words);
        assert_eq!(of(Some(1), "x"), format!("{words} It resets at 14:05"));
        // Without a time the agent's own words may know more.
        assert_eq!(of(None, "Ask your admin"), "Ask your admin");
    }

    #[test]
    fn the_cli_names_aliases_and_can_leave_a_name_empty() {
        for (id, name, want) in [
            ("opus", "Opus 5.6", "Opus 5.6"),
            ("opus", "Opus 6", "Opus 6"),
            ("claude-haiku-4-5-20260101", "", "Haiku 4.5"),
            ("gpt-5", "GPT-5", "5"),
        ] {
            assert_eq!(
                model_label(&talk::Model {
                    id: id.into(),
                    name: name.into(),
                    ..Default::default()
                }),
                want
            );
        }
        let off = note(&Note::FastOff {
            why: FastOff::NoCredits,
        });
        assert!(off.contains("claude.ai") && off.contains("Settings → Usage"));
    }

    #[test]
    fn a_model_has_a_readable_name() {
        for (id, name) in [
            ("claude-opus-5-6[1m]", "Opus 5.6"),
            ("claude-haiku-4-5-20260101", "Haiku 4.5"),
            ("claude-sonnet-5", "Sonnet 5"),
            ("gpt-5.6-codex", "5.6-codex"),
            ("big", "big"),
        ] {
            assert_eq!(model(id), name);
        }
    }

    #[test]
    fn what_holds_an_answer_up_counts_down() {
        let retry = Hold::Retry {
            detail: None,
            why: RetryWhy::Overloaded,
            count: Some(2),
            max: Some(10),
            until: Some(5_000),
        };
        assert_eq!(
            hold(&retry, 2_000),
            "The server is overloaded. Attempt 2 of 10 in 3s"
        );
        assert_eq!(
            hold(&retry, 4_999),
            "The server is overloaded. Attempt 2 of 10 in 1s"
        );
        assert_eq!(
            hold(&retry, 5_000),
            "The server is overloaded. Attempt 2 of 10"
        );
        let offline = Hold::Retry {
            detail: None,
            why: RetryWhy::Offline,
            count: None,
            max: None,
            until: None,
        };
        assert_eq!(hold(&offline, 0), "No connection. Trying again");
    }
}

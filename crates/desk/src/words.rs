//! Words of the window: times, folders, modes.

use feed::lang::{day, t};
use std::path::Path;
use talk::{Access, Time, Title, Trouble};

/// Transport errors may contain paths or come from a different locale.
pub(crate) fn engine_unavailable(id: &'static str, detail: String) -> gpui::Stateful<gpui::Div> {
    use gpui::prelude::*;
    let words = t(
        "Couldn't connect to the engine. Hover for details",
        "Нет связи с движком. Наведите для подробностей",
    );
    gpui::div()
        .id(id)
        .debug_selector(move || id.to_string())
        .child(words)
        .tooltip(move |_, cx| cx.new(|_| feed::Tip(detail.clone().into())).into())
}

pub(crate) fn console_place(row: &talk::wire::Row) -> String {
    let dir = Path::new(&row.line);
    let home = Path::new(&row.project);
    let root = name(&row.project);
    let mut place = match dir.strip_prefix(home).map(|p| p.components().count()) {
        Ok(0) => root.to_owned(),
        Ok(1) => format!("{root}/{}", name(&row.line)),
        Ok(_) => format!("{root}/…/{}", name(&row.line)),
        Err(_) => format!("{root} · {}", name(&row.line)),
    };
    if let Some(branch) = &row.branch {
        place.push_str(" · ");
        place.push_str(branch);
    }
    place
}

/// How long ago, as short as a row of the list needs it.
pub fn ago(at: Time, now: Time) -> String {
    let minutes = now.saturating_sub(at) / 60_000;
    if minutes < 60 {
        return match minutes {
            0 => t("now", "сейчас").into(),
            _ => format!("{minutes}{}", t("m", " мин")),
        };
    }
    // Yesterday ends at midnight, not a day after.
    let date = |at: Time| {
        let at = jiff::Timestamp::from_millisecond(at as i64).unwrap_or_default();
        at.to_zoned_datetime(jiff::tz::TimeZone::system()).date()
    };
    let (then, today) = (date(at), date(now));
    match (today - then).get_days() {
        ..1 => format!("{}{}", minutes / 60, t("h", " ч")),
        1 => t("yesterday", "вчера").into(),
        days @ 2..7 => format!("{days}{}", t("d", " дн")),
        _ => day(then),
    }
}

/// How long until then, unless it has passed: “in 2h 5m”.
pub fn till(at: Time, now: Time) -> Option<String> {
    let left = at.checked_sub(now).filter(|left| *left > 0)?;
    let minutes = left.div_ceil(60_000);
    let (hours, days) = (minutes / 60, minutes / 1440);
    let (m, h) = (t("m", " мин"), t("h", " ч"));
    Some(match (days, hours) {
        (1.., _) => feed::lang::n(
            days,
            ["in {} day", "in {} days"],
            ["через {} день", "через {} дня", "через {} дней"],
        ),
        (_, 1..) => format!("{} {hours}{h} {}{m}", t("in", "через"), minutes % 60),
        _ => format!("{} {minutes}{m}", t("in", "через")),
    })
}

/// A long number in groups of three.
pub fn digits(n: u64) -> String {
    let all = n.to_string();
    let mut out = String::with_capacity(all.len() * 2);
    for (at, digit) in all.chars().enumerate() {
        if at > 0 && (all.len() - at).is_multiple_of(3) {
            // Never broken over two lines.
            out.push_str(t(",", "\u{a0}"));
        }
        out.push(digit);
    }
    out
}

/// The last name of a folder; `~` of a home folder.
pub fn name(folder: &str) -> &str {
    let mut parts = folder.trim_end_matches('/').split('/').skip(1);
    match (parts.next(), parts.next(), parts.next()) {
        (Some("Users" | "home"), Some(_), None) | (Some("root"), None, None) => return "~",
        _ => {}
    }
    let name = Path::new(folder).file_name().and_then(|n| n.to_str());
    name.unwrap_or(folder)
}

/// The name of a file without its folder.
pub fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// Why git told nothing.
pub fn trouble(why: &Trouble) -> String {
    match why {
        Trouble::NoRepository => t(
            "This isn't a git repository, there is nothing to compare the changes with",
            "Это не репозиторий git, сравнивать изменения не с чем",
        )
        .into(),
        Trouble::Gone => t("The folder is gone", "Папки больше нет").into(),
        Trouble::Slow(what, seconds) => format!(
            "git {what} {} {seconds} {}",
            t("didn't answer in", "не ответил за"),
            t("seconds", "секунд")
        ),
        Trouble::Says(words) => words.clone(),
    }
}

/// With `~` for the home folder.
pub fn tilde(folder: &str) -> String {
    let home = std::env::home_dir();
    let home = home.as_deref().and_then(Path::to_str).unwrap_or("");
    match folder.strip_prefix(home) {
        Some(rest) if !home.is_empty() && (rest.is_empty() || rest.starts_with('/')) => {
            format!("~{rest}")
        }
        _ => folder.to_owned(),
    }
}

/// A way to work, and what it means.
pub fn agent_access(id: Option<&str>, choice: Access) -> (&'static str, &'static str) {
    match (id, choice) {
        (Some("dsh"), Access::Edits) => (
            t("In the project folder", "В папке проекта"),
            t(
                "Edit files and run commands in the project",
                "Правки и команды в папке проекта",
            ),
        ),
        (Some("dsh"), Access::Plan) => (
            t("Read only", "Только чтение"),
            t("No file changes", "Без изменения файлов"),
        ),
        _ => access(choice),
    }
}

pub fn access(access: Access) -> (&'static str, &'static str) {
    match access {
        Access::Ask => (
            t("Ask first", "Спрашивать"),
            t(
                "Asks before every edit and command",
                "Спрашивает перед каждой правкой и командой",
            ),
        ),
        Access::Edits => (
            t("Edit freely", "Правки сразу"),
            t(
                "Edits files by itself, asks about the rest",
                "Правит файлы сам, об остальном спрашивает",
            ),
        ),
        Access::Plan => (
            t("Plan only", "Только план"),
            t(
                "Reads and proposes, changes nothing",
                "Читает и предлагает, ничего не меняет",
            ),
        ),
        Access::Full => (
            t("Full access", "Полный доступ"),
            t("Works without asking", "Работает без вопросов"),
        ),
    }
}

pub fn effort(id: &str) -> String {
    match id {
        "none" => t("None", "Нет"),
        "minimal" => t("Minimal", "Минимум"),
        "low" => t("Low", "Низкое"),
        "medium" => t("Medium", "Среднее"),
        "high" => t("High", "Высокое"),
        "xhigh" => "XHigh",
        "max" => t("Max", "Максимум"),
        other => other,
    }
    .to_owned()
}

pub fn called(title: &Title) -> String {
    match title {
        Title::None => t("New thread", "Новый тред"),
        Title::Words(words) => return talk::one_line(words),
        Title::Pictures => t("Picture", "Картинка"),
        Title::Files => t("Files", "Файлы"),
    }
    .to_owned()
}

/// A program that has a conversation open, by what it calls itself.
pub fn program(app: &str) -> &'static str {
    match app {
        "orca" => "Orca",
        "cli" => t("the terminal", "терминал"),
        "claude-desktop" => "Claude",
        "claude-vscode" => "VS Code",
        _ => t("another program", "другая программа"),
    }
}

/// The same with the word for where.
pub fn in_program(app: &str) -> String {
    match app {
        "cli" => t("in the terminal", "в терминале").into(),
        "orca" | "claude-desktop" | "claude-vscode" => format!("{} {}", t("in", "в"), program(app)),
        _ => t("in another program", "в другой программе").into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_terminal_shows_the_project_a_short_folder_and_branch() {
        let mut row = talk::wire::Row {
            project: "/w/shop".into(),
            line: "/w/shop".into(),
            ..Default::default()
        };
        assert_eq!(console_place(&row), "shop");
        row.line = "/w/shop/src".into();
        assert_eq!(console_place(&row), "shop/src");
        row.line = "/w/shop/src/kit".into();
        row.branch = Some("cart".into());
        assert_eq!(console_place(&row), "shop/…/kit · cart");
    }

    #[test]
    fn a_thread_without_words_has_a_name() {
        assert_eq!(called(&Title::None), "New thread");
        assert_eq!(called(&Title::Pictures), "Picture");
        assert_eq!(called(&Title::Files), "Files");
        assert_eq!(called(&Title::Words("Shop".into())), "Shop");
    }

    #[test]
    fn changing_language_keeps_the_two_meanings_of_low() {
        // Desk links the real, process-wide feed locale. Isolate other tests.
        const CHILD: &str = "NATIVE_WORDS_CHILD";
        if std::env::var_os(CHILD).is_none() {
            let child = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "words::tests::changing_language_keeps_the_two_meanings_of_low",
                ])
                .env(CHILD, "1")
                .output()
                .unwrap();
            let log = String::from_utf8_lossy(&child.stdout);
            assert!(child.status.success() && log.contains("1 passed"), "{log}");
            return;
        }
        let height = || {
            crate::shape::settings(&crate::Shape::default())[0]
                .iter()
                .find(|setting| setting.id == "high")
                .unwrap()
                .choices[0]
        };
        let date = jiff::civil::date(2026, 12, 25);
        let room = || crate::choices::room(105_500, 1_250_000);
        feed::lang::speak("ru-RU");
        assert_eq!(height(), "Низкие");
        assert_eq!(effort("low"), "Низкое");
        assert_eq!(room(), "Контекст: 106 тыс. из 1,3 млн, 8%");
        assert_eq!(day(date), "25 дек");
        assert_eq!(digits(1_234_567), "1\u{a0}234\u{a0}567");
        feed::lang::speak("en");
        assert_eq!(height(), "Low");
        assert_eq!(effort("low"), "Low");
        assert_eq!(room(), "Context: 106K of 1.3M, 8%");
        assert_eq!(day(date), "25 Dec");
        assert_eq!(digits(1_234_567), "1,234,567");
    }

    #[test]
    fn numbers_and_what_is_left_are_short() {
        assert_eq!(
            [7, 1_234, 12_345_678].map(digits),
            ["7", "1,234", "12,345,678"]
        );
        let of = |minutes: u64| till(minutes * 60_000, 60_000);
        assert_eq!([0, 1].map(of), [None, None]);
        let all = [6, 126, 2_881, 4_330].map(|m| of(m).unwrap());
        assert_eq!(all, ["in 5m", "in 2h 5m", "in 2 days", "in 3 days"]);
    }

    #[test]
    fn times_and_folders_are_short() {
        // Late in the evening is yesterday an hour after midnight.
        let zone = jiff::tz::TimeZone::system();
        let at = |month, day, hour| {
            let at = jiff::civil::date(2026, month, day).at(hour, 0, 0, 0);
            at.to_zoned_datetime(zone.clone())
                .unwrap()
                .timestamp()
                .as_millisecond() as Time
        };
        let now = at(11, 20, 1);
        assert_eq!(ago(at(11, 19, 22), now), "yesterday");
        let of = |minutes: u64| ago(at(11, 20, 20) - minutes * 60_000, at(11, 20, 20));
        assert_eq!([0, 5, 180].map(of), ["now", "5m", "3h"]);
        assert_eq!(ago(at(11, 14, 22), now), "6d");
        assert_eq!(ago(at(11, 12, 1), now), "12 Nov");
        assert_eq!((name("/w/shop"), name("/")), ("shop", "/"));
        assert_eq!((name("/Users/me"), name("/home/me/shop")), ("~", "shop"));
        let home = std::env::home_dir().unwrap();
        let home = home.to_str().unwrap();
        assert_eq!(tilde(&format!("{home}/shop")), "~/shop");
        assert_eq!(tilde(&format!("{home}shop")), format!("{home}shop"));
    }
}

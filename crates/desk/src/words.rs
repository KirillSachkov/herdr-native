//! Words of the window: times, folders, modes.

use feed::lang::t;
use std::path::Path;
use talk::{Access, Time, Title};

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
    let day = |at: Time| {
        let at = jiff::Timestamp::from_millisecond(at as i64).unwrap_or_default();
        at.to_zoned_datetime(jiff::tz::TimeZone::system()).date()
    };
    let (then, today) = (day(at), day(now));
    match (today - then).get_days() {
        ..1 => format!("{}{}", minutes / 60, t("h", " ч")),
        1 => t("yesterday", "вчера").into(),
        days @ 2..7 => format!("{days}{}", t("d", " дн")),
        _ => format!("{} {}", then.day(), month(then.month())),
    }
}

fn month(n: i8) -> &'static str {
    let names = [
        ("Jan", "янв"),
        ("Feb", "фев"),
        ("Mar", "мар"),
        ("Apr", "апр"),
        ("May", "мая"),
        ("Jun", "июн"),
        ("Jul", "июл"),
        ("Aug", "авг"),
        ("Sep", "сен"),
        ("Oct", "окт"),
        ("Nov", "ноя"),
        ("Dec", "дек"),
    ];
    let (en, ru) = names[n as usize - 1];
    t(en, ru)
}

/// The last name of a folder.
pub fn name(folder: &str) -> &str {
    let name = Path::new(folder).file_name().and_then(|n| n.to_str());
    name.unwrap_or(folder)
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
        Title::Words(words) => words,
        Title::Pictures => t("Picture", "Картинка"),
        Title::Files => t("Files", "Файлы"),
    }
    .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thread_without_words_has_a_name() {
        assert_eq!(called(&Title::None), "New thread");
        assert_eq!(called(&Title::Pictures), "Picture");
        assert_eq!(called(&Title::Files), "Files");
        assert_eq!(called(&Title::Words("Shop".into())), "Shop");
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
        let home = std::env::home_dir().unwrap();
        let home = home.to_str().unwrap();
        assert_eq!(tilde(&format!("{home}/shop")), "~/shop");
        assert_eq!(tilde(&format!("{home}shop")), format!("{home}shop"));
    }
}

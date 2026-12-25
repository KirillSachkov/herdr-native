//! Words of the window: times, folders, modes.

use feed::lang::t;
use std::path::Path;
use talk::{Access, Time};

/// How long ago, as short as a row of the list needs it.
pub fn ago(at: Time, now: Time) -> String {
    let minutes = now.saturating_sub(at) / 60_000;
    match minutes {
        0 => t("now", "сейчас").into(),
        1..60 => format!("{minutes}{}", t("m", " мин")),
        60..1440 => format!("{}{}", minutes / 60, t("h", " ч")),
        1440..2880 => t("yesterday", "вчера").into(),
        2880..10080 => format!("{}{}", minutes / 1440, t("d", " дн")),
        _ => {
            let at = jiff::Timestamp::from_millisecond(at as i64).unwrap_or_default();
            let at = jiff::ZonedDateTime::new(at, jiff::tz::TimeZone::system());
            at.strftime("%d.%m").to_string()
        }
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_and_folders_are_short() {
        let now = 1_000 * 86_400_000;
        let of = |minutes: u64| ago(now - minutes * 60_000, now);
        assert_eq!(
            [0, 5, 180, 1500, 4400].map(of),
            ["now", "5m", "3h", "yesterday", "3d"]
        );
        assert_eq!(of(20_000).len(), 5);
        assert_eq!((name("/w/shop"), name("/")), ("shop", "/"));
        let home = std::env::home_dir().unwrap();
        let home = home.to_str().unwrap();
        assert_eq!(tilde(&format!("{home}/shop")), "~/shop");
        assert_eq!(tilde(&format!("{home}shop")), format!("{home}shop"));
    }
}

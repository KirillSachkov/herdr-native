//! Shared Russian interface strings adapted from KirillSachkov/herdr-kit,
//! herdr/mods/kit/ru.js at 6f433932c2d0e624bbadc47a94ca67204d129419,
//! MIT (THIRD-PARTY-NOTICES). The native controls keep each translation
//! beside its English text.
//! Words for the person, in the language of the window. Both stand side by side
//! where they are used, so neither can be forgotten.

use jiff::civil::Date;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

#[cfg(not(test))]
static RUSSIAN: AtomicBool = AtomicBool::new(false);

#[cfg(not(test))]
fn russian() -> &'static AtomicBool {
    &RUSSIAN
}

/// Tests run beside each other: each has a language of its own.
#[cfg(test)]
fn russian() -> &'static AtomicBool {
    thread_local!(static OWN: &'static AtomicBool = Box::leak(Box::default()));
    OWN.with(|own| *own)
}

/// `ru…`: Russian, anything else: English.
pub fn speak(locale: &str) {
    russian().store(locale.to_ascii_lowercase().starts_with("ru"), Relaxed);
}

pub fn is_russian() -> bool {
    russian().load(Relaxed)
}

pub fn t<'a>(en: &'a str, ru: &'a str) -> &'a str {
    if russian().load(Relaxed) { ru } else { en }
}

/// With a number in place of `{}`. English: one, many; Russian: one, two, five.
pub fn n(count: u64, en: [&str; 2], ru: [&str; 3]) -> String {
    let form = if russian().load(Relaxed) {
        ru[match (count % 100, count % 10) {
            (11..=19, _) => 2,
            (_, 1) => 0,
            (_, 2..=4) => 1,
            _ => 2,
        }]
    } else {
        en[(count != 1) as usize]
    };
    form.replace("{}", &count.to_string())
}

/// Context sizes in the composer and in compaction notes. Round half up,
/// including counts too large for a floating point mantissa.
pub fn tokens(count: u64) -> String {
    if count < 1_000_000 {
        return format!("{}{}", (count + 500) / 1000, t("K", " тыс."));
    }
    let tenths = count / 100_000 + u64::from(count % 100_000 >= 50_000);
    let whole = tenths / 10;
    let unit = t("M", " млн");
    match tenths % 10 {
        0 => format!("{whole}{unit}"),
        part => format!("{whole}{}{part}{unit}", t(".", ",")),
    }
}

/// A date without its year.
pub fn day(date: Date) -> String {
    format!("{} {}", date.day(), month(date.month()))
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

fn seconds(s: u64) -> String {
    format!("{s}{}", t("s", " с"))
}

fn minutes(m: u64) -> String {
    format!("{m}{}", t("m", " мин"))
}

fn hours(h: u64) -> String {
    format!("{h}{}", t("h", " ч"))
}

/// How long something took: “2m 5s”.
pub fn took(ms: u64) -> String {
    let s = (ms + 500) / 1000;
    match s {
        0 => t("less than a second", "меньше секунды").to_owned(),
        1..60 => seconds(s),
        60..3600 if s.is_multiple_of(60) => minutes(s / 60),
        60..3600 => format!("{} {}", minutes(s / 60), seconds(s % 60)),
        _ if (s / 60).is_multiple_of(60) => hours(s / 3600),
        _ => format!("{} {}", hours(s / 3600), minutes(s / 60 % 60)),
    }
}

/// A clock that runs: no seconds after ten minutes.
pub fn running(ms: u64) -> String {
    let s = ms / 1000;
    match s {
        0..60 => seconds(s),
        60..600 if !s.is_multiple_of(60) => format!("{} {}", minutes(s / 60), seconds(s % 60)),
        60..3600 => minutes(s / 60),
        _ if (s / 60).is_multiple_of(60) => hours(s / 3600),
        _ => format!("{} {}", hours(s / 3600), minutes(s / 60 % 60)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_times_in_both_languages() {
        let files = |count| {
            n(
                count,
                ["{} file", "{} files"],
                ["{} файл", "{} файла", "{} файлов"],
            )
        };
        assert_eq!([1, 2, 21].map(files), ["1 file", "2 files", "21 files"]);
        assert_eq!(
            [400, 13_000, 125_000, 3_840_000, 7_200_000].map(took),
            ["less than a second", "13s", "2m 5s", "1h 4m", "2h"]
        );
        assert_eq!(
            [900, 59_999, 125_000, 660_500, 3_840_000].map(running),
            ["0s", "59s", "2m 5s", "11m", "1h 4m"]
        );
        speak("ru_RU.UTF-8");
        assert_eq!(
            [1, 2, 5, 11, 21, 112].map(files),
            [
                "1 файл",
                "2 файла",
                "5 файлов",
                "11 файлов",
                "21 файл",
                "112 файлов"
            ]
        );
        assert_eq!(took(125_000), "2 мин 5 с");
        speak("en_US");
        assert_eq!(t("Stop", "Остановить"), "Stop");
    }
}

//! The keys: which command each does on this system, how it is called there,
//! and what the person has changed. The table is herdr-kit's.

use crate::over;
use crate::shell::*;
use feed::lang::t;
use gpui::{Action, App, KeyBinding, KeyBindingContextPredicate};
use std::collections::BTreeMap;
use std::path::Path;
use std::rc::Rc;
use std::sync::{LazyLock, Mutex};

const MAC: bool = cfg!(target_os = "macos");

pub struct Command {
    pub id: &'static str,
    /// Its keys on a Mac, and on the other systems, where a plain Ctrl with a
    /// letter belongs to the program in a terminal and so has a second one. The
    /// first is the one that is told of.
    mac: &'static [&'static str],
    others: &'static [&'static str],
    pub(super) act: Box<dyn Action>,
}

pub fn commands() -> Vec<Command> {
    let command = |id, mac, others, act: &dyn Action| Command {
        id,
        mac,
        others,
        act: act.boxed_clone(),
    };
    let mut all = vec![
        command(
            "new",
            &["cmd-n"],
            &["ctrl-shift-n", "ctrl-n"],
            &NewThread as &dyn Action,
        ),
        command("palette", &["cmd-shift-p"], &["ctrl-shift-p"], &Palette),
        command("find", &["cmd-k"], &["ctrl-shift-k", "ctrl-k"], &Find),
        command("seek", &["cmd-f"], &["ctrl-shift-f", "ctrl-f"], &Seek),
        command("close", &["cmd-w"], &["ctrl-shift-w", "ctrl-w"], &CloseTop),
        command(
            "close-thread",
            &["cmd-shift-backspace"],
            &["ctrl-shift-backspace"],
            &CloseThread,
        ),
        command("reopen", &["cmd-shift-t"], &["alt-shift-t"], &ReopenThread),
        command("rename", &["f2"], &["f2"], &RenameThread),
        // With Shift a key may come as the sign it types.
        command(
            "down",
            &["cmd-alt-down", "ctrl-tab", "cmd-]", "cmd-shift-]", "cmd-}"],
            &["alt-down", "ctrl-tab", "ctrl-pagedown", "alt-]"],
            &NextThread,
        ),
        command(
            "up",
            &[
                "cmd-alt-up",
                "ctrl-shift-tab",
                "cmd-[",
                "cmd-shift-[",
                "cmd-{",
            ],
            &["alt-up", "ctrl-shift-tab", "ctrl-pageup", "alt-["],
            &PreviousThread,
        ),
        command("needs", &["cmd-shift-u"], &["ctrl-shift-a"], &NeedsYou),
        command("list", &["cmd-b"], &["ctrl-shift-b", "ctrl-b"], &ToggleList),
        command("changes", &["cmd-shift-g"], &["ctrl-shift-g"], &TurnChanges),
        command(
            "terminal",
            &["cmd-t"],
            &["ctrl-shift-t", "ctrl-t"],
            &NewTerminal,
        ),
        command(
            "side",
            &["cmd-j"],
            &["ctrl-shift-j", "ctrl-j"],
            &crate::Visit("terminal".into()),
        ),
        command("files", &["cmd-shift-e"], &["ctrl-shift-e"], &TurnFiles),
        command("file", &["cmd-p"], &["ctrl-shift-o", "ctrl-p"], &FindFile),
        command("save", &["cmd-s"], &["ctrl-s"], &SaveFile),
        command("comment", &["cmd-shift-m"], &["ctrl-shift-m"], &CommentHere),
        command("field", &["cmd-l"], &["ctrl-shift-i", "ctrl-l"], &ToField),
        command(
            "keys",
            &["cmd-/", "cmd-shift-/", "cmd-?"],
            &["ctrl-?", "ctrl-shift-/", "ctrl-shift-?"],
            &ListKeys,
        ),
        // A key for it is the person's to give.
        command("look", &[], &[], &NextLook),
        command(
            "zoom_in",
            &["cmd-=", "cmd-+"],
            &["ctrl-=", "ctrl-+"],
            &Zoom(1),
        ),
        command("zoom_out", &["cmd--"], &["ctrl--"], &Zoom(-1)),
        command("zoom_reset", &["cmd-0"], &["ctrl-0"], &Zoom(0)),
        command("settings", &["cmd-,"], &["ctrl-,"], &AppSettings),
        command("quit", &["cmd-q"], &["ctrl-q"], &Quit),
    ];
    let digits: [(&str, &[&str], &[&str]); 9] = [
        ("go-1", &["cmd-1"], &["ctrl-1"]),
        ("go-2", &["cmd-2"], &["ctrl-2"]),
        ("go-3", &["cmd-3"], &["ctrl-3"]),
        ("go-4", &["cmd-4"], &["ctrl-4"]),
        ("go-5", &["cmd-5"], &["ctrl-5"]),
        ("go-6", &["cmd-6"], &["ctrl-6"]),
        ("go-7", &["cmd-7"], &["ctrl-7"]),
        ("go-8", &["cmd-8"], &["ctrl-8"]),
        ("go-9", &["cmd-9"], &["ctrl-9"]),
    ];
    let digits = digits.into_iter().enumerate();
    all.extend(digits.map(|(n, (id, mac, others))| command(id, mac, others, &Nth(n + 1))));
    all
}

type Table = BTreeMap<String, Vec<String>>;

fn stroke(mac: bool, key: &str) -> Option<gpui::Keystroke> {
    let os = if mac {
        gpui::OperatingSystem::Mac
    } else {
        gpui::OperatingSystem::Linux
    };
    gpui::Keystroke::parse_with_os(key, os).ok()
}

fn normalized(mac: bool, key: &str) -> Option<String> {
    key.split_whitespace()
        .map(|part| {
            let k = stroke(mac, part)?;
            if !mac && k.modifiers.control && k.modifiers.alt {
                // AltGr is how people type letters on many keyboards.
                return None;
            }
            // Use the same modifier names for comparing profile and native keys.
            Some(if k.key_char.is_none() {
                let mut key = String::new();
                for (active, name) in [
                    (k.modifiers.function, "fn-"),
                    (k.modifiers.platform, "cmd-"),
                    (k.modifiers.control, "ctrl-"),
                    (k.modifiers.alt, "alt-"),
                    (k.modifiers.shift, "shift-"),
                ] {
                    if active {
                        key.push_str(name);
                    }
                }
                key.push_str(&k.key);
                key
            } else {
                part.to_owned()
            })
        })
        .collect::<Option<Vec<_>>>()
        .filter(|v| !v.is_empty())
        .map(|v| v.join(" "))
}

/// The keys of each command. `own`: what the person has written, a command by
/// its key; `null` turns a key off.
fn table(mac: bool, own: &BTreeMap<String, Option<String>>) -> Table {
    let own: BTreeMap<_, _> = own
        .iter()
        .filter_map(|(k, v)| Some((normalized(mac, k)?, v)))
        .collect();
    let mut all = Table::new();
    for command in commands() {
        let keys = if mac { command.mac } else { command.others };
        let keys = keys
            .iter()
            .filter(|k| !normalized(mac, k).is_some_and(|k| own.contains_key(&k)));
        let theirs = own.iter().filter(|o| o.1.as_deref() == Some(command.id));
        // The person's own is the one to tell of.
        let keys = theirs
            .map(|o| o.0.clone())
            .chain(keys.map(|k| k.to_string()));
        all.insert(command.id.to_owned(), keys.collect());
    }
    all
}

/// The keys in force.
static NOW: LazyLock<Mutex<Table>> = LazyLock::new(|| Mutex::new(table(MAC, &BTreeMap::new())));

/// What the person has changed: `{"cmd-y": "new", "cmd-n": null}`.
fn own(file: &Path) -> BTreeMap<String, Option<String>> {
    let Ok(text) = std::fs::read(file) else {
        return BTreeMap::new();
    };
    match serde_json::from_slice(&text) {
        Ok(own) => own,
        Err(e) => {
            eprintln!("{}: {e}", file.display());
            BTreeMap::new()
        }
    }
}

/// Binds them; once for the application. `file`: the person's own keys.
pub fn install(file: Option<&Path>, cx: &mut App) {
    bind(file.map(own).unwrap_or_default(), cx)
}

fn herdr(value: &serde_json::Value) -> BTreeMap<String, Option<String>> {
    let mut keys = BTreeMap::new();
    let known = commands();
    for (key, cmd) in value["global"].as_object().into_iter().flatten() {
        if let Some(name) = cmd.as_str().and_then(|s| s.strip_prefix("app."))
            && matches!(
                name,
                "zoom_in" | "zoom_out" | "zoom_reset" | "settings" | "palette"
            )
        {
            keys.insert(key.clone(), Some(name.into()));
        } else if cmd.is_null() {
            keys.insert(key.clone(), None);
        }
    }
    for section in ["layout:kit", "mod:kit"] {
        for (key, cmd) in value[section].as_object().into_iter().flatten() {
            if cmd.is_null() {
                keys.insert(key.clone(), None);
                continue;
            }
            let Some(name) = cmd.as_str().and_then(|s| s.strip_prefix("kit.")) else {
                continue;
            };
            let id = match name {
                "end-tab" => "close",
                "archive" => "close-thread",
                "next" => "needs",
                "search" => "find",
                "above" => "up",
                "below" => "down",
                "write" => "field",
                "sidebar" => "list",
                v => v,
            };
            if known.iter().any(|c| c.id == id) {
                keys.insert(key.clone(), Some(id.into()));
            }
        }
    }
    keys
}
mod live;

fn bind(own: BTreeMap<String, Option<String>>, cx: &mut App) {
    let table = table(MAC, &own);
    // A field has some of these for itself: the window comes first.
    for context in ["Desk", "Desk > Input"] {
        let context = KeyBindingContextPredicate::parse(context).expect("a context");
        let context = Rc::new(context);
        for command in commands() {
            for key in &table[command.id] {
                let act = command.act.boxed_clone();
                match KeyBinding::load(key, act, Some(context.clone()), false, None, cx) {
                    Ok(binding) => cx.bind_keys([binding]),
                    Err(e) => eprintln!("the key {key}: {e:?}"),
                }
            }
        }
    }
    *NOW.lock().expect("no panic with it held") = table;
    feed::keys(cx);
    over::keys(cx);
    crate::find::keys(cx);
    crate::seek::keys(cx);
    crate::composer::keys(cx);
    crate::jot::keys(cx);
    crate::files::keys(cx);
    // The last: a menu lies over all of these, and its keys are its own.
    crate::menu::keys(cx);
    cx.bind_keys([KeyBinding::new("escape", StopTurn, Some("Desk"))]);
}

/// A key as it is written on the keyboard of the system: “⇧⌘T”, “Ctrl+Shift+T”.
fn label(stroke: &str, mac: bool) -> String {
    let at = match stroke.strip_suffix('-') {
        Some(rest) => rest.len(),
        None => stroke.rfind('-').map_or(0, |at| at + 1),
    };
    let (mods, key) = stroke.split_at(at);
    let has = |m: &str| {
        mods.split('-')
            .any(|x| x == m || m == secondary(mac) && x == "secondary")
    };
    let names = match mac {
        true => [("ctrl", "⌃"), ("alt", "⌥"), ("shift", "⇧"), ("cmd", "⌘")],
        false => [
            ("ctrl", "Ctrl"),
            ("alt", "Alt"),
            ("shift", "Shift"),
            ("cmd", "Super"),
        ],
    };
    let key = match key {
        "up" => "↑".into(),
        "down" => "↓".into(),
        "left" => "←".into(),
        "right" => "→".into(),
        "enter" => "↵".into(),
        "escape" => "Esc".into(),
        "tab" => "Tab".into(),
        "pageup" => "PgUp".into(),
        "pagedown" => "PgDn".into(),
        "space" => "Space".into(),
        "backspace" if mac => "⌫".into(),
        "backspace" => "Backspace".into(),
        // A letter, or F2.
        key => key.to_uppercase(),
    };
    let mods = names.iter().filter(|m| has(m.0)).map(|m| m.1.to_owned());
    let all: Vec<String> = mods.chain([key]).collect();
    all.join(if mac { "" } else { "+" })
}

fn secondary(mac: bool) -> &'static str {
    if mac { "cmd" } else { "ctrl" }
}

/// The names of the keys of a command, the first ones.
fn names(id: &str, most: usize) -> Vec<String> {
    let table = NOW.lock().expect("no panic with it held");
    let keys = table.get(id).map_or(&[][..], |k| k).iter();
    // The same key by the sign it types is not told twice.
    let signs = ['}', '{', '?'];
    let keys = keys.filter(|k| !k.contains("shift-") || !k.ends_with(['[', ']', '/']));
    let mut all: Vec<String> = keys.map(|k| label(k, MAC)).collect();
    if all.len() > 1 {
        all.retain(|k| !k.ends_with(signs) || id == "keys");
    }
    all.truncate(most);
    all
}

/// The key of a command, empty when it has none.
pub fn hint(id: &str) -> String {
    names(id, 1).pop().unwrap_or_default()
}

/// The words of a tooltip with the key after them.
pub fn tip(words: &str, id: &str) -> String {
    format!("{words}  {}", hint(id)).trim_end().to_owned()
}

/// A key that is no command of the table: Enter, Esc.
pub fn plain(stroke: &str) -> String {
    label(stroke, MAC)
}

/// What a command is called and the keys it has.
pub type Named = (&'static str, Vec<String>);

/// Both titles are searchable regardless of the current language.
pub(super) fn titles(id: &str) -> Option<(&'static str, &'static str)> {
    Some(match id {
        "down" => ("Next one down", "Следующий вниз"),
        "up" => ("Next one up", "Следующий вверх"),
        "needs" => ("Next one that needs you", "Следующий, который ждёт вас"),
        "find" => ("Find a thread or project", "Найти тред или проект"),
        "new" => ("New thread", "Новый тред"),
        "close" => (
            "Close the thread or what is over it",
            "Закрыть тред или то, что над ним",
        ),
        "close-thread" => ("Close the thread at once", "Закрыть тред сразу"),
        "reopen" => (
            "Bring back the last closed one",
            "Вернуть закрытый последним",
        ),
        "rename" => ("Rename", "Переименовать"),
        "field" => ("Go to the message field", "К полю сообщения"),
        "seek" => ("Find in the chat", "Найти в чате"),
        "terminal" => ("New terminal", "Новый терминал"),
        "side" => ("Terminal panel", "Панель терминала"),
        "files" => ("Files", "Файлы"),
        "changes" => ("Changes", "Изменения"),
        "file" => ("Find a file or text", "Найти файл или текст"),
        "save" => ("Save the file", "Сохранить файл"),
        "comment" => ("Comment on the selection", "Комментарий к выделенному"),
        "list" => ("List of threads", "Список тредов"),
        "look" => ("Next look of the list", "Следующий вид списка"),
        "zoom_in" => ("Zoom in", "Увеличить масштаб"),
        "zoom_out" => ("Zoom out", "Уменьшить масштаб"),
        "zoom_reset" => ("Actual size", "Исходный масштаб"),
        "settings" => ("Settings", "Настройки"),
        "keys" => ("Keyboard shortcuts", "Горячие клавиши"),
        "palette" => ("Command palette", "Палитра команд"),
        "quit" => ("Quit", "Выйти из приложения"),
        _ => return None,
    })
}

/// The list of keys: parts with the words of a command and its keys.
pub fn sheet() -> Vec<(&'static str, Vec<Named>)> {
    let row = |id| {
        let (en, ru) = titles(id).expect("a named command");
        (t(en, ru), names(id, 2))
    };
    let digits = match (hint("go-1"), hint("go-9")) {
        (first, last) if !first.is_empty() && !last.is_empty() => {
            vec![format!("{first} … {last}")]
        }
        _ => vec![],
    };
    let threads = vec![
        (
            t("Thread by its place in the list", "Тред по месту в списке"),
            digits,
        ),
        row("down"),
        row("up"),
        row("needs"),
        row("find"),
        row("new"),
        row("close"),
        row("close-thread"),
        row("reopen"),
        row("rename"),
    ];
    let message = vec![
        (t("Send", "Отправить"), vec![plain("enter")]),
        (t("New line", "Новая строка"), vec![plain("shift-enter")]),
        (
            t(
                "Send now, in the middle of the work",
                "Отправить сейчас, посреди работы",
            ),
            vec![plain("secondary-enter")],
        ),
        (
            t("Stop the agent", "Остановить агента"),
            vec![plain("escape")],
        ),
        (
            t(
                "Earlier messages in an empty field",
                "Прошлые сообщения в пустом поле",
            ),
            vec![plain("up")],
        ),
        row("field"),
        row("seek"),
    ];
    let beside = vec![
        row("terminal"),
        row("side"),
        row("files"),
        row("changes"),
        row("file"),
        row("save"),
        row("comment"),
    ];
    let window = vec![
        row("list"),
        row("look"),
        row("zoom_in"),
        row("zoom_out"),
        row("zoom_reset"),
        row("palette"),
        row("settings"),
        row("keys"),
    ];
    let parts = [
        (t("Threads", "Треды"), threads),
        (t("Message", "Сообщение"), message),
        (t("Beside the thread", "Рядом с тредом"), beside),
        (t("Window", "Окно"), window),
    ];
    let parts = parts.into_iter().map(|(title, rows)| {
        let rows = rows.into_iter().filter(|r| !r.1.is_empty());
        (title, rows.collect::<Vec<_>>())
    });
    parts.filter(|p| !p.1.is_empty()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_systems_have_the_same_commands_and_no_key_twice() {
        let of = |mac| {
            let table = table(mac, &BTreeMap::new());
            let mut keys: Vec<&String> = table.values().flatten().collect();
            let count = keys.len();
            keys.sort();
            keys.dedup();
            assert_eq!(keys.len(), count);
            for key in keys {
                // Option types letters on a Mac, Ctrl with Alt does elsewhere.
                let own = ["f2", "ctrl-tab", "ctrl-shift-tab"].contains(&key.as_str());
                match mac {
                    true => assert!(own || key.starts_with("cmd-"), "{key}"),
                    false => assert!(!(key.contains("ctrl-") && key.contains("alt-")), "{key}"),
                }
            }
            let bound = table.into_iter().filter(|k| !k.1.is_empty());
            bound.map(|k| k.0).collect::<Vec<_>>()
        };
        assert_eq!(of(true), of(false));
    }

    #[test]
    fn a_custom_key_has_one_owner_in_any_modifier_order() {
        let own = [
            ("ALT-secondary-Down".into(), Some("field".into())),
            ("secondary-UP".into(), None),
            ("shift-ctrl-N".into(), None),
            ("ctrl-alt-q".into(), Some("find".into())),
        ]
        .into();
        let mac = table(true, &own);
        assert_eq!(mac["field"][0], "cmd-alt-down");
        assert!(!mac["down"].contains(&"cmd-alt-down".into()));
        let other = table(false, &own);
        assert_eq!(other["new"], ["ctrl-n"]);
        assert_eq!(other["find"], ["ctrl-shift-k", "ctrl-k"]);
        assert_eq!(other["field"], ["ctrl-shift-i", "ctrl-l"]);
    }

    #[test]
    fn a_key_is_called_as_on_the_keyboard_of_the_system() {
        let of = |keys: &[&str], mac| {
            let names = keys.iter().map(|k| label(k, mac));
            names.collect::<Vec<_>>().join(" ")
        };
        let all = [
            "cmd-shift-t",
            "cmd-alt-down",
            "secondary-enter",
            "cmd--",
            "f2",
        ];
        assert_eq!(of(&all, true), "⇧⌘T ⌥⌘↓ ⌘↵ ⌘- F2");
        let all = [
            "ctrl-shift-t",
            "alt-down",
            "ctrl-pagedown",
            "secondary-enter",
        ];
        assert_eq!(of(&all, false), "Ctrl+Shift+T Alt+↓ Ctrl+PgDn Ctrl+↵");
    }

    #[test]
    fn the_persons_own_keys_are_the_ones_that_count() {
        let own = [
            ("cmd-y".to_owned(), Some("new".to_owned())),
            ("cmd-k".to_owned(), None),
            // Moved to another command.
            ("cmd-b".to_owned(), Some("look".to_owned())),
        ];
        let table = table(true, &own.into());
        assert_eq!(table["new"], ["cmd-y", "cmd-n"]);
        assert!(table["find"].is_empty() && table["list"].is_empty());
        assert_eq!(table["look"], ["cmd-b"]);
        let file = std::env::temp_dir().join(format!("hn-keys-{}.json", std::process::id()));
        std::fs::write(&file, r#"{"cmd-y": "new", "cmd-k": null}"#).unwrap();
        assert_eq!(super::own(&file).len(), 2);
        std::fs::write(&file, "{").unwrap();
        assert!(super::own(&file).is_empty());
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn the_list_of_keys_has_only_what_has_one() {
        let sheet = sheet();
        let words: Vec<_> = sheet.iter().flat_map(|p| &p.1).collect();
        assert!(words.iter().all(|r| !r.1.is_empty() && r.1.len() <= 2));
        assert!(!words.iter().any(|r| r.0 == "Next look of the list"));
    }
}

#[test]
fn the_herdr_profile_keeps_custom_shortcuts_and_disabled_keys() {
    let own = herdr(
        &serde_json::json!({"global":{"cmd-,":null,"cmd-shift-,":"app.settings","cmd-alt-p":"app.palette","cmd-shift-p":null},"layout:kit":{"cmd-b":null,"cmd-y":"kit.sidebar","cmd-shift-j":"kit.tab-notes","cmd-down":"kit.below","cmd-f":"kit.search"},"mod:kit":{"cmd-w":"kit.close"}}),
    );
    assert_eq!(own["cmd-b"], None);
    assert!(!own.contains_key("cmd-shift-j"));
    let all = table(true, &own);
    assert_eq!(all["settings"], ["cmd-shift-,"]);
    assert_eq!(all["palette"], ["cmd-alt-p"]);
    assert_eq!(all["list"], ["cmd-y"]);
    assert_eq!(all["close"], ["cmd-w"]);
    assert!(all["seek"].is_empty());
    assert_eq!(all["down"][0], "cmd-down");
}

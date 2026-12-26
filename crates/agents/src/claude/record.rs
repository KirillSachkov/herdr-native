//! What Claude Code writes of a conversation on the disk. Only read, never written.

use crate::text;
use serde_json::Value;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;

/// The title stands near the end: Claude Code writes it anew as the file grows.
const TAIL: u64 = 512 * 1024;

/// The title Claude Code made up, or that was given to it with `/rename`.
pub(crate) fn title(session: &str) -> Option<String> {
    let mut file = File::open(path(session)?).ok()?;
    let size = file.metadata().ok()?.len();
    file.seek(SeekFrom::Start(size.saturating_sub(TAIL))).ok()?;
    let mut tail = vec![];
    file.take(TAIL).read_to_end(&mut tail).ok()?;
    title_in(&String::from_utf8_lossy(&tail))
}

/// Where Claude Code keeps what is its own.
pub(crate) fn folder() -> Option<PathBuf> {
    let own = std::env::var_os("CLAUDE_CONFIG_DIR").filter(|v| !v.is_empty());
    Some(match own {
        Some(own) => PathBuf::from(own),
        None => PathBuf::from(std::env::var_os("HOME")?).join(".claude"),
    })
}

/// The folder of a project is named by its path, in a way that has changed
/// before; the session is looked for by its own name.
fn path(session: &str) -> Option<PathBuf> {
    let name = format!("{session}.jsonl");
    let projects = std::fs::read_dir(folder()?.join("projects")).ok()?;
    projects
        .flatten()
        .map(|project| project.path().join(&name))
        .find(|p| p.is_file())
}

fn title_in(tail: &str) -> Option<String> {
    let last = |kind: &str, field: &str| {
        let lines = tail.lines().rev().filter(|l| l.contains(kind));
        lines
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .find(|line| line["type"] == kind)
            .map(|line| text(&line, field).trim().to_owned())
            .filter(|title| !title.is_empty())
    };
    last("custom-title", "customTitle").or_else(|| last("ai-title", "aiTitle"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_title_counts_and_the_persons_before_all() {
        let made = r#"{"type":"ai-title","aiTitle":"Login page"}"#;
        let anew = r#"{"type":"ai-title","aiTitle":"Login and logout"}"#;
        let own = r#"{"type":"custom-title","customTitle":"Door"}"#;
        // Someone speaks of a title: that is none.
        let talk =
            r#"{"type":"user","message":{"content":"what is an ai-title? a custom-title?"}}"#;
        let of = |lines: &[&str]| title_in(&lines.join("\n"));
        assert_eq!(of(&["cut\"}", talk]), None);
        assert_eq!(of(&[made, talk]).as_deref(), Some("Login page"));
        assert_eq!(of(&[made, anew]).as_deref(), Some("Login and logout"));
        assert_eq!(of(&[own, anew, talk]).as_deref(), Some("Door"));
    }
}

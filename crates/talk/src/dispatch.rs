//! Explicit actions on the user's own drafts. An answer to a question,
//! a handover or a command has its own delivery rules.
use crate::{Message, Settings, Time, kit, wire::Row};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Destination {
    pub agent: String,
    pub folder: String,
    pub session: Option<String>,
    pub settings: Settings,
}

impl From<&Row> for Destination {
    fn from(row: &Row) -> Self {
        Self {
            agent: row.agent.clone(),
            folder: row.folder.clone(),
            session: row.session.clone(),
            settings: row.settings.clone(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum When {
    /// The local click time bounds a retry before the engine knew of it.
    Undo(Time),
    At(Time),
}

impl When {
    pub const GRACE: Time = 5_000;
    pub const YEAR: Time = 365 * 24 * 60 * 60 * 1_000;

    pub fn deadline(self, now: Time) -> Option<Time> {
        match self {
            Self::Undo(clicked) if clicked.abs_diff(now) < Self::GRACE => {
                now.checked_add(Self::GRACE)
            }
            Self::Undo(_) => None,
            Self::At(at) => (at > now && at - now <= Self::YEAR).then_some(at),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Paused {
    Missed,
    Changed,
    Interrupted,
    Unavailable,
}

/// The message remains here until the engine moves it to the ordinary
/// queue or honours one window's request to take it back.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Later {
    pub message: Message,
    pub to: Destination,
    pub at: Time,
    pub undo: bool,
    pub paused: Option<Paused>,
}

pub fn plain(message: &Message) -> bool {
    !message.id.is_empty()
        && !message.id.starts_with("reply/")
        && ordinary(&message.text, &message.files)
}

pub fn ordinary(text: &str, files: &[String]) -> bool {
    let words = text.trim();
    let command = words
        .split_whitespace()
        .next()
        .and_then(|word| word.strip_prefix('/'))
        .is_some_and(|name| !name.contains('/'));
    (!words.is_empty() || !files.is_empty()) && !command && kit::Letter::parse(words).is_none()
}

pub fn combinable(queue: &[Message]) -> bool {
    queue.len() > 1 && queue.iter().all(|m| !m.now && plain(m))
}

/// Preserve both text and attachment order, including file-only drafts.
pub fn combine(queue: &[Message], id: String) -> Option<Message> {
    if !combinable(queue) || id.is_empty() || queue.iter().any(|m| m.id == id) {
        return None;
    }
    let mut result = Message {
        id,
        ..Default::default()
    };
    for part in queue {
        if !part.text.is_empty() {
            if !result.text.is_empty() {
                result.text.push_str("\n\n");
            }
            result.text.push_str(&part.text);
        }
        result.files.extend_from_slice(&part.files);
    }
    plain(&result).then_some(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(id: &str, text: &str, files: &[&str]) -> Message {
        Message {
            id: id.into(),
            text: text.into(),
            files: files.iter().map(|name| (*name).into()).collect(),
            now: false,
        }
    }

    #[test]
    fn one_turn_keeps_each_paragraph_and_file_in_queue_order() {
        let q = [
            draft("a", "Read", &["/shop/one"]),
            draft("b", "", &["/shop/two"]),
            draft("c", "  compare\n  both", &["/shop/three"]),
        ];
        let joined = combine(&q, "new".into()).unwrap();
        assert_eq!(joined.text, "Read\n\n  compare\n  both");
        assert_eq!(joined.files, ["/shop/one", "/shop/two", "/shop/three"]);
        assert!(combine(&q, "b".into()).is_none());
        assert!(combine(&q[..1], "new".into()).is_none());
    }

    #[test]
    fn never_join_an_action_with_another_prompt() {
        let ordinary = draft("b", "Later", &[]);
        for first in [
            draft("a", "/compact now", &[]),
            draft("a", "/review --base main", &[]),
            draft("reply/1/a", "result", &[]),
            draft("a", "  ", &[]),
            Message {
                now: true,
                ..draft("a", "going", &[])
            },
        ] {
            assert!(!combinable(&[first, ordinary.clone()]));
        }
    }

    #[test]
    fn choose_once_in_the_future_or_hold_for_five_seconds_from_acceptance() {
        assert_eq!(When::Undo(60).deadline(70), Some(5070));
        assert_eq!(When::Undo(60).deadline(5060), None);
        assert_eq!(When::At(69).deadline(70), None);
        assert_eq!(When::At(70).deadline(70), None);
        assert_eq!(When::At(71).deadline(70), Some(71));
        assert_eq!(When::At(When::YEAR + 71).deadline(70), None);
        assert_eq!(When::Undo(Time::MAX).deadline(Time::MAX), None);
    }
}

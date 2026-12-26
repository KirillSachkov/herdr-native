//! Conversations the agents keep on this computer, whoever began them.

use crate::Time;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Past {
    pub agent: String,
    /// The agent's name of it.
    pub session: String,
    pub folder: String,
    /// The repository the folder belongs to, else the folder itself.
    #[serde(default)]
    pub project: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    pub updated: Time,
    /// The chat of it here, closed or open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat: Option<String>,
    /// Another program has it open now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub live: Option<Live>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Live {
    /// As that program calls itself: `cli`, `orca`.
    pub app: String,
    pub busy: bool,
}

/// The last part of a path.
pub fn base(path: &str) -> &str {
    path.trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or(path)
}

/// Words that were typed to find something by.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sought(Vec<String>);

impl Sought {
    pub fn new(typed: &str) -> Self {
        let words = typed.to_lowercase();
        Self(words.split_whitespace().map(str::to_owned).collect())
    }

    /// Every word is somewhere in one of these texts, in any order and case.
    pub fn in_any(&self, texts: &[&str]) -> bool {
        self.0.is_empty() || {
            let text = texts.join("\n").to_lowercase();
            self.0.iter().all(|w| text.contains(w))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_are_found_in_any_order_and_case() {
        let is = |typed: &str| Sought::new(typed).in_any(&["Login PAGE", base("/w/shop/")]);
        assert_eq!(
            ["page log", "shop login", "", "login blog"].map(is),
            [true, true, true, false]
        );
        assert!(Sought::new("ВХОД").in_any(&["Страница входа"]));
    }
}

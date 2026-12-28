//! A turn is identified by its capture, including after a rewrite. The window
//! never supplies a repository path, file content, or a revision to write.
use crate::{Changed, Time};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    List,
    Files {
        id: String,
    },
    Preview {
        id: String,
        undo: bool,
    },
    /// A one-use confirmation from a preview in this window.
    Apply {
        token: String,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Report {
    /// Ask an open turn list to refresh after a capture or restore.
    Refresh,
    List(Vec<Turn>),
    Files {
        turn: Turn,
        files: Vec<Changed>,
    },
    Preview {
        turn: Turn,
        undo: bool,
        blocked: Vec<String>,
        token: Option<String>,
    },
    Applied(Turn),
}

/// An incomplete or overlapping capture still belongs to the history. It
/// cannot be used to replace files without knowing both sides of the edit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Turn {
    pub id: String,
    pub message: String,
    pub number: u64,
    pub at: Time,
    pub count: usize,
    pub restored: bool,
    pub state: State,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Running,
    Ready,
    Overlap,
    Incomplete,
    /// The disk could have changed on only one side of a restore. Another
    /// preview checks each path against both sides before offering recovery.
    Interrupted,
}

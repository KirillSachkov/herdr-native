//! Commands a single invocation of kit can send to the engine.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Kit {
    Threads,
    Show {
        path: String,
        line: Option<u32>,
        more: bool,
    },
    Transfer {
        agent: String,
        mode: Mode,
        text: String,
        worktree: bool,
        copy: bool,
    },
    Find(String),
    Read {
        target: String,
        slice: Slice,
    },
    New(Box<StartThread>),
    Send {
        target: String,
        text: String,
        confirmed: bool,
    },
    Stop {
        target: String,
        confirmed: bool,
    },
    Close {
        target: String,
        confirmed: bool,
    },
    Projects,
    Project {
        name: String,
        remove: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Slice {
    Turns(usize),
    All,
    Answer,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StartThread {
    #[serde(default)]
    pub settings: Option<crate::Settings>,
    #[serde(default)]
    pub files: Vec<String>,
    pub text: String,
    pub title: Option<String>,
    pub agent: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub project: Option<String>,
    pub report: bool,
    pub handoff: bool,
    pub worktree: bool,
    pub from: Option<String>,
}

/// Where the work goes and who prepares the instructions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    Latest,
    Full,
    Ask,
    Task,
    Independent,
}

impl Mode {
    pub fn direct(self) -> bool {
        matches!(self, Self::Latest | Self::Full)
    }
    pub fn task(self) -> bool {
        matches!(self, Self::Task | Self::Independent)
    }
    pub fn offered(self, row: &crate::wire::Row) -> bool {
        if row.reading || row.title == crate::Title::None {
            return false;
        }
        if row.terminal.is_some() || row.live.is_some() {
            return self.direct() && row.session.is_some() && row.status == crate::Status::Idle;
        }
        if self.task() {
            row.parent.is_none()
        } else {
            row.status == crate::Status::Idle
        }
    }
}

/// The envelope is presentation data only. The engine checks permissions
/// against the caller's recorded relationship, never against these words.
#[derive(Debug)]
pub struct Letter<'a> {
    pub kind: &'a str,
    pub chat: &'a str,
    pub agent: &'a str,
    pub title: &'a str,
    pub project: &'a str,
    pub broken: bool,
    pub text: &'a str,
}

impl<'a> Letter<'a> {
    pub fn parse(words: &'a str) -> Option<Self> {
        let (header, rest) = words.strip_prefix("<thread ")?.split_once(">\n")?;
        let mut header = header;
        let mut take = |name: &str| {
            let pair = header
                .strip_prefix(name)?
                .strip_prefix("=\"")?
                .split_once('"')?;
            header = pair.1;
            Some(pair.0)
        };
        let kind = take("kind")?;
        if !matches!(kind, "start" | "task" | "handoff" | "reply" | "message") {
            return None;
        }
        let chat = take(" id")?;
        let agent = take(" agent")?;
        let title = take(" title")?;
        let project = take(" project")?;
        let broken = match header {
            "" => false,
            " end=\"error\"" => true,
            _ => return None,
        };
        if chat.is_empty() || agent.is_empty() || chat.contains(char::is_whitespace) {
            return None;
        }
        let (text, note) = rest
            .strip_suffix("</note>\n</thread>")?
            .rsplit_once("\n<note>")?;
        if note.contains("</note>") || text.is_empty() {
            return None;
        }
        Some(Self {
            kind,
            chat,
            agent,
            title,
            project,
            broken,
            text,
        })
    }

    pub fn visible(words: &'a str) -> &'a str {
        Self::parse(words).map_or(words, |l| l.text)
    }

    pub fn expanded(&self) -> bool {
        matches!(self.kind, "start" | "task" | "handoff")
    }
}

//! The dialects of coding agents. A [`Bridge`] is the only one that knows how
//! its agent speaks; the rest of the app knows [`talk::Event`]s.
//!
//! A bridge changes only by the lines that went between the app and the agent,
//! in their order: [`Bridge::heard`] and [`Bridge::wrote`]. What to write is
//! not a reaction to an event but a comparison: [`Bridge::next`] looks at what
//! the person wants and at what the agent was told already. So a bridge that
//! is given all lines of a turn again, after a crash of the engine, stands
//! where the first one stood and goes on from there. Nothing is lost and
//! nothing is written twice.

mod attach;
#[cfg(test)]
mod chat;
mod claude;
mod codex;

pub use attach::is_picture;
pub use claude::Claude;
pub use codex::Codex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use talk::{Access, Answer, Event, Message, Time};

pub trait Bridge: Send {
    /// A line the agent printed.
    fn heard(&mut self, line: &Value, settings: &Settings, at: Time, out: &mut Heard);

    /// A line that was written to the agent.
    fn wrote(&mut self, line: &Value, at: Time, out: &mut Heard);

    /// The lines to write now. Asked again only after [`Bridge::wrote`] was
    /// told of all of them.
    fn next(&self, want: &Want) -> Vec<Value>;

    /// The agent can't take the new settings on the way: its program has to be
    /// started again with them.
    fn stuck(&self) -> bool;

    fn can(&self) -> Can;

    /// The state, for [`Bridge::heard`] to go on after a restart of the engine.
    fn save(&self) -> Value;
}

/// What came out of a line.
#[derive(Debug, Default)]
pub struct Heard {
    pub events: Vec<Event>,
    /// What the agent offers, when it told so.
    pub offers: Option<Offers>,
}

impl Heard {
    fn tell(&mut self, event: Event) {
        self.events.push(event);
    }
}

/// How an agent should work in a chat. None: as the person set it up everywhere.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub model: Option<String>,
    pub effort: Option<String>,
    pub speed: Option<String>,
    pub access: Option<Access>,
    /// What `access: None` means for this agent.
    pub usual: Option<Access>,
}

impl Settings {
    /// The access that is in force.
    pub fn allows(&self) -> Access {
        self.access.or(self.usual).unwrap_or(Access::Ask)
    }
}

/// All that the person and the engine want of an agent at a moment.
#[derive(Debug, Default)]
pub struct Want<'a> {
    pub settings: Settings,
    /// The message to give now, see [`talk::Talk::due`].
    pub message: Option<&'a Message>,
    /// It goes into a turn that goes on.
    pub mid: bool,
    /// What was said before with another agent: goes in front of the message.
    pub before: Option<&'a str>,
    /// The pictures of the message, read from the disk.
    pub pictures: Vec<Picture>,
    pub answers: &'a [(String, Answer)],
    pub stop: bool,
    /// Jobs to stop, by their ids.
    pub stop_jobs: &'a [String],
}

#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub media: String,
    /// In base64.
    pub data: String,
}

/// What an agent is able to do. The window asks for these, never for its name.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Can {
    /// Take a message into a turn that goes on.
    pub steer: bool,
    pub pictures: bool,
    /// Stop one job and work on.
    pub stop_job: bool,
    /// Go back to a message, and copy a conversation up to one.
    pub go_back: bool,
    pub compact: bool,
    /// Hear words with a refusal. One that can't gets them as a message.
    pub hear_why: bool,
    /// What begins the name of a command in a message.
    pub mark: char,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Offers {
    pub models: Vec<Model>,
    pub commands: Vec<Command>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Model {
    pub id: String,
    pub name: String,
    pub about: String,
    pub efforts: Vec<String>,
    /// Id and name of the speeds beside the usual one.
    pub speeds: Vec<(String, String)>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Command {
    pub name: String,
    pub about: String,
    /// The agent reads it only at the very beginning of a message.
    pub first: bool,
}

/// A program to start.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Program {
    pub name: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
}

/// Which conversation of the agent a program goes on with. One where nothing
/// was said yet is begun anew: agents write a conversation down with its first
/// message.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Begin {
    /// With this name, where the agent lets us choose.
    New(String),
    /// `at`: the conversation is cut there. For Claude Code it is the last
    /// record that stays, for Codex the first turn that goes.
    Resume { session: String, at: Option<String> },
    /// A copy of another one, under a new name.
    Copy {
        from: String,
        session: String,
        at: Option<String>,
    },
}

/// A text field of a message, empty when it is not there.
fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or("")
}

fn list(v: &Value) -> impl DoubleEndedIterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}

fn strings(v: &Value) -> Vec<String> {
    list(v)
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}

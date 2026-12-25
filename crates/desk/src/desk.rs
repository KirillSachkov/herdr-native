//! What the window knows and what the person chose, without a pixel of it.

use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::BTreeMap;
use talk::wire::{AgentRow, Request, Row};
use talk::*;

/// Messages begun and not sent that are kept.
const DRAFTS: usize = 30;
/// Closed threads that can be brought back, one after another.
const CLOSED: usize = 20;
/// Folders that are offered for a new thread.
const FOLDERS: usize = 40;

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Engine {
    #[default]
    Connecting,
    Here,
    Away(String),
}

/// What is in the middle of the window.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Page {
    /// Of a thread that does not exist yet.
    #[default]
    New,
    Chat(String),
}

impl Page {
    pub fn chat(&self) -> Option<&str> {
        match self {
            Page::Chat(chat) => Some(chat),
            Page::New => None,
        }
    }
}

/// What a row says without words, the most urgent first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Mark {
    Asks,
    Works,
    Failed,
    Done,
    /// It rests, something it began goes on.
    Waits,
}

pub fn mark(row: &Row) -> Option<Mark> {
    match (row.status, row.ended) {
        (Status::Blocked, _) => Some(Mark::Asks),
        (Status::Working, _) => Some(Mark::Works),
        (_, Ended::Broken) if row.unread => Some(Mark::Failed),
        // Also of one that the person marked.
        _ if row.unread => Some(Mark::Done),
        _ if row.back => Some(Mark::Waits),
        _ => None,
    }
}

/// Whether it can be closed at once: an agent in the middle of something is
/// stopped first.
pub fn closable(row: &Row) -> bool {
    row.status == Status::Idle
}

/// A line of the list.
#[derive(Clone, Debug, PartialEq)]
pub enum Entry {
    Pinned,
    Others,
    /// The place of the thread among the rows.
    Thread(usize),
}

/// A message that is not sent.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Draft {
    pub text: String,
    pub files: Vec<String>,
}

impl Draft {
    pub fn is_empty(&self) -> bool {
        self.text.trim().is_empty() && self.files.is_empty()
    }

    /// The same file goes once.
    pub fn attach(&mut self, files: impl IntoIterator<Item = String>) {
        for file in files {
            if !self.files.contains(&file) {
                self.files.push(file);
            }
        }
    }
}

/// What the window finds again after a restart.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    pub open: Option<String>,
    /// Of the next new thread.
    pub agent: String,
    pub folder: String,
    pub folders: Vec<String>,
    /// What was chosen last, by the agent.
    pub choices: BTreeMap<String, Settings>,
    /// By the chat, the last changed at the end. Of a new thread: under no name.
    pub drafts: Vec<(String, Draft)>,
    pub list_hidden: bool,
    /// The last closed at the end.
    pub closed: Vec<String>,
    /// x, y, width, height.
    pub place: Option<[f32; 4]>,
}

#[derive(Default)]
pub struct Desk {
    rows: Vec<Row>,
    pub agents: Vec<AgentRow>,
    pub engine: Engine,
    pub page: Page,
    pub kept: Kept,
    /// Made here, and the engine has not told of them yet.
    born: Vec<String>,
    /// The next rows are all there are.
    anew: bool,
}

impl Desk {
    pub fn new(kept: Kept) -> Self {
        Self {
            page: kept.open.clone().map_or(Page::New, Page::Chat),
            kept,
            ..Self::default()
        }
    }

    // What the engine says.

    pub fn here(&mut self) {
        (self.engine, self.anew) = (Engine::Here, true);
    }

    pub fn rows_came(&mut self, rows: Vec<Row>, gone: &[String]) {
        self.born.retain(|b| !rows.iter().any(|r| r.chat == *b));
        if std::mem::take(&mut self.anew) {
            let lost = self.rows.iter().map(|r| r.chat.clone());
            let lost =
                lost.filter(|c| !rows.iter().any(|r| r.chat == *c) && !self.born.contains(c));
            let lost: Vec<String> = lost.collect();
            lost.iter().for_each(|chat| self.take_out(chat));
        }
        gone.iter().for_each(|chat| self.closed(chat));
        for row in rows {
            self.learn_folder(&row.folder);
            match self.rows.iter_mut().find(|r| r.chat == row.chat) {
                Some(old) => *old = row,
                None => self.rows.push(row),
            }
        }
        self.sort();
        // The one that was open when the window closed may be gone.
        if self.engine == Engine::Here
            && let Page::Chat(chat) = &self.page
            && self.row(chat).is_none()
        {
            self.go(self
                .rows
                .first()
                .map_or(Page::New, |r| Page::Chat(r.chat.clone())));
        }
    }

    /// The pinned first, as they were pinned; the others by the time they came
    /// into the list alone: nothing that happens to a thread moves its row.
    fn sort(&mut self) {
        let place = |r: &Row| (r.pinned == 0, r.pinned, Reverse(r.opened), r.chat.clone());
        self.rows.sort_by_key(place);
    }

    pub fn agent_came(&mut self, agent: AgentRow) {
        match self.agents.iter_mut().find(|a| a.agent == agent.agent) {
            Some(old) => *old = agent,
            None => self.agents.push(agent),
        }
    }

    // The list.

    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    /// The list as it is drawn. Headings are there only when they part something.
    pub fn entries(&self) -> Vec<Entry> {
        let pinned = self.rows.iter().take_while(|r| r.pinned > 0).count();
        let mut all: Vec<Entry> = (0..self.rows.len()).map(Entry::Thread).collect();
        if pinned > 0 {
            if pinned < all.len() {
                all.insert(pinned, Entry::Others);
            }
            all.insert(0, Entry::Pinned);
        }
        all
    }

    pub fn row(&self, chat: &str) -> Option<&Row> {
        self.rows.iter().find(|r| r.chat == chat)
    }

    /// The thread in the middle of the window.
    pub fn open(&self) -> Option<&Row> {
        self.row(self.page.chat()?)
    }

    pub fn go(&mut self, page: Page) {
        self.kept.open = page.chat().map(str::to_owned);
        if let Some(row) = page.chat().and_then(|c| self.row(c)) {
            // The next new thread begins where the person is.
            self.kept.folder = row.folder.clone();
        }
        self.page = page;
    }

    /// The next thread down, or up; around the ends.
    pub fn step(&self, by: isize) -> Option<Page> {
        let count = self.rows.len() as isize;
        let at = self
            .rows
            .iter()
            .position(|r| Some(r.chat.as_str()) == self.page.chat());
        let next = match at {
            Some(at) => (at as isize + by).rem_euclid(count),
            None if count == 0 => return None,
            None if by > 0 => 0,
            None => count - 1,
        };
        Some(Page::Chat(self.rows[next as usize].chat.clone()))
    }

    /// The next thread that needs the person: asks, failed, done.
    pub fn needs(&self) -> Option<Page> {
        let mut all: Vec<(Mark, &str)> = self
            .rows
            .iter()
            .filter_map(|r| Some((mark(r)?, r.chat.as_str())))
            .filter(|m| !matches!(m.0, Mark::Works | Mark::Waits))
            .collect();
        all.sort_by_key(|m| m.0);
        let at = all.iter().position(|m| Some(m.1) == self.page.chat());
        let next = all.get(at.map_or(0, |at| (at + 1) % all.len()))?;
        Some(Page::Chat(next.1.to_owned()))
    }

    /// Takes a thread out of the list. Its place on the screen goes to the one
    /// below, else to the one above.
    pub fn take_out(&mut self, chat: &str) {
        self.born.retain(|b| b != chat);
        let Some(at) = self.rows.iter().position(|r| r.chat == chat) else {
            return;
        };
        self.rows.remove(at);
        if self.page.chat() == Some(chat) {
            let next = self.rows.get(at).or(self.rows.last());
            self.go(next.map_or(Page::New, |r| Page::Chat(r.chat.clone())));
        }
    }

    /// It is closed, here or elsewhere, and can be brought back.
    pub fn closed(&mut self, chat: &str) {
        if self.row(chat).is_some_and(|r| !r.title.is_empty()) {
            let closed = &mut self.kept.closed;
            closed.retain(|c| c != chat);
            closed.push(chat.to_owned());
            let old = closed.len().saturating_sub(CLOSED);
            closed.drain(..old);
        }
        self.take_out(chat);
    }

    /// The thread that was closed last. It is asked for once.
    pub fn last_closed(&mut self) -> Option<String> {
        let chat = std::iter::from_fn(|| self.kept.closed.pop());
        let here = |c: &String| self.rows.iter().any(|r| r.chat == *c);
        chat.into_iter().find(|c| !here(c))
    }

    // Agents and what is chosen of them.

    pub fn agent(&self, agent: &str) -> Option<&AgentRow> {
        self.agents.iter().find(|a| a.agent == agent)
    }

    /// The agent of the page: the thread's own, or the one chosen for a new one.
    pub fn agent_here(&self) -> Option<&AgentRow> {
        if let Some(row) = self.open() {
            return self.agent(&row.agent);
        }
        let chosen = self.agent(&self.kept.agent).filter(|a| a.installed);
        chosen.or_else(|| self.agents.iter().find(|a| a.installed))
    }

    pub fn settings(&self) -> Settings {
        if let Some(row) = self.open() {
            return row.settings.clone();
        }
        let agent = self.agent_here().map(|a| a.agent.as_str()).unwrap_or("");
        self.kept.choices.get(agent).cloned().unwrap_or_default()
    }

    /// The model in force, as far as the agent told of it. `told`: what it
    /// says it works with.
    pub fn model(&self, told: Option<&str>) -> Option<&Model> {
        let models = &self.agent_here()?.offers.models;
        let settings = self.settings();
        let id = settings.model.as_deref().or(told)?;
        let same = |m: &&Model| m.id == id;
        let alike =
            |m: &&Model| m.id != "default" && feed::acts::model(&m.name) == feed::acts::model(id);
        models
            .iter()
            .find(same)
            .or_else(|| models.iter().find(alike))
    }

    /// Changes what is chosen on the page; the next new thread has it, too.
    pub fn choose(&mut self, change: impl FnOnce(&mut Settings)) -> Option<Request> {
        let agent = self.agent_here()?.clone();
        let mut settings = self.settings();
        change(&mut settings);
        // What the model does not have is as usual again.
        let model = settings.model.as_ref();
        let model = model.and_then(|id| agent.offers.models.iter().find(|m| m.id == *id));
        if let Some(model) = model {
            settings.effort = settings.effort.filter(|e| model.efforts.contains(e));
            settings.speed = settings
                .speed
                .filter(|s| model.speeds.iter().any(|x| x.0 == *s));
        }
        self.kept.choices.insert(agent.agent, settings.clone());
        let chat = self.page.chat()?.to_owned();
        let row = self.rows.iter_mut().find(|r| r.chat == chat)?;
        row.settings = settings.clone();
        Some(Request::Set { chat, settings })
    }

    pub fn learn_folder(&mut self, folder: &str) {
        let folders = &mut self.kept.folders;
        if !folders.iter().any(|f| f == folder) {
            folders.insert(0, folder.to_owned());
            folders.truncate(FOLDERS);
        }
        // Until one is chosen, a new thread goes where the others are.
        if self.kept.folder.is_empty() {
            self.kept.folder = folder.to_owned();
        }
    }

    // Messages.

    pub fn draft(&self) -> Draft {
        let of = self.page.chat().unwrap_or("");
        let draft = self.kept.drafts.iter().find(|d| d.0 == of);
        draft.map(|d| d.1.clone()).unwrap_or_default()
    }

    pub fn keep_draft(&mut self, draft: Draft) {
        let of = self.page.chat().unwrap_or("").to_owned();
        let drafts = &mut self.kept.drafts;
        drafts.retain(|d| d.0 != of);
        if !draft.is_empty() {
            drafts.push((of, draft));
        }
        let old = drafts.len().saturating_sub(DRAFTS);
        drafts.drain(..old);
    }

    /// Sends a message from the page: a new thread is made for it when there is
    /// none. None: there is nobody or nowhere to send it to.
    pub fn send(
        &mut self,
        draft: Draft,
        now: bool,
        id: impl Fn() -> String,
        at: Time,
    ) -> Option<Vec<Request>> {
        let message = Message {
            id: id(),
            text: draft.text.trim().to_owned(),
            files: draft.files,
            now,
        };
        if let Some(chat) = self.page.chat() {
            let chat = chat.to_owned();
            return Some(vec![Request::Send { chat, message, now }]);
        }
        let agent = self.agent_here()?.agent.clone();
        let (chat, folder, settings) = (id(), self.kept.folder.clone(), self.settings());
        if folder.is_empty() {
            return None;
        }
        // It is in the list at once; the engine tells of it a moment later.
        self.rows.insert(
            0,
            Row {
                chat: chat.clone(),
                agent: agent.clone(),
                folder: folder.clone(),
                settings: settings.clone(),
                title: clip(message.text.lines().next().unwrap_or(""), 80),
                line: String::new(),
                status: Status::Working,
                ended: Ended::No,
                unread: false,
                back: false,
                turn: 0,
                since: at,
                opened: at,
                pinned: 0,
                updated: at,
            },
        );
        self.sort();
        self.born.push(chat.clone());
        self.learn_folder(&folder);
        self.kept.agent = agent.clone();
        self.go(Page::Chat(chat.clone()));
        let new = Request::New {
            chat: chat.clone(),
            agent,
            folder,
            settings,
        };
        Some(vec![new, Request::Send { chat, message, now }])
    }
}

/// What the round button does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Nothing,
    Send,
    /// Behind the turn that goes on.
    Later,
    /// The words are an answer to what is asked.
    Reply,
    Stop,
}

pub fn press(empty: bool, status: Status, asks: bool) -> Press {
    match (empty, status) {
        (false, _) if asks => Press::Reply,
        (false, Status::Idle) => Press::Send,
        (false, _) => Press::Later,
        (true, Status::Idle) => Press::Nothing,
        (true, _) => Press::Stop,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(chat: &str, opened: Time) -> Row {
        Row {
            chat: chat.into(),
            agent: "claude".into(),
            folder: format!("/w/{chat}"),
            settings: Settings::default(),
            title: chat.into(),
            line: String::new(),
            status: Status::Idle,
            ended: Ended::No,
            unread: false,
            back: false,
            turn: 0,
            since: 0,
            opened,
            pinned: 0,
            updated: 0,
        }
    }

    fn agent(id: &str, models: Vec<Model>) -> AgentRow {
        AgentRow {
            agent: id.into(),
            name: id.into(),
            installed: true,
            can: Can::default(),
            offers: Offers {
                models,
                commands: vec![],
            },
        }
    }

    fn desk(chats: &[(&str, Time)]) -> Desk {
        let mut desk = Desk::default();
        desk.here();
        desk.rows_came(chats.iter().map(|c| row(c.0, c.1)).collect(), &[]);
        desk.agent_came(agent("claude", vec![]));
        desk
    }

    fn list(desk: &Desk) -> String {
        desk.rows().iter().map(|r| r.chat.as_str()).collect()
    }

    fn chat(id: &str) -> Page {
        Page::Chat(id.into())
    }

    #[test]
    fn a_row_keeps_its_place_whatever_happens_to_it() {
        let mut desk = desk(&[("a", 1), ("c", 3), ("b", 2)]);
        assert_eq!(list(&desk), "cba");
        let busy = Row {
            status: Status::Working,
            updated: 99,
            ..row("a", 1)
        };
        desk.rows_came(vec![busy], &[]);
        assert_eq!(
            (list(&desk).as_str(), mark(&desk.rows()[2])),
            ("cba", Some(Mark::Works))
        );
        desk.rows_came(vec![row("d", 4)], &["c".into()]);
        assert_eq!(list(&desk), "dba");
    }

    #[test]
    fn after_a_lost_connection_only_what_the_engine_names_is_left() {
        let mut desk = desk(&[("a", 1), ("b", 2)]);
        desk.kept.folder = "/w/a".into();
        desk.send(
            Draft {
                text: "hi".into(),
                files: vec![],
            },
            false,
            || "n".into(),
            5,
        )
        .unwrap();
        desk.here();
        desk.rows_came(vec![row("b", 2)], &[]);
        // One that the engine is only about to hear of stays.
        assert_eq!((list(&desk).as_str(), &desk.page), ("nb", &chat("n")));
        desk.rows_came(vec![row("n", 5)], &[]);
        desk.here();
        desk.rows_came(vec![row("b", 2)], &[]);
        assert_eq!((list(&desk).as_str(), &desk.page), ("b", &chat("b")));
    }

    #[test]
    fn the_thread_that_was_open_is_open_again_if_it_is_still_there() {
        let kept = |open: &str| Kept {
            open: Some(open.into()),
            ..Kept::default()
        };
        for (open, page) in [("a", "a"), ("gone", "b")] {
            let mut desk = Desk::new(kept(open));
            assert_eq!(desk.page, chat(open));
            desk.here();
            desk.rows_came(vec![row("a", 1), row("b", 2)], &[]);
            assert_eq!(desk.page, chat(page));
        }
    }

    #[test]
    fn a_closed_thread_gives_its_place_to_a_neighbour() {
        let mut desk = desk(&[("a", 1), ("b", 2), ("c", 3)]);
        desk.go(chat("b"));
        desk.take_out("c");
        assert_eq!(desk.page, chat("b"));
        desk.take_out("b");
        assert_eq!(desk.page, chat("a"));
        desk.take_out("a");
        assert_eq!(desk.page, Page::New);
        // With nobody below it is the one above.
        desk.rows_came(vec![row("a", 1), row("b", 2)], &[]);
        desk.go(chat("a"));
        desk.take_out("a");
        assert_eq!(desk.page, chat("b"));
    }

    #[test]
    fn the_pinned_stand_above_in_the_order_they_were_pinned() {
        let mut desk = desk(&[("a", 1), ("b", 2), ("c", 3), ("d", 4)]);
        let threads = |all: &[usize]| all.iter().map(|n| Entry::Thread(*n)).collect::<Vec<_>>();
        assert_eq!(desk.entries(), threads(&[0, 1, 2, 3]));
        let pin = |chat, opened, pinned| Row {
            pinned,
            ..row(chat, opened)
        };
        desk.rows_came(vec![pin("c", 3, 50), pin("a", 1, 40)], &[]);
        assert_eq!(list(&desk), "acdb");
        let [first, others] = [threads(&[0, 1]), threads(&[2, 3])];
        let drawn = [vec![Entry::Pinned], first, vec![Entry::Others], others].concat();
        assert_eq!(desk.entries(), drawn);
        // The keys follow what is drawn, and a new one comes below the pinned.
        desk.go(chat("c"));
        assert_eq!(desk.step(1), Some(chat("d")));
        desk.rows_came(vec![row("e", 9)], &[]);
        assert_eq!(list(&desk), "acedb");
        desk.rows_came(vec![pin("a", 1, 0)], &["b".into(), "d".into(), "e".into()]);
        assert_eq!(list(&desk), "ca");
        desk.rows_came(vec![], &["a".into()]);
        assert_eq!(desk.entries(), [Entry::Pinned, Entry::Thread(0)]);
    }

    #[test]
    fn closed_threads_come_back_the_last_one_first() {
        let mut desk = desk(&[("a", 1), ("b", 2), ("c", 3)]);
        let blank = Row {
            title: String::new(),
            ..row("d", 4)
        };
        desk.rows_came(vec![blank], &[]);
        for chat in ["a", "d", "b"] {
            desk.closed(chat);
        }
        desk.rows_came(vec![], &["c".into()]);
        let kept = serde_json::to_string(&desk.kept).unwrap();
        let mut desk = Desk::new(serde_json::from_str(&kept).unwrap());
        // One that somebody else has opened is here already.
        desk.rows_came(vec![row("b", 2)], &[]);
        let back: Vec<_> = std::iter::from_fn(|| desk.last_closed()).collect();
        assert_eq!(back, ["c", "a"]);
    }

    #[test]
    fn keys_go_around_the_list_and_to_what_needs_the_person() {
        let mut desk = desk(&[("a", 1), ("b", 2), ("c", 3), ("d", 4)]);
        assert_eq!(
            (desk.step(1), desk.step(-1)),
            (Some(chat("d")), Some(chat("a")))
        );
        desk.go(chat("a"));
        assert_eq!(
            (desk.step(1), desk.step(-1)),
            (Some(chat("d")), Some(chat("b")))
        );
        assert_eq!(desk.needs(), None);
        let with = |chat, opened, status, ended| Row {
            status,
            ended,
            unread: status == Status::Idle,
            ..row(chat, opened)
        };
        desk.rows_came(
            vec![
                with("a", 1, Status::Working, Ended::No),
                with("b", 2, Status::Blocked, Ended::No),
                with("c", 3, Status::Idle, Ended::Done),
                with("d", 4, Status::Idle, Ended::Broken),
            ],
            &[],
        );
        let mut order = String::new();
        for _ in 0..4 {
            let page = desk.needs().unwrap();
            order.push_str(page.chat().unwrap());
            desk.go(page);
        }
        assert_eq!(order, "bdcb");
        assert_eq!(Desk::default().step(1), None);
    }

    #[test]
    fn a_mark_is_the_most_urgent_of_all_that_fit() {
        let of = |status, ended, unread, back| {
            mark(&Row {
                status,
                ended,
                unread,
                back,
                ..row("a", 1)
            })
        };
        let idle = Status::Idle;
        assert_eq!(
            of(Status::Blocked, Ended::No, false, true),
            Some(Mark::Asks)
        );
        assert_eq!(of(idle, Ended::Broken, true, true), Some(Mark::Failed));
        assert_eq!(of(idle, Ended::Done, true, true), Some(Mark::Done));
        assert_eq!(of(idle, Ended::Done, false, true), Some(Mark::Waits));
        assert_eq!(of(idle, Ended::Stopped, true, false), Some(Mark::Done));
        assert_eq!(of(idle, Ended::Broken, false, false), None);
    }

    #[test]
    fn a_new_thread_begins_with_what_was_chosen_last() {
        let big = Model {
            id: "big".into(),
            name: "Big".into(),
            efforts: vec!["low".into(), "high".into()],
            speeds: vec![("fast".into(), "Fast".into())],
            ..Model::default()
        };
        let small = Model {
            id: "small".into(),
            name: "Small".into(),
            efforts: vec!["low".into()],
            ..Model::default()
        };
        let mut desk = desk(&[("a", 1)]);
        desk.agent_came(agent("claude", vec![big, small]));
        desk.go(chat("a"));
        let set = desk.choose(|s| {
            (s.model, s.effort, s.speed) =
                (Some("big".into()), Some("high".into()), Some("fast".into()))
        });
        assert!(matches!(set, Some(Request::Set { chat, .. }) if chat == "a"));
        // What the other model has no word for is not carried over.
        desk.choose(|s| s.model = Some("small".into()));
        assert_eq!(
            (desk.settings().effort, desk.settings().speed),
            (None, None)
        );
        desk.go(Page::New);
        assert_eq!(desk.settings().model.as_deref(), Some("small"));
        assert_eq!(desk.model(None).unwrap().name, "Small");
        assert_eq!(desk.choose(|s| s.access = Some(Access::Full)), None);
        let sent = desk
            .send(
                Draft {
                    text: " hi \n".into(),
                    files: vec![],
                },
                false,
                || "n".into(),
                5,
            )
            .unwrap();
        assert!(
            matches!(&sent[0], Request::New { folder, settings, .. } if folder == "/w/a" && settings.access == Some(Access::Full))
        );
        assert!(matches!(&sent[1], Request::Send { message, .. } if message.text == "hi"));
        assert_eq!(
            (desk.page.clone(), desk.rows()[0].title.as_str()),
            (chat("n"), "hi")
        );
    }

    #[test]
    fn a_message_needs_a_folder_and_an_agent() {
        let draft = || Draft {
            text: "hi".into(),
            files: vec![],
        };
        let id = || "n".to_owned();
        assert!(desk(&[]).send(draft(), false, id, 1).is_none());
        let mut nobody = Desk::default();
        nobody.kept.folder = "/w/shop".into();
        assert!(nobody.send(draft(), false, id, 1).is_none());
        nobody.agent_came(AgentRow {
            installed: false,
            ..agent("claude", vec![])
        });
        assert!(nobody.agent_here().is_none());
        nobody.agent_came(agent("codex", vec![]));
        nobody.kept.agent = "claude".into();
        assert_eq!(nobody.agent_here().unwrap().agent, "codex");
    }

    #[test]
    fn a_draft_waits_in_its_own_thread() {
        let mut desk = desk(&[("a", 1), ("b", 2)]);
        let draft = |text: &str| Draft {
            text: text.into(),
            files: vec!["/w/x".into()],
        };
        desk.keep_draft(draft("new"));
        desk.go(chat("a"));
        assert!(desk.draft().is_empty());
        desk.keep_draft(draft("old"));
        desk.go(Page::New);
        assert_eq!(desk.draft(), draft("new"));
        let kept = serde_json::to_string(&desk.kept).unwrap();
        let mut desk = Desk::new(serde_json::from_str(&kept).unwrap());
        assert_eq!(desk.draft(), draft("new"));
        desk.go(chat("a"));
        assert_eq!(desk.draft(), draft("old"));
        desk.keep_draft(Draft::default());
        assert_eq!(desk.kept.drafts.len(), 1);
        for n in 0..40 {
            desk.go(chat(&n.to_string()));
            desk.keep_draft(draft("x"));
        }
        assert_eq!(
            (desk.kept.drafts.len(), desk.kept.drafts[0].0.as_str()),
            (DRAFTS, "10")
        );
        let mut twice = Draft::default();
        twice.attach(["a".to_owned(), "a".to_owned()]);
        twice.attach(["a".to_owned()]);
        assert_eq!(twice.files, ["a"]);
    }

    #[test]
    fn the_button_says_what_enter_does() {
        use Status::*;
        assert_eq!(
            [true, false].map(|e| press(e, Idle, false)),
            [Press::Nothing, Press::Send]
        );
        assert_eq!(
            [true, false].map(|e| press(e, Working, false)),
            [Press::Stop, Press::Later]
        );
        assert_eq!(
            [true, false].map(|e| press(e, Blocked, true)),
            [Press::Stop, Press::Reply]
        );
    }
}

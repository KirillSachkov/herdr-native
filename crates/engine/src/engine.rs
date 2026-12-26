//! The loop of the engine.

use crate::Home;
use crate::chat::{Asks, Chat, Kept, Waits};
use crate::clients::Clients;
use crate::files::Files;
use crate::journal::Journal;
use crate::link::{self, Word};
use crate::{now, offers, plans, programs, tokens};
use agents::Agent;
use anyhow::{Context, Result, bail};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::Write;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};
use talk::wire::{AgentRow, Call, News, Refusal, Request, VERSION};
use talk::{Body, Command, Item, Model, Offers, Plan};

/// Views hear of changes at most so often.
const FRAME: Duration = Duration::from_millis(33);
/// A growing answer is saved so often; anything the person did, at once.
const SAVE: Duration = Duration::from_secs(1);
/// Items a view gets at first.
const TAIL: usize = 200;
/// Commands older than this are told and asked for anew.
const STALE: Duration = Duration::from_secs(30);
/// An agent that could not tell its commands is not asked again so soon.
const SORRY: Duration = Duration::from_secs(3);
/// Files told for one search.
const FOUND: usize = 200;

/// How long the engine waits for things. Tests are in a hurry.
#[derive(Clone, Copy)]
pub struct Limits {
    waits: Waits,
    /// With no client and no work.
    alone: Duration,
    /// Between two questions about the plans.
    plans: Duration,
}

impl Limits {
    /// `HERDR_NATIVE_LIMITS`: milliseconds for a deaf agent, an idle one, an engine
    /// nobody needs and between questions about the plans.
    pub fn from_env() -> Self {
        let own = std::env::var("HERDR_NATIVE_LIMITS").unwrap_or_default();
        let mut own = own.split(',').map(|n| n.trim().parse().ok());
        let mut next = |usual: u64| Duration::from_millis(own.next().flatten().unwrap_or(usual));
        Self {
            waits: Waits {
                deaf: next(5_000),
                idle: next(600_000),
            },
            alone: next(30_000),
            plans: next(15_000),
        }
    }
}

enum In {
    Client(u64, UnixStream),
    /// None: it is gone.
    Asked(u64, Option<Vec<u8>>),
    Host {
        chat: String,
        host: String,
        word: Word,
    },
    /// What a program said it offers in a folder.
    Offered {
        agent: Agent,
        folder: String,
        offers: Option<Offers>,
    },
    /// What is left of the plans now.
    Plans(Vec<(String, Plan)>),
    /// Something for one client that took its time.
    Ready(u64, News),
}

/// What an agent can be told in a folder.
#[derive(Default)]
struct Shelf {
    commands: Option<Vec<Command>>,
    /// When its program was asked last.
    at: Option<Instant>,
    /// It is asked now, and these wait for it.
    asking: Option<Vec<u64>>,
}

struct Engine {
    home: Home,
    limits: Limits,
    journal: Journal,
    chats: BTreeMap<String, Chat>,
    clients: Clients,
    models: BTreeMap<&'static str, Vec<Model>>,
    shelves: BTreeMap<(&'static str, String), Shelf>,
    files: Files,
    plans: Vec<(String, Plan)>,
    /// When they were asked for last, and whether they still are.
    plans_asked: Option<Instant>,
    asks_plans: bool,
    to_me: mpsc::Sender<In>,
    /// Chats something happened to since the views were told.
    touched: BTreeSet<String>,
    told: Instant,
    /// The oldest change that is not in the journal.
    unsaved: Option<Instant>,
    save_now: bool,
    /// Said only once what they answer to is in the journal.
    replies: Vec<(u64, News)>,
    unknown: BTreeSet<String>,
    alone: Option<Instant>,
    leaves: bool,
    log: bool,
}

/// Runs until nobody needs it.
pub fn run(home: Home, limits: Limits) -> Result<()> {
    let lock = File::create(home.lock())?;
    if lock.try_lock().is_err() {
        bail!("an engine is running already");
    }
    let socket = home.engine()?;
    // Of an engine that crashed: the lock says that there is no other.
    let _ = std::fs::remove_file(&socket);
    let listener = UnixListener::bind(&socket).with_context(|| format!("{}", socket.display()))?;
    let (to_me, inbox) = mpsc::channel();
    let comes = to_me.clone();
    thread::spawn(move || {
        for (n, client) in listener.incoming().flatten().enumerate() {
            if comes.send(In::Client(n as u64, client)).is_err() {
                return;
            }
        }
    });
    let journal = Journal::open(&home.journal())?;
    let mut models = BTreeMap::new();
    for agent in Agent::ALL {
        let known = journal.fact(&format!("models {}", agent.id()))?;
        models.insert(agent.id(), known.unwrap_or_default());
    }
    let plans = journal.fact("plans")?.unwrap_or_default();
    let mut engine = Engine {
        limits,
        chats: BTreeMap::new(),
        clients: Clients::default(),
        models,
        shelves: BTreeMap::new(),
        files: Files::default(),
        plans,
        plans_asked: None,
        asks_plans: false,
        to_me,
        touched: BTreeSet::new(),
        told: Instant::now(),
        unsaved: None,
        save_now: false,
        replies: vec![],
        unknown: BTreeSet::new(),
        alone: None,
        leaves: false,
        log: std::env::var_os("HERDR_NATIVE_LOG").is_some(),
        journal,
        home,
    };
    engine.load()?;
    engine.serve(&inbox)?;
    let _ = std::fs::remove_file(&socket);
    Ok(())
}

impl Engine {
    fn load(&mut self) -> Result<()> {
        for kept in self.journal.chats::<Kept>()? {
            let id = kept.id.clone();
            let Some(chat) = Chat::load(kept) else {
                continue;
            };
            let host = chat.kept.run.clone();
            let waits = chat.kept.talk.due().is_some();
            self.chats.insert(id.clone(), chat);
            if let Some(run) = host {
                self.fill(&id)?;
                let tell = self.teller(&id, &run.host);
                link::find(&self.home, &run.host, run.seen(), tell);
            }
            if waits {
                self.touched.insert(id);
            }
        }
        Ok(())
    }

    fn teller(&self, chat: &str, host: &str) -> impl Fn(Word) + Send + 'static {
        let (to_me, chat, host) = (self.to_me.clone(), chat.to_owned(), host.to_owned());
        move |word| {
            let _ = to_me.send(In::Host {
                chat: chat.clone(),
                host: host.clone(),
                word,
            });
        }
    }

    fn serve(&mut self, inbox: &mpsc::Receiver<In>) -> Result<()> {
        loop {
            self.settle()?;
            let next = self.clock();
            if self.leaves {
                self.save()?;
                self.clients.close();
                return Ok(());
            }
            let wait = next.map(|t| t.saturating_duration_since(Instant::now()));
            let first = match wait {
                None => inbox.recv().ok(),
                Some(wait) => match inbox.recv_timeout(wait) {
                    Ok(input) => Some(input),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(e) => return Err(e.into()),
                },
            };
            // Whatever came together is settled together.
            for input in first.into_iter().chain(inbox.try_iter().take(1_000)) {
                self.take(input)?;
            }
        }
    }

    fn take(&mut self, input: In) -> Result<()> {
        match input {
            In::Client(id, stream) => {
                let to_me = self.to_me.clone();
                let added = self.clients.add(id, stream, move |line| {
                    let _ = to_me.send(In::Asked(id, line));
                });
                if let Err(e) = added {
                    eprintln!("client: {e}");
                }
            }
            In::Asked(id, None) => {
                self.clients.remove(id);
                for chat in self.chats.values_mut() {
                    chat.watchers.retain(|w| *w != id);
                }
            }
            In::Asked(id, Some(line)) => {
                let (to, error) = match serde_json::from_slice::<Call>(&line) {
                    Ok(call) => (call.id, self.asked(id, call.request)?),
                    Err(_) => {
                        let line: serde_json::Value =
                            serde_json::from_slice(&line).unwrap_or_default();
                        (line["id"].as_u64().unwrap_or(0), Some(Refusal::Unknown))
                    }
                };
                self.replies.push((id, News::Reply { to, error }));
            }
            In::Host { chat, host, word } => {
                if self.log {
                    self.log(&host, &word);
                }
                let c = self.chats.get_mut(&chat);
                let c = c.filter(|c| c.kept.run.as_ref().is_some_and(|r| r.host == host));
                let Some(c) = c else {
                    // Late words of a host that was let go of. One that had
                    // only been starting then does not know it yet.
                    if let Word::Open(link) = word {
                        link.dismiss();
                    }
                    return Ok(());
                };
                let asks = c.hear(word, &self.home);
                let agent = Agent::find(&c.kept.agent).expect("a known one");
                let folder = c.kept.folder.clone();
                self.touched.insert(chat);
                self.listen(agent, &folder, asks)?;
            }
            In::Offered {
                agent,
                folder,
                offers,
            } => {
                let key = (agent.id(), folder);
                let commands = offers.as_ref().map(|o| o.commands.clone());
                let known = commands.is_some();
                if let Some(offers) = offers {
                    self.learn(agent, &key.1, offers)?;
                }
                let shelf = self.shelves.entry(key.clone()).or_default();
                // None at all is an answer, too.
                shelf.commands = commands.or(shelf.commands.take());
                let wait = shelf.asking.take().unwrap_or_default();
                let news = News::Commands {
                    agent: key.0.into(),
                    folder: key.1,
                    commands: shelf.commands.clone(),
                };
                // What they were told is still the best there is.
                if known || shelf.commands.is_none() {
                    self.clients.tell_all(&wait, &news);
                }
            }
            In::Plans(plans) => {
                self.journal.learn("plans", &plans)?;
                (self.plans, self.asks_plans) = (plans, false);
                self.clients
                    .tell_all(&self.clients.everyone(), &self.known_plans());
            }
            In::Ready(client, news) => self.clients.tell(client, &news),
        }
        Ok(())
    }

    fn listen(&mut self, agent: Agent, folder: &str, asks: Asks) -> Result<()> {
        self.save_now |= asks.save;
        for what in asks.unknown {
            let what = format!("{}: {what}", agent.id());
            if !self.unknown.contains(&what) {
                eprintln!("unknown message of {what}");
                self.unknown.insert(what);
            }
        }
        match asks.offers {
            Some(offers) => self.learn(agent, folder, offers),
            None => Ok(()),
        }
    }

    fn learn(&mut self, agent: Agent, folder: &str, offers: Offers) -> Result<()> {
        // Codex tells its models first and then the commands.
        if !offers.commands.is_empty() {
            let shelf = self.shelves.entry((agent.id(), folder.to_owned()));
            let shelf = shelf.or_default();
            (shelf.commands, shelf.at) = (Some(offers.commands), Some(Instant::now()));
        }
        if !offers.models.is_empty() && self.models[agent.id()] != offers.models {
            let fact = format!("models {}", agent.id());
            self.journal.learn(&fact, &offers.models)?;
            self.models.insert(agent.id(), offers.models);
            let row = News::Agent(self.agent(agent));
            self.clients.tell_all(&self.clients.everyone(), &row);
        }
        Ok(())
    }

    /// Tells what is known at once; an answer of the agent comes later.
    fn commands(&mut self, client: u64, agent: Agent, folder: String) {
        let shelf = self
            .shelves
            .entry((agent.id(), folder.clone()))
            .or_default();
        let age = shelf.at.map(|at| at.elapsed());
        let asks = shelf.asking.is_some()
            || age.is_none_or(|age| match shelf.commands {
                Some(_) => age > STALE,
                None => age > SORRY,
            });
        if shelf.commands.is_some() || !asks {
            let news = News::Commands {
                agent: agent.id().into(),
                folder: folder.clone(),
                commands: shelf.commands.clone(),
            };
            self.clients.tell(client, &news);
        }
        if !asks {
            return;
        }
        if let Some(waiting) = &mut shelf.asking {
            return waiting.push(client);
        }
        (shelf.asking, shelf.at) = (Some(vec![client]), Some(Instant::now()));
        let to_me = self.to_me.clone();
        thread::spawn(move || {
            let home = || std::env::home_dir().map(|h| h.to_string_lossy().into_owned());
            let place = match folder.is_empty() {
                true => home().unwrap_or_default(),
                false => folder.clone(),
            };
            let offers = offers::ask(agent, &place);
            let offers = offers.map_err(|e| eprintln!("{} offers: {e:#}", agent.id()));
            let _ = to_me.send(In::Offered {
                agent,
                folder,
                offers: offers.ok(),
            });
        });
    }

    fn find(&self, client: u64, folder: String, words: String) {
        let (files, to_me) = (self.files.clone(), self.to_me.clone());
        thread::spawn(move || {
            let found = files.find(Path::new(&folder), &words, FOUND);
            let news = News::Found {
                folder,
                words,
                files: found,
            };
            let _ = to_me.send(In::Ready(client, news));
        });
    }

    fn known_plans(&self) -> News {
        News::Plans {
            plans: self.plans.clone(),
            asking: self.asks_plans,
        }
    }

    /// However many ask, the agents are asked once and not again too soon.
    fn ask_plans(&mut self, client: u64) {
        let asked = self.plans_asked.map(|at| at.elapsed());
        if self.asks_plans || asked.is_some_and(|age| age < self.limits.plans) {
            return self.clients.tell(client, &self.known_plans());
        }
        (self.asks_plans, self.plans_asked) = (true, Some(Instant::now()));
        self.clients
            .tell_all(&self.clients.everyone(), &self.known_plans());
        let (to_me, old) = (self.to_me.clone(), self.plans.clone());
        thread::spawn(move || _ = to_me.send(In::Plans(plans::ask(old))));
    }

    fn count_tokens(&self, client: u64, days: Vec<talk::Time>) {
        let to_me = self.to_me.clone();
        thread::spawn(move || {
            let used = tokens::used(&days);
            let _ = to_me.send(In::Ready(client, News::Tokens { days, used }));
        });
    }

    fn agent(&self, agent: Agent) -> AgentRow {
        let (_, bridge) = agent.begin(
            &agents::Begin::New(String::new()),
            &Default::default(),
            "",
            vec![],
        );
        AgentRow {
            agent: agent.id().into(),
            name: agent.name().into(),
            installed: programs::find(agent.id()).is_some(),
            can: bridge.can(),
            models: self.models[agent.id()].clone(),
        }
    }

    /// Brings a closed chat back; one that is open stays as it is.
    fn reopen(&mut self, id: &str) -> Result<()> {
        if !self.chats.contains_key(id)
            && let Some(kept) = self.journal.reopen::<Kept>(id)?
            && let Some(mut chat) = Chat::load(kept)
        {
            chat.reopened();
            self.chats.insert(id.to_owned(), chat);
        }
        Ok(())
    }

    /// The items of a chat are read when they are needed.
    fn fill(&mut self, id: &str) -> Result<()> {
        if let Some(chat) = self.chats.get_mut(id).filter(|c| !c.is_loaded()) {
            chat.fill(self.journal.items(id)?);
        }
        Ok(())
    }

    fn asked(&mut self, client: u64, request: Request) -> Result<Option<Refusal>> {
        if let Request::Hello { version } = request {
            if version != VERSION {
                return Ok(Some(Refusal::Version));
            }
            if let Some(client) = self.clients.get(client) {
                client.known = true;
            }
            for agent in Agent::ALL {
                self.clients.tell(client, &News::Agent(self.agent(agent)));
            }
            self.clients.tell(client, &self.known_plans());
            let rows = self.chats.values().map(Chat::row).collect();
            self.clients
                .tell(client, &News::Rows { rows, gone: vec![] });
            return Ok(None);
        }
        let id = match &request {
            Request::Leave => {
                self.leaves = true;
                return Ok(None);
            }
            Request::Commands { agent, folder } => {
                let Some(agent) = Agent::find(agent) else {
                    return Ok(Some(Refusal::NoAgent));
                };
                self.commands(client, agent, folder.clone());
                return Ok(None);
            }
            Request::Plans => {
                self.ask_plans(client);
                return Ok(None);
            }
            Request::Tokens { days } => {
                self.count_tokens(client, days.clone());
                return Ok(None);
            }
            Request::Find { folder, words } => {
                self.find(client, folder.clone(), words.clone());
                return Ok(None);
            }
            Request::New {
                chat,
                agent,
                folder,
                settings,
            } => {
                if self.chats.contains_key(chat) {
                    return Ok(Some(Refusal::Exists));
                }
                let Some(agent) = Agent::find(agent) else {
                    return Ok(Some(Refusal::NoAgent));
                };
                let new = Chat::new(chat.clone(), agent, folder.clone(), settings.clone());
                self.chats.insert(chat.clone(), new);
                chat
            }
            Request::Send { chat, .. }
            | Request::Unqueue { chat, .. }
            | Request::Reorder { chat, .. }
            | Request::Answer { chat, .. }
            | Request::Stop { chat, .. }
            | Request::StopJob { chat, .. }
            | Request::Set { chat, .. }
            | Request::Watch { chat }
            | Request::Unwatch { chat }
            | Request::Older { chat, .. }
            | Request::Seen { chat }
            | Request::Rename { chat, .. }
            | Request::Pin { chat, .. }
            | Request::Unread { chat }
            | Request::Reopen { chat }
            | Request::Close { chat } => chat,
            Request::Hello { .. } => unreachable!("answered above"),
        }
        .clone();
        if matches!(request, Request::Watch { .. }) {
            // What it is told whole must not come once more as a change.
            self.tell(&id);
        }
        if matches!(request, Request::Send { .. } | Request::Reopen { .. }) {
            self.reopen(&id)?;
        }
        self.fill(&id)?;
        let Some(chat) = self.chats.get_mut(&id) else {
            return Ok(Some(Refusal::NoChat));
        };
        match request {
            Request::Send { message, now, .. } => _ = chat.send(message, now),
            Request::Unqueue { message, .. } => _ = chat.talk().unqueue(&message),
            Request::Reorder { message, place, .. } => chat.talk().reorder(&message, place),
            Request::Answer { ask, answer, .. } => chat.answer(ask, answer),
            Request::Stop { turn, .. } => chat.stop(turn),
            Request::StopJob { job, .. } => chat.stop_job(job),
            Request::Set { settings, .. } => chat.set(settings),
            Request::Seen { .. } => chat.seen(),
            Request::Unread { .. } => chat.mark_unread(),
            Request::Rename { name, .. } => chat.rename(&name),
            Request::Pin { on, .. } => chat.pin(on),
            Request::Watch { .. } => {
                let talk = &chat.kept.talk;
                let items = talk.items();
                let start = begins(items);
                let news = News::Chat {
                    chat: id.clone(),
                    start,
                    items: items[start..].to_vec(),
                    head: Box::new(talk.head().clone()),
                };
                self.clients.tell(client, &news);
                chat.watchers.retain(|w| *w != client);
                chat.watchers.push(client);
                return Ok(None);
            }
            Request::Unwatch { .. } => {
                chat.watchers.retain(|w| *w != client);
                chat.rest();
                return Ok(None);
            }
            Request::Older { before, count, .. } => {
                let items = chat.kept.talk.items();
                let end = before.min(items.len());
                let start = end.saturating_sub(count);
                let news = News::Older {
                    chat: id,
                    start,
                    items: items[start..end].to_vec(),
                };
                self.clients.tell(client, &news);
                return Ok(None);
            }
            Request::Close { .. } => {
                let spoken = chat.close(&self.home);
                self.touched.insert(id.clone());
                self.save()?;
                self.chats.remove(&id);
                self.touched.remove(&id);
                match spoken {
                    true => self.journal.close(&id, now())?,
                    false => self.journal.remove(&id)?,
                }
                let news = News::Rows {
                    rows: vec![],
                    gone: vec![id],
                };
                self.clients.tell_all(&self.clients.everyone(), &news);
                return Ok(None);
            }
            _ => {}
        }
        self.save_now = true;
        self.touched.insert(id);
        Ok(None)
    }

    /// Tells the views, saves, and only then gives the agents their lines: a
    /// message is on the disk before the agent hears it.
    fn settle(&mut self) -> Result<()> {
        let now = Instant::now();
        let changed = self.touched.iter().filter_map(|id| self.chats.get(id));
        if changed.into_iter().any(Chat::is_unsaved) {
            self.unsaved.get_or_insert(now);
        }
        let late = self.unsaved.is_some_and(|t| now >= t + SAVE);
        if self.save_now || late {
            self.save()?;
        }
        for (client, news) in std::mem::take(&mut self.replies) {
            self.clients.tell(client, &news);
        }
        for id in self.touched.clone() {
            let Some(chat) = self.chats.get_mut(&id) else {
                continue;
            };
            if let Some((host, spec)) = chat.drive() {
                // Whoever comes after a crash has to know of the host.
                self.save()?;
                let tell = self.teller(&id, &host);
                link::start(&self.home, &host, spec, tell);
            }
        }
        if now >= self.told + FRAME {
            for id in std::mem::take(&mut self.touched) {
                self.tell(&id);
            }
            self.told = now;
        }
        Ok(())
    }

    /// Tells the views what happened to a chat.
    fn tell(&mut self, id: &str) {
        let Some(chat) = self.chats.get_mut(id) else {
            return;
        };
        let update = chat.update();
        if !update.is_empty() && !chat.watchers.is_empty() {
            let news = News::Update {
                chat: id.to_owned(),
                update: Box::new(update),
            };
            self.clients.tell_all(&chat.watchers, &news);
        }
        let row = chat.row();
        if chat.told.as_ref() != Some(&row) {
            chat.told = Some(row.clone());
            let news = News::Rows {
                rows: vec![row],
                gone: vec![],
            };
            self.clients.tell_all(&self.clients.everyone(), &news);
        }
        if chat.is_unsaved() {
            self.unsaved.get_or_insert_with(Instant::now);
        }
        chat.rest();
    }

    fn save(&mut self) -> Result<()> {
        for id in std::mem::take(&mut self.touched) {
            self.tell(&id);
            self.touched.insert(id);
        }
        let mut chats: Vec<&mut Chat> =
            self.chats.values_mut().filter(|c| c.is_unsaved()).collect();
        if !chats.is_empty() {
            self.journal
                .save(|to| chats.iter_mut().try_for_each(|c| c.save(to)))?;
            chats.iter_mut().for_each(|c| c.saved());
        }
        (self.unsaved, self.save_now) = (None, false);
        Ok(())
    }

    /// Does what is due by the clock, and says when to look again.
    fn clock(&mut self) -> Option<Instant> {
        let mut next = vec![];
        for (id, chat) in &mut self.chats {
            next.extend(chat.clock(self.limits.waits));
            if chat.look() {
                self.touched.insert(id.clone());
            }
            next.extend(chat.looks_at());
        }
        next.extend(self.unsaved.map(|t| t + SAVE));
        next.extend(self.files.rest());
        if !self.touched.is_empty() {
            next.push(self.told + FRAME);
        }
        if !self.clients.is_empty() || !self.chats.values().all(Chat::is_quiet) {
            self.alone = None;
        } else {
            let till = *self.alone.get_or_insert_with(Instant::now) + self.limits.alone;
            if till <= Instant::now() {
                self.chats.values_mut().for_each(Chat::let_go);
                self.leaves = true;
            }
            next.push(till);
        }
        next.into_iter().min()
    }

    /// What went between the app and an agent, for looking at what an update of
    /// the agent has changed. Only when it is asked for: it holds all that was said.
    fn log(&self, host: &str, word: &Word) {
        let (n, mark, line) = match word {
            Word::Line { n, out, line, .. } => (n, if *out { '>' } else { '<' }, &line[..]),
            Word::Gone { n, words, .. } => (n, 'x', words.as_bytes()),
            _ => return,
        };
        let folder = self.home.path().join("log");
        let _ = std::fs::create_dir_all(&folder);
        let file = File::options()
            .create(true)
            .append(true)
            .open(folder.join(host));
        if let Ok(mut file) = file {
            let mut whole = format!("{n} {mark} ").into_bytes();
            whole.extend_from_slice(line);
            whole.push(b'\n');
            let _ = file.write_all(&whole);
        }
    }
}

/// Where the last screens of a chat begin: with a message, not in the middle of
/// an answer to it.
fn begins(items: &[Item]) -> usize {
    let mut before = (0..items.len().saturating_sub(TAIL) + 1).rev();
    before
        .find(|&n| matches!(items.get(n).map(|i| &i.body), Some(Body::User(_))))
        .unwrap_or(0)
}

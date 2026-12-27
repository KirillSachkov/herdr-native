//! A Core report owns the state of a terminal. The engine can add an identity
//! and the matching conversation can provide a name and a place in the list.
use super::*;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TerminalAgent {
    pub probe: TerminalProbe,
    pub status: Status,
    pub title: String,
    pub changed: Time,
    pub unread: bool,
    /// Only a main terminal launched here to resume a specific conversation.
    pub lease: Option<String>,
}

/// Captured when a button or menu appears, checked again when invoked.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReturnConsole {
    pub key: String,
    pub agent: String,
    pub session: String,
}

impl ReturnConsole {
    pub fn from_row(row: &Row) -> Option<Self> {
        let session = row.session.as_ref()?;
        if session.is_empty() || row.status != Status::Idle || row.reading || row.chat.contains('/')
        {
            return None;
        }
        Some(Self {
            key: row.chat.clone(),
            agent: row.agent.clone(),
            session: session.clone(),
        })
    }
}

struct LivePage {
    agent: TerminalAgent,
    original: Row,
    past: Option<Past>,
    read: Time,
}

#[derive(Default)]
pub(super) struct Sessions {
    generation: u64,
    pages: BTreeMap<String, LivePage>,
    retry: Option<Task<()>>,
}

impl Model {
    pub(crate) fn console_past(&self, key: &str) -> Option<&Past> {
        self.sessions.pages.get(key)?.past.as_ref()
    }

    pub fn can_return(&self, choice: &ReturnConsole) -> bool {
        self.sessions.pages.contains_key(&choice.key)
            && self
                .desk
                .consoles
                .iter()
                .find(|r| r.chat == choice.key)
                .and_then(ReturnConsole::from_row)
                .as_ref()
                == Some(choice)
    }

    pub(crate) fn original_chat(&self, key: &str) -> Option<&Row> {
        let row = self.desk.consoles.iter().find(|r| r.chat == key)?;
        self.desk
            .rows()
            .iter()
            .find(|r| row.session.is_some() && r.session == row.session && r.agent == row.agent)
    }

    /// The caller has stopped exactly this CLI. A conversion is not an
    /// entry in the history of closed threads. Other split panes survive.
    pub fn take_return(
        &mut self,
        choice: &ReturnConsole,
    ) -> Option<impl FnOnce(&mut Model, &mut Context<Model>) + use<>> {
        if !self.can_return(choice) {
            return None;
        }
        let key = &choice.key;
        let chat = self.original_chat(key).map(|row| row.chat.clone());
        let mut past = self.sessions.pages.get_mut(key)?.past.take();
        if let Some(past) = past.as_mut()
            && let Some(name) = self.desk.kept.console_names.get(key)
        {
            past.title = name.clone();
        }
        self.forget_agent(key);
        Some(move |model: &mut Model, cx: &mut Context<Model>| {
            if let Some(chat) = chat {
                model.go(Page::Chat(chat), cx)
            } else if let Some(past) = past {
                model.open_past(past, cx)
            }
        })
    }

    /// Called once per changed group. A split with a shell beside an agent
    /// keeps showing the agent regardless of which half has the keyboard.
    pub fn console_agent(
        &mut self,
        key: &str,
        mut agent: Option<TerminalAgent>,
        cx: &mut Context<Self>,
    ) {
        let Some(row) = self.desk.consoles.iter().find(|r| r.chat == key) else {
            return;
        };
        if let Some(a) = agent.as_mut() {
            a.probe.key = key.to_owned();
        }
        let old = self.sessions.pages.get(key);
        if old.map(|p| &p.agent) == agent.as_ref() {
            return;
        }
        let row = row.clone();
        let same = old.zip(agent.as_ref()).is_some_and(|(p, a)| {
            let prev = &p.agent.probe;
            let next = &a.probe;
            prev.agent == next.agent
                && a.lease == p.agent.lease
                && prev.ids == next.ids
                && (a.lease.is_some() || (prev.pids == next.pids && prev.since == next.since))
        });
        let mut lookup = false;
        if same {
            let page = self.sessions.pages.get_mut(key).unwrap();
            let next = agent.unwrap();
            lookup = page.past.is_none()
                && (next.status != page.agent.status || next.probe != page.agent.probe);
            page.agent = next;
        } else {
            if old.is_some() {
                self.forget_agent(key);
                lookup = true;
            }
            if let Some(agent) = agent {
                let original = self
                    .desk
                    .consoles
                    .iter()
                    .find(|r| r.chat == key)
                    .unwrap()
                    .clone();
                self.sessions.pages.insert(
                    key.into(),
                    LivePage {
                        agent,
                        original,
                        past: None,
                        read: 0,
                    },
                );
                lookup = true;
            }
        }
        self.update_console(key);
        if lookup {
            self.find_consoles(true, cx);
        }
        if self.desk.consoles.iter().find(|r| r.chat == key) != Some(&row) {
            self.save(cx);
            cx.notify();
        }
    }

    pub(super) fn find_consoles(&mut self, retry: bool, cx: &mut Context<Self>) {
        self.sessions.generation += 1;
        let generation = self.sessions.generation;
        self.sessions.retry = None;
        let probes: Vec<_> = self
            .sessions
            .pages
            .values()
            .filter(|s| {
                !s.agent.probe.key.contains('/')
                    && !matches!(s.agent.probe.agent.as_str(), "" | "agent")
            })
            .map(|s| s.agent.probe.clone())
            .collect();
        if probes.is_empty() {
            return;
        }
        self.ask(Request::TerminalSessions { generation, probes });
        // A new conversation can be written after its foreground process
        // appeared. Share a single follow-up across all incomplete pages.
        if retry {
            self.sessions.retry = Some(cx.spawn(async move |model, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(5250))
                    .await;
                let _ = model.update(cx, |m, cx| {
                    if m.sessions.generation == generation
                        && m.sessions.pages.values().any(|p| p.past.is_none())
                    {
                        m.find_consoles(false, cx);
                    }
                });
            }));
        }
    }

    pub(super) fn console_matches(&mut self, generation: u64, sessions: Vec<(String, Past)>) {
        if self.sessions.generation != generation {
            return;
        }
        for (key, mut past) in sessions {
            let Some(page) = self.sessions.pages.get_mut(&key) else {
                continue;
            };
            if past.agent != page.agent.probe.agent || past.session.is_empty() {
                continue;
            }
            // A lease names exactly one chat. Never redirect it on a timing guess.
            if page.agent.lease.is_some() && !page.agent.probe.ids.contains(&past.session) {
                continue;
            }
            past.live = None;
            page.past = Some(past);
            self.update_console(&key);
        }
        if self.sessions.pages.values().all(|p| p.past.is_some()) {
            self.sessions.retry = None;
        }
    }

    pub(super) fn sync_consoles(&mut self) {
        for key in self.sessions.pages.keys().cloned().collect::<Vec<_>>() {
            self.update_console(&key);
        }
    }

    fn update_console(&mut self, key: &str) {
        let Some(page) = self.sessions.pages.get_mut(key) else {
            return;
        };
        let a = &page.agent;
        let past = page.past.as_ref();
        let session = past.map(|p| p.session.as_str()).or_else(|| {
            a.lease
                .as_ref()
                .and_then(|_| a.probe.ids.first().map(String::as_str))
        });
        let chat = self.desk.rows().iter().find(|r| {
            session.is_some() && session == r.session.as_deref() && a.probe.agent == r.agent
        });
        let opened = chat.map_or(page.original.opened, |r| r.opened);
        let pinned = chat.map_or(0, |r| r.pinned);
        let parent = chat.and_then(|r| r.parent.clone());
        let title = chat
            .and_then(|r| match &r.title {
                Title::Words(name) if !name.is_empty() => Some(name.clone()),
                _ => None,
            })
            .or_else(|| past.map(|s| s.title.clone()).filter(|s| !s.is_empty()))
            .unwrap_or_else(|| a.title.clone());
        let at = a
            .changed
            .max(chat.map_or(0, |r| r.updated))
            .max(page.original.opened);
        let news = a.unread || chat.is_some_and(|r| r.unread);
        let marked = chat.is_some_and(|r| self.marked.as_ref() == Some(&r.chat));
        if self.front && self.desk.page.terminal() == Some(key) && !marked {
            page.read = at;
        }
        let Some(row) = self.desk.consoles.iter_mut().find(|r| r.chat == key) else {
            return;
        };
        row.agent.clone_from(&a.probe.agent);
        row.session = session.map(str::to_owned);
        row.terminal.clone_from(&a.lease);
        row.title = if title.is_empty() {
            Title::None
        } else {
            Title::Words(title)
        };
        row.pinned = pinned;
        row.parent = parent;
        row.opened = opened;
        row.updated = at;
        row.status = a.status;
        row.unread = a.status == Status::Idle && news && (marked || page.read < at);
        if let Some(p) = past {
            if !p.project.is_empty() {
                row.project.clone_from(&p.project);
            }
            if p.branch.is_some() {
                row.branch.clone_from(&p.branch);
            }
        }
    }

    /// The chat is still kept by its owner. Only a terminal-only conversation
    /// needs a local undo entry. A plain shell never has a session to resume.
    pub(super) fn forget_agent(&mut self, key: &str) {
        let Some(page) = self.sessions.pages.remove(key) else {
            return;
        };
        if let Some(mut past) = page.past
            && !self
                .desk
                .rows()
                .iter()
                .any(|r| r.session.as_ref() == Some(&past.session) && r.agent == past.agent)
        {
            let id = if let Some(chat) = past.chat {
                chat
            } else {
                if let Some(name) = self.desk.kept.console_names.get(key) {
                    past.title = name.clone()
                }
                let id = format!("terminal:{}", new_id());
                self.desk.kept.past_terminals.insert(id.clone(), past);
                id
            };
            self.desk.remember_close(id);
        }
        if let Some(row) = self.desk.consoles.iter_mut().find(|r| r.chat == key) {
            let cwd = std::mem::take(&mut row.line);
            *row = page.original;
            row.line = cwd;
        }
    }

    pub(super) fn read_console(&mut self) {
        if self.front
            && let Some(key) = self.desk.page.terminal().map(str::to_owned)
        {
            self.update_console(&key);
        }
    }
}

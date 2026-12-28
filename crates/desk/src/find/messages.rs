//! The same search field and row controls as the palette. A result is a
//! preview only. Read one full prompt on demand into the original draft.
use super::*;
use crate::desk::Draft;
use crate::model::Happened;
use std::sync::atomic::{AtomicU64, Ordering};
use talk::recall::{Answer, Hit, Key, Query};
use talk::wire::Request;

static NEXT: AtomicU64 = AtomicU64::new(1);

#[derive(PartialEq)]
struct Destination {
    page: Page,
    folder: String,
    agent: String,
    opened: Time,
    session: Option<String>,
}

impl Destination {
    fn here(model: &Model) -> Option<Self> {
        let desk = &model.desk;
        if !matches!(desk.engine, Engine::Here)
            || model.snapshot().is_some()
            || model.edit().is_some()
        {
            return None;
        }
        let agent = desk
            .agent_here()
            .map_or_else(|| desk.kept.agent.clone(), |a| a.agent.clone());
        let (folder, opened, session) = match &desk.page {
            Page::New => (desk.kept.folder.clone(), 0, None),
            Page::Chat(chat) if model.can_append(chat) => {
                let row = desk.row(chat)?;
                (row.folder.clone(), row.opened, row.session.clone())
            }
            _ => return None,
        };
        Some(Self {
            page: desk.page.clone(),
            folder,
            agent,
            opened,
            session,
        })
    }
}

pub(super) fn available(model: &Model) -> bool {
    Destination::here(model).is_some()
}

pub(super) struct Messages {
    to: Destination,
    hits: Vec<Hit>,
    waiting: Option<Waiting>,
    pub(super) failed: bool,
    online: bool,
}

enum Waiting {
    Pause,
    Searching(u64),
    Inserting(u64),
}

impl Messages {
    pub(super) fn pending(&self) -> bool {
        self.waiting.is_some()
    }

    pub(super) fn rows(&self) -> Vec<Found> {
        self.hits
            .iter()
            .enumerate()
            .map(|(i, hit)| Found::Message(i, hit.key.clone()))
            .collect()
    }

    pub(super) fn line(
        &self,
        n: usize,
        now: Time,
        look: Look,
    ) -> (gpui::AnyElement, String, String, Option<Mark>) {
        let hit = &self.hits[n];
        let glyph = feed::icons::glyph(feed::icons::agent_mark(&hit.agent), 14., look.dim, look);
        let about = [
            ago(hit.key.at, now),
            name(&hit.folder).to_owned(),
            hit.title.clone(),
        ];
        let about = about
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        (glyph, hit.preview.clone(), about, None)
    }

    fn cancel(&mut self, model: &Model) {
        if let Some(Waiting::Searching(ticket) | Waiting::Inserting(ticket)) = self.waiting.take() {
            model.ask(Request::Recall {
                ticket,
                query: Query::Cancel,
            });
        }
    }

    fn ask(&mut self, model: &Model, query: Query) {
        let ticket = NEXT.fetch_add(1, Ordering::Relaxed);
        self.waiting = Some(if matches!(query, Query::Read(_)) {
            Waiting::Inserting(ticket)
        } else {
            Waiting::Searching(ticket)
        });
        model.ask(Request::Recall { ticket, query });
    }
}

pub(super) fn open(model: &Entity<Model>, window: &mut Window, cx: &mut App) {
    let Some(to) = Destination::here(model.read(cx)) else {
        return;
    };
    let messages = Messages {
        to,
        hits: Vec::new(),
        waiting: None,
        failed: false,
        online: true,
    };
    let of = model.clone();
    over::open(
        model,
        "recall",
        Place::Top(TOP),
        window,
        cx,
        move |window, cx| {
            cx.subscribe_in(&of, window, |find: &mut Find, _, event, window, cx| {
                if let Happened::Recall(ticket, answer) = event {
                    find.receive(*ticket, answer, window, cx);
                }
            })
            .detach();
            cx.observe(&of, |find, model, cx| {
                let Source::Messages(state) = &mut find.source else {
                    return;
                };
                let online = matches!(model.read(cx).desk.engine, Engine::Here);
                if online != state.online {
                    state.online = online;
                    // A new connection can serve the same search. Never retry
                    // the insertion that the previous connection lost.
                    find.ask_messages(cx);
                    cx.notify();
                }
            })
            .detach();
            cx.on_release(|find, cx| {
                if let Source::Messages(state) = &mut find.source {
                    state.cancel(find.model.read(cx));
                }
            })
            .detach();
            Find::new(of, Source::Messages(Box::new(messages)), window, cx)
        },
    );
}

impl Find {
    pub(super) fn ask_messages(&mut self, cx: &mut Context<Self>) {
        self.search = None;
        let words = self.words(cx);
        let Source::Messages(state) = &mut self.source else {
            return;
        };
        state.hits.clear();
        state.failed = false;
        if !state.online {
            state.waiting = None;
            return;
        }
        state.cancel(self.model.read(cx));
        if words.is_empty() {
            state.ask(self.model.read(cx), Query::Search(words));
            return;
        }
        state.waiting = Some(Waiting::Pause);
        self.search = Some(cx.spawn(async move |view, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(220))
                .await;
            let _ = view.update(cx, |v, cx| {
                if let Source::Messages(state) = &mut v.source
                    && matches!(state.waiting, Some(Waiting::Pause))
                {
                    state.ask(v.model.read(cx), Query::Search(words));
                }
            });
        }));
    }

    pub(super) fn insert(&mut self, key: Key, cx: &mut Context<Self>) {
        let Source::Messages(state) = &mut self.source else {
            return;
        };
        if state.pending() {
            return;
        }
        let model = self.model.read(cx);
        if Destination::here(model).as_ref() == Some(&state.to) {
            state.failed = false;
            state.ask(model, Query::Read(key));
        } else {
            state.failed = true;
        }
        cx.notify();
    }

    fn receive(
        &mut self,
        ticket: u64,
        answer: &Answer,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Source::Messages(state) = &mut self.source else {
            return;
        };
        let inserting = match &state.waiting {
            Some(Waiting::Searching(id)) if ticket == *id => false,
            Some(Waiting::Inserting(id)) if ticket == *id => true,
            _ => return,
        };
        state.waiting = None;
        let model = self.model.read(cx);
        if !model
            .over
            .as_ref()
            .is_some_and(|o| o.contains(cx.entity_id()))
        {
            return;
        }
        match answer {
            Answer::Hits(hits) if !inserting => state.hits.clone_from(hits),
            Answer::Text(text)
                if inserting
                    && !text.trim().is_empty()
                    && Destination::here(model).as_ref() == Some(&state.to) =>
            {
                over::close(&self.model, window, cx);
                self.model.update(cx, |_, cx| {
                    cx.emit(Happened::Append(Draft {
                        text: text.clone(),
                        files: Vec::new(),
                    }));
                });
            }
            _ => state.failed = true,
        }
        cx.notify();
    }
}

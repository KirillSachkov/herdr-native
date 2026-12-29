//! While the first sends await receipts, their row may exist only in
//! this window. Keep their order and recipients, never their calls.
use super::*;
use crate::shell::popout::DraftOwner;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct FirstDrafts {
    folder: String,
    agent: String,
    confirmed: bool,
    /// Once the first real row arrives, this owner survives Reopen and
    /// restart. Never infer it from a later row bearing the same name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    owner: Option<DraftOwner>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    provisional: Option<Time>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    closed: bool,
    #[serde(skip)]
    origin: Origin,
    sent: Vec<Submission>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Origin {
    #[default]
    Restored,
    New(u64),
    Retry,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Submission {
    agent: String,
    draft: Draft,
    /// On restart every missing receipt is uncertain. Only a deliberate
    /// edit and send in the new window can issue another request.
    #[serde(skip)]
    ticket: Option<u64>,
}

impl FirstDrafts {
    pub(crate) fn restored(folder: &str, agent: &str) -> Self {
        Self {
            folder: folder.into(),
            agent: agent.into(),
            confirmed: false,
            owner: None,
            provisional: None,
            closed: false,
            origin: Origin::Restored,
            sent: Vec::new(),
        }
    }

    /// The main profile can outlive a separate window. A replacement
    /// client must not wait for, or accept, the old client's tickets.
    pub(crate) fn snapshot(&self) -> Self {
        let mut saved = self.clone();
        saved.origin = Origin::Restored;
        for entry in &mut saved.sent {
            entry.ticket = None;
        }
        saved
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.sent.is_empty()
    }

    pub(crate) fn has(&self, owner: &DraftOwner, agent: &str) -> bool {
        self.owner.as_ref().is_some_and(|o| o.same_thread(owner))
            && self.sent.iter().any(|entry| entry.agent == agent)
    }

    pub(crate) fn take(&mut self, agent: &str) -> Draft {
        let mut draft = Draft::default();
        for entry in self.sent.extract_if(.., |entry| entry.agent == agent) {
            draft.append(entry.draft);
        }
        draft
    }

    /// An acknowledgement predating this connection cannot tell us
    /// whether a restarted engine kept an empty chat.
    pub(crate) fn reconnect(&mut self) {
        self.confirmed = false;
    }

    pub(crate) fn closed(&mut self) {
        self.closed = true;
    }

    fn matches(&self, row: &Row, provisional: bool) -> bool {
        self.owner.as_ref().map_or_else(
            || {
                provisional
                    && self.folder == row.folder
                    && self.provisional == Some(row.first_opened())
            },
            |owner| owner.owns(row),
        )
    }

    fn recipient(&self, desk: &Desk, chat: &str) -> String {
        desk.kept
            .next
            .get(chat)
            .map(|next| &next.agent)
            .or_else(|| desk.row(chat).map(|row| &row.agent))
            .unwrap_or(&self.agent)
            .clone()
    }
}

impl crate::desk::Kept {
    /// A locally created row can have a different timestamp from the
    /// engine's. Bind it once, while this client still owns the creation.
    pub(crate) fn observe_first(&mut self, row: &Row, provisional: bool) -> bool {
        let chat = &row.chat;
        let mut changed = false;
        let group = self.first_drafts.get_mut(chat);
        if let Some(group) = group
            && group.owner.is_none()
            && group.folder == row.folder
            && !group.closed
            && (provisional && matches!(group.origin, Origin::New(_))
                || group.provisional == Some(row.first_opened()))
        {
            group.owner = Some(DraftOwner::new(row, None));
            group.provisional = None;
            changed = true;
        }
        let owner = self
            .first_drafts
            .get(chat)
            .and_then(|g| g.owner.clone())
            .or_else(|| self.draft_owners.get(chat).cloned());
        changed |= self.identify_first(chat, owner);
        changed
    }
}

impl Model {
    /// Move the draft into the ordered group or leave it with its own call.
    pub(super) fn first_draft(
        &mut self,
        chat: &str,
        create: Option<u64>,
        ticket: u64,
        draft: Draft,
    ) -> Option<Draft> {
        let Some(row) = self.desk.row(chat) else {
            return Some(draft);
        };
        if let Some(group) = self.desk.kept.first_drafts.get(chat) {
            if !group.matches(row, self.desk.provisional(chat)) {
                return Some(draft);
            }
        } else {
            // Pressing Enter again after a refusal doesn't issue another
            // New. The original empty row can still disappear on restart.
            let origin = match create {
                Some(id) => Origin::New(id),
                None if row.turn == 0
                    && row.session.is_none()
                    && row.parent.is_none()
                    && row.terminal.is_none()
                    && !row.copy
                    && !row.reading =>
                {
                    Origin::Retry
                }
                None => return Some(draft),
            };
            let group = FirstDrafts {
                origin,
                confirmed: origin == Origin::Retry,
                owner: (origin == Origin::Retry).then(|| DraftOwner::new(row, None)),
                provisional: create.map(|_| row.first_opened()),
                ..FirstDrafts::restored(&row.folder, &row.agent)
            };
            self.desk.kept.first_drafts.insert(chat.into(), group);
        }
        // A creation receipt can arrive between two sends. Keep them
        // together until all the outstanding messages have a result.
        let agent = self.desk.kept.first_drafts[chat].recipient(&self.desk, chat);
        let group = self.desk.kept.first_drafts.get_mut(chat).unwrap();
        group.sent.push(Submission {
            ticket: Some(ticket),
            agent,
            draft,
        });
        None
    }

    pub(super) fn creation_received(&mut self, ticket: u64, cx: &mut Context<Self>) {
        if let Some(group) = self
            .desk
            .kept
            .first_drafts
            .values_mut()
            .find(|g| g.origin == Origin::New(ticket))
        {
            group.confirmed = true;
            self.save(cx);
        }
    }

    pub(super) fn first_receipt(
        &mut self,
        chat: &str,
        ticket: u64,
        sent: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(group) = self.desk.kept.first_drafts.get_mut(chat) else {
            return;
        };
        let Some(at) = group
            .sent
            .iter()
            .position(|entry| entry.ticket == Some(ticket))
        else {
            return;
        };
        if sent {
            group.confirmed = true;
            group.sent.remove(at);
            self.save(cx);
        } else {
            group.sent[at].ticket = None;
        }
    }

    pub(super) fn reconcile_first_drafts(&mut self, cx: &mut Context<Self>) {
        let ready = self.desk.has_list();
        let mut changed = false;
        for (chat, mut group) in std::mem::take(&mut self.desk.kept.first_drafts) {
            if group.origin == Origin::Restored && !ready {
                self.desk.kept.first_drafts.insert(chat, group);
                continue;
            }
            let row = self.desk.row(&chat);
            let provisional = self.desk.provisional(&chat);
            let same = row.is_none_or(|r| group.matches(r, provisional));
            if ready && !group.confirmed && row.is_some() && same && !provisional {
                group.confirmed = true;
                changed = true;
            }
            if group.sent.iter().any(|entry| entry.ticket.is_some()) {
                // A late refusal can still precede one already returned. A
                // positive receipt removes just that entry from the group.
                self.desk.kept.first_drafts.insert(chat, group);
                continue;
            }
            let agent = group.recipient(&self.desk, &chat);
            // Group by destination in submission order, even when the
            // current field already belongs to a different recipient.
            let available = same && !(group.closed && row.is_none());
            let uncertain = group.origin == Origin::Restored && !group.sent.is_empty();
            // A positive receipt may precede the first real row. Until
            // that row arrives the provisional timestamp is not an owner.
            let waiting = if group.confirmed {
                provisional && !group.closed
            } else {
                !ready || matches!(group.origin, Origin::New(id) if self.asked.contains_key(&id))
            };
            changed |= !group.sent.is_empty() || !waiting || !available;
            let mut replies = BTreeMap::<String, Draft>::new();
            for entry in group.sent.drain(..) {
                replies.entry(entry.agent).or_default().append(entry.draft);
            }
            for (recipient, draft) in replies {
                let here = recipient == agent && available;
                let owner = group.owner.clone().map(|o| o.for_agent(&recipient));
                let mut saved = Parked::first(
                    if available || owner.is_some() {
                        chat.clone()
                    } else {
                        String::new()
                    },
                    group.folder.clone(),
                    recipient,
                    draft,
                );
                saved.owner = owner;
                if here {
                    self.desk
                        .kept
                        .first_for
                        .insert(chat.clone(), saved.recipient());
                    self.desk.put_back(Some(&chat), saved.draft);
                    if self.desk.page.chat() == Some(&chat) && self.edit().is_none() {
                        cx.emit(Happened::Rewrite);
                    }
                } else {
                    // A missing creation will give its own instructions
                    // after the parked draft moves to the new thread page.
                    if group.confirmed || waiting || saved.chat.is_empty() {
                        self.first_draft_notice(&saved.chat, cx);
                    }
                    self.desk.kept.parked.push(saved);
                }
            }
            if waiting && available {
                self.desk.kept.first_drafts.insert(chat, group);
                continue;
            }
            if !group.confirmed && available {
                self.missing_creation(&chat, group.folder, agent, cx);
            }
            if uncertain {
                self.say(tr::ACTION_NOT_CONFIRMED.get().into(), cx);
            }
        }
        if changed {
            self.save(cx);
        }
    }

    fn missing_creation(
        &mut self,
        chat: &str,
        folder: String,
        agent: String,
        cx: &mut Context<Self>,
    ) {
        // A prepared agent can answer Watch without ever having a row.
        // Only a deliberate retry should create the missing conversation.
        self.positions.forget(chat);
        self.open.retain(|o| o.chat != chat);
        self.coming.retain(|c| c != chat);
        self.unwatch(chat.into());
        if self.desk.page.chat() == Some(chat) {
            let issue = self.field_issue.take();
            self.go(Page::New, cx);
            self.field_issue = issue;
        }
        self.return_first_draft(chat, folder, agent, cx);
        self.field_errors.remove(chat);
        self.desk.take_out(chat);
    }
}

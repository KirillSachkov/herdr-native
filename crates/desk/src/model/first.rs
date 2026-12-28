//! Until creation is acknowledged, several sends can belong to a row
//! that exists only in this window. Keep their order, never their calls.
use super::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct FirstDrafts {
    folder: String,
    agent: String,
    confirmed: bool,
    #[serde(skip)]
    create: Option<u64>,
    sent: Vec<Submission>,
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

impl Model {
    /// Move the draft into the ordered group or leave it with its own call.
    pub(super) fn first_draft(
        &mut self,
        chat: &str,
        create: Option<u64>,
        ticket: u64,
        draft: Draft,
    ) -> Option<Draft> {
        if let Some(new) = create {
            let row = self.desk.row(chat).expect("just created");
            let group = FirstDrafts {
                folder: row.folder.clone(),
                agent: row.agent.clone(),
                confirmed: false,
                create: Some(new),
                sent: Vec::new(),
            };
            self.desk.kept.first_drafts.insert(chat.into(), group);
        }
        let kept = &mut self.desk.kept;
        let Some(group) = kept.first_drafts.get_mut(chat).filter(|g| !g.confirmed) else {
            return Some(draft);
        };
        let agent = kept
            .next
            .get(chat)
            .map_or(&group.agent, |next| &next.agent)
            .clone();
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
            .find(|g| g.create == Some(ticket))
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
        for (chat, mut group) in std::mem::take(&mut self.desk.kept.first_drafts) {
            if group.create.is_none() && !ready {
                self.desk.kept.first_drafts.insert(chat, group);
                continue;
            }
            if !group.confirmed && self.desk.row(&chat).is_some() && !self.desk.provisional(&chat) {
                group.confirmed = true;
                self.save(cx);
            }
            if group.sent.iter().any(|entry| entry.ticket.is_some()) {
                // A late refusal can still precede one already returned. A
                // positive receipt removes just that entry from the group.
                self.desk.kept.first_drafts.insert(chat, group);
                continue;
            }
            let row = self.desk.row(&chat);
            let agent = self
                .desk
                .kept
                .next
                .get(&chat)
                .map(|a| &a.agent)
                .or_else(|| row.map(|r| &r.agent))
                .unwrap_or(&group.agent)
                .clone();
            // Group by destination in submission order, even when the
            // current field already belongs to a different recipient.
            let same_folder = row.is_none_or(|row| row.folder == group.folder);
            let mut replies = BTreeMap::<String, Draft>::new();
            for entry in group.sent.drain(..) {
                replies.entry(entry.agent).or_default().append(entry.draft);
            }
            for (recipient, draft) in replies {
                if recipient == agent && same_folder {
                    self.desk.put_back(Some(&chat), draft);
                    if self.desk.page.chat() == Some(&chat) && self.edit().is_none() {
                        cx.emit(Happened::Rewrite);
                    }
                } else {
                    self.desk.kept.parked.push(Parked::new(
                        if same_folder {
                            chat.clone()
                        } else {
                            String::new()
                        },
                        group.folder.clone(),
                        recipient,
                        draft,
                    ));
                    self.say(tr::FIRST_DRAFT_SAVED_APART.get().into(), cx);
                }
                self.save(cx);
            }
            if !group.confirmed
                && (!ready || group.create.is_some_and(|id| self.asked.contains_key(&id)))
            {
                self.desk.kept.first_drafts.insert(chat, group);
                continue;
            }
            if !group.confirmed {
                self.missing_creation(&chat, group.folder, agent, cx);
            }
            if group.create.is_none() {
                self.say(tr::ACTION_NOT_CONFIRMED.get().into(), cx);
            }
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

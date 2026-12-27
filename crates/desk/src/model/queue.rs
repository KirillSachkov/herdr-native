//! A click is a request to edit. Only the engine knows whether a different
//! window or the agent has already taken this message.
use super::*;
use talk::wire::NextAgent;

impl Model {
    pub fn unqueue(&mut self, message: &Message, edit: bool, cx: &mut Context<Self>) {
        if self.wait_for_engine(cx) {
            return;
        }
        let Some(row) = self.desk.open() else {
            return;
        };
        let chat = row.chat.clone();
        if self
            .asked
            .values()
            .any(|a| matches!(a, Asked::Unqueue(c, ..) if c == &chat))
        {
            return;
        }
        if !edit {
            self.ask(Request::Unqueue {
                chat,
                message: message.id.clone(),
            });
            return;
        }
        if kit::Letter::parse(&message.text).is_some() {
            return;
        }
        let next = row
            .recipients
            .get(&message.id)
            .cloned()
            .unwrap_or_else(|| NextAgent {
                agent: row.agent.clone(),
                settings: row.settings.clone(),
            });
        if self.desk.kept.recovered.contains_key(&chat) || self.draft_conflicts(&chat, &next) {
            self.say(tr::QUEUE_EDIT_COLLISION.get().into(), cx);
            return;
        }
        let id = (self.ask)(Request::EditQueue {
            chat: chat.clone(),
            message: message.id.clone(),
            agent: next.agent.clone(),
            ticket: new_id(),
        });
        let draft = Draft {
            text: kit::Letter::visible(&message.text).to_owned(),
            files: message.files.clone(),
        };
        self.asked
            .insert(id, Asked::Unqueue(chat, Box::new(next), draft));
    }

    fn draft_conflicts(&self, chat: &str, target: &NextAgent) -> bool {
        let saved = &self.desk.kept;
        let agent = saved
            .next
            .get(chat)
            .map(|a| &a.agent)
            .or_else(|| self.desk.row(chat).map(|r| &r.agent));
        agent != Some(&target.agent)
            && saved
                .drafts
                .iter()
                .any(|(id, d)| id == chat && !d.is_empty())
    }

    pub(super) fn queue_taken(
        &mut self,
        chat: String,
        mut next: NextAgent,
        draft: Draft,
        cx: &mut Context<Self>,
    ) {
        // A delayed reply must never mix text or files for two providers.
        if self.draft_conflicts(&chat, &next) {
            self.desk.kept.recovered.insert(chat, (next, draft));
        } else {
            let current = self.desk.row(&chat);
            if current.is_some_and(|row| row.agent == next.agent) {
                self.desk.kept.next.remove(&chat);
            } else {
                if let Some(row) = current {
                    next.settings.access = Some(row.settings.allows().min(next.settings.allows()));
                }
                self.desk.kept.next.insert(chat.clone(), next);
            }
            self.desk.put_back(Some(&chat), draft);
            if self.desk.page.chat() == Some(&chat) && self.edit().is_none() {
                self.new_target(cx);
                cx.emit(Happened::Rewrite);
            }
        }
        self.save(cx);
        cx.notify();
    }

    pub(crate) fn recover_queue_edit(&mut self, edit: bool, cx: &mut Context<Self>) {
        let Some(chat) = self.desk.page.chat().map(str::to_owned) else {
            return;
        };
        let Some((next, draft)) = self.desk.kept.recovered.remove(&chat) else {
            return;
        };
        if edit {
            if self.draft_conflicts(&chat, &next) {
                self.say(tr::QUEUE_EDIT_COLLISION.get().into(), cx);
            }
            self.queue_taken(chat, next, draft, cx);
        } else {
            self.save(cx);
            cx.notify();
        }
    }
}

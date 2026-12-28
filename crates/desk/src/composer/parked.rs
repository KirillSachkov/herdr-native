//! An explicit swap keeps both drafts. A different chat, project or
//! recipient must never inherit the parked files.
use super::*;
use chips::Chip;
use serde::{Deserialize, Serialize};
use std::ops::Range;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Parked {
    pub(crate) chat: String,
    folder: String,
    agent: String,
    pub(crate) draft: Draft,
    chips: Vec<Chip>,
    selection: Range<usize>,
    reversed: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Recipient {
    folder: String,
    agent: String,
}

impl Parked {
    pub(crate) fn new(chat: String, folder: String, agent: String, draft: Draft) -> Self {
        let end = draft.text.len();
        Self {
            chat,
            folder,
            agent,
            draft,
            selection: end..end,
            ..Default::default()
        }
    }

    pub(crate) fn recipient(&self) -> Recipient {
        Recipient {
            folder: self.folder.clone(),
            agent: self.agent.clone(),
        }
    }
}

impl crate::desk::Desk {
    pub(crate) fn same_recipient(&self, chat: &str, to: &Recipient) -> bool {
        self.row(chat).is_some_and(|r| {
            let agent = self
                .kept
                .next
                .get(chat)
                .map_or(&r.agent, |next| &next.agent);
            r.folder == to.folder && *agent == to.agent
        })
    }
}

impl crate::desk::Kept {
    pub(crate) fn park_answer(&mut self, chat: String, to: Recipient) {
        let Some(at) = self.drafts.iter().position(|(id, _)| id == &chat) else {
            return;
        };
        let (_, draft) = self.drafts.remove(at);
        let chips = self.chips.remove(&chat).unwrap_or_default();
        let mut saved = Parked::new(chat, to.folder, to.agent, draft);
        saved.chips = chips;
        self.parked.push(saved);
    }
}

impl Model {
    /// A failed creation has no permanent thread. The empty key is shared
    /// by every new project, including one the user has just switched to.
    pub(crate) fn return_first_draft(
        &mut self,
        chat: &str,
        folder: String,
        agent: String,
        cx: &mut Context<Self>,
    ) {
        let kept = &mut self.desk.kept;
        kept.next.remove(chat);
        for saved in kept.parked.iter_mut().filter(|p| p.chat == chat) {
            saved.chat.clear();
        }
        let Some(at) = self.desk.kept.drafts.iter().position(|(id, _)| id == chat) else {
            return;
        };
        let draft = self.desk.kept.drafts.remove(at).1;
        let chips = self.desk.kept.chips.remove(chat);
        if self.desk.kept.folder == folder
            && self.desk.new_agent().is_some_and(|a| a.agent == agent)
            && self.desk.draft_for("").is_none()
        {
            self.desk.put_back(None, draft);
            if let Some(chips) = chips {
                self.desk.kept.chips.insert(String::new(), chips);
            }
            if self.desk.page == Page::New {
                cx.emit(Happened::Rewrite);
            }
        } else {
            let mut parked = Parked::new(String::new(), folder, agent, draft);
            parked.chips = chips.unwrap_or_default();
            self.desk.kept.parked.push(parked);
            self.warn(
                tr::DRAFT.get(),
                tr::FIRST_DRAFT_SAVED_APART.get().into(),
                cx,
            );
        }
    }

    /// Only free text travels with a refused answer. The choices and files
    /// belong to the live card, and a replacement must never receive them.
    pub(crate) fn answer_draft(&self, draft: Draft) -> Option<Box<Parked>> {
        if draft.is_empty() {
            return None;
        }
        let (chat, folder, agent) = self.recipient();
        Some(Box::new(Parked::new(
            chat.into(),
            folder.into(),
            agent.into(),
            draft,
        )))
    }

    fn recipient(&self) -> (&str, &str, &str) {
        let desk = &self.desk;
        let agent = desk
            .next_agent()
            .map(|a| a.agent.as_str())
            .or_else(|| desk.open().map(|r| r.agent.as_str()))
            .or_else(|| desk.agent_here().map(|a| a.agent.as_str()))
            .unwrap_or(&desk.kept.agent);
        let folder = desk
            .open()
            .map_or(desk.kept.folder.as_str(), |r| r.folder.as_str());
        (desk.page.chat().unwrap_or_default(), folder, agent)
    }

    fn parked(&self) -> Option<usize> {
        let (chat, folder, agent) = self.recipient();
        self.desk
            .kept
            .parked
            .iter()
            .position(|p| p.chat == chat && p.folder == folder && p.agent == agent)
    }

    pub(crate) fn park_label(&self) -> Option<tr::Text> {
        if !self.can_insert() {
            return None;
        }
        let chat = self.desk.page.chat().unwrap_or_default();
        let full = self
            .desk
            .kept
            .drafts
            .iter()
            .any(|(id, draft)| id == chat && !draft.is_empty());
        match (self.parked().is_some(), full) {
            (false, false) => None,
            (false, true) => Some(tr::PARK_DRAFT),
            (true, false) => Some(tr::TAKE_DRAFT),
            (true, true) => Some(tr::SWAP_DRAFT),
        }
    }

    fn exchange(&mut self, current: Option<Parked>, cx: &mut Context<Self>) -> Parked {
        let parked = self
            .parked()
            .map(|index| self.desk.kept.parked.remove(index));
        if let Some(current) = current {
            self.desk.kept.parked.push(current);
        }
        let mut next = parked.unwrap_or_default();
        let key = self.desk.page.chat().unwrap_or_default();
        self.desk.kept.answer_for.remove(key);
        if next.chips.is_empty() {
            self.desk.kept.chips.remove(key);
        } else {
            self.desk
                .kept
                .chips
                .insert(key.into(), std::mem::take(&mut next.chips));
        }
        self.save(cx);
        cx.notify();
        next
    }
}

impl Composer {
    pub(crate) fn park(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let model = self.model.read(cx);
        if model.park_label().is_none() || self.locating.is_some() {
            return;
        }
        let draft = self.draft(cx);
        let current = (!draft.text.is_empty() || !draft.files.is_empty()).then(|| {
            let (chat, folder, agent) = model.recipient();
            let field = self.field.read(cx);
            Parked {
                chat: chat.into(),
                folder: folder.into(),
                agent: agent.into(),
                draft,
                chips: self.saved_chips(cx),
                selection: field.selected_range(),
                reversed: field.is_selection_reversed(),
            }
        });
        let saved = self.model.update(cx, |m, cx| m.exchange(current, cx));
        let valid = saved.draft.text.get(saved.selection.clone()).is_some();
        self.put(saved.draft, window, cx);
        if valid {
            self.field.update(cx, |field, cx| {
                field.set_selected_range_with_direction(saved.selection, saved.reversed, cx);
            });
        }
        self.focus(window, cx);
    }

    pub(super) fn park_control(&self, look: Look, cx: &mut Context<Self>) -> Option<AnyElement> {
        let model = self.model.read(cx);
        let label = model.park_label()?;
        let to = model.draft_target()?;
        let mark = if model.parked().is_some() {
            "undo-2"
        } else {
            "layers"
        };
        Some(
            button("park-draft".into(), mark, label.get(), look)
                .debug_selector(|| "park-draft".into())
                .size(px(28.))
                .on_click(cx.listener(move |composer, _, window, cx| {
                    if composer.model.read(cx).draft_target().as_ref() == Some(&to) {
                        composer.park(window, cx);
                    }
                }))
                .into_any_element(),
        )
    }
}

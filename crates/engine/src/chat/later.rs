//! Transfer a scheduled draft to the ordinary durable queue exactly once.
//! Nothing here reads a file or starts a process on the engine thread.
use super::*;
use talk::dispatch::{Destination, Later, Paused, When};

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct Appointment {
    draft: Later,
    /// Compare the profile across relaunches without journalling a program,
    /// its arguments or any environment variable.
    profile: [u8; 32],
    // Older drafts that lack identity information cannot authorize a file.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    stamps: Vec<attachments::Stamp>,
}

impl Chat {
    pub fn later(&self) -> Option<&Later> {
        self.kept.appointment.as_ref().map(|p| &p.draft)
    }

    pub(super) fn destination(&self, to: &Destination) -> Result<(), Refusal> {
        if self.kept.terminal.is_some() {
            return Err(Refusal::InTerminal);
        }
        if self.live.is_some() {
            return Err(Refusal::InUse);
        }
        // A prepared agent can have received the id of a fresh local
        // session before the first prompt leaves the new-thread screen.
        let first = to.session.is_none()
            && self.kept.talk.turns() == 0
            && !self.kept.found
            && self.kept.start.is_none()
            && !self.kept.changes.any()
            && self.kept.clear_ticket.is_none()
            && !self.kept.talk.heard();
        if to.agent != self.kept.agent
            || to.settings != self.kept.settings
            || to.folder != self.kept.folder
            || !first && to.session != self.kept.talk.session
            || self.kept.changes.original().is_some()
            || !self.kept.changes.waiting.is_empty()
        {
            return Err(Refusal::Over);
        }
        if self.kept.redo.is_some()
            || self.ending.is_some()
            || self.kept.family.starting
            || self.kept.family.retry.is_some()
            || self.kept.reads
            || self.stop.is_some()
            || self.kept.changes.urgent.is_some()
        {
            return Err(Refusal::PendingWork);
        }
        Ok(())
    }

    fn already(&self, id: &str) -> bool {
        let talk = &self.kept.talk;
        talk.head().queue.iter().any(|m| m.id == id)
            || talk.item(id).is_some()
            || talk.compacting_request(id)
            || self.kept.changes.taken(id)
    }

    pub fn schedule(
        &mut self,
        message: Message,
        to: Destination,
        when: When,
        wall: Time,
        stamps: Vec<attachments::Stamp>,
    ) -> Result<(), Refusal> {
        if let Some(previous) = self.later() {
            if previous.message == message && previous.to == to {
                return Ok(());
            }
            return Err(Refusal::PendingWork);
        }
        if self.already(&message.id) {
            return Ok(());
        }
        self.destination(&to)?;
        let head = self.kept.talk.head();
        if self.is_bare_copy()
            || !head.asks.is_empty()
            || head.hold.is_some()
            || self.kept.talk.queue_paused()
        {
            return Err(Refusal::PendingWork);
        }
        if message.now || !dispatch::plain(&message) || crate::wsl::message(&message).is_err() {
            return Err(Refusal::Unknown);
        }
        let at = when.deadline(wall).ok_or(Refusal::Over)?;
        let profile = programs::profile_key(&to.agent).ok_or(Refusal::NoAgent)?;
        let paused = (stamps.len() != message.files.len()).then_some(Paused::Changed);
        self.kept.appointment = Some(Box::new(Appointment {
            draft: Later {
                message,
                to,
                at,
                undo: matches!(when, When::Undo(_)),
                paused,
            },
            profile,
            stamps,
        }));
        self.restored_empty = false;
        self.talk().refresh();
        Ok(())
    }

    pub fn pause_later(&mut self, why: Paused) {
        if let Some(p) = &mut self.kept.appointment
            && p.draft.paused.is_none()
        {
            p.draft.paused = Some(why);
            self.talk().refresh();
        }
    }

    pub(super) fn take_later(&mut self) {
        self.kept.appointment = None;
        self.talk().refresh();
    }

    pub fn knows_attachments(&self) -> bool {
        self.kept
            .appointment
            .as_ref()
            .is_some_and(|p| p.stamps.len() == p.draft.message.files.len())
    }

    /// Keep a file-backed prompt in the tray while a previous turn or
    /// queue entry runs. Verify its files when they can actually be given.
    pub fn waiting_to_check_files(&self) -> bool {
        let talk = &self.kept.talk;
        let head = talk.head();
        self.later().is_some_and(|p| !p.message.files.is_empty())
            && (talk.busy() || !head.queue.is_empty())
            && head.asks.is_empty()
            && head.hold.is_none()
            && !talk.queue_paused()
            && self.stop.is_none()
    }

    fn ready_later(&self) -> Result<(), Paused> {
        if !self.knows_attachments() {
            return Err(Paused::Changed);
        }
        let p = self.kept.appointment.as_ref().ok_or(Paused::Changed)?;
        self.destination(&p.draft.to).map_err(|why| match why {
            Refusal::Over => Paused::Changed,
            _ => Paused::Interrupted,
        })?;
        if programs::profile_key(&p.draft.to.agent) != Some(p.profile) {
            return Err(Paused::Changed);
        }
        let talk = &self.kept.talk;
        let head = talk.head();
        if !self.visible()
            || !head.asks.is_empty()
            || head.hold.is_some()
            || !self.answers.is_empty()
            || talk.queue_paused()
            || talk.paused_report().is_some()
            || self.kept.run.is_some() && (!self.caught_up || self.link.is_none())
        {
            return Err(Paused::Interrupted);
        }
        Ok(())
    }

    pub fn send_early(&mut self, id: &str, wall: Time) -> Result<(), Refusal> {
        let Some(p) = self.later().filter(|p| p.message.id == id) else {
            return Err(Refusal::Sent);
        };
        if p.at <= wall && p.paused.is_none() {
            return Ok(());
        }
        if let Err(why) = self.ready_later() {
            self.pause_later(why);
            return Err(if why == Paused::Changed {
                Refusal::Over
            } else {
                Refusal::PendingWork
            });
        }
        let p = &mut self.kept.appointment.as_mut().unwrap().draft;
        p.paused = None;
        p.at = wall;
        self.talk().refresh();
        Ok(())
    }

    /// The caller has just checked the files off-thread. The question,
    /// selected profile and permissions may have changed in the meantime.
    pub fn release_later(&mut self, stamps: Vec<attachments::Stamp>) -> Result<(), Paused> {
        self.ready_later()?;
        if self
            .kept
            .appointment
            .as_ref()
            .is_none_or(|p| p.stamps != stamps)
        {
            return Err(Paused::Changed);
        }
        let message = self.later().ok_or(Paused::Changed)?.message.clone();
        if self.already(&message.id) {
            return Err(Paused::Changed);
        }
        self.send(message, false).map_err(|_| Paused::Interrupted)?;
        self.take_later();
        Ok(())
    }

    pub fn join_queue(
        &mut self,
        to: &Destination,
        turn: u64,
        expected: &[Message],
        ticket: String,
    ) -> Result<(), Refusal> {
        self.destination(to)?;
        if self.list_turn() != turn
            || self.already(&ticket)
            || self.later().is_some_and(|p| p.message.id == ticket)
        {
            return Err(Refusal::Over);
        }
        let talk = &self.kept.talk;
        let head = talk.head();
        // Waiting for capacity makes the first item editable. It is
        // still marked due internally so it can start when admitted.
        let same = if self.waiting_slot.is_some() {
            head.queue.len() == expected.len()
                && head.queue.iter().zip(expected).all(|(m, shown)| {
                    !shown.now && m.id == shown.id && m.text == shown.text && m.files == shown.files
                })
        } else {
            head.queue == expected && talk.due().is_none()
        };
        if !same
            || self.flying != 0
            || !head.asks.is_empty()
            || head.hold.is_some()
            || !self.answers.is_empty()
            || talk.paused_report().is_some()
        {
            return Err(Refusal::PendingWork);
        }
        let message = dispatch::combine(expected, ticket).ok_or(Refusal::Over)?;
        // Validate and insert the replacement before dropping any draft.
        // No other request or host write can run in the middle.
        self.send(message, true)?;
        for part in expected {
            self.talk().unqueue(&part.id);
        }
        Ok(())
    }
}

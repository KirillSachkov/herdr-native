//! Wake only for an armed local draft or an outstanding path check.
//! Release and cancellation run on the engine thread and share its journal.
use super::*;
use crate::chat::attachments;
use talk::dispatch::Paused;

const CHECK: Duration = Duration::from_secs(3);
// Recheck the wall clock after sleep and before a distant appointment.
const RECHECK: u64 = 60_000;

struct Job {
    chat: String,
    serial: u64,
    folder: String,
    files: Vec<String>,
    by: Instant,
}

pub(super) struct Checked {
    chat: String,
    serial: u64,
    stamps: Option<Vec<attachments::Stamp>>,
}

struct Pending {
    id: String,
    serial: u64,
    by: Instant,
}

#[derive(Default)]
pub(super) struct Checks {
    // The usual engine loop does not scan every saved session for timers.
    pub(super) armed: BTreeSet<String>,
    serial: u64,
    jobs: Option<mpsc::SyncSender<Job>>,
    pending: BTreeMap<String, Pending>,
    // A long-running turn can span the deadline. The engine is awake
    // and still owns the draft. A restart loses this observation.
    waiting: BTreeMap<String, (String, Time)>,
}

/// Two bounded readers keep a stalled volume out of the engine loop.
/// A late result cannot act on a different draft in the same window.
fn readers(output: mpsc::Sender<In>, home: &Home) -> mpsc::SyncSender<Job> {
    let (writer, jobs) = mpsc::sync_channel::<Job>(32);
    let jobs = Arc::new(Mutex::new(jobs));
    for _ in 0..2 {
        let jobs = jobs.clone();
        let output = output.clone();
        let home = home.clone();
        thread::spawn(move || {
            loop {
                let job = jobs.lock().expect("draft checks").recv();
                let Ok(job) = job else { return };
                let stamps = if Instant::now() < job.by
                    && folders::destination(home.path(), &job.folder).is_ok()
                {
                    attachments::inspect(&job.files, job.by)
                } else {
                    None
                };
                let _ = output.send(In::CheckedDraft(Checked {
                    chat: job.chat,
                    serial: job.serial,
                    stamps,
                }));
            }
        });
    }
    writer
}

impl Engine {
    pub(super) fn draft_clock(&mut self, next: &mut Vec<Instant>, at: Instant, wall: Time) -> bool {
        let room = self.turn_room();
        let checks = &mut self.drafts;
        checks.armed.retain(|id| {
            let Some(chat) = self.chats.get_mut(id) else {
                checks.pending.remove(id);
                checks.waiting.remove(id);
                return false;
            };
            let Some(draft) = chat.later().filter(|draft| draft.paused.is_none()) else {
                checks.pending.remove(id);
                checks.waiting.remove(id);
                return false;
            };
            if draft.at > wall {
                checks.waiting.remove(id);
                next.push(at + Duration::from_millis((draft.at - wall).min(RECHECK)));
                return true;
            }
            let last = checks
                .waiting
                .get(id)
                .filter(|(message, _)| message == &draft.message.id)
                .map_or(draft.at, |(_, last)| *last);
            let state = if wall.saturating_sub(last) > RECHECK {
                Paused::Missed
            } else if chat.waiting_to_check_files() || !room && !draft.message.files.is_empty() {
                checks.pending.remove(id);
                match checks.waiting.get_mut(id) {
                    Some((message, last)) if message == &draft.message.id => *last = wall,
                    _ => {
                        checks
                            .waiting
                            .insert(id.clone(), (draft.message.id.clone(), wall));
                    }
                }
                next.push(at + Duration::from_millis(RECHECK / 2));
                return true;
            } else if let Some(check) = checks.pending.get(id).filter(|p| p.id == draft.message.id)
            {
                if at < check.by {
                    next.push(check.by);
                    return true;
                }
                Paused::Unavailable
            } else {
                checks.serial = checks.serial.wrapping_add(1);
                let serial = checks.serial;
                let by = at + CHECK;
                let job = Job {
                    chat: id.clone(),
                    serial,
                    by,
                    folder: draft.to.folder.clone(),
                    files: draft.message.files.clone(),
                };
                let jobs = checks
                    .jobs
                    .get_or_insert_with(|| readers(self.to_me.clone(), &self.home));
                if jobs.try_send(job).is_ok() {
                    checks.pending.insert(
                        id.clone(),
                        Pending {
                            id: draft.message.id.clone(),
                            serial,
                            by,
                        },
                    );
                    next.push(by);
                    return true;
                }
                Paused::Unavailable
            };
            checks.pending.remove(id);
            checks.waiting.remove(id);
            chat.pause_later(state);
            self.save_now = true;
            self.touched.insert(id.clone());
            false
        });
        !checks.armed.is_empty()
    }

    pub(super) fn checked_draft(&mut self, result: Checked) -> Result<()> {
        let id = result.chat;
        if self
            .drafts
            .pending
            .get(&id)
            .is_none_or(|check| check.serial != result.serial)
        {
            return Ok(());
        }
        let check = self.drafts.pending.remove(&id).expect("same draft");
        // Another checked draft may have taken the last slot in this
        // inbox batch. Keep the original file stamps for a fresh check.
        self.admit_turns();
        let Some(chat) = self.chats.get(&id) else {
            return Ok(());
        };
        if !chat
            .later()
            .is_some_and(|p| p.message.id == check.id && p.paused.is_none() && p.at <= now())
        {
            return Ok(());
        }
        if !self.turn_room() && chat.later().is_some_and(|p| !p.message.files.is_empty()) {
            return Ok(());
        }
        if !self.fill(&id)? {
            return Ok(());
        }
        let Some(chat) = self.chats.get_mut(&id) else {
            return Ok(());
        };
        if chat.waiting_to_check_files() {
            return Ok(());
        }
        let released = if let Some(stamps) = result.stamps.filter(|_| Instant::now() < check.by) {
            chat.has_more();
            chat.is_live(Self::other(&past::opened(), chat));
            chat.release_later(stamps)
        } else {
            Err(Paused::Unavailable)
        };
        match released {
            Err(reason) => chat.pause_later(reason),
            Ok(()) => {
                if chat.kept.family.following {
                    chat.family().owes = false;
                    chat.family().following = false;
                }
                if chat.agent().acp().is_some()
                    && let Some(session) = chat.kept.talk.session.clone()
                {
                    let agent = chat.agent();
                    self.source_advanced(agent, &session, &check.id);
                }
            }
        }
        self.touched.insert(id);
        self.save_now = true;
        Ok(())
    }
}

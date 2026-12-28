//! How many tokens the agents have used on this computer, day by day: counted
//! from the conversations they write down, those of other programs included.

use agents::{Agent, Spent};
use memchr::memmem::Finder;
use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::hash::{Hash, Hasher};
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::thread;
use std::time::{Duration, Instant, UNIX_EPOCH};
use talk::Time;

/// Records are read by so many at once: more would take the computer from the agents.
const HANDS: usize = 4;

pub type Totals = Vec<(String, Vec<u64>)>;

/// One week of local midnights. Shorter periods are used by other clients.
pub fn valid(days: &[Time]) -> bool {
    (2..=8).contains(&days.len())
        && days.windows(2).all(|pair| pair[0] < pair[1])
        && days.last().is_some_and(|last| {
            i64::try_from(*last).is_ok_and(|at| jiff::Timestamp::from_millisecond(at).is_ok())
        })
}

/// Several windows may ask for the same gigabytes of records. Keep just
/// their latest requests, one running scan and one recent result per engine.
#[derive(Default)]
pub struct Reader {
    waiting: BTreeMap<u64, Waiting>,
    busy: bool,
    started: Option<Instant>,
    recent: Option<(Instant, Vec<Time>, Totals)>,
}

struct Waiting {
    days: Vec<Time>,
    /// Asked after a change that invalidated the scan still running.
    next: bool,
}

impl Reader {
    pub fn forget(&mut self, client: u64) {
        self.waiting.remove(&client);
    }

    /// New usage can arrive while a count is in progress. Still deliver
    /// that snapshot to the original callers, but never cache it as fresh.
    pub fn changed(&mut self) {
        self.started = None;
        self.recent = None;
    }

    pub fn request(&mut self, client: u64, days: &[Time], now: Instant) -> Option<Totals> {
        self.forget(client);
        if let Some((at, week, sums)) = &self.recent
            && days == week
            && now.saturating_duration_since(*at) < Duration::from_secs(60)
        {
            return Some(sums.clone());
        }
        self.waiting.insert(
            client,
            Waiting {
                days: days.to_vec(),
                next: self.busy && self.started.is_none(),
            },
        );
        None
    }

    pub fn start(&mut self, now: Instant) -> Option<Vec<Time>> {
        if self.busy {
            return None;
        }
        let days = self.waiting.values().next()?.days.clone();
        for wait in self.waiting.values_mut() {
            wait.next = false;
        }
        self.busy = true;
        self.started = Some(now);
        Some(days)
    }

    pub fn finish(&mut self, days: &[Time], sums: &Totals) -> Vec<u64> {
        self.busy = false;
        if let Some(at) = self.started.take() {
            self.recent = Some((at, days.to_vec(), sums.clone()));
        }
        self.waiting
            .extract_if(.., |_, wait| !wait.next && wait.days == days)
            .map(|(client, _)| client)
            .collect()
    }
}

/// For each agent a number a day, between one moment and the next.
pub fn used(days: &[Time]) -> Totals {
    let count = |agent: Agent| {
        let used = agent.records().map(|folder| count(agent, &folder, days));
        (agent.id().to_owned(), used.unwrap_or_default())
    };
    Agent::PRIMARY.into_iter().map(count).collect()
}

/// Messages by their name: which day, how many tokens.
type Messages = HashMap<u64, (usize, u64)>;

fn count(agent: Agent, folder: &Path, days: &[Time]) -> Vec<u64> {
    // As the records have it, so that no time in them has to be parsed.
    let marks: Vec<String> = days.iter().map(|d| mark(*d)).collect();
    let mut sums = vec![0u64; days.len().saturating_sub(1)];
    let files = touched_since(folder, days.first().copied().unwrap_or(0));
    let (next, all) = (AtomicUsize::new(0), Mutex::new(Messages::new()));
    let hand = || {
        let (mut mine, mut sums) = (Messages::new(), sums.clone());
        while let Some(file) = files.get(next.fetch_add(1, Relaxed)) {
            read(agent, file, &marks, &mut mine, &mut sums);
        }
        let mut all = all.lock().expect("no hand fails");
        mine.into_iter()
            .for_each(|(id, said)| add(&mut all, id, said));
        sums
    };
    let counted: Vec<Vec<u64>> = thread::scope(|scope| {
        let hands: Vec<_> = (0..HANDS.min(files.len()))
            .map(|_| scope.spawn(hand))
            .collect();
        hands.into_iter().filter_map(|h| h.join().ok()).collect()
    });
    for one in counted {
        sums.iter_mut()
            .zip(one)
            .for_each(|(sum, n)| *sum = sum.saturating_add(n));
    }
    for (day, tokens) in all.into_inner().expect("no hand fails").into_values() {
        sums[day] = sums[day].saturating_add(tokens);
    }
    sums
}

/// A message is written down for each of its parts, and again in a copy of the
/// conversation: it counts once, with the most it was said to be.
fn add(all: &mut Messages, id: u64, (day, tokens): (usize, u64)) {
    let kept = all.entry(id).or_insert((day, tokens));
    *kept = (kept.0.min(day), kept.1.max(tokens));
}

fn touched_since(folder: &Path, since: Time) -> Vec<PathBuf> {
    let since = UNIX_EPOCH + Duration::from_millis(since);
    let all = ignore::WalkBuilder::new(folder)
        .standard_filters(false)
        .build();
    let fresh = |entry: &ignore::DirEntry| {
        let touched = entry.metadata().ok().and_then(|m| m.modified().ok());
        entry.file_type().is_some_and(|t| t.is_file())
            && entry.path().extension().is_some_and(|e| e == "jsonl")
            && touched.is_none_or(|t| t >= since)
    };
    all.flatten()
        .filter(fresh)
        .map(ignore::DirEntry::into_path)
        .collect()
}

fn read(agent: Agent, file: &Path, marks: &[String], messages: &mut Messages, sums: &mut [u64]) {
    let Ok(file) = File::open(file) else { return };
    let mut lines = BufReader::with_capacity(64 << 10, file);
    let (finder, mut line, mut before) = (Finder::new(agent.spent_mark()), vec![], 0);
    let day = |at: &str| {
        let at = at.get(..19)?;
        let day = marks.partition_point(|m| m.as_str() <= at).checked_sub(1)?;
        (day + 1 < marks.len()).then_some(day)
    };
    loop {
        let next = agents::record_line(
            &mut lines,
            u64::MAX,
            &mut line,
            std::slice::from_ref(&finder),
        );
        if !matches!(next, Ok(1..)) {
            return;
        }
        if finder.find(&line).is_none() {
            continue;
        }
        match agent.spent(&line) {
            Some(Spent::Message { id, at, tokens }) => {
                if let Some(day) = day(at) {
                    let mut name = DefaultHasher::new();
                    id.hash(&mut name);
                    add(messages, name.finish(), (day, tokens));
                }
            }
            Some(Spent::InAll { at, tokens }) => {
                let more = tokens.saturating_sub(before);
                before = tokens;
                if let Some(day) = day(at) {
                    sums[day] = sums[day].saturating_add(more);
                }
            }
            None => {}
        }
    }
}

fn mark(at: Time) -> String {
    let at = jiff::Timestamp::from_millisecond(at as i64).unwrap_or_default();
    at.strftime("%Y-%m-%dT%H:%M:%S").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn at(time: &str) -> Time {
        let at: jiff::Timestamp = time.parse().unwrap();
        at.as_millisecond() as Time
    }

    #[test]
    fn windows_share_one_read_until_midnight_a_new_turn_or_one_minute() {
        let start = Instant::now();
        let today = [1_000, 2_000, 3_000];
        let tomorrow = [2_000, 3_000, 4_000];
        let sums = vec![("codex".into(), vec![34, 55])];
        let mut reader = Reader::default();
        for client in 1..=32 {
            assert!(reader.request(client, &today, start).is_none());
            assert_eq!(reader.start(start), (client == 1).then(|| today.to_vec()));
        }
        // A window closed and another crossed midnight during the first read.
        reader.forget(32);
        assert!(reader.request(31, &tomorrow, start).is_none());
        assert_eq!(reader.finish(&today, &sums), (1..=30).collect::<Vec<_>>());
        assert_eq!(reader.start(start), Some(tomorrow.to_vec()));
        assert_eq!(
            reader.request(1, &today, start + Duration::from_secs(59)),
            Some(sums.clone())
        );
        assert_eq!(
            reader.request(1, &today, start + Duration::from_secs(60)),
            None
        );
        // Work arrived while counting. The result is no longer fresh.
        reader.changed();
        assert_eq!(reader.request(32, &tomorrow, start), None);
        assert_eq!(reader.finish(&tomorrow, &sums), [31]);
        assert_eq!(reader.request(1, &tomorrow, start), None);
        assert_eq!(reader.start(start), Some(tomorrow.to_vec()));
        assert_eq!(reader.finish(&tomorrow, &sums), [1, 32]);
        assert_eq!(reader.request(1, &tomorrow, start), Some(sums));
        reader.changed();
        assert_eq!(reader.request(1, &tomorrow, start), None);
    }

    #[test]
    fn malformed_day_ranges_do_not_trigger_a_scan() {
        assert!(valid(&[1, 2]));
        assert!(valid(&[1, 2, 3, 4, 5, 6, 7, 8]));
        for days in [
            &[][..],
            &[1],
            &[1, 1],
            &[2, 1],
            &[1, u64::MAX],
            &[1, 2, 3, 4, 5, 6, 7, 8, 9],
        ] {
            assert!(!valid(days));
        }
    }

    #[test]
    fn a_message_counts_once_and_on_its_day() {
        let root = std::env::temp_dir().join(format!("hn-tokens-{}", std::process::id()));
        std::fs::create_dir_all(root.join("shop/subagents")).unwrap();
        // Days of a place two hours ahead: they begin at ten in the evening.
        let days: Vec<Time> = (1..=4)
            .map(|d| at(&format!("2026-01-0{d}T22:00:00Z")))
            .collect();
        let total = |time: &str, tokens: u64| {
            json!({"timestamp": time, "type": "event_msg", "payload": {"type": "token_count", "info": {"total_token_usage": {"total_tokens": tokens}}}}).to_string()
        };
        let said = |id: &str, time: &str, tokens: u64| {
            json!({"timestamp": time, "type": "assistant", "message": {"id": id, "usage": {"input_tokens": tokens}}}).to_string()
        };
        let codex = [
            total("2026-01-01T21:59:59.9Z", 50),
            total("2026-01-01T22:00:00.1Z", 70),
            total("2026-01-02T23:00:00Z", 70),
            total("2026-01-04T21:59:59Z", 90),
            total("2026-01-04T22:00:00Z", 95),
        ];
        let claude = [
            said("m", "2026-01-02T00:00:00Z", 3),
            said("m", "2026-01-02T00:00:01Z", 17),
            said("n", "2026-01-03T00:00:00Z", 1),
            "{\"usage\" broken".into(),
        ];
        let lines = [&codex[..], &claude[..]].concat().join("\n");
        std::fs::write(root.join("shop/a.jsonl"), lines).unwrap();
        // The same conversation gone on with in another file, and a sub-agent.
        let copy = [claude[1].clone(), said("o", "2026-01-04T00:00:00Z", 4)].join("\n");
        std::fs::write(root.join("shop/subagents/b.jsonl"), copy).unwrap();
        std::fs::write(
            root.join("shop/c.txt"),
            said("x", "2026-01-03T00:00:00Z", 9),
        )
        .unwrap();
        assert_eq!(count(Agent::Claude, &root, &days), [17, 1, 4]);
        assert_eq!(count(Agent::Codex, &root, &days), [20, 0, 20]);
        std::fs::write(
            root.join("huge.jsonl"),
            total("2026-01-02T00:00:00Z", u64::MAX),
        )
        .unwrap();
        assert_eq!(count(Agent::Codex, &root, &days), [u64::MAX, 0, 20]);
        // Nobody has written into them since.
        let later: Vec<Time> = [2, 3]
            .map(|d| at(&format!("2096-01-0{d}T00:00:00Z")))
            .into();
        assert_eq!(count(Agent::Claude, &root, &later), [0]);
        assert_eq!(count(Agent::Claude, &root.join("none"), &days), [0, 0, 0]);
        std::fs::remove_dir_all(root).unwrap();
    }
}

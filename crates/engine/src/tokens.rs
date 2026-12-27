//! How many tokens the agents have used on this computer, day by day: counted
//! from the conversations they write down, those of other programs included.

use agents::{Agent, Spent};
use memchr::memmem::Finder;
use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::fs::File;
use std::hash::{Hash, Hasher};
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::thread;
use std::time::{Duration, UNIX_EPOCH};
use talk::Time;

/// Records are read by so many at once: more would take the computer from the agents.
const HANDS: usize = 4;

/// For each agent a number a day, between one moment and the next.
pub fn used(days: &[Time]) -> Vec<(String, Vec<u64>)> {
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
        sums.iter_mut().zip(one).for_each(|(sum, n)| *sum += n);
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
        // Nobody has written into them since.
        let later: Vec<Time> = [2, 3]
            .map(|d| at(&format!("2096-01-0{d}T00:00:00Z")))
            .into();
        assert_eq!(count(Agent::Claude, &root, &later), [0]);
        assert_eq!(count(Agent::Claude, &root.join("none"), &days), [0, 0, 0]);
        std::fs::remove_dir_all(root).unwrap();
    }
}

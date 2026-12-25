//! What runs because of an agent. A shell it starts is in a process group of
//! its own, so a signal to the agent's group passes it by: the tree is looked
//! at while the agent lives. What an agent put outside of its tree on purpose
//! (`nohup … &`) isn't its own any more and stays. From herdr-kit.

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

/// One process and no other: a pid alone is soon given to somebody else.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Who {
    pid: i32,
    start: u64,
}

impl Who {
    pub fn of(pid: i32) -> Option<Self> {
        look(pid).map(|x| x.0)
    }

    pub fn alive(&self) -> bool {
        Self::of(self.pid) == Some(*self)
    }

    fn signal(&self, signal: i32) {
        if self.alive() {
            unsafe { libc::kill(self.pid, signal) };
        }
    }
}

#[cfg(target_os = "macos")]
fn look(pid: i32) -> Option<(Who, i32)> {
    let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
    let size = size_of::<libc::proc_bsdinfo>() as i32;
    let got =
        unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDTBSDINFO, 0, (&raw mut info).cast(), size) };
    let start = info.pbi_start_tvsec * 1_000_000 + info.pbi_start_tvusec;
    (got == size && info.pbi_status != libc::SZOMB)
        .then_some((Who { pid, start }, info.pbi_ppid as i32))
}

#[cfg(target_os = "macos")]
fn children(pid: i32) -> Vec<i32> {
    let mut pids = vec![0i32; 256];
    loop {
        let size = (pids.len() * size_of::<i32>()) as i32;
        let count = unsafe { libc::proc_listchildpids(pid, pids.as_mut_ptr().cast(), size) };
        let count = count.max(0) as usize;
        if count < pids.len() {
            pids.truncate(count);
            return pids;
        }
        pids.resize(pids.len() * 4, 0);
    }
}

#[cfg(target_os = "linux")]
fn look(pid: i32) -> Option<(Who, i32)> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // The name comes in brackets and may hold anything, also brackets: what
    // follows the last one is the state, the parent, and 18th after it the start.
    let words: Vec<&str> = stat[stat.rfind(')')? + 1..].split_whitespace().collect();
    let start = words.get(19)?.parse().ok()?;
    (!["Z", "X"].contains(&words[0])).then_some((Who { pid, start }, words[1].parse().ok()?))
}

#[cfg(target_os = "linux")]
fn children(pid: i32) -> Vec<i32> {
    let threads = std::fs::read_dir(format!("/proc/{pid}/task"))
        .into_iter()
        .flatten();
    threads
        .flatten()
        .filter_map(|t| std::fs::read_to_string(t.path().join("children")).ok())
        .flat_map(|l| {
            l.split_whitespace()
                .filter_map(|p| p.parse().ok())
                .collect::<Vec<_>>()
        })
        .collect()
}

/// Everything started by this one, however deep.
pub fn under(pid: i32) -> BTreeSet<Who> {
    let (mut all, mut next) = (BTreeSet::new(), vec![pid]);
    while let Some(parent) = next.pop() {
        for (who, up) in children(parent).into_iter().filter_map(look) {
            if up == parent && all.insert(who) {
                next.push(who.pid);
            }
        }
    }
    all
}

/// Asks them to end, then makes them, with what they started meanwhile.
pub fn end(all: &BTreeSet<Who>, wait: Duration) {
    all.iter().for_each(|w| w.signal(libc::SIGTERM));
    let till = Instant::now() + wait;
    while all.iter().any(Who::alive) {
        if Instant::now() > till {
            let left = all.iter().filter(|w| w.alive());
            let more: BTreeSet<Who> = left.flat_map(|w| under(w.pid)).collect();
            all.union(&more).for_each(|w| w.signal(libc::SIGKILL));
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

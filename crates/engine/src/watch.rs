//! Follows folders that somebody looks at, and tells when something changes in them.

use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use std::collections::HashMap;
use std::path::Path;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

/// A burst, as of a build or a switch of the branch, is told of once.
const BURST: Duration = Duration::from_millis(120);
/// What is written all the time and read by nobody.
const NOISE: [&str; 7] = [
    "/node_modules/",
    "/target/",
    "/.next/",
    "/dist/",
    "/.venv/",
    "/__pycache__/",
    "/.claude/worktrees/",
];

#[derive(Default)]
pub struct Watches {
    /// By the client: which one it follows.
    follows: HashMap<u64, String>,
    live: HashMap<String, Option<RecommendedWatcher>>,
}

impl Watches {
    /// `tell` is called on a thread of its own.
    pub fn follow(
        &mut self,
        client: u64,
        folder: Option<String>,
        tell: impl Fn(String) + Send + 'static,
    ) {
        match folder {
            Some(folder) => {
                self.live
                    .entry(folder.clone())
                    .or_insert_with(|| watch(&folder, tell));
                self.follows.insert(client, folder);
            }
            None => _ = self.follows.remove(&client),
        }
        let follows = &self.follows;
        self.live.retain(|f, _| follows.values().any(|o| o == f));
    }

    pub fn who(&self, folder: &str) -> Vec<u64> {
        let of = self.follows.iter().filter(|f| f.1 == folder);
        of.map(|f| *f.0).collect()
    }
}

/// None: something always changes there, or it is not there.
fn watch(folder: &str, tell: impl Fn(String) + Send + 'static) -> Option<RecommendedWatcher> {
    // The system names what changed by where it really is.
    let top = Path::new(folder).canonicalize().ok()?;
    let home = std::env::home_dir().and_then(|h| h.canonicalize().ok());
    if top.parent().is_none() || home.is_some_and(|h| h.starts_with(&top)) {
        return None;
    }
    let (moved, moves) = mpsc::channel();
    let seen = top.clone();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        if let Ok(event) = event
            && !event.kind.is_access()
            && event.paths.iter().any(|p| matters(&seen, p))
        {
            let _ = moved.send(());
        }
    })
    .ok()?;
    if let Err(e) = watcher.watch(&top, RecursiveMode::Recursive) {
        eprintln!("{folder}: {e}");
        return None;
    }
    // A worktree has its index and its HEAD in the repository.
    let link = std::fs::read_to_string(top.join(".git")).unwrap_or_default();
    if let Some(own) = link.trim().strip_prefix("gitdir: ") {
        let _ = watcher.watch(&top.join(own), RecursiveMode::Recursive);
    }
    let folder = folder.to_owned();
    // Ends with the watcher.
    thread::spawn(move || {
        while moves.recv().is_ok() {
            thread::sleep(BURST);
            while moves.try_recv().is_ok() {}
            tell(folder.clone());
        }
    });
    Some(watcher)
}

/// Of git's own files only those that say what is committed and staged.
fn matters(top: &Path, path: &Path) -> bool {
    // From the top down: a checkout may itself be in a folder of the noise.
    let inside = path.strip_prefix(top).unwrap_or(path);
    let inside = format!("/{}", inside.to_string_lossy());
    match inside.split_once("/.git/") {
        Some((_, git)) => {
            let name = git.rsplit('/').next();
            matches!(name, Some("index" | "HEAD")) && !git.starts_with("logs/")
                || git.starts_with("refs/")
        }
        None => !NOISE.iter().any(|n| inside.contains(n)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noise_is_not_heard_and_the_index_is() {
        let of = |p: &str| matters(Path::new("/w/shop"), Path::new(p));
        for path in [
            "/w/shop/src/a.rs",
            "/w/shop/.git/index",
            "/w/shop/.git/refs/heads/main",
            "/w/main/.git/worktrees/shop/HEAD",
        ] {
            assert!(of(path), "{path}");
        }
        for path in [
            "/w/shop/.git/objects/ab/cd",
            "/w/shop/.git/logs/HEAD",
            "/w/shop/.git/index.lock",
            "/w/shop/node_modules/x/y.js",
            "/w/shop/target/debug/a",
        ] {
            assert!(!of(path), "{path}");
        }
        let tree = "/w/shop/.claude/worktrees/fix";
        let file = format!("{tree}/a.rs");
        assert!(matters(Path::new(tree), Path::new(&file)));
    }

    #[test]
    fn a_folder_is_followed_while_somebody_looks() {
        let root = std::env::temp_dir().join(format!("hn-watch-{}", std::process::id()));
        std::fs::create_dir_all(root.join("sub")).unwrap();
        let folder = root.to_string_lossy().into_owned();
        let (told, tells) = mpsc::channel();
        let mut watches = Watches::default();
        watches.follow(1, Some(folder.clone()), move |f| _ = told.send(f));
        assert_eq!(watches.who(&folder), [1]);
        // The system may begin a moment after it was asked to.
        let till = std::time::Instant::now() + Duration::from_secs(10);
        let heard = loop {
            std::fs::write(root.join("sub/a.txt"), "x").unwrap();
            if let Ok(folder) = tells.recv_timeout(Duration::from_millis(500)) {
                break Some(folder);
            }
            if std::time::Instant::now() > till {
                break None;
            }
        };
        assert_eq!(heard.as_ref(), Some(&folder));
        watches.follow(1, None, |_| {});
        assert!(watches.live.is_empty());
        // Of the whole disk and of the home folder nobody would hear the end.
        let home = std::env::home_dir().unwrap();
        for folder in ["/", home.to_str().unwrap()] {
            assert!(watch(folder, |_| {}).is_none());
        }
        std::fs::remove_dir_all(root).unwrap();
    }
}

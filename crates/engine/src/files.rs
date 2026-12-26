//! The files of a folder, for finding one by a part of its name.

use ignore::{WalkBuilder, WalkState};
use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How long a list is taken for what is on the disk.
const FRESH: Duration = Duration::from_secs(8);
/// An unused one takes megabytes in a large folder.
const KEPT: Duration = Duration::from_secs(60);
const MOST: usize = 200_000;

/// A list, and when it was read.
type Listed = (Instant, Arc<Vec<String>>);

#[derive(Clone, Default)]
pub struct Files(Arc<Mutex<HashMap<PathBuf, Listed>>>);

impl Files {
    /// Paths inside the folder that have these letters, the likeliest first.
    /// May take long: not for the thread of the engine.
    pub fn find(&self, folder: &Path, words: &str, most: usize) -> Vec<String> {
        best(&self.all(folder), words, most)
    }

    fn all(&self, folder: &Path) -> Arc<Vec<String>> {
        // Held while a folder is read: the next letter waits for the same list.
        let mut known = self.0.lock().expect("no panic with it held");
        if let Some((at, all)) = known.get(folder)
            && at.elapsed() < FRESH
        {
            return all.clone();
        }
        let all = Arc::new(list(folder));
        known.retain(|_, (at, _)| at.elapsed() < KEPT);
        known.insert(folder.to_owned(), (Instant::now(), all.clone()));
        all
    }

    /// Lets go of what nobody asked for lately. When to come again, if there is more.
    pub fn rest(&self) -> Option<Instant> {
        let mut known = self.0.try_lock().ok()?;
        known.retain(|_, (at, _)| at.elapsed() < KEPT);
        known.values().map(|(at, _)| *at + KEPT).min()
    }
}

/// What git would not ignore, hidden files too.
fn list(folder: &Path) -> Vec<String> {
    let found = Mutex::new(vec![]);
    let walk = WalkBuilder::new(folder)
        .hidden(false)
        .require_git(false)
        .filter_entry(|e| e.file_name() != ".git" && e.file_name() != ".DS_Store")
        .threads(4)
        .build_parallel();
    walk.run(|| {
        Box::new(|entry| {
            let Ok(entry) = entry else {
                return WalkState::Continue;
            };
            if entry.file_type().is_some_and(|t| t.is_file())
                && let Ok(path) = entry.path().strip_prefix(folder)
            {
                let mut found = found.lock().expect("no panic with it held");
                found.push(path.to_string_lossy().into_owned());
                if found.len() >= MOST {
                    return WalkState::Quit;
                }
            }
            WalkState::Continue
        })
    });
    let mut all = found.into_inner().expect("no panic with it held");
    all.sort_unstable();
    all
}

fn best(all: &[String], words: &str, most: usize) -> Vec<String> {
    let pattern = Pattern::parse(words, CaseMatching::Smart, Normalization::Smart);
    let mut matcher = Matcher::new(Config::DEFAULT.match_paths());
    let mut letters = vec![];
    let mut hits: Vec<(u32, &String)> = vec![];
    for path in all {
        let score = pattern.score(Utf32Str::new(path, &mut letters), &mut matcher);
        hits.extend(score.map(|score| (score, path)));
    }
    hits.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.len().cmp(&b.1.len())));
    hits.truncate(most);
    hits.into_iter().map(|(_, path)| path.clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_found_by_a_part_of_its_name() {
        let all = [
            "src/app.rs",
            "src/map/paper.rs",
            "README.md",
            "docs/app/index.md",
        ];
        let all = all.map(str::to_owned);
        assert_eq!(best(&all, "app.rs", 9)[0], "src/app.rs");
        assert_eq!(best(&all, "src/ap", 1), ["src/app.rs"]);
        assert_eq!(best(&all, "readme", 9), ["README.md"]);
        assert_eq!(best(&all, "zzz", 9), [""; 0]);
        assert_eq!(best(&all, "", 2).len(), 2);
    }

    #[test]
    fn what_git_ignores_is_not_listed() {
        let root = std::env::temp_dir().join(format!("hn-files-{}", std::process::id()));
        for file in ["src/a.rs", "target/b.rs", ".git/c", ".env", ".gitignore"] {
            let file = root.join(file);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, "target\n").unwrap();
        }
        let files = Files::default();
        assert_eq!(*files.all(&root), [".env", ".gitignore", "src/a.rs"]);
        // Typing on does not read the folder again.
        std::fs::write(root.join("new.rs"), "").unwrap();
        assert_eq!(files.find(&root, "new", 9), [""; 0]);
        assert!(files.rest().is_some());
        std::fs::remove_dir_all(root).unwrap();
        assert_eq!(files.find(Path::new("/nowhere/at/all"), "", 9), [""; 0]);
    }
}

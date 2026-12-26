//! Texts the person has changed and not saved, one file each: they outlive the
//! view, the thread and the window.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Edit {
    pub root: String,
    pub path: String,
    pub text: String,
    /// Of the file it was made from.
    pub version: String,
}

impl Edit {
    fn full(&self) -> PathBuf {
        Path::new(&self.root).join(&self.path)
    }
}

pub struct Edits {
    all: BTreeMap<PathBuf, Edit>,
    disk: Disk,
}

/// What is still to be written, and where. Whoever writes takes the last state
/// of a file, one after another.
#[derive(Clone)]
pub struct Disk {
    folder: Option<PathBuf>,
    waits: Arc<Mutex<HashMap<PathBuf, Option<Edit>>>>,
    writes: Arc<Mutex<()>>,
}

impl Disk {
    fn file(folder: &Path, full: &Path) -> PathBuf {
        let mut hash = DefaultHasher::new();
        full.hash(&mut hash);
        folder.join(format!("{:016x}.json", hash.finish()))
    }

    /// Writes down whatever waits.
    pub fn write(&self) {
        let _one = self.writes.lock().expect("no panic with it held");
        let waits = std::mem::take(&mut *self.waits.lock().expect("no panic with it held"));
        let Some(folder) = &self.folder else { return };
        for (full, edit) in waits {
            let file = Self::file(folder, &full);
            let done = match edit {
                None => fs::remove_file(&file).or_else(|e| match e.kind() {
                    std::io::ErrorKind::NotFound => Ok(()),
                    _ => Err(e),
                }),
                Some(edit) => {
                    let part = file.with_extension("part");
                    let text = serde_json::to_vec(&edit).expect("plain data");
                    fs::create_dir_all(folder)
                        .and_then(|()| fs::write(&part, text))
                        .and_then(|()| fs::rename(&part, &file))
                }
            };
            if let Err(e) = done {
                eprintln!("{}: {e}", file.display());
            }
        }
    }
}

impl Edits {
    /// `folder`: where they are kept. None: nowhere.
    pub fn new(folder: Option<PathBuf>) -> Self {
        let files = folder.iter().filter_map(|f| fs::read_dir(f).ok());
        let files = files.flatten().flatten().map(|entry| entry.path());
        let files = files.filter(|f| f.extension().is_some_and(|e| e == "json"));
        let read = |file: PathBuf| {
            let edit: Edit = serde_json::from_slice(&fs::read(file).ok()?).ok()?;
            Some((edit.full(), edit))
        };
        Self {
            all: files.filter_map(read).collect(),
            disk: Disk {
                folder,
                waits: Arc::default(),
                writes: Arc::default(),
            },
        }
    }

    pub fn of(&self, full: &Path) -> Option<&Edit> {
        self.all.get(full)
    }

    /// The files of a checkout that have some.
    pub fn paths(&self, root: &str) -> impl Iterator<Item = &str> {
        let here = self.all.values().filter(move |e| e.root == root);
        here.map(|e| e.path.as_str())
    }

    /// None: it is saved, or dropped. Gives what writes it down, if there is anything to.
    pub fn put(&mut self, full: &Path, edit: Option<Edit>) -> Option<Disk> {
        if self.all.get(full) == edit.as_ref() {
            return None;
        }
        match edit.clone() {
            Some(edit) => _ = self.all.insert(full.to_owned(), edit),
            None => _ = self.all.remove(full),
        }
        let mut waits = self.disk.waits.lock().expect("no panic with it held");
        waits.insert(full.to_owned(), edit);
        Some(self.disk.clone())
    }

    pub fn disk(&self) -> Disk {
        self.disk.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn they_are_there_after_a_restart_until_they_are_saved() {
        let home = tempfile::tempdir().unwrap();
        let folder = Some(home.path().join("edits"));
        let edit = |path: &str, text: &str| Edit {
            root: "/w/shop".into(),
            path: path.into(),
            text: text.into(),
            version: "1".into(),
        };
        let mut edits = Edits::new(folder.clone());
        let (a, b) = (Path::new("/w/shop/a.rs"), Path::new("/etc/hosts"));
        edits.put(a, Some(edit("a.rs", "one")));
        edits.put(b, Some(edit("/etc/hosts", "two")));
        // The last one counts, however many were waiting.
        let disk = edits.put(a, Some(edit("a.rs", "three"))).unwrap();
        assert!(edits.put(a, Some(edit("a.rs", "three"))).is_none());
        disk.write();
        let mut again = Edits::new(folder.clone());
        assert_eq!(again.of(a).unwrap().text, "three");
        assert_eq!(
            again.paths("/w/shop").collect::<Vec<_>>(),
            ["/etc/hosts", "a.rs"]
        );
        again.put(a, None).unwrap().write();
        let last = Edits::new(folder);
        assert!(last.of(a).is_none() && last.of(b).is_some());
    }
}

//! Texts the person has changed and not saved, one file each: they outlive the
//! view, the thread and the window.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::rc::Rc;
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
    // The main window keeps the drafts of closed windows, without keeping
    // their views or connections alive. Only the main window has children.
    windows: BTreeMap<Window, Rc<RefCell<Edits>>>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
struct Window {
    chat: String,
    opened: talk::Time,
}

/// Keep these in a distinct envelope. An older reader must never mistake
/// a separate window's text for the main editor's draft.
#[derive(Serialize, Deserialize)]
struct Saved<T> {
    window: Window,
    edit: T,
}

/// What is still to be written, and where. Whoever writes takes the last state
/// of a file, one after another.
#[derive(Clone)]
pub struct Disk {
    folder: Option<PathBuf>,
    window: Option<Window>,
    waits: Arc<Mutex<HashMap<PathBuf, Option<Edit>>>>,
    writes: Arc<Mutex<()>>,
}

impl Disk {
    fn file(&self, folder: &Path, full: &Path) -> PathBuf {
        if let Some(window) = &self.window {
            let key = serde_json::to_vec(&(window, full)).expect("paths from the wire");
            return folder.join(format!("window-{:x}.json", Sha256::digest(key)));
        }
        let mut hash = DefaultHasher::new();
        full.hash(&mut hash);
        folder.join(format!("{:016x}.json", hash.finish()))
    }

    /// A closing window may still be writing or retrying a deletion.
    /// Reuse its writer if the same window is opened in the meantime.
    fn idle(&self) -> bool {
        Arc::strong_count(&self.writes) == 1
            && self.waits.lock().expect("no panic with it held").is_empty()
    }

    /// Writes down whatever waits.
    pub fn write(&self) {
        let _one = self.writes.lock().expect("no panic with it held");
        let waits = std::mem::take(&mut *self.waits.lock().expect("no panic with it held"));
        let Some(folder) = &self.folder else { return };
        for (full, edit) in waits {
            let file = self.file(folder, &full);
            let done = match &edit {
                None => fs::remove_file(&file).or_else(|e| match e.kind() {
                    std::io::ErrorKind::NotFound => Ok(()),
                    _ => Err(e),
                }),
                Some(edit) => {
                    let text = match &self.window {
                        Some(window) => serde_json::to_vec(&Saved {
                            window: window.clone(),
                            edit,
                        }),
                        None => serde_json::to_vec(edit),
                    }
                    .expect("plain data");
                    fs::create_dir_all(folder).and_then(|()| client::replace_private(&file, &text))
                }
            };
            if let Err(e) = done {
                // Retry on the next flush, unless another edit or deletion won.
                let mut waiting = self.waits.lock().expect("no panic with it held");
                waiting.entry(full).or_insert(edit);
                eprintln!("{}: {e}", file.display());
            }
        }
    }
}

impl Edits {
    /// `folder`: where they are kept. None: nowhere.
    pub fn new(folder: Option<PathBuf>) -> Self {
        let mut edits = Self::empty(folder.clone(), None);
        let files = folder.iter().filter_map(|f| fs::read_dir(f).ok());
        let files = files.flatten().flatten().map(|entry| entry.path());
        let files = files.filter(|f| f.extension().is_some_and(|e| e == "json"));
        for file in files {
            if !file.symlink_metadata().is_ok_and(|m| m.is_file()) {
                continue;
            }
            let Ok(bytes) = fs::read(&file) else { continue };
            if file
                .file_name()
                .is_some_and(|n| n.as_encoded_bytes().starts_with(b"window-"))
            {
                let Ok(Saved { window, edit }) = serde_json::from_slice::<Saved<Edit>>(&bytes)
                else {
                    continue;
                };
                let slot = edits.window(window);
                let mut slot = slot.borrow_mut();
                let full = edit.full();
                if slot.disk.file(file.parent().unwrap(), &full) == file {
                    slot.all.insert(full, edit);
                }
            } else if let Ok(edit) = serde_json::from_slice::<Edit>(&bytes) {
                edits.all.insert(edit.full(), edit);
            }
        }
        edits
    }

    fn empty(folder: Option<PathBuf>, window: Option<Window>) -> Self {
        Self {
            all: BTreeMap::new(),
            windows: BTreeMap::new(),
            disk: Disk {
                folder,
                window,
                waits: Arc::default(),
                writes: Arc::default(),
            },
        }
    }

    fn window(&mut self, window: Window) -> Rc<RefCell<Edits>> {
        self.windows
            .entry(window)
            .or_insert_with_key(|key| {
                Rc::new(RefCell::new(Self::empty(
                    self.disk.folder.clone(),
                    Some(key.clone()),
                )))
            })
            .clone()
    }

    pub fn separate(&mut self, chat: &str, opened: talk::Time) -> Rc<RefCell<Edits>> {
        self.windows.retain(|_, slot| {
            let edits = slot.borrow();
            Rc::strong_count(slot) > 1 || !edits.all.is_empty() || !edits.disk.idle()
        });
        self.window(Window {
            chat: chat.into(),
            opened,
        })
    }

    pub fn has_separate(&self, chat: &str, opened: talk::Time) -> bool {
        let window = Window {
            chat: chat.into(),
            opened,
        };
        self.windows
            .get(&window)
            .is_some_and(|edits| !edits.borrow().all.is_empty())
    }

    /// The main view can see a closed editor's draft too. Only the matching
    /// thread window may recover the text.
    pub fn separate_conflict(&self, full: &Path, desk: &crate::Desk, path: &str) -> Option<String> {
        self.windows.values().find_map(|edits| {
            let edits = edits.borrow();
            edits
                .all
                .contains_key(full)
                .then(|| edits.warning(desk, path))
        })
    }

    pub fn warning(&self, desk: &crate::Desk, path: &str) -> String {
        use feed::lang::book as tr;
        let warning = tr::SAVE_EDITS_BEFORE_RESTORE.get();
        let Some(window) = &self.disk.window else {
            return warning.into();
        };
        let row = desk.row(&window.chat).filter(|r| r.opened == window.opened);
        let title = row
            .map(|r| crate::words::called(&r.title))
            .unwrap_or_else(|| tr::DRAFT.get().into());
        format!(
            "{warning} · {} · {title} · {}",
            tr::OPEN_WINDOW.get(),
            talk::one_line(path)
        )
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

    /// Saving an older revision must leave any later typing intact.
    pub fn saved(&mut self, full: &Path, over: Option<&str>, text: &str) -> Option<Disk> {
        let edit = self.of(full)?;
        if edit.text != text || over.is_some_and(|version| version != edit.version) {
            return None;
        }
        self.put(full, None)
    }

    pub fn disk(&self) -> Disk {
        self.disk.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_names_cannot_choose_paths_and_a_late_save_cannot_remove_newer_text() {
        let home = tempfile::tempdir().unwrap();
        let folder = home.path().join("edits");
        let mut main = Edits::new(Some(folder.clone()));
        let chat = "../../window.json";
        let slot = main.separate(chat, 3);
        let mut edits = slot.borrow_mut();
        let edit = Edit {
            root: "/w/shop".into(),
            path: "a.rs".into(),
            text: "latest".into(),
            version: "two".into(),
        };
        let path = edit.full();
        edits.put(&path, Some(edit.clone())).unwrap().write();
        assert!(edits.saved(&path, Some("two"), "earlier").is_none());
        assert!(edits.saved(&path, Some("one"), "latest").is_none());
        let files = fs::read_dir(&folder)
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(files.len(), 1);
        let file = files[0].path();
        assert!(
            file.file_stem()
                .unwrap()
                .to_str()
                .unwrap()
                .strip_prefix("window-")
                .unwrap()
                .bytes()
                .all(|c| c.is_ascii_hexdigit())
        );
        assert!(serde_json::from_slice::<Edit>(&fs::read(&file).unwrap()).is_err());
        let mut main = Edits::new(Some(folder.clone()));
        assert!(main.of(&path).is_none());
        assert!(main.separate(chat, 4).borrow().of(&path).is_none());
        assert_eq!(main.separate(chat, 3).borrow().of(&path), Some(&edit));
        fs::rename(file, folder.join("window-renamed.json")).unwrap();
        assert!(!Edits::new(Some(folder)).has_separate(chat, 3));
    }

    #[test]
    fn a_failed_write_retries_the_latest_edits_and_leaves_no_partial_file() {
        let home = tempfile::tempdir().unwrap();
        let folder = home.path().join("edits");
        fs::write(&folder, "shop").unwrap();
        let mut edits = Edits::new(Some(folder.clone()));
        let edit = Edit {
            root: "/w/shop".into(),
            path: "a.rs".into(),
            text: "latest".into(),
            version: "one".into(),
        };
        let file = edit.full();
        let disk = edits.put(&file, Some(edit.clone())).unwrap();
        disk.write();
        assert_eq!(fs::read_to_string(&folder).unwrap(), "shop");
        fs::remove_file(&folder).unwrap();
        disk.write();
        assert_eq!(Edits::new(Some(folder.clone())).of(&file), Some(&edit));
        let files = fs::read_dir(folder).unwrap().flatten().collect::<Vec<_>>();
        assert_eq!(files.len(), 1);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(files[0].metadata().unwrap().permissions().mode() & 0o077, 0);
        }
    }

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

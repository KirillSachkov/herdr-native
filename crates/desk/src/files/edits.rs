//! Texts the person has changed and not saved, one file each: they outlive the
//! view, the thread and the window.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::{fs, io};
use talk::wire::Row;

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
    revision: u64,
    disk: Disk,
    // The main window keeps the drafts of closed windows, without keeping
    // their views or connections alive. Only the main window has children.
    windows: BTreeMap<Window, Rc<RefCell<Edits>>>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
struct Window {
    chat: String,
    opened: talk::Time,
    // Preserve the digest of profiles from before the folder was recorded.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    folder: String,
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Offer {
    window: Window,
    revision: u64,
    destination: u64,
}

impl Window {
    fn matches(&self, row: &Row, edits: &Edits) -> bool {
        row.chat == self.chat
            && row.first_opened() == self.opened
            && (row.folder == self.folder
                || self.folder.is_empty()
                    && edits
                        .all
                        .values()
                        .all(|edit| edit.root == row.folder || edit.root == row.checkout))
    }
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
            revision: 0,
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

    fn key(&self, row: &Row) -> Window {
        let mut key = Window {
            chat: row.chat.clone(),
            opened: row.first_opened(),
            folder: String::new(),
        };
        if !self
            .windows
            .get(&key)
            .is_some_and(|s| key.matches(row, &s.borrow()))
        {
            key.folder.clone_from(&row.folder);
        }
        key
    }

    pub fn separate(&mut self, row: &Row) -> Rc<RefCell<Edits>> {
        self.windows.retain(|_, slot| {
            let edits = slot.borrow();
            Rc::strong_count(slot) > 1 || !edits.all.is_empty() || !edits.disk.idle()
        });
        self.window(self.key(row))
    }

    pub fn has_separate(&self, row: &Row) -> bool {
        self.windows
            .get(&self.key(row))
            .is_some_and(|edits| !edits.borrow().all.is_empty())
    }

    pub(crate) fn legacy_window(
        &self,
        chat: &str,
        selected: Option<(talk::Time, &str)>,
    ) -> Option<(talk::Time, String)> {
        let mut known = selected.map(|(at, folder)| (at, folder.to_owned()));
        for (window, slot) in self.windows.iter().filter(|(w, _)| w.chat == chat) {
            let edits = slot.borrow();
            if edits.all.is_empty() {
                continue;
            }
            let folder = if window.folder.is_empty() {
                let root = &edits.all.values().next()?.root;
                if !edits.all.values().all(|e| e.root == *root) {
                    return None;
                }
                root.clone()
            } else {
                window.folder.clone()
            };
            let owner = (window.opened, folder);
            if known.as_ref().is_some_and(|earlier| *earlier != owner) {
                return None;
            }
            known = Some(owner);
        }
        known
    }

    fn closed<'a>(
        &'a self,
        model: &'a crate::Model,
    ) -> impl Iterator<Item = (&'a Window, &'a Rc<RefCell<Edits>>)> {
        self.windows.iter().filter(move |(window, slot)| {
            Rc::strong_count(slot) == 1
                && model.desk.has_list()
                && model.remote_machine().is_none()
                && model
                    .desk
                    .row(&window.chat)
                    .is_none_or(|r| !window.matches(r, &slot.borrow()))
                && !model.closing_chat(&window.chat)
        })
    }

    pub(super) fn closed_paths(
        &self,
        root: &str,
        model: &crate::Model,
        paths: &mut std::collections::HashSet<String>,
    ) {
        for (_, slot) in self.closed(model) {
            paths.extend(slot.borrow().paths(root).map(str::to_owned));
        }
    }

    /// Just the owner and revision during layout. Copy text only on demand.
    pub(super) fn offer(&self, full: &Path, model: &crate::Model) -> Option<Offer> {
        if self.all.contains_key(full) {
            return None;
        }
        self.closed(model).find_map(|(window, slot)| {
            let edits = slot.borrow();
            edits.all.contains_key(full).then(|| Offer {
                window: window.clone(),
                revision: edits.revision,
                destination: model.draft_epoch,
            })
        })
    }

    pub(super) fn transfer(&self, full: &Path, offer: &Offer) -> Option<(PathBuf, Edit)> {
        let file = self.disk.file(self.disk.folder.as_deref()?, full);
        let src = self.windows.get(&offer.window)?.borrow();
        Some((file, src.of(full)?.clone()))
    }

    /// Publish first, never replacing an existing draft. A failed transfer
    /// leaves the original available, including after a restart.
    pub(super) fn accept(
        &mut self,
        full: &Path,
        offer: &Offer,
        publish: impl FnOnce() -> io::Result<()>,
    ) -> io::Result<Disk> {
        let busy = || io::Error::from(io::ErrorKind::WouldBlock);
        let _one = self.disk.writes.try_lock().map_err(|_| busy())?;
        if self.all.contains_key(full)
            || self
                .disk
                .waits
                .lock()
                .expect("no panic with it held")
                .contains_key(full)
        {
            return Err(busy());
        }
        let mut src = self
            .windows
            .get(&offer.window)
            .ok_or_else(busy)?
            .borrow_mut();
        let edit = src
            .of(full)
            .filter(|_| src.revision == offer.revision)
            .ok_or_else(busy)?;
        publish()?;
        self.all.insert(full.to_owned(), edit.clone());
        Ok(src.put(full, None).expect("transferred edit"))
    }

    /// The main view can see a closed editor's draft too.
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
        let row = desk.row(&window.chat).filter(|r| window.matches(r, self));
        let Some(row) = row else {
            return format!(
                "{warning} · {} · {} · {}",
                tr::FILES.get(),
                talk::one_line(path),
                tr::RESTORE.get()
            );
        };
        let title = crate::words::called(&row.title);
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
        self.revision += 1;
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

    fn row(chat: &str, opened: talk::Time) -> Row {
        Row {
            chat: chat.into(),
            opened,
            folder: "/w/shop".into(),
            ..Default::default()
        }
    }

    #[gpui::test]
    fn a_remote_cwd_is_never_an_invitation_to_recover_a_local_file(cx: &mut gpui::TestAppContext) {
        use gpui::AppContext;
        let model = cx.new(|cx| crate::Model::new(|_| 1, None, cx));
        model.update(cx, |m, cx| {
            let edit = Edit {
                root: "/w/shop".into(),
                path: "cart.txt".into(),
                text: "local".into(),
                version: "older".into(),
            };
            let path = edit.full();
            let mut edits = Edits::new(None);
            edits
                .separate(&row("lost", 1))
                .borrow_mut()
                .put(&path, Some(edit));
            assert!(edits.offer(&path, m).is_none());
            m.desk.here();
            m.desk.rows_came(Vec::new(), &[]);
            assert!(edits.offer(&path, m).is_some());
            m.attach_console(
                crate::Console::remote("peer/main".into(), "/w/shop".into(), 5).unwrap(),
                None,
                true,
                cx,
            );
            assert_eq!(m.remote_machine(), Some("peer"));
            assert!(edits.offer(&path, m).is_none());
            let mut paths = std::collections::HashSet::new();
            edits.closed_paths("/w/shop", m, &mut paths);
            assert!(paths.is_empty());
        });
    }

    #[test]
    fn old_window_files_confirm_a_unique_owner_only_in_their_original_folder() {
        let home = tempfile::tempdir().unwrap();
        let folder = home.path().join("edits");
        fs::create_dir(&folder).unwrap();
        let full = Path::new("/w/shop/cart.txt");
        let key = serde_json::to_vec(&(serde_json::json!({"chat":"a", "opened":3}), full)).unwrap();
        let file = folder.join(format!("window-{:x}.json", Sha256::digest(key)));
        fs::write(file, br#"{"window":{"chat":"a","opened":3},"edit":{"root":"/w/shop","path":"cart.txt","text":"old","version":"one"}}"#).unwrap();
        let mut main = Edits::new(Some(folder));
        assert_eq!(main.legacy_window("a", None), Some((3, "/w/shop".into())));
        assert_eq!(main.legacy_window("a", Some((4, "/w/shop"))), None);
        let mut other = row("a", 3);
        other.folder = "/w/site".into();
        assert!(!main.has_separate(&other));
        assert!(main.separate(&other).borrow().of(full).is_none());
        assert_eq!(
            main.separate(&row("a", 3)).borrow().of(full).unwrap().text,
            "old"
        );
    }

    #[test]
    fn window_names_cannot_choose_paths_and_a_late_save_cannot_remove_newer_text() {
        let home = tempfile::tempdir().unwrap();
        let folder = home.path().join("edits");
        let mut main = Edits::new(Some(folder.clone()));
        let chat = "../../window.json";
        let slot = main.separate(&row(chat, 3));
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
        assert!(main.separate(&row(chat, 4)).borrow().of(&path).is_none());
        assert_eq!(main.separate(&row(chat, 3)).borrow().of(&path), Some(&edit));
        fs::rename(file, folder.join("window-renamed.json")).unwrap();
        assert!(!Edits::new(Some(folder)).has_separate(&row(chat, 3)));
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

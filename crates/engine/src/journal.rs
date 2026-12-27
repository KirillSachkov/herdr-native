//! The journal: all chats in one SQLite file, written by the engine alone.

use anyhow::{Result, bail};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Serialize, de::DeserializeOwned};
use std::path::Path;
use talk::{Item, Time};

/// Each step makes the file of the version before into one of its own number.
const STEPS: [&str; 2] = [
    "
    CREATE TABLE facts (name TEXT PRIMARY KEY, data TEXT NOT NULL) WITHOUT ROWID;
    CREATE TABLE chats (id TEXT PRIMARY KEY, data TEXT NOT NULL) WITHOUT ROWID;
    CREATE TABLE items (
        chat TEXT NOT NULL REFERENCES chats(id) ON DELETE CASCADE,
        place INTEGER NOT NULL,
        data TEXT NOT NULL,
        PRIMARY KEY (chat, place)
    ) WITHOUT ROWID;
",
    "ALTER TABLE chats ADD COLUMN closed INTEGER;",
];

pub struct Journal(Connection);

impl Journal {
    pub fn open(file: &Path) -> Result<Self> {
        use rusqlite::OpenFlags;
        use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};

        // Private even if the umask permits other readers. SQLite inherits
        // the database mode when creating a WAL and shared memory. Restrict
        // existing sidecars too, before SQLite opens any descriptors.
        for suffix in ["", "-wal", "-shm", "-journal"] {
            let mut side = file.as_os_str().to_os_string();
            side.push(suffix);
            let opened = std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .create(suffix.is_empty())
                .truncate(false)
                .mode(0o600)
                .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
                .open(&side);
            let handle = match opened {
                Err(e) if !suffix.is_empty() && e.kind() == std::io::ErrorKind::NotFound => {
                    continue;
                }
                other => other?,
            };
            let metadata = handle.metadata()?;
            if !metadata.is_file() || metadata.nlink() != 1 {
                bail!("the journal must be a private regular file");
            }
            if metadata.mode() & 0o077 != 0 {
                handle.set_permissions(std::fs::Permissions::from_mode(0o600))?;
            }
        }
        let mut db = Connection::open_with_flags(
            file.canonicalize()?,
            OpenFlags::default() | OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )?;
        // Without WAL a reader would stop the engine. A transaction is there
        // after a crash of the engine; one of the whole computer may take the
        // last ones with it, never the file.
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "synchronous", "NORMAL")?;
        db.pragma_update(None, "foreign_keys", true)?;
        db.pragma_update(None, "cache_size", -1024)?;
        let version: u32 = db.pragma_query_value(None, "user_version", |r| r.get(0))?;
        let version = version as usize;
        if version > STEPS.len() {
            bail!("the journal was written by a newer version of the app");
        }
        for (n, step) in STEPS.iter().enumerate().skip(version) {
            let change = db.transaction()?;
            change.execute_batch(step)?;
            change.pragma_update(None, "user_version", n as u32 + 1)?;
            change.commit()?;
        }
        Ok(Self(db))
    }

    pub fn contains(&self, id: &str) -> Result<bool> {
        Ok(self.0.query_row(
            "SELECT EXISTS(SELECT 1 FROM chats WHERE id = ?)",
            [id],
            |r| r.get(0),
        )?)
    }

    /// Keep a bad record in place. A later build may know how to read it.
    /// Only the engine writes the journal, so validate before changing a
    /// closed flag or allowing a new chat to claim the same key.
    pub fn records<T: DeserializeOwned>(
        &self,
        closed: bool,
        valid: impl Fn(&str, &T) -> bool,
    ) -> Result<Vec<T>> {
        let mut good = Vec::new();
        let mut broken = false;
        {
            let mut query = self.0.prepare(
                "SELECT id, CAST(data AS BLOB) FROM chats WHERE (closed IS NOT NULL) = ?",
            )?;
            let mut rows = query.query([closed])?;
            while let Some(row) = rows.next()? {
                let key = row.get_ref(0)?.as_str();
                let data = row.get_ref(1)?.as_blob()?;
                match (key, serde_json::from_slice(data)) {
                    (Ok(id), Ok(value)) if valid(id, &value) => good.push(value),
                    _ => broken = true,
                }
            }
        }
        if broken {
            self.preserve();
        }
        Ok(good)
    }

    /// A partial list could put later changes in the wrong slots. Never
    /// hand it to the engine, even when only the last item is unreadable.
    pub fn items(&self, chat: &str) -> Result<Option<Vec<Item>>> {
        let mut items = Vec::new();
        {
            let query = "SELECT place, CAST(data AS BLOB) FROM items WHERE chat = ? ORDER BY place";
            let mut all = self.0.prepare_cached(query)?;
            let mut rows = all.query([chat])?;
            loop {
                let Some(row) = rows.next()? else {
                    return Ok(Some(items));
                };
                let place: i64 = row.get(0)?;
                if place != items.len() as i64 {
                    break;
                }
                let Ok(item) = serde_json::from_slice(row.get_ref(1)?.as_blob()?) else {
                    break;
                };
                items.push(item);
            }
        }
        self.preserve();
        Ok(None)
    }

    /// VACUUM INTO includes committed WAL pages. Keep the first snapshot,
    /// even across restarts. A full disk must not hide the healthy chats.
    fn preserve(&self) {
        let Some(path) = self.0.path() else { return };
        let copy = Path::new(path).with_extension("broken.db");
        if copy.exists() {
            eprintln!(
                "Unreadable thread. Kept the existing journal copy at {}",
                copy.display()
            );
            return;
        }
        let temp = copy.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
        let snapshot = || -> Result<()> {
            use std::os::unix::fs::OpenOptionsExt;
            std::fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .mode(0o600)
                .open(&temp)?;
            let saved = (|| -> Result<()> {
                self.0
                    .execute("VACUUM INTO ?", [temp.to_string_lossy().as_ref()])?;
                std::fs::hard_link(&temp, &copy)?;
                Ok(())
            })();
            let _ = std::fs::remove_file(&temp);
            saved
        };
        match snapshot() {
            Ok(()) => eprintln!(
                "Unreadable thread. Saved a journal copy at {}",
                copy.display()
            ),
            Err(e) => eprintln!("Unreadable thread. Could not copy journal: {e}"),
        }
    }

    pub fn fact<T: DeserializeOwned>(&self, name: &str) -> Result<Option<T>> {
        let query = "SELECT data FROM facts WHERE name = ?";
        let row = self.0.query_row(query, [name], |r| r.get::<_, String>(0));
        Ok(row
            .optional()?
            .map(|r| serde_json::from_str(&r))
            .transpose()?)
    }

    pub fn learn(&self, name: &str, fact: &impl Serialize) -> Result<()> {
        let data = serde_json::to_string(fact)?;
        let change = "INSERT INTO facts VALUES (?1, ?2) ON CONFLICT DO UPDATE SET data = ?2";
        self.0.execute(change, params![name, data])?;
        Ok(())
    }

    pub fn close(&self, chat: &str, at: Time) -> Result<()> {
        let change = "UPDATE chats SET closed = ? WHERE id = ?";
        self.0.execute(change, params![at as i64, chat])?;
        Ok(())
    }

    pub fn closed<T: DeserializeOwned>(&self, chat: &str) -> Result<T> {
        let row: String = self.0.query_row(
            "SELECT data FROM chats WHERE id = ? AND closed IS NOT NULL",
            [chat],
            |r| r.get(0),
        )?;
        Ok(serde_json::from_str(&row)?)
    }

    /// None: there is no closed chat of this name.
    pub fn reopen<T: DeserializeOwned>(&self, chat: &str) -> Result<Option<T>> {
        let change =
            "UPDATE chats SET closed = NULL WHERE id = ? AND closed IS NOT NULL RETURNING data";
        let row = self.0.query_row(change, [chat], |r| r.get::<_, String>(0));
        Ok(row
            .optional()?
            .map(|r| serde_json::from_str(&r))
            .transpose()?)
    }

    pub fn remove(&self, chat: &str) -> Result<()> {
        self.0.execute("DELETE FROM chats WHERE id = ?", [chat])?;
        Ok(())
    }

    /// Everything done by `write` is there after a crash, or nothing of it.
    pub fn save(&mut self, write: impl FnOnce(&Writer) -> Result<()>) -> Result<()> {
        let writer = Writer(self.0.transaction()?);
        write(&writer)?;
        Ok(writer.0.commit()?)
    }
}

pub struct Writer<'a>(Transaction<'a>);

impl Writer<'_> {
    pub fn chat(&self, id: &str, data: &impl Serialize) -> Result<()> {
        let data = serde_json::to_string(data)?;
        let change =
            "INSERT INTO chats (id, data) VALUES (?1, ?2) ON CONFLICT DO UPDATE SET data = ?2";
        let mut change = self.0.prepare_cached(change)?;
        change.execute(params![id, data])?;
        Ok(())
    }

    /// Store the name of a closed session in the same transaction. An
    /// existing conversation retains its original closure time and items.
    pub fn closed(&self, id: &str, data: &impl Serialize, at: Time) -> Result<()> {
        let data = serde_json::to_string(data)?;
        let change = "INSERT INTO chats (id,data,closed) VALUES (?1,?2,?3) ON CONFLICT DO UPDATE SET data=?2 WHERE closed IS NOT NULL";
        anyhow::ensure!(
            self.0.execute(change, params![id, data, at as i64])? == 1,
            "Session is already open"
        );
        Ok(())
    }

    /// Forgets the items from this one on.
    pub fn cut(&self, chat: &str, place: usize) -> Result<()> {
        let change = "DELETE FROM items WHERE chat = ? AND place >= ?";
        let mut change = self.0.prepare_cached(change)?;
        change.execute(params![chat, place as i64])?;
        Ok(())
    }

    pub fn item(&self, chat: &str, place: usize, item: &Item) -> Result<()> {
        let data = serde_json::to_string(item)?;
        let change = "INSERT INTO items VALUES (?1, ?2, ?3) ON CONFLICT DO UPDATE SET data = ?3";
        let mut change = self.0.prepare_cached(change)?;
        change.execute(params![chat, place as i64, data])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use talk::{Body, Item};

    fn item(id: &str) -> Item {
        Item {
            id: id.into(),
            at: 1,
            end: None,
            over: false,
            body: Body::Text { text: id.into() },
        }
    }

    fn file(name: &str) -> std::path::PathBuf {
        let folder = std::env::temp_dir().join(format!("hn-journal-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        folder.join("journal.db")
    }

    #[test]
    fn a_private_journal_repairs_old_modes_and_rejects_an_aliased_sidecar() {
        use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
        let path = file("private");
        let parent = path.parent().unwrap();
        std::fs::write(&path, "").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        let db = Journal::open(&path).unwrap();
        for name in ["journal.db", "journal.db-wal", "journal.db-shm"] {
            assert_eq!(
                std::fs::metadata(parent.join(name)).unwrap().mode() & 0o777,
                0o600
            );
        }
        drop(db);
        let other = parent.join("shop");
        std::fs::write(&other, "unchanged").unwrap();
        std::fs::set_permissions(&other, std::fs::Permissions::from_mode(0o644)).unwrap();
        let wal = parent.join("journal.db-wal");
        symlink(&other, &wal).unwrap();
        assert!(Journal::open(&path).is_err());
        std::fs::remove_file(&wal).unwrap();
        std::fs::hard_link(&other, &wal).unwrap();
        assert!(Journal::open(&path).is_err());
        assert_eq!(std::fs::metadata(&other).unwrap().mode() & 0o777, 0o644);
        assert_eq!(std::fs::read_to_string(other).unwrap(), "unchanged");
        std::fs::remove_dir_all(parent).unwrap();
    }

    #[test]
    fn what_was_saved_is_there_and_half_a_save_is_not() {
        let file = file("save");
        let mut j = Journal::open(&file).unwrap();
        j.save(|w| {
            w.chat("a", &json!({"id": "a"}))?;
            for n in 0..3 {
                w.item("a", n, &item(&format!("i{n}")))?;
            }
            Ok(())
        })
        .unwrap();
        let broken = j.save(|w| {
            w.cut("a", 0)?;
            bail!("no")
        });
        assert!(broken.is_err());
        j.save(|w| {
            w.cut("a", 2)?;
            w.item("a", 1, &item("new"))
        })
        .unwrap();
        drop(j);
        let j = Journal::open(&file).unwrap();
        assert_eq!(
            j.records::<Value>(false, |_, _| true).unwrap(),
            [json!({"id": "a"})]
        );
        assert_eq!(j.items("a").unwrap().unwrap(), [item("i0"), item("new")]);
        j.remove("a").unwrap();
        assert_eq!(
            (
                j.items("a").unwrap().unwrap(),
                j.records::<Value>(false, |_, _| true).unwrap()
            ),
            (vec![], vec![])
        );
        assert_eq!(j.fact::<u32>("x").unwrap(), None);
        j.learn("x", &1).unwrap();
        j.learn("x", &2).unwrap();
        assert_eq!(j.fact("x").unwrap(), Some(2));
        std::fs::remove_dir_all(file.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_closed_chat_is_out_of_the_way_and_comes_back_whole() {
        let file = file("close");
        // Written before chats could be closed.
        let db = Connection::open(&file).unwrap();
        db.execute_batch(STEPS[0]).unwrap();
        db.pragma_update(None, "user_version", 1).unwrap();
        drop(db);
        let mut j = Journal::open(&file).unwrap();
        j.save(|w| {
            w.chat("a", &json!({"id": "a"}))?;
            w.item("a", 0, &item("i"))
        })
        .unwrap();
        assert_eq!(j.reopen::<Value>("a").unwrap(), None);
        j.close("a", 5).unwrap();
        assert_eq!(
            j.records::<Value>(false, |_, _| true).unwrap(),
            Vec::<Value>::new()
        );
        assert_eq!(j.reopen("a").unwrap(), Some(json!({"id": "a"})));
        assert_eq!(
            j.records::<Value>(false, |_, _| true).unwrap(),
            [json!({"id": "a"})]
        );
        assert_eq!(j.items("a").unwrap().unwrap(), [item("i")]);
        std::fs::remove_dir_all(file.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_journal_of_a_newer_app_is_left_alone() {
        let file = file("newer");
        drop(Journal::open(&file).unwrap());
        let db = Connection::open(&file).unwrap();
        db.pragma_update(None, "user_version", STEPS.len() as u32 + 1)
            .unwrap();
        assert!(Journal::open(&file).is_err());
        std::fs::remove_dir_all(file.parent().unwrap()).unwrap();
    }
}

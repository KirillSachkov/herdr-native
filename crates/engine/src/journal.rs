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
        let mut db = Connection::open(file)?;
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

    /// Those that are not closed.
    pub fn chats<T: DeserializeOwned>(&self) -> Result<Vec<T>> {
        let query = "SELECT data FROM chats WHERE closed IS NULL";
        let mut all = self.0.prepare(query)?;
        let rows = all.query_map([], |r| r.get::<_, String>(0))?;
        rows.map(|r| Ok(serde_json::from_str(&r?)?)).collect()
    }

    /// Those that are closed.
    pub fn closed<T: DeserializeOwned>(&self) -> Result<Vec<T>> {
        let query = "SELECT data FROM chats WHERE closed IS NOT NULL";
        let mut all = self.0.prepare(query)?;
        let rows = all.query_map([], |r| r.get::<_, String>(0))?;
        rows.map(|r| Ok(serde_json::from_str(&r?)?)).collect()
    }

    pub fn items(&self, chat: &str) -> Result<Vec<Item>> {
        let query = "SELECT data FROM items WHERE chat = ? ORDER BY place";
        let mut all = self.0.prepare_cached(query)?;
        let rows = all.query_map([chat], |r| r.get::<_, String>(0))?;
        rows.map(|r| Ok(serde_json::from_str(&r?)?)).collect()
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
        assert_eq!(j.chats::<Value>().unwrap(), [json!({"id": "a"})]);
        assert_eq!(j.items("a").unwrap(), [item("i0"), item("new")]);
        j.remove("a").unwrap();
        assert_eq!(
            (j.items("a").unwrap(), j.chats::<Value>().unwrap()),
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
        assert_eq!(j.chats::<Value>().unwrap(), Vec::<Value>::new());
        assert_eq!(j.reopen("a").unwrap(), Some(json!({"id": "a"})));
        assert_eq!(j.chats::<Value>().unwrap(), [json!({"id": "a"})]);
        assert_eq!(j.items("a").unwrap(), [item("i")]);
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

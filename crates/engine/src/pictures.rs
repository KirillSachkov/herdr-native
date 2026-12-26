//! Pictures that came inside of conversations are files here. One that no
//! conversation has any more is taken away; what the person pasted has no other
//! copy and lies elsewhere.

use crate::Home;
use rusqlite::{Connection, OpenFlags};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, SystemTime};

/// They stay so long after they were made.
const STAY: Duration = Duration::from_secs(14 * 24 * 3_600);

/// Beside the engine, which nobody has to wait for.
pub fn tidy(home: &Home) {
    let (folder, journal) = (home.pictures(), home.journal());
    thread::spawn(move || {
        if let Err(e) = clear(&folder, &journal, SystemTime::now()) {
            eprintln!("pictures: {e:#}");
        }
    });
}

fn clear(folder: &Path, journal: &Path, now: SystemTime) -> anyhow::Result<()> {
    let is_old = |file: &PathBuf| {
        let made = file.metadata().and_then(|m| m.modified());
        made.is_ok_and(|made| now.duration_since(made).is_ok_and(|age| age > STAY))
    };
    let all = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let old: Vec<PathBuf> = all.map(|f| f.path()).filter(is_old).collect();
    if old.is_empty() {
        return Ok(());
    }
    let db = Connection::open_with_flags(journal, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let named = "SELECT data FROM items WHERE instr(data, '/pictures/') > 0
        UNION ALL SELECT data FROM chats WHERE instr(data, '/pictures/') > 0";
    let mut named = db.prepare(named)?;
    let mut rows = named.query([])?;
    let mut needed = HashSet::new();
    while let Some(row) = rows.next()? {
        for rest in row.get_ref(0)?.as_str()?.split("/pictures/").skip(1) {
            let name = rest.split(['"', '\\', '/']).next().unwrap_or(rest);
            needed.insert(name.to_owned());
        }
    }
    for file in old {
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        if !needed.contains(&*name) {
            std::fs::remove_file(&file)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::journal::Journal;
    use talk::{Body, Item, Message, Reached, Said};

    #[test]
    fn a_picture_nobody_has_is_taken_away_after_two_weeks() {
        let root = std::env::temp_dir().join(format!("hn-pictures-{}", std::process::id()));
        let folder = root.join("pictures");
        std::fs::create_dir_all(&folder).unwrap();
        let file = |name: &str| folder.join(name);
        for name in ["needed.png", "waits.png", "nobodys.png"] {
            std::fs::write(file(name), "x").unwrap();
        }
        let path = |name: &str| file(name).to_string_lossy().into_owned();
        let mut journal = Journal::open(&root.join("journal")).unwrap();
        let said = Said {
            transition: None,
            text: String::new(),
            files: vec![path("needed.png")],
            mid: false,
            reached: Reached::Taken,
            turn: None,
        };
        let item = Item {
            id: "u".into(),
            at: 1,
            end: None,
            over: false,
            body: Body::User(said),
        };
        let waits = Message {
            files: vec![path("waits.png")],
            ..Message::default()
        };
        let save = journal.save(|to| {
            to.chat("c", &waits)?;
            to.item("c", 0, &item)
        });
        save.unwrap();
        let clear = |days: u64| {
            let now = SystemTime::now() + Duration::from_secs(days * 24 * 3_600);
            clear(&folder, &root.join("journal"), now).unwrap();
            std::fs::read_dir(&folder).unwrap().count()
        };
        assert_eq!((clear(13), clear(15)), (3, 2));
        assert!(file("needed.png").exists() && file("waits.png").exists());
        std::fs::remove_dir_all(root).unwrap();
    }
}

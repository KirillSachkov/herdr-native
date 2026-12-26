//! Folders, and texts that are read, edited and saved. The rules are those of
//! herdr-kit (`src/files.rs`): nobody's edit is ever written over unseen.

use encoding_rs::{UTF_16BE, UTF_16LE, WINDOWS_1251};
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use std::fs::{self, File};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

/// So many names of one folder are shown.
const MOST: usize = 3_000;
/// A longer text is shown by its beginning.
pub const LONG: u64 = 2 << 20;
const BEGINNING: u64 = 1 << 20;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub is_folder: bool,
    /// Git is told to leave it alone.
    pub ignored: bool,
}

/// What `inner`, a folder inside of `root`, holds: folders first.
pub fn folder(root: &Path, inner: &str) -> io::Result<Vec<Entry>> {
    let ignored = ignored(root);
    let mut all: Vec<Entry> = fs::read_dir(root.join(inner))?
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            if name == ".git" || name == ".DS_Store" {
                return None;
            }
            // Of a link: what it leads to.
            let kind = entry.file_type().ok()?;
            let is_folder = kind.is_dir() || kind.is_symlink() && entry.path().is_dir();
            let inner = Path::new(inner).join(&name);
            Some(Entry {
                ignored: ignored
                    .matched_path_or_any_parents(&inner, is_folder)
                    .is_ignore(),
                is_folder,
                name,
            })
        })
        .collect();
    all.sort_by_cached_key(|e| (!e.is_folder, e.name.to_lowercase(), e.name.clone()));
    all.truncate(MOST);
    Ok(all)
}

fn ignored(root: &Path) -> Gitignore {
    let mut rules = GitignoreBuilder::new(root);
    rules.add(root.join(".gitignore"));
    rules.build().unwrap_or_else(|_| Gitignore::empty())
}

/// What stands at a path. A folder: true.
pub fn stands(path: &Path) -> Option<bool> {
    fs::metadata(path).ok().map(|m| m.is_dir())
}

/// When a file was written and how long it is: enough to know that nothing changed.
pub type Stamp = (Option<SystemTime>, u64);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Text {
    pub text: String,
    /// Of these very bytes: a save goes only over them.
    pub version: String,
    pub size: u64,
    pub stamp: Stamp,
    /// Only its beginning.
    pub is_part: bool,
    /// How it is written, when not in UTF-8.
    pub letters: Option<&'static str>,
}

impl Text {
    /// Saving it would spoil the file.
    pub fn is_fixed(&self) -> bool {
        self.is_part || self.letters.is_some()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found {
    /// As it was.
    Same,
    Folder,
    Text(Text),
    /// Not a text.
    Other {
        size: u64,
        stamp: Stamp,
    },
}

/// `had`: the stamp of what is known of it. An error: there is no such file, or
/// it can't be read.
pub fn read(path: &Path, had: Option<Stamp>) -> io::Result<Found> {
    let about = fs::metadata(path)?;
    if about.is_dir() {
        return Ok(Found::Folder);
    }
    let (size, stamp) = (about.len(), (about.modified().ok(), about.len()));
    // A pipe or a device would never end.
    if !about.is_file() {
        return Ok(Found::Other { size: 0, stamp });
    }
    if had == Some(stamp) {
        return Ok(Found::Same);
    }
    // These are never edited as a text, whatever their letters. A `.key` may be one.
    if crate::kind(path).is_some_and(|kind| kind != crate::Kind::Other) {
        return Ok(Found::Other { size, stamp });
    }
    let is_part = size > LONG;
    let mut bytes = vec![];
    let most = if is_part { BEGINNING } else { u64::MAX };
    File::open(path)?.take(most).read_to_end(&mut bytes)?;
    if is_part && let Some(end) = bytes.iter().rposition(|b| *b == b'\n') {
        bytes.truncate(end + 1);
    }
    Ok(match decode(&bytes) {
        None => Found::Other { size, stamp },
        Some((text, letters)) => Found::Text(Text {
            text,
            version: version(&bytes),
            size,
            stamp,
            is_part,
            letters,
        }),
    })
}

fn version(bytes: &[u8]) -> String {
    let mut hash = DefaultHasher::new();
    bytes.hash(&mut hash);
    format!("{:x}-{}", hash.finish(), bytes.len())
}

/// A text, and how it is written when not in UTF-8. None: these are no letters.
pub fn decode(bytes: &[u8]) -> Option<(String, Option<&'static str>)> {
    for (mark, letters) in [(b"\xff\xfe", UTF_16LE), (b"\xfe\xff", UTF_16BE)] {
        if let Some(rest) = bytes.strip_prefix(mark) {
            return Some((letters.decode(rest).0.into_owned(), Some("UTF-16")));
        }
    }
    if bytes.iter().take(8_000).any(|b| *b == 0) {
        return None;
    }
    if let Ok(text) = std::str::from_utf8(bytes) {
        return Some((text.to_owned(), None));
    }
    // Old Windows programs write so. Signs no text has give away the rest.
    let strange = |b: &&u8| **b < 32 && !matches!(**b, b'\t' | b'\n' | b'\r' | 12 | 27);
    if bytes.iter().filter(strange).count() > bytes.len() / 200 {
        return None;
    }
    let text = WINDOWS_1251.decode_without_bom_handling(bytes).0;
    Some((text.into_owned(), Some("windows-1251")))
}

#[derive(Debug)]
pub enum NotSaved {
    /// Somebody wrote the file after it was read.
    Conflict,
    /// It is not there any more.
    Gone,
    Failed(io::Error),
}

impl From<io::Error> for NotSaved {
    fn from(error: io::Error) -> Self {
        Self::Failed(error)
    }
}

/// Writes a text over the version it was made from, or, with none, as a file
/// that is not there yet. Gives the new version and stamp.
pub fn save(path: &Path, text: &str, over: Option<&str>) -> Result<(String, Stamp), NotSaved> {
    match over {
        Some(over) => replace(path, text, over, || ())?,
        None => create(path, text)?,
    }
    let about = fs::metadata(path)?;
    let stamp = (about.modified().ok(), about.len());
    Ok((version(text.as_bytes()), stamp))
}

fn create(path: &Path, text: &str) -> Result<(), NotSaved> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let mut file = File::create_new(path).map_err(|e| match e.kind() {
        ErrorKind::AlreadyExists => NotSaved::Conflict,
        _ => NotSaved::Failed(e),
    })?;
    let done = file
        .write_all(text.as_bytes())
        .and_then(|_| file.sync_all());
    if done.is_err() {
        let _ = fs::remove_file(path);
    }
    Ok(done?)
}

/// `meanwhile`: what happens while the disk is busy, in a test.
fn replace(path: &Path, text: &str, over: &str, meanwhile: impl Fn()) -> Result<(), NotSaved> {
    let is_same = |path: &Path| match fs::read(path) {
        Err(e) if e.kind() == ErrorKind::NotFound => Err(NotSaved::Gone),
        Err(e) => Err(e.into()),
        Ok(bytes) if version(&bytes) == over => Ok(()),
        Ok(_) => Err(NotSaved::Conflict),
    };
    is_same(path)?;
    // A link stays a link: what it leads to is replaced.
    let path = path.canonicalize()?;
    let beside = beside(&path);
    let written = || -> io::Result<()> {
        let mut file = File::create(&beside)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        fs::set_permissions(&beside, fs::metadata(&path)?.permissions())
    };
    let done = written().map_err(NotSaved::from).and_then(|()| {
        meanwhile();
        // An agent may have written while the disk took its time.
        is_same(&path)?;
        Ok(fs::rename(&beside, &path)?)
    });
    if done.is_err() {
        let _ = fs::remove_file(&beside);
    }
    done
}

fn beside(path: &Path) -> PathBuf {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let count = COUNT.fetch_add(1, Ordering::Relaxed);
    path.with_file_name(format!(".{name}.{}-{count}.new", std::process::id()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(path: &Path) -> Text {
        match read(path, None).unwrap() {
            Found::Text(text) => text,
            other => panic!("{other:?}"),
        }
    }

    fn put(folder: &tempfile::TempDir, name: &str, bytes: impl AsRef<[u8]>) -> PathBuf {
        let path = folder.path().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, bytes).unwrap();
        path
    }

    #[test]
    fn a_document_is_no_text_even_when_it_is_written_in_letters() {
        let root = tempfile::tempdir().unwrap();
        let is_text = |name| {
            let path = put(&root, name, "{\\rtf1 letters}");
            matches!(read(&path, None).unwrap(), Found::Text(_))
        };
        assert!(!is_text("a.rtf") && !is_text("a.pdf") && !is_text("a.png"));
        // A key of a server, not slides of Keynote.
        assert!(is_text("a.key") && is_text("a.csv") && is_text("a.ipynb"));
    }

    #[test]
    fn a_folder_has_its_folders_first_and_tells_what_git_leaves_alone() {
        let root = tempfile::tempdir().unwrap();
        for name in [
            "b.rs",
            "A.rs",
            "zoo/x",
            "out/x",
            ".git/x",
            ".DS_Store",
            ".env",
            "src/gen/x",
        ] {
            put(&root, name, "");
        }
        put(&root, ".gitignore", "out\n/src/gen\n");
        let names = |inner| {
            let all = folder(root.path(), inner).unwrap();
            let name = |e: Entry| format!("{}{}", e.name, if e.ignored { " –" } else { "" });
            all.into_iter().map(name).collect::<Vec<_>>()
        };
        assert_eq!(
            names(""),
            ["out –", "src", "zoo", ".env", ".gitignore", "A.rs", "b.rs"]
        );
        assert_eq!(names("src"), ["gen –"]);
        assert_eq!(names("src/gen"), ["x –"]);
        assert!(folder(root.path(), "none").is_err());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(root.path().join("zoo"), root.path().join("y")).unwrap();
            assert_eq!(names("")[2], "y");
        }
    }

    #[test]
    fn a_text_says_how_it_is_written_and_what_is_no_text() {
        let root = tempfile::tempdir().unwrap();
        let plain = put(&root, "a", "раз\n");
        let was = text(&plain);
        assert_eq!((was.text.as_str(), was.is_fixed()), ("раз\n", false));
        assert_eq!(read(&plain, Some(was.stamp)).unwrap(), Found::Same);
        fs::write(&plain, "раз и два\n").unwrap();
        assert_ne!(read(&plain, Some(was.stamp)).unwrap(), Found::Same);
        let old = text(&put(&root, "old", b"\xe4\xe0"));
        assert_eq!(
            (old.text.as_str(), old.letters),
            ("да", Some("windows-1251"))
        );
        let wide = text(&put(&root, "wide", b"\xff\xfeh\0i\0"));
        assert_eq!((wide.text.as_str(), wide.letters), ("hi", Some("UTF-16")));
        assert!(wide.is_fixed());
        let other = |path: &Path| matches!(read(path, None).unwrap(), Found::Other { .. });
        assert!(other(&put(&root, "bin", b"a\0b")));
        assert!(other(&put(&root, "noise", b"\x01\x02\xff\x03")));
        assert_eq!(read(root.path(), None).unwrap(), Found::Folder);
        assert_eq!(
            read(&root.path().join("no"), None).unwrap_err().kind(),
            ErrorKind::NotFound
        );
        #[cfg(unix)]
        assert!(other(Path::new("/dev/zero")));
    }

    #[test]
    fn a_long_text_is_shown_by_its_beginning_in_whole_lines() {
        let root = tempfile::tempdir().unwrap();
        let long = text(&put(&root, "log", "строка\n".repeat(200_000)));
        assert!(long.is_part && long.is_fixed() && long.size > LONG);
        assert!(long.text.len() as u64 <= BEGINNING && long.text.ends_with("строка\n"));
    }

    #[test]
    fn a_save_goes_only_over_what_was_read() {
        let root = tempfile::tempdir().unwrap();
        let path = put(&root, "a", "one");
        let one = text(&path).version;
        let (two, stamp) = save(&path, "two", Some(&one)).unwrap();
        assert_eq!(
            (text(&path).version, text(&path).stamp),
            (two.clone(), stamp)
        );
        // An agent was here.
        fs::write(&path, "agent").unwrap();
        assert!(matches!(
            save(&path, "mine", Some(&two)),
            Err(NotSaved::Conflict)
        ));
        assert_eq!(fs::read_to_string(&path).unwrap(), "agent");
        let agent = text(&path).version;
        // Also one that comes while the disk is busy.
        let raced = replace(&path, "mine", &agent, || fs::write(&path, "again").unwrap());
        assert!(matches!(raced, Err(NotSaved::Conflict)));
        assert_eq!(fs::read_to_string(&path).unwrap(), "again");
        fs::remove_file(&path).unwrap();
        assert!(matches!(
            save(&path, "mine", Some(&agent)),
            Err(NotSaved::Gone)
        ));
        // Nothing is left of the tries.
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 0);
    }

    #[test]
    fn a_new_file_brings_its_folders_and_takes_no_place() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("a/b/new");
        save(&path, "one", None).unwrap();
        assert!(matches!(save(&path, "two", None), Err(NotSaved::Conflict)));
        assert_eq!(fs::read_to_string(&path).unwrap(), "one");
    }

    #[test]
    #[cfg(unix)]
    fn a_save_keeps_the_rights_and_the_link() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let root = tempfile::tempdir().unwrap();
        let (path, link) = (put(&root, "run", "a"), root.path().join("link"));
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        symlink(&path, &link).unwrap();
        save(&link, "b", Some(&text(&link).version)).unwrap();
        assert!(link.is_symlink());
        assert_eq!(fs::read_to_string(&path).unwrap(), "b");
        assert_eq!(path.metadata().unwrap().permissions().mode() & 0o777, 0o755);
        // A folder nothing can be written to: why, and no half of a file.
        let closed = root.path().join("closed");
        fs::create_dir(&closed).unwrap();
        fs::write(closed.join("a"), "a").unwrap();
        fs::set_permissions(&closed, fs::Permissions::from_mode(0o555)).unwrap();
        let version = text(&closed.join("a")).version;
        let refused = save(&closed.join("a"), "b", Some(&version));
        // Root may write everywhere.
        if unsafe { libc_uid() } != 0 {
            assert!(matches!(refused, Err(NotSaved::Failed(_))));
            assert_eq!(fs::read_to_string(closed.join("a")).unwrap(), "a");
        }
        fs::set_permissions(&closed, fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[cfg(unix)]
    unsafe fn libc_uid() -> u32 {
        unsafe extern "C" {
            fn getuid() -> u32;
        }
        unsafe { getuid() }
    }
}

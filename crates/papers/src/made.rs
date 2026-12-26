//! What a file that is no plain text is made into: something the window can
//! draw. It knows pictures, tables, pages and Markdown, and nothing else.
//! Programs that may be missing (ffmpeg, those of macOS) only add to it.
//! After herdr-kit, `src/view.rs` at a473c25 (MIT).

use crate::disk::Stamp;
use crate::{Pages, Table, office, tables, tools};
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// How a file is shown that has no text to edit, or has a look besides it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Picture,
    Pdf,
    Sheet,
    /// A document that is told in Markdown.
    Page,
    Video,
    Sound,
    Font,
    Archive,
    Base,
    /// Only the preview of the system knows it.
    Other,
}

/// Why there is nothing to show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Why {
    Gone,
    Shut(String),
    /// By a password, or it is no such file at all.
    Locked,
    Password,
    NotSuch,
    Damaged,
    Empty,
    OnlyMac,
    /// Nothing on this computer can show it.
    Nothing,
    /// Nothing can play it without ffmpeg.
    Mute,
    Long,
}

impl From<io::Error> for Why {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            ErrorKind::NotFound => Self::Gone,
            _ => Self::Shut(error.to_string()),
        }
    }
}

pub enum Made {
    Tables(Vec<Table>),
    /// Markdown; its pictures are named by their whole paths.
    Page(String),
    Pages(Pages),
    Picture(PathBuf),
    /// How long it is, in seconds.
    Sound(Option<f64>),
    Film(Film),
}

/// What of a film can be seen without playing it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Film {
    /// A large one of its beginning, and a sheet of small ones if it is long enough.
    pub shots: Vec<PathBuf>,
    pub seconds: Option<f64>,
}

fn end(path: &Path) -> String {
    let end = path.extension().unwrap_or_default();
    end.to_string_lossy().to_lowercase()
}

/// Of a file that is never shown as text. None: it is read as text first.
pub fn kind(path: &Path) -> Option<Kind> {
    Some(match end(path).as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "ico" | "tif" | "tiff" | "heic"
        | "heif" | "avif" => Kind::Picture,
        "pdf" => Kind::Pdf,
        "xlsx" | "xlsm" | "xlsb" | "xls" | "ods" => Kind::Sheet,
        "docx" | "docm" | "pptx" | "pptm" | "doc" | "rtf" | "odt" => Kind::Page,
        "mp4" | "m4v" | "mov" | "webm" | "mkv" | "avi" | "mpg" | "mpeg" | "ogv" | "wmv" | "flv"
        | "3gp" => Kind::Video,
        "mp3" | "wav" | "m4a" | "aac" | "flac" | "ogg" | "opus" | "aif" | "aiff" => Kind::Sound,
        "ttf" | "otf" | "ttc" => Kind::Font,
        "zip" | "jar" | "tar" | "tgz" | "gz" | "bz2" | "xz" => Kind::Archive,
        "sqlite" | "sqlite3" | "db" => Kind::Base,
        "key" | "numbers" | "pages" | "psd" | "ppt" => Kind::Other,
        _ => return None,
    })
}

/// How a text can be shown besides its letters.
pub fn look(path: &Path) -> Option<Kind> {
    match end(path).as_str() {
        "csv" | "tsv" => Some(Kind::Sheet),
        "ipynb" | "mmd" | "mermaid" => Some(Kind::Page),
        _ => None,
    }
}

/// Where what is made of this version of a file lies. `all`: the folder for all
/// of them; those nobody asked for in a week go.
pub fn parts(all: &Path, path: &Path, stamp: Stamp) -> io::Result<PathBuf> {
    let mut hash = DefaultHasher::new();
    (path, stamp, env!("CARGO_PKG_VERSION")).hash(&mut hash);
    let to = all.join(format!("{:016x}", hash.finish()));
    if !to.exists() {
        fs::create_dir_all(&to)?;
        let old = |e: &fs::DirEntry| {
            let since = e.metadata().and_then(|m| m.modified()).ok();
            let since = since.and_then(|t| t.elapsed().ok());
            since.is_some_and(|t| t > Duration::from_secs(7 * 86_400))
        };
        for entry in fs::read_dir(all)?.flatten().filter(old) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
    Ok(to)
}

/// `text`: as it is in the editor, when the disk does not have it yet.
/// `parts`: a folder of this version of the file.
pub fn make(path: &Path, kind: Kind, text: Option<&str>, parts: &Path) -> Result<Made, Why> {
    let end = end(path);
    let quick = || tools::quick(path, parts).map(Made::Picture);
    match (kind, end.as_str()) {
        (Kind::Picture, "heic" | "heif" | "avif") => {
            tools::familiar(path, parts).map(Made::Picture)
        }
        (Kind::Picture, _) => Ok(Made::Picture(path.to_owned())),
        (Kind::Pdf, _) => Pages::open(path).map(Made::Pages),
        (Kind::Sheet, "csv" | "tsv") => {
            let table = match text {
                Some(text) => tables::words(text, end == "tsv"),
                None => tables::text(path, end == "tsv")?,
            };
            Ok(Made::Tables(vec![table]))
        }
        (Kind::Sheet, _) => tables::book(path).map(Made::Tables),
        (Kind::Page, "ipynb") => {
            let read = match text {
                Some(text) => text.as_bytes().to_vec(),
                None => fs::read(path)?,
            };
            office::notebook(&read, parts).map(Made::Page)
        }
        (Kind::Page, "mmd" | "mermaid") => {
            let text = match text {
                Some(text) => text.to_owned(),
                None => fs::read_to_string(path)?,
            };
            let runs = text.split(|c| c != '`').map(str::len);
            let fence = "`".repeat(runs.max().unwrap_or(0).max(2) + 1);
            let text = text.trim();
            Ok(Made::Page(format!("{fence}mermaid\n{text}\n{fence}")))
        }
        (Kind::Page, "pptx" | "pptm") => office::slides(path, parts).map(Made::Page),
        (Kind::Page, "doc" | "rtf" | "odt") => {
            let path = tools::anew(path, parts)?;
            office::document(&path, parts).map(Made::Page)
        }
        (Kind::Page, _) => office::document(path, parts).map(Made::Page),
        (Kind::Archive, "zip" | "jar") => tables::zip(path).map(|t| Made::Tables(vec![t])),
        (Kind::Archive, _) => tables::tar(path).map(|t| Made::Tables(vec![t])),
        (Kind::Base, _) => tables::base(path).map(Made::Tables).or_else(|_| quick()),
        (Kind::Sound, _) => Ok(Made::Sound(tools::seconds(path))),
        // The window asks for a specimen itself: it depends on its colours.
        (Kind::Video, _) => tools::film(path, parts).map(Made::Film),
        (Kind::Font | Kind::Other, _) => quick(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_known_by_its_end() {
        let of = |name: &str| kind(Path::new(name));
        assert_eq!(of("a.PNG"), Some(Kind::Picture));
        assert_eq!(of("shop.tar.gz"), Some(Kind::Archive));
        assert_eq!(of("a.rs"), None);
        assert_eq!(of("Makefile"), None);
        // These are texts first.
        assert_eq!(of("a.csv"), None);
        assert_eq!(look(Path::new("a.CSV")), Some(Kind::Sheet));
        assert_eq!(look(Path::new("a.rs")), None);
    }

    #[test]
    fn a_diagram_is_a_page_with_nothing_else() {
        let path = Path::new("/w/shop/a.mmd");
        assert_eq!(look(path), Some(Kind::Page));
        let made = make(path, Kind::Page, Some("flowchart LR\nA[```] --> B\n"), path);
        let Ok(Made::Page(text)) = made else {
            panic!("no page");
        };
        assert_eq!(text, "````mermaid\nflowchart LR\nA[```] --> B\n````");
    }

    #[test]
    fn what_was_made_of_another_version_is_not_taken() {
        let all = tempfile::tempdir().unwrap();
        let path = Path::new("/w/shop/a.docx");
        let a = parts(all.path(), path, (None, 5)).unwrap();
        assert_eq!(a, parts(all.path(), path, (None, 5)).unwrap());
        assert_ne!(a, parts(all.path(), path, (None, 6)).unwrap());
        assert!(a.is_dir());
    }

    #[test]
    fn what_nobody_asked_for_in_a_week_goes() {
        let all = tempfile::tempdir().unwrap();
        let old = parts(all.path(), Path::new("/w/a.docx"), (None, 5)).unwrap();
        let week = std::time::SystemTime::now() - Duration::from_secs(8 * 86_400);
        fs::File::open(&old).unwrap().set_modified(week).unwrap();
        let new = parts(all.path(), Path::new("/w/b.docx"), (None, 5)).unwrap();
        assert_eq!((old.exists(), new.exists()), (false, true));
    }
}

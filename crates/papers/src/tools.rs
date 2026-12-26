//! Programs that are not a part of this one: those of macOS and ffmpeg. Each may
//! be missing, take too long or fail, and then something else is tried or said.

use crate::Why;
use std::ffi::OsStr;
use std::fs;
use std::io::{BufRead, BufReader, ErrorKind};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(20);

/// An app that was not started from a terminal does not see where Homebrew puts them.
pub(crate) fn tool(name: &str) -> PathBuf {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let more = ["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from);
    let mut all = std::env::split_paths(&path).chain(more);
    let found = all.find_map(|f| Some(f.join(name)).filter(|p| p.is_file()));
    found.unwrap_or(name.into())
}

/// Runs a program and hears it line by line.
pub fn lines(name: &str, args: &[&OsStr], mut hear: impl FnMut(&str)) -> Result<(), Why> {
    let mut program = Command::new(tool(name));
    program.args(args).stdin(Stdio::null());
    program.stdout(Stdio::piped()).stderr(Stdio::null());
    let mut child = program.spawn().map_err(|e| match e.kind() {
        ErrorKind::NotFound => Why::Nothing,
        _ => e.into(),
    })?;
    let out = child.stdout.take();
    let child = Arc::new(Mutex::new(child));
    let (done, ends) = mpsc::channel::<()>();
    let late = std::thread::spawn({
        let child = child.clone();
        move || {
            let late = ends.recv_timeout(WAIT) == Err(mpsc::RecvTimeoutError::Timeout);
            if late {
                let _ = child.lock().expect("a program").kill();
            }
            late
        }
    });
    let mut out = BufReader::new(out.expect("piped"));
    let mut line = vec![];
    while let Ok(1..) = out.read_until(b'\n', &mut line) {
        hear(String::from_utf8_lossy(&line).trim_end_matches(['\n', '\r']));
        line.clear();
    }
    let ended = loop {
        // Not held while it is waited for: it may have to be ended.
        if let Some(ended) = child.lock().expect("a program").try_wait()? {
            break ended;
        }
        std::thread::sleep(Duration::from_millis(2));
    };
    drop(done);
    if late.join().unwrap_or(false) {
        return Err(Why::Long);
    }
    match ended.success() {
        true => Ok(()),
        false => Err(Why::Damaged),
    }
}

fn run(name: &str, args: &[&OsStr]) -> Result<String, Why> {
    let mut all = String::new();
    lines(name, args, |line| {
        all += line;
        all.push('\n');
    })?;
    Ok(all)
}

/// What a program writes is taken only once it is whole.
fn made(to: PathBuf, write: impl FnOnce(&Path) -> Result<(), Why>) -> Result<PathBuf, Why> {
    if to.exists() {
        return Ok(to);
    }
    let name = to.file_name().unwrap_or_default().to_string_lossy();
    let part = to.with_file_name(format!("part-{name}"));
    let done = write(&part);
    let there = done.and_then(|()| Ok(fs::rename(&part, &to)?));
    if let Err(why) = there {
        let _ = fs::remove_file(&part);
        return Err(why);
    }
    Ok(to)
}

/// `.doc`, `.rtf` and `.odt` written anew as `.docx`: macOS knows how.
pub fn anew(path: &Path, parts: &Path) -> Result<PathBuf, Why> {
    fs::metadata(path)?;
    if !cfg!(target_os = "macos") {
        return Err(Why::OnlyMac);
    }
    made(parts.join("as.docx"), |to| {
        let convert = ["-convert", "docx", "-output"].map(OsStr::new);
        let args = [&convert[..], &[to.as_ref(), path.as_ref()]].concat();
        lines("textutil", &args, |_| ())
    })
}

/// A picture in a format the window does not know, made one it does.
pub fn familiar(path: &Path, parts: &Path) -> Result<PathBuf, Why> {
    fs::metadata(path)?;
    made(parts.join("as.png"), |to| {
        let format = ["-s", "format", "png"].map(OsStr::new);
        let args = [&format[..], &[path.as_ref(), "--out".as_ref(), to.as_ref()]].concat();
        // It says that all went well, too, when it wrote nothing.
        let sips = || lines("sips", &args, |_| ()).is_ok() && to.exists();
        if cfg!(target_os = "macos") && sips() {
            return Ok(());
        }
        let from = ["-v", "error", "-i"].map(OsStr::new);
        let one = ["-frames:v", "1", "-y"].map(OsStr::new);
        let args = [&from[..], &[path.as_ref()], &one[..], &[to.as_ref()]].concat();
        lines("ffmpeg", &args, |_| ()).map_err(|_| Why::Nothing)
    })
}

/// What Quick Look of macOS shows of a file: its first page, or what is in it.
pub fn quick(path: &Path, parts: &Path) -> Result<PathBuf, Why> {
    fs::metadata(path)?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let to = parts.join(format!("{name}.png"));
    if !to.exists() && cfg!(target_os = "macos") {
        let look = ["-t", "-s", "1600", "-o"].map(OsStr::new);
        let args = [&look[..], &[parts.as_ref(), path.as_ref()]].concat();
        lines("qlmanage", &args, |_| ()).map_err(|_| Why::Nothing)?;
    }
    if to.exists() {
        Ok(to)
    } else {
        Err(Why::Nothing)
    }
}

/// How long a sound or a film is.
pub fn seconds(path: &Path) -> Option<f64> {
    let ask = [
        "-v",
        "error",
        "-show_entries",
        "format=duration",
        "-of",
        "csv=p=0",
    ];
    let args = [&ask.map(OsStr::new)[..], &[path.as_ref()]].concat();
    let told = run("ffprobe", &args).ok();
    let long = told.and_then(|t| t.trim().parse().ok());
    let long = long.or_else(|| {
        let told = run("afinfo", &[path.as_ref()]).ok()?;
        let line = told
            .lines()
            .find_map(|l| l.trim().strip_prefix("estimated duration:"))?;
        line.trim().trim_end_matches("sec").trim().parse().ok()
    });
    long.filter(|s: &f64| s.is_finite() && *s >= 0.)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_that_is_missing_or_fails_says_so() {
        let words = |name: &str, args: &[&str]| {
            let args: Vec<&OsStr> = args.iter().map(OsStr::new).collect();
            run(name, &args)
        };
        assert_eq!(words("echo", &["a\nb"]), Ok("a\nb\n".into()));
        assert_eq!(words("no-such-program", &[]), Err(Why::Nothing));
        assert_eq!(words("false", &[]), Err(Why::Damaged));
    }

    #[test]
    fn half_of_a_file_is_never_taken_for_it() {
        let root = tempfile::tempdir().unwrap();
        let to = root.path().join("a.png");
        let fails = made(to.clone(), |part| {
            fs::write(part, "half")?;
            Err(Why::Long)
        });
        assert_eq!(fails, Err(Why::Long));
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 0);
        let write = |part: &Path| Ok(fs::write(part, "whole")?);
        assert_eq!(made(to.clone(), write), Ok(to.clone()));
        // It is made once.
        assert_eq!(made(to.clone(), |_| Err(Why::Long)), Ok(to));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn what_macos_knows_is_made_into_what_the_window_does() {
        let root = tempfile::tempdir().unwrap();
        let parts = root.path().join("parts");
        fs::create_dir(&parts).unwrap();
        let old = root.path().join("a.rtf");
        fs::write(&old, "{\\rtf1\\ansi Tea \\b hot\\b0 .}").unwrap();
        let path = anew(&old, &parts).unwrap();
        let told = crate::office::document(&path, &parts).unwrap();
        assert_eq!(told, "Tea **hot**.");

        let dot = resvg::tiny_skia::Pixmap::new(8, 6).unwrap();
        let png = root.path().join("a.png");
        dot.save_png(&png).unwrap();
        let photo = root.path().join("a.heic");
        let args = ["-s", "format", "heic"].map(OsStr::new);
        let args = [&args[..], &[png.as_ref(), "--out".as_ref(), photo.as_ref()]].concat();
        lines("sips", &args, |_| ()).unwrap();
        let shown = familiar(&photo, &parts).unwrap();
        assert!(fs::read(shown).unwrap().starts_with(b"\x89PNG"));
        let broken = root.path().join("b.heic");
        fs::write(&broken, "no").unwrap();
        let other = root.path().join("other");
        fs::create_dir(&other).unwrap();
        assert_eq!(familiar(&broken, &other), Err(Why::Nothing));
    }
}

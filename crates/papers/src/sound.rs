//! A sound that is played by a program of the computer. One at a time: another
//! one, or the last word of whoever plays it, ends it.

use crate::Why;
use crate::tools::tool;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;

/// The one that is heard, and its number.
static HEARD: Mutex<(u64, Option<Child>)> = Mutex::new((0, None));

pub struct Sound(u64);

/// Ends a player and waits for its end: no dead process stays behind.
fn hush(child: Option<Child>) {
    if let Some(mut child) = child {
        let _ = child.kill();
        let _ = child.wait();
    }
}

impl Sound {
    pub fn play(path: &Path) -> Result<Self, Why> {
        std::fs::metadata(path)?;
        let end = path.extension().unwrap_or_default().to_string_lossy();
        // The player of macOS knows the common ones, that of ffmpeg all.
        let common = ["mp3", "wav", "m4a", "aac", "flac", "aif", "aiff"];
        let own = common.contains(&&*end.to_lowercase());
        let start = |name: &str, args: &[&str]| {
            let mut player = Command::new(tool(name));
            player.args(args).arg(path);
            player.stdin(Stdio::null()).stdout(Stdio::null());
            player.stderr(Stdio::null()).spawn().ok()
        };
        let player = own.then(|| start("afplay", &[])).flatten();
        let all = ["-v", "error", "-nodisp", "-autoexit"];
        let player = player.or_else(|| start("ffplay", &all));
        Ok(Self::by(player.ok_or(Why::Mute)?))
    }

    /// By a player that is started already.
    pub fn by(player: Child) -> Self {
        let mut heard = HEARD.lock().expect("the sound");
        hush(heard.1.replace(player));
        heard.0 += 1;
        Self(heard.0)
    }

    /// None while it is heard. Then whether it was played to its end; one that
    /// gave way to another has ended well, too.
    pub fn end(&self) -> Option<Result<(), Why>> {
        let mut heard = HEARD.lock().expect("the sound");
        if heard.0 != self.0 {
            return Some(Ok(()));
        }
        let ended = match &mut heard.1 {
            Some(player) => player.try_wait().ok()??,
            None => return Some(Ok(())),
        };
        heard.1 = None;
        Some(ended.success().then_some(()).ok_or(Why::Damaged))
    }
}

impl Drop for Sound {
    fn drop(&mut self) {
        let mut heard = HEARD.lock().expect("the sound");
        if heard.0 == self.0 {
            hush(heard.1.take());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn player(program: &str, args: &[&str]) -> Sound {
        Sound::by(Command::new(program).args(args).spawn().unwrap())
    }

    fn end(sound: &Sound) -> Result<(), Why> {
        let till = Instant::now() + Duration::from_secs(8);
        loop {
            if let Some(end) = sound.end() {
                return end;
            }
            assert!(Instant::now() < till);
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[cfg(unix)]
    #[test]
    fn one_sound_is_heard_at_a_time_and_none_after_it_is_left() {
        let pid = || HEARD.lock().unwrap().1.as_ref().map(|p| p.id() as i32);
        let alive = |pid| unsafe { libc::kill(pid, 0) } == 0;
        let first = player("sleep", &["60"]);
        assert_eq!(first.end(), None);
        let one = pid().unwrap();
        let second = player("sleep", &["60"]);
        let two = pid().unwrap();
        assert!(!alive(one) && alive(two));
        assert_eq!(first.end(), Some(Ok(())));
        // The one that has given way leaves the other alone.
        drop(first);
        assert!(alive(two));
        drop(second);
        assert!(!alive(two) && pid().is_none());

        assert_eq!(end(&player("true", &[])), Ok(()));
        assert_eq!(end(&player("false", &[])), Err(Why::Damaged));
        let no = Sound::play(Path::new("/no/a.mp3"));
        assert_eq!(no.err(), Some(Why::Gone));
    }
}

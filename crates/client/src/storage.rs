//! Publish complete files inside a private profile. SQLite handles the journal.
use std::io::{self, Write};
use std::path::Path;
use tempfile::NamedTempFile;

fn staged(path: &Path, bytes: &[u8]) -> io::Result<NamedTempFile> {
    let dir = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let mut file = NamedTempFile::new_in(dir)?;
    file.write_all(bytes)?;
    Ok(file)
}

/// A reader can see either complete version, even with concurrent writers.
pub fn replace_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    staged(path, bytes)?.persist(path)?;
    Ok(())
}

/// Attachments and imports must never replace a file with the same name.
pub fn create_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    staged(path, bytes)?.persist_noclobber(path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::PermissionsExt};

    #[test]
    fn concurrent_replacements_are_whole_and_private() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("past.json");
        create_private(&path, b"first")?;
        assert!(create_private(&path, b"second").is_err());
        assert_eq!(fs::read(&path)?, b"first");
        let start = std::sync::Barrier::new(4);
        std::thread::scope(|scope| {
            for n in 1..=4 {
                let (path, start) = (&path, &start);
                scope.spawn(move || {
                    let data = vec![n; 65536];
                    start.wait();
                    for _ in 0..8 {
                        replace_private(path, &data).unwrap();
                        let seen = fs::read(path).unwrap();
                        assert_eq!(seen.len(), 65536);
                        assert!(seen.iter().all(|b| *b == seen[0]));
                    }
                });
            }
        });
        assert_eq!(path.metadata()?.permissions().mode() & 0o777, 0o600);
        assert!(replace_private(&path, b"latest").is_ok());
        let target = dir.path().join("folder");
        fs::create_dir(&target)?;
        assert!(replace_private(&target, b"cannot publish").is_err());
        assert_eq!(fs::read_dir(dir.path())?.count(), 2);
        Ok(())
    }

    #[test]
    fn a_redirected_lock_cannot_truncate_another_file() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let home = crate::Home::at(dir.path().join("engine"))?;
        let target = dir.path().join("shop");
        fs::write(&target, "keep")?;
        std::os::unix::fs::symlink(&target, home.lock())?;
        assert!(home.open_lock().is_err());
        assert_eq!(fs::read(&target)?, b"keep");
        Ok(())
    }
}

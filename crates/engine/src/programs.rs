//! Where the programs of the agents are.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

/// Where installers put them in the home folder. They come first: installers
/// put these before all others for the person's shell, and an older copy may be
/// on the PATH this process was started with.
const OWN: [&str; 6] = [
    ".local/bin",
    ".claude/local",
    ".bun/bin",
    ".volta/bin",
    ".npm-global/bin",
    ".cargo/bin",
];
const SHARED: [&str; 2] = ["/opt/homebrew/bin", "/usr/local/bin"];

pub fn find(name: &str) -> Option<PathBuf> {
    let home = std::env::home_dir().unwrap_or_default();
    if let Some(row) = agents::ACP.iter().find(|r| r.id == name || r.bin == name) {
        let path = std::env::var_os("PATH").unwrap_or_default();
        let dirs = row
            .dirs
            .iter()
            .filter_map(|s| s.strip_prefix("~/").map(|sub| home.join(sub)));
        let extra = row
            .dirs
            .iter()
            .filter(|s| s.starts_with('/'))
            .map(PathBuf::from);
        return dirs
            .chain(std::env::split_paths(&path))
            .chain(extra)
            .filter(|dir| std::env::var_os("STAND_IN_HOME").is_none() || dir.starts_with(&home))
            .map(|p| p.join(row.bin))
            .find(|p| p.is_absolute() && runs(p));
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    OWN.iter()
        .map(|d| home.join(d))
        .chain(std::env::split_paths(&path))
        .chain(SHARED.iter().map(PathBuf::from))
        .map(|d| d.join(name))
        .find(|p| p.is_absolute() && runs(p))
}

fn runs(file: &Path) -> bool {
    std::fs::metadata(file).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

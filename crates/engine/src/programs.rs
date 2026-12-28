//! Where the programs of the agents are.

#[cfg(unix)]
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

pub(crate) fn installer(row: &agents::AcpRow) -> Option<&'static str> {
    if client::wsl::current().is_some() {
        (!row.install.is_empty()).then_some(row.install)
    } else {
        row.installer()
    }
}

pub fn find(name: &str) -> Option<PathBuf> {
    if let Some(guest) = client::wsl::current() {
        let binary = agents::ACP
            .iter()
            .find(|row| row.id == name)
            .map_or(name, |row| row.bin);
        return guest.program(binary);
    }
    let home = std::env::home_dir().unwrap_or_default();
    if let Some(row) = agents::ACP.iter().find(|r| r.id == name || r.bin == name) {
        let path = std::env::var_os("PATH").unwrap_or_default();
        let dirs = row
            .dirs
            .iter()
            .filter_map(|s| s.strip_prefix("~/").map(|sub| home.join(sub)));
        let shared = row
            .dirs
            .iter()
            .filter(|s| s.starts_with('/'))
            .map(PathBuf::from);
        return dirs
            .chain(std::env::split_paths(&path))
            .chain(extra())
            .chain(shared)
            .filter(|dir| std::env::var_os("STAND_IN_HOME").is_none() || dir.starts_with(&home))
            .find_map(|dir| in_dir(&dir, row.bin));
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    OWN.iter()
        .map(|d| home.join(d))
        .chain(extra())
        .chain(std::env::split_paths(&path))
        .chain(SHARED.iter().map(PathBuf::from))
        .filter(|dir| {
            !cfg!(windows) || std::env::var_os("STAND_IN_HOME").is_none() || dir.starts_with(&home)
        })
        .find_map(|dir| in_dir(&dir, name))
}

#[cfg(unix)]
fn extra() -> std::iter::Empty<PathBuf> {
    std::iter::empty()
}

#[cfg(windows)]
fn extra() -> impl Iterator<Item = PathBuf> {
    [
        ("APPDATA", "npm"),
        ("LOCALAPPDATA", "Microsoft/WinGet/Links"),
        ("LOCALAPPDATA", "Volta/bin"),
        ("ProgramFiles", "nodejs"),
    ]
    .into_iter()
    .filter_map(|(var, folder)| std::env::var_os(var).map(|p| PathBuf::from(p).join(folder)))
}

#[cfg(windows)]
pub(crate) fn in_dir(dir: &Path, name: &str) -> Option<PathBuf> {
    windows_binary(dir, name, std::env::consts::ARCH)
}

#[cfg(any(windows, test))]
fn windows_binary(dir: &Path, name: &str, arch: &str) -> Option<PathBuf> {
    // Skip relative PATH entries and the extensionless POSIX shell files
    // laid down by npm next to its Windows command shims.
    if !dir.is_absolute() {
        return None;
    }
    let exe = dir.join(format!("{name}.exe"));
    if exe.is_file() {
        return Some(exe);
    }
    // The npm layout follows herdr-kit src/acp/known.rs at
    // ee91d78220cf5ca15662f83687308ade901e33b2 (MIT, licenses/herdr-kit-MIT.txt).
    // Prefer the process that owns the session to a command wrapper.
    let npm = match arch {
        "aarch64" => Some("arm64"),
        "x86_64" => Some("x64"),
        _ => None,
    };
    if name == "codex"
        && let Some(npm) = npm
    {
        let package = dir.join("node_modules/@openai/codex/node_modules/@openai");
        let binary = package.join(format!(
            "codex-win32-{npm}/vendor/{arch}-pc-windows-msvc/codex/codex.exe"
        ));
        if binary.is_file() {
            return Some(binary);
        }
    }
    ["cmd", "bat"]
        .into_iter()
        .map(|ext| dir.join(format!("{name}.{ext}")))
        .find(|path| path.is_file())
}

#[cfg(unix)]
pub(crate) fn in_dir(dir: &Path, name: &str) -> Option<PathBuf> {
    let path = dir.join(name);
    (path.is_absolute() && runs(&path)).then_some(path)
}

#[cfg(unix)]
fn runs(file: &Path) -> bool {
    std::fs::metadata(file).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_prefers_an_executable_then_an_npm_shim_and_never_a_shell_script() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("мой shop");
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("codex"), "sh").unwrap();
        let find = |arch| windows_binary(&dir, "codex", arch);
        assert_eq!(find("x86_64"), None);
        std::fs::write(dir.join("codex.cmd"), "cmd").unwrap();
        assert_eq!(find("x86_64"), Some(dir.join("codex.cmd")));
        for (arch, pkg) in [("x86_64", "x64"), ("aarch64", "arm64")] {
            let binary = dir.join(format!("node_modules/@openai/codex/node_modules/@openai/codex-win32-{pkg}/vendor/{arch}-pc-windows-msvc/codex/codex.exe"));
            std::fs::create_dir_all(binary.parent().unwrap()).unwrap();
            std::fs::write(&binary, "exe").unwrap();
            assert_eq!(find(arch), Some(binary));
            assert_eq!(windows_binary(&dir, "claude", arch), None);
        }
        std::fs::write(dir.join("codex.exe"), "exe").unwrap();
        assert_eq!(find("aarch64"), Some(dir.join("codex.exe")));
        assert!(windows_binary(Path::new("."), "codex", "aarch64").is_none());
    }

    #[cfg(windows)]
    #[test]
    fn windows_only_offers_native_install_commands() {
        let primary = ["claude", "codex"]
            .into_iter()
            .map(|name| talk::wire::builtin_install(name).unwrap());
        for command in primary.chain(agents::ACP.iter().filter_map(agents::AcpRow::installer)) {
            assert!(
                ["winget ", "npm ", "bun "]
                    .iter()
                    .any(|prefix| command.starts_with(prefix)),
                "{command}"
            );
            assert!(!command.contains('|'));
        }
    }
}

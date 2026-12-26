//! A file argument is a request to show it. Preserve the actual viewer
//! (including its arguments and exit status) for everything else.
use super::{CALLER, Home, Kit, Result, call};
use anyhow::{Context, bail, ensure};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

pub(super) const NAMES: &[&str] = &[
    "open",
    "code",
    "code-insiders",
    "cursor",
    "codium",
    "windsurf",
    "idea",
    "webstorm",
    "subl",
    "zed",
    "xdg-open",
];

fn locate(word: &str) -> Result<(PathBuf, Option<u32>)> {
    ensure!(!word.is_empty(), "Choose a file");
    let path = if word.starts_with("file://") {
        url::Url::parse(word)?
            .to_file_path()
            .ok()
            .context("Expected a local file URL")?
    } else {
        ensure!(
            !word.contains("://") && !word.starts_with("mailto:"),
            "Put the link in your answer"
        );
        std::path::absolute(word)?
    };
    let mut name = path.to_str().context("Expected a UTF-8 path")?;
    let mut line = None;
    for _ in 0..=2 {
        if Path::new(name).exists() {
            return Ok((name.into(), line));
        }
        let Some((rest, number)) = name.rsplit_once(':') else {
            break;
        };
        let Ok(at) = number.parse::<u32>() else { break };
        name = rest;
        line = Some(at.max(1));
    }
    bail!("Missing file: {word}")
}

pub(super) fn show(paths: &[String]) -> Result<Kit> {
    let (path, line) = locate(paths.first().context("Choose a file")?)?;
    Ok(Kit::Show {
        path: path.to_string_lossy().into_owned(),
        line,
        more: paths.len() > 1,
    })
}

fn viewer(name: &str) -> bool {
    let app = name.rsplit('/').next().unwrap_or(name).to_lowercase();
    matches!(
        app.trim_end_matches(".app"),
        "preview"
            | "textedit"
            | "finder"
            | "visual studio code"
            | "visual studio code - insiders"
            | "code"
            | "zed"
            | "vscodium"
            | "cursor"
            | "windsurf"
            | "webstorm"
            | "sublime text"
            | "intellij idea"
            | "quicktime player"
            | "safari"
            | "google chrome"
            | "google chrome canary"
            | "firefox"
            | "chromium"
            | "microsoft edge"
            | "opera"
            | "arc"
            | "dia"
            | "brave browser"
    )
}

fn file_request(name: &str, args: &[String]) -> Option<Kit> {
    let mut files = Vec::new();
    let mut tokens = args.iter();
    while let Some(token) = tokens.next() {
        if token.starts_with('-') {
            let switch = token.as_str();
            let accepted = match name {
                "xdg-open" => false,
                "open" if switch == "-a" => viewer(tokens.next()?),
                "open" => matches!(switch, "-g" | "-n" | "-e" | "-F" | "-R" | "-t"),
                _ => matches!(
                    switch,
                    "--goto"
                        | "-g"
                        | "--add"
                        | "-a"
                        | "--reuse-window"
                        | "-r"
                        | "--new-window"
                        | "-n"
                ),
            };
            if !accepted {
                return None;
            }
            continue;
        }
        let (path, _) = locate(token).ok()?;
        let ext = path
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase();
        if matches!(
            ext.as_str(),
            "dmg"
                | "app"
                | "mpkg"
                | "pkg"
                | "command"
                | "scpt"
                | "terminal"
                | "workflow"
                | "webloc"
                | "mobileconfig"
                | "prefpane"
                | "playground"
                | "xcworkspace"
                | "xcodeproj"
        ) {
            return None;
        }
        files.push(token.clone());
    }
    show(&files).ok()
}

pub fn dispatch(name: &str) {
    let Some(name) = Path::new(name)
        .file_name()
        .and_then(|f| f.to_str())
        .filter(|n| NAMES.contains(n))
    else {
        return;
    };
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if std::env::var_os(CALLER).is_some()
        && let Some(show) = file_request(name, &args)
    {
        match Home::find().and_then(|h| call(&h.engine()?, show)) {
            Ok(answer) => {
                println!("{answer}");
                std::process::exit(0)
            }
            Err(e) => eprintln!("Could not show the file here: {e}"),
        }
    }
    let this = std::env::current_exe().and_then(std::fs::canonicalize).ok();
    let path = std::env::var_os("PATH").unwrap_or_default();
    for dir in std::env::split_paths(&path) {
        let candidate = dir.join(name);
        if !candidate.is_file() || candidate.canonicalize().ok() == this {
            continue;
        }
        let error = Command::new(candidate).args(&args).exec();
        eprintln!("{name}: {error}");
        std::process::exit(126)
    }
    eprintln!("{name}: command not found");
    std::process::exit(127)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_request_for_a_file_uses_the_window() {
        let request = |name: &str, args: &str| {
            file_request(
                name,
                &args
                    .split_whitespace()
                    .map(str::to_owned)
                    .collect::<Vec<_>>(),
            )
        };
        for name in NAMES {
            assert!(matches!(
                request(name, "Cargo.toml:12:8"),
                Some(Kit::Show { line: Some(12), .. })
            ));
            for external in [
                "",
                "--wait Cargo.toml",
                "--install-extension Cargo.toml",
                "https://example.com",
                "mailto:a@example.com",
                "--extra Cargo.toml",
            ] {
                assert!(request(name, external).is_none());
            }
        }
        assert!(request("open", "-a Preview Cargo.toml").is_some());
        assert!(request("open", "-a Shop Cargo.toml").is_none());
        assert!(request("code", "--goto Cargo.toml:20").is_some());
    }
}

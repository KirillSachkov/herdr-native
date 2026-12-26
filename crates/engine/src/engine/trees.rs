//! Create a separate checkout without changing the branch under a running agent.
use crate::{Home, repo};
use anyhow::{Context, Result, bail, ensure};
use std::path::Path;
use std::time::Duration;

/// Local checkout hooks may run considerably longer than a git status.
pub(crate) const ADD_TIMEOUT: Duration = Duration::from_secs(600);

fn slug(title: &str) -> String {
    let mut plain = String::new();
    for c in title.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            plain.push(c);
        } else if let Some(n) = "абвгдеёжзийклмнопрстуфхцчшщъыьэюя"
            .chars()
            .position(|v| v == c)
        {
            plain.push_str(
                [
                    "a", "b", "v", "g", "d", "e", "yo", "zh", "z", "i", "y", "k", "l", "m", "n",
                    "o", "p", "r", "s", "t", "u", "f", "kh", "ts", "ch", "sh", "shch", "", "y", "",
                    "e", "yu", "ya",
                ][n],
            );
        } else {
            plain.push(' ');
        }
    }
    let mut pieces = plain.split_whitespace();
    let mut name = pieces
        .next()
        .unwrap_or("chat")
        .chars()
        .take(32)
        .collect::<String>();
    for piece in pieces {
        if name.len() + piece.len() >= 32 {
            break;
        }
        name.push('-');
        name.push_str(piece);
    }
    name
}

pub(crate) fn create(home: &Home, folder: &str, title: &str, from: Option<&str>) -> Result<String> {
    let root = Path::new(folder);
    ensure!(root.is_dir(), "The folder is gone: {folder}");
    let git = |args: &[&str]| {
        repo::run(root, args, &[0], Duration::from_secs(30)).map_err(|e| anyhow::anyhow!("{e:?}"))
    };
    let entries = git(&["worktree", "list", "--porcelain", "-z"])
        .with_context(|| format!("{folder} isn't a git repository"))?;
    let paths = entries
        .split('\0')
        .filter_map(|s| s.strip_prefix("worktree "))
        .collect::<Vec<_>>();
    let name = paths
        .first()
        .and_then(|p| Path::new(p).file_name())
        .context("No main checkout")?;
    let branches = git(&[
        "for-each-ref",
        "--format=%(refname)",
        "refs/heads",
        "refs/remotes",
    ])?;
    let (base, branch) = match from {
        Some(b) => {
            let reference = ["heads", "remotes"]
                .map(|kind| format!("refs/{kind}/{b}"))
                .into_iter()
                .find(|full| branches.lines().any(|r| r == full))
                .with_context(|| format!("There is no branch {b}"))?;
            (reference, Some(b.to_string()))
        }
        None => ("HEAD".to_string(), client::place::branch(folder)),
    };
    let hash = git(&["rev-parse", "--verify", &format!("{base}^{{commit}}")])
        .context("The repository has no commits yet")?;
    let shared = std::env::home_dir()
        .map(|p| p.join("Worktrees"))
        .filter(|p| p.is_dir());
    let dir = shared
        .unwrap_or_else(|| home.path().join("worktrees"))
        .join(name);
    std::fs::create_dir_all(&dir)?;
    let dir = dir.canonicalize()?;
    let disk = std::fs::read_dir(&dir)?
        .flatten()
        .map(|f| f.file_name().to_string_lossy().to_lowercase())
        .collect::<Vec<_>>();
    let names = branches
        .lines()
        .filter_map(|s| s.strip_prefix("refs/heads/"))
        .map(str::to_lowercase)
        .collect::<Vec<_>>();
    let group = if names.iter().any(|n| n == "chat") {
        "chat-"
    } else {
        "chat/"
    };
    let short = slug(title);
    for n in 1..=99 {
        let leaf = if n == 1 {
            short.clone()
        } else {
            format!("{short}-{n}")
        };
        let candidate = format!("{group}{leaf}");
        let path = dir.join(&leaf).to_string_lossy().into_owned();
        if disk.contains(&leaf)
            || paths.iter().any(|s| s.eq_ignore_ascii_case(&path))
            || names
                .iter()
                .any(|s| s == &candidate || s.starts_with(&format!("{candidate}/")))
        {
            continue;
        }
        let args = ["worktree", "add", "-b", &candidate, &path, hash.trim()];
        match repo::run(root, &args, &[0], ADD_TIMEOUT) {
            Ok(_) => {
                if let Some(start) = &branch {
                    let _ = git(&["config", &format!("branch.{candidate}.kit-base"), start]);
                }
                return Ok(path);
            }
            Err(talk::Trouble::Says(s))
                if s.contains("already exists") || s.contains("already registered") =>
            {
                continue;
            }
            Err(e) => bail!("Could not create the worktree: {e:?}"),
        }
    }
    bail!("All names for {short} are taken")
}

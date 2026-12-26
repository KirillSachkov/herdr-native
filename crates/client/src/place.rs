//! Where a folder belongs: its repository and the branch it is on.

use std::path::{Path, PathBuf};

/// The main checkout a folder is in, so that worktrees stand under their
/// project; a folder outside of git is a project of its own.
pub fn project(folder: &str) -> String {
    let home = std::env::home_dir().unwrap_or_default();
    project_under(folder, &home)
}

/// Not looked for in the home folder: with its settings in git, all would be one project.
fn project_under(folder: &str, home: &Path) -> String {
    for at in above(folder, home) {
        let git = at.join(".git");
        if git.is_dir() {
            return at.to_string_lossy().into_owned();
        }
        let of = std::fs::read_to_string(&git).unwrap_or_default();
        let of = of.trim_start_matches("gitdir:").trim();
        if let Some((main, _)) = of.split_once("/.git/worktrees/") {
            return main.to_owned();
        }
    }
    // A removed worktree of Claude Code still names its repository.
    let main = folder.split_once("/.claude/worktrees/");
    main.map_or(folder, |x| x.0).to_owned()
}

/// The checkout a folder is in, the main one or a worktree; else the folder.
pub fn checkout(folder: &str) -> String {
    let home = std::env::home_dir().unwrap_or_default();
    let top = above(folder, &home).find(|p| p.join(".git").exists());
    top.and_then(Path::to_str).unwrap_or(folder).to_owned()
}

fn above<'a>(folder: &'a str, home: &'a Path) -> impl Iterator<Item = &'a Path> {
    let top = move |p: &&Path| *p != home && p.parent().is_some();
    let itself = Path::new(folder);
    itself
        .ancestors()
        .enumerate()
        .take_while(move |(n, p)| *n == 0 || top(p))
        .map(|x| x.1)
}

/// None: it is outside of git, or on a commit and not on a branch.
pub fn branch(folder: &str) -> Option<String> {
    let home = std::env::home_dir().unwrap_or_default();
    let git = above(folder, &home).map(|p| p.join(".git"));
    let git = git.into_iter().find(|g| g.exists())?;
    let own = match git.is_dir() {
        true => git,
        false => {
            let of = std::fs::read_to_string(&git).ok()?;
            let of = PathBuf::from(of.trim_start_matches("gitdir:").trim());
            // A submodule names it from where it is.
            git.parent()?.join(of)
        }
    };
    let head = std::fs::read_to_string(own.join("HEAD")).ok()?;
    Some(head.trim().strip_prefix("ref: refs/heads/")?.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_worktree_belongs_to_its_repository_and_has_a_branch_of_its_own() {
        let root = std::env::temp_dir().join(format!("hn-place-{}", std::process::id()));
        let own = root.join("shop/.git/worktrees/fix");
        for folder in [&own, &root.join("shop/src"), &root.join("wt/src")] {
            std::fs::create_dir_all(folder).unwrap();
        }
        std::fs::create_dir_all(root.join("notes")).unwrap();
        std::fs::write(root.join("shop/.git/HEAD"), "ref: refs/heads/main\n").unwrap();
        std::fs::write(own.join("HEAD"), "ref: refs/heads/team/fix\n").unwrap();
        let link = format!("gitdir: {}\n", own.display());
        std::fs::write(root.join("wt/.git"), link).unwrap();
        let at = |p: &str| root.join(p).to_string_lossy().into_owned();
        let project = |p: &str| project_under(&at(p), Path::new("/home/me"));
        assert_eq!(
            [project("shop/src"), project("wt/src")],
            [at("shop"), at("shop")]
        );
        assert_eq!(project("notes"), at("notes"));
        assert_eq!(
            project_under("/gone/site/.claude/worktrees/x", Path::new("/")),
            "/gone/site"
        );
        // The home folder is no project of what is in it.
        std::fs::create_dir_all(root.join("home/.git")).unwrap();
        std::fs::create_dir_all(root.join("home/a")).unwrap();
        assert_eq!(
            project_under(&at("home/a"), &root.join("home")),
            at("home/a")
        );
        assert_eq!(project_under(&at("home"), &root.join("home")), at("home"));
        assert_eq!(branch(&at("shop/src")).as_deref(), Some("main"));
        assert_eq!(branch(&at("wt/src")).as_deref(), Some("team/fix"));
        assert_eq!(branch(&at("notes")), None);
        assert_eq!(checkout(&at("shop/src")), at("shop"));
        assert_eq!(checkout(&at("wt/src")), at("wt"));
        assert_eq!(checkout(&at("notes")), at("notes"));
        std::fs::write(root.join("shop/.git/HEAD"), "1f2e3d\n").unwrap();
        assert_eq!(branch(&at("shop")), None);
        std::fs::remove_dir_all(root).unwrap();
    }
}

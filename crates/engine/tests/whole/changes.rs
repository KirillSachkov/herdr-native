//! What git tells of a folder that a window follows.

use crate::*;
use std::path::Path;

pub fn git(root: &Path, args: &[&str]) {
    let mut git = std::process::Command::new("git");
    for (name, value) in [("NAME", "kim"), ("EMAIL", "kim@shop.test")] {
        git.env(format!("GIT_AUTHOR_{name}"), value);
        git.env(format!("GIT_COMMITTER_{name}"), value);
    }
    git.env("GIT_CONFIG_GLOBAL", "/dev/null");
    let done = git.arg("-C").arg(root).args(args).output().unwrap();
    assert!(done.status.success(), "{args:?}: {done:?}");
}

#[test]
fn a_window_hears_of_changes_and_reads_only_what_it_asks_for() {
    let rig = Rig::new("changes", USUAL);
    let root = rig.root.join("work");
    git(&root, &["init", "-q", "-b", "main"]);
    std::fs::write(root.join("a.rs"), "one\ntwo\n").unwrap();
    git(&root, &["add", "."]);
    git(&root, &["commit", "-qm", "The first"]);
    let folder = root.to_string_lossy().into_owned();
    let mut view = rig.view();
    let read = Request::Changes {
        folder: folder.clone(),
    };
    let follow = |folder: Option<&String>| Request::Follow {
        folder: folder.cloned(),
    };
    assert_eq!(view.ask(follow(Some(&folder))), None);
    assert_eq!(view.ask(read.clone()), None);
    let clean = view.till("nothing changed", |s| s.changes.is_some());
    let clean = clean.changes.unwrap().unwrap();
    assert_eq!((clean.work.len(), clean.commits.len()), (0, 1));
    std::fs::write(root.join("a.rs"), "one\nsecond\n").unwrap();
    let moves = view.till("the move", |s| s.moves > 0).moves;
    assert_eq!(view.ask(read.clone()), None);
    let seen = view.till(
        "the change",
        |s| matches!(&s.changes, Some(Ok(c)) if c.work.len() == 1),
    );
    let file = seen.changes.unwrap().unwrap().work.remove(0);
    assert_eq!((file.path.as_str(), file.how), ("a.rs", How::Changed));
    let diffs = Request::Diffs {
        folder: folder.clone(),
        scope: Scope::Work,
        files: vec![Wanted {
            path: file.path,
            new: false,
            version: file.version.clone(),
        }],
    };
    assert_eq!(view.ask(diffs), None);
    let seen = view.till("the diff", |s| !s.diffs.is_empty());
    let (path, version, diff) = &seen.diffs[0];
    assert_eq!((path.as_str(), version), ("a.rs", &file.version));
    assert_eq!(diff.lines.len(), 3, "{diff:?}");
    let commit = Request::Commit {
        folder: folder.clone(),
        commit: clean.commits[0].id.clone(),
    };
    assert_eq!(view.ask(commit), None);
    let seen = view.till("the commit", |s| s.commit.is_some());
    assert_eq!(seen.commit.unwrap()[0].how, How::Added);
    // Not followed any more, it says nothing.
    assert_eq!(view.ask(follow(None)), None);
    let moves = view.now().moves.max(moves);
    std::fs::write(root.join("a.rs"), "third\n").unwrap();
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(view.now().moves, moves);
    // Outside of git and without a folder the answer says so.
    for (folder, why) in [
        (rig.root.join("home"), Trouble::NoRepository),
        (rig.root.join("none"), Trouble::Gone),
    ] {
        let read = Request::Changes {
            folder: folder.to_string_lossy().into_owned(),
        };
        assert_eq!(view.ask(read), None);
        view.till("why", |s| s.changes == Some(Err(why.clone())));
    }
}

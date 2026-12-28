//! What changed in a checkout, asked of the person's own `git`. Nothing here
//! writes, and nothing runs on the thread of the engine: git may take long.

use std::collections::{BTreeMap, HashMap};
mod count;
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;
#[cfg(test)]
use std::time::SystemTime;
use talk::{About, Changed, Changes, Commit, Diff, How, Scope, Tree, Trouble, Wanted};

type Told<T> = Result<T, Trouble>;

/// A lock of another program or a disk that sleeps must not hold a view for ever.
const WAIT: Duration = Duration::from_secs(30);
/// A new file that is larger is not read.
const BIG: u64 = 2 << 20;
/// New files that are told of.
const NEW: usize = 3_000;
/// Commits to choose from.
const COMMITS: &str = "40";
/// Diffs that are made at once, and told together.
const TOGETHER: usize = 12;
/// The tree of a commit with nothing in it.
const EMPTY: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";
/// What a branch made by the app began from, in the settings of the repository:
/// it goes with the branch. herdr-kit writes the same.
const BASE: &str = "kit-base";

fn git(root: &Path, args: &[&str]) -> Told<String> {
    run(root, args, &[0], WAIT)
}

pub(crate) fn run(root: &Path, args: &[&str], fine: &[i32], wait: Duration) -> Told<String> {
    if !root.is_dir() {
        return Err(Trouble::Gone);
    }
    let mut git = Command::new("git");
    // `diff` writes the index anew when a file was touched and not changed,
    // whatever `--no-optional-locks` says: an agent that commits at that moment
    // would fail on the lock.
    for setting in [
        "core.quotepath=off",
        "core.fsmonitor=false",
        "diff.autoRefreshIndex=false",
        "diff.mnemonicPrefix=false",
        "color.ui=false",
        "color.diff=false",
        "diff.submodule=short",
    ] {
        git.args(["-c", setting]);
    }
    for name in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE"] {
        git.env_remove(name);
    }
    git.args(args)
        .current_dir(root)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let says = |e: std::io::Error| Trouble::Says(e.to_string());
    let mut child = git.spawn().map_err(says)?;
    let (done, ends) = mpsc::channel();
    let (mut out, mut err) = (child.stdout.take(), child.stderr.take());
    thread::spawn(move || {
        let read = |from: &mut dyn Read| {
            let mut all = vec![];
            let _ = from.read_to_end(&mut all);
            all
        };
        let words = thread::spawn(move || err.as_mut().map(|e| read(e)).unwrap_or_default());
        let out = out.as_mut().map(|o| read(o)).unwrap_or_default();
        let _ = done.send((out, words.join().unwrap_or_default()));
    });
    let Ok((out, words)) = ends.recv_timeout(wait) else {
        let _ = child.kill();
        let _ = child.wait();
        let what = args.iter().find(|a| !a.starts_with('-')).unwrap_or(&"");
        return Err(Trouble::Slow((*what).into(), wait.as_secs()));
    };
    let status = child.wait().map_err(says)?;
    if !fine.contains(&status.code().unwrap_or(-1)) {
        let words = String::from_utf8_lossy(&words);
        if words.to_lowercase().contains("not a git repository") {
            return Err(Trouble::NoRepository);
        }
        // After the reason git may explain all of its options.
        let why = words.split("\nusage:").next().unwrap_or("").trim();
        return Err(Trouble::Says(why.into()));
    }
    Ok(String::from_utf8_lossy(&out).into_owned())
}

fn word(root: &Path, args: &[&str]) -> Option<String> {
    let word = git(root, args).ok()?.trim().to_owned();
    (!word.is_empty()).then_some(word)
}

fn head(root: &Path) -> String {
    word(root, &["rev-parse", "--verify", "-q", "HEAD"]).unwrap_or(EMPTY.into())
}

/// Where the commits of this branch start, and what it began from. On the
/// default branch those are the ones not pushed. None: there are none.
fn base(root: &Path) -> Option<(String, String)> {
    let head = word(root, &["rev-parse", "HEAD"])?;
    let own = word(root, &["symbolic-ref", "--short", "-q", "HEAD"]);
    let own = own.and_then(|b| {
        let name = format!("branch.{b}.{BASE}");
        word(root, &["config", "--get", &name])
    });
    let usual = [
        "origin/HEAD",
        "origin/main",
        "origin/master",
        "main",
        "master",
    ];
    for from in own.iter().map(String::as_str).chain(usual) {
        if let Some(at) = word(root, &["merge-base", "HEAD", from]) {
            let name = word(root, &["rev-parse", "--abbrev-ref", from]);
            return (at != head).then(|| (at, name.unwrap_or(from.into())));
        }
    }
    None
}

/// The two sides of a scope; without a second one: the files on the disk.
fn sides(root: &Path, scope: &Scope) -> Told<(String, Option<String>)> {
    Ok(match scope {
        Scope::Work => (head(root), None),
        Scope::Branch => {
            let from = base(root).map_or_else(|| head(root), |b| b.0);
            (from, Some("HEAD".into()))
        }
        Scope::Commit(id) if !id.is_empty() && id.bytes().all(|c| c.is_ascii_hexdigit()) => {
            let before = format!("{id}^1");
            let before = word(root, &["rev-parse", "--verify", "-q", &before]);
            (before.unwrap_or(EMPTY.into()), Some(id.clone()))
        }
        Scope::Commit(id) => return Err(Trouble::Says(format!("no commit {id:?}"))),
    })
}

/// Recent local branches for the new conversation menu. A checked out
/// branch stays available even if it is older than the last 300.
pub(crate) fn branches(root: &Path) -> Told<(Vec<Tree>, Vec<String>)> {
    let list = git(root, &["worktree", "list", "--porcelain", "-z"])?;
    let names = git(
        root,
        &[
            "for-each-ref",
            "--sort=-committerdate",
            "--count=300",
            "--format=%(refname:strip=2)",
            "refs/heads",
        ],
    )?;
    Ok((trees(&list), names.lines().map(String::from).collect()))
}

fn trees(list: &str) -> Vec<Tree> {
    let of = |tree: &str| {
        let get = |name: &str| tree.split('\0').find_map(|l| l.strip_prefix(name));
        let path = get("worktree ")?;
        (get("bare").is_none() && Path::new(path).is_dir()).then(|| Tree {
            path: path.into(),
            branch: get("branch refs/heads/").map(str::to_owned),
        })
    };
    list.split("\0\0").filter_map(of).collect()
}

/// Of `--numstat -z`: lines that came and went, by the path.
fn numbers(list: &str) -> HashMap<&str, (u32, u32)> {
    let of = |line| {
        let mut parts = str::trim_start_matches(line, '\n').splitn(3, '\t');
        let mut number = || Some(parts.next()?.parse().unwrap_or(0));
        let numbers = (number()?, number()?);
        Some((parts.next()?, numbers))
    };
    list.split('\0').filter_map(of).collect()
}

fn how(mark: &str) -> How {
    match mark {
        "A" => How::Added,
        "D" => How::Deleted,
        "U" => How::Conflict,
        _ => How::Changed,
    }
}

/// Files that differ between two sides.
fn changed(root: &Path, from: &str, to: Option<&str>) -> Told<Vec<Changed>> {
    let differ = |kind: &'static str| {
        let mut args = vec![
            "--no-optional-locks",
            "diff",
            kind,
            "-z",
            "--no-renames",
            from,
        ];
        args.extend(to);
        args.push("--");
        git(root, &args)
    };
    let (raw, numstat, new) = thread::scope(|s| {
        let raw = s.spawn(|| differ("--raw"));
        let numstat = s.spawn(|| differ("--numstat"));
        let new = match to {
            None => git(root, &["ls-files", "--others", "--exclude-standard", "-z"]),
            Some(_) => Ok(String::new()),
        };
        let ended = "a thread that asks git does not panic";
        (raw.join().expect(ended), numstat.join().expect(ended), new)
    });
    let (raw, numstat, new) = (raw?, numstat?, new?);
    let numbers = numbers(&numstat);
    let mut out = BTreeMap::new();
    let mut put = |path: &str, how: How, sides: &str, (mut added, removed): (u32, u32)| {
        let version = match to {
            // The two versions themselves.
            Some(_) => sides.to_owned(),
            None => {
                let full = root.join(path);
                let metadata = full.symlink_metadata().ok();
                let at = metadata.as_ref().map(count::version).unwrap_or_default();
                if how == How::New
                    && let Some(m) = metadata
                {
                    added = count::lines(&full, &m, &at);
                }
                format!("{from}-{at}-{added}-{removed}")
            }
        };
        let file = Changed {
            path: path.to_owned(),
            how,
            added,
            removed,
            version,
        };
        out.insert(path.to_owned(), file);
    };
    let mut parts = raw.split('\0');
    // :100644 100755 <blob> <blob> M
    while let (Some(line), Some(path)) = (parts.next(), parts.next()) {
        let (sides, mark) = line.rsplit_once(' ').unwrap_or(("", line));
        // Touched and not changed: git names it and counts nothing in it.
        let count = numbers.get(path).copied();
        if let Some(count) = count.or_else(|| (mark != "M").then_some((0, 0))) {
            put(path, how(mark), sides, count);
        }
    }
    let new = new
        .split('\0')
        .filter(|p| !p.is_empty() && !p.ends_with('/'));
    for path in new.take(NEW) {
        put(path, How::New, "", (0, 0));
    }
    Ok(out.into_values().collect())
}

/// The state of a checkout.
pub fn changes(root: &Path) -> Told<Changes> {
    let (base, head) = thread::scope(|s| {
        let base = s.spawn(|| base(root));
        let head = head(root);
        (base.join().unwrap_or_default(), head)
    });
    let range = base
        .as_ref()
        .map_or("HEAD".into(), |b| format!("{}..HEAD", b.0));
    let log = [
        "log",
        "-n",
        COMMITS,
        "-z",
        "--format=%H%x1f%ct%x1f%s",
        &range,
        "--",
    ];
    thread::scope(|s| {
        let work = s.spawn(|| changed(root, &head, None));
        let done = s.spawn(|| match &base {
            Some(b) => changed(root, &b.0, Some("HEAD")),
            None => Ok(vec![]),
        });
        let list = s.spawn(|| git(root, &["worktree", "list", "--porcelain", "-z"]));
        let log = s.spawn(|| git(root, &log).unwrap_or_default());
        let branch = word(root, &["symbolic-ref", "--short", "-q", "HEAD"]);
        let ended = "a thread that asks git does not panic";
        let commit = |line: &str| {
            let mut parts = line.splitn(3, '\x1f');
            Some(Commit {
                id: parts.next().filter(|s| !s.is_empty())?.to_owned(),
                at: parts.next()?.parse::<u64>().ok()? * 1_000,
                title: parts.next()?.to_owned(),
            })
        };
        let log = log.join().expect(ended);
        Ok(Changes {
            branch,
            base: base.as_ref().map(|b| b.1.clone()),
            trees: trees(&list.join().expect(ended).unwrap_or_default()),
            work: work.join().expect(ended)?,
            done: done.join().expect(ended)?,
            commits: log.split('\0').filter_map(commit).collect(),
        })
    })
}

pub fn commit(root: &Path, id: &str) -> Told<Vec<Changed>> {
    let (from, to) = sides(root, &Scope::Commit(id.into()))?;
    changed(root, &from, to.as_deref())
}

/// Tells some of the diffs whenever they are ready. One that fails is told of
/// with its reason and hurts no other.
pub fn diffs(
    root: &Path,
    scope: &Scope,
    files: Vec<Wanted>,
    mut tell: impl FnMut(Vec<(String, String, Diff)>),
) {
    let sides = sides(root, scope);
    for some in files.chunks(TOGETHER) {
        let made = thread::scope(|s| {
            let made: Vec<_> = some
                .iter()
                .map(|file| {
                    let sides = &sides;
                    s.spawn(move || match sides {
                        Ok((from, to)) => diff(root, from, to.as_deref(), file),
                        Err(e) => Err(e.clone()),
                    })
                })
                .collect();
            let made = made.into_iter().map(|m| m.join());
            made.collect::<Vec<_>>()
        });
        let told = some.iter().zip(made).map(|(file, diff)| {
            let diff = diff.unwrap_or(Err(Trouble::Says("it broke".into())));
            let diff = diff.unwrap_or_else(|e| Diff::only(About::Failed(e)));
            (file.path.clone(), file.version.clone(), diff)
        });
        tell(told.collect());
    }
}

fn diff(root: &Path, from: &str, to: Option<&str>, file: &Wanted) -> Told<Diff> {
    if !file.new {
        let mut args = vec![
            "--no-optional-locks",
            "diff",
            "--no-ext-diff",
            "--no-textconv",
            "--no-renames",
            from,
        ];
        // Brackets and stars in a name are letters.
        let path = format!(":(literal){}", file.path);
        args.extend(to);
        args.extend(["--", &path]);
        return Ok(Diff::from_patch(&git(root, &args)?));
    }
    let file_info = std::fs::symlink_metadata(root.join(&file.path))
        .map_err(|e| Trouble::Says(e.to_string()))?;
    if !file_info.is_file() && !file_info.is_symlink() {
        return Err(Trouble::Gone);
    }
    if file_info.len() > BIG {
        return Ok(Diff::only(About::Big(file_info.len())));
    }
    let args = [
        "diff",
        "--no-index",
        "--no-ext-diff",
        "--",
        "/dev/null",
        &file.path,
    ];
    let mut diff = Diff::from_patch(&run(root, &args, &[0, 1], WAIT)?);
    // A new one that runs was no other before.
    diff.about.retain(|a| !matches!(a, About::Runs(_)));
    Ok(diff)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use talk::Mark;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let root = std::env::temp_dir().join(format!("hn-repo-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(&root).unwrap();
            let folder = Self(root.canonicalize().unwrap());
            folder.init("shop");
            folder
        }

        fn init(&self, name: &str) {
            let at = self.0.join(name);
            std::fs::create_dir_all(&at).unwrap();
            git(&at, &["init", "-q", "-b", "main"]).unwrap();
            for (name, value) in [
                ("user.email", "a@b.c"),
                ("user.name", "a"),
                ("commit.gpgsign", "false"),
                ("core.autocrlf", "false"),
                ("core.hooksPath", "/dev/null"),
            ] {
                git(&at, &["config", name, value]).unwrap();
            }
        }

        fn shop(&self) -> PathBuf {
            self.0.join("shop")
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn put(root: &Path, file: &str, text: &str) {
        let file = root.join(file);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }

    fn save(root: &Path, title: &str) {
        git(root, &["add", "-A"]).unwrap();
        git(root, &["commit", "-qm", title]).unwrap();
    }

    fn one(root: &Path, scope: Scope, path: &str, new: bool) -> Diff {
        let file = Wanted {
            path: path.into(),
            new,
            version: "v".into(),
        };
        let mut told = vec![];
        diffs(root, &scope, vec![file], |some| told.extend(some));
        assert_eq!((told[0].0.as_str(), told[0].1.as_str()), (path, "v"));
        told.remove(0).2
    }

    fn lines(diff: &Diff) -> Vec<(Mark, &str)> {
        diff.lines
            .iter()
            .map(|l| (l.mark, l.text.as_str()))
            .collect()
    }

    fn names(files: &[Changed]) -> Vec<(&str, How, u32, u32)> {
        let of = |f: &'_ Changed| (f.how, f.added, f.removed);
        let all = files.iter().map(|f| (f.path.as_str(), of(f)));
        all.map(|(p, (h, a, r))| (p, h, a, r)).collect()
    }

    #[test]
    fn work_is_what_no_commit_has_whatever_the_name() {
        let folder = Folder::new("work");
        let (root, file) = (&folder.shop(), "папка/a [1]*.txt");
        put(root, file, "one\ntwo\n");
        let work = || changes(root).unwrap().work;
        assert_eq!(names(&work()), [(file, How::New, 2, 0)]);
        let new = one(root, Scope::Work, file, true);
        assert_eq!(lines(&new), [(Mark::Added, "one"), (Mark::Added, "two")]);
        // Staged before the first commit is not committed either.
        git(root, &["add", "-A"]).unwrap();
        assert_eq!(names(&work()), [(file, How::Added, 2, 0)]);
        save(root, "first");
        assert_eq!(work(), []);
        put(root, file, "one\ntwo words\n");
        put(root, "b", "x\n");
        git(root, &["add", "b"]).unwrap();
        let all = [("b", How::Added, 1, 0), (file, How::Changed, 1, 1)];
        assert_eq!(names(&work()), all);
        let diff = one(root, Scope::Work, file, false);
        assert_eq!(lines(&diff)[2], (Mark::Added, "two words"));
        // A name is no pattern: only its own file is told.
        assert_eq!(diff.lines.len(), 3);
        std::fs::remove_file(root.join(file)).unwrap();
        assert_eq!(names(&work())[1], (file, How::Deleted, 0, 2));
    }

    #[test]
    fn recent_local_branches_are_capped_and_unusual_checkout_paths_are_literal() {
        let folder = Folder::new("many-branches");
        let root = &folder.shop();
        put(root, "cart", "one");
        save(root, "first");
        let old = git(root, &["rev-parse", "HEAD"]).unwrap();
        let tree = folder.0.join("a shop\nand a cart");
        git(
            root,
            &["worktree", "add", "-b", "fix", tree.to_str().unwrap()],
        )
        .unwrap();
        for i in 0..305 {
            std::fs::write(root.join(".git/refs/heads").join(format!("shop-{i}")), &old).unwrap();
        }
        git(root, &["update-ref", "refs/remotes/site/external", "HEAD"]).unwrap();
        let latest = Command::new("git")
            .current_dir(root)
            .env("GIT_COMMITTER_DATE", "2099-01-01T10:00:00Z")
            .args(["commit", "--allow-empty", "-m", "recent"])
            .output()
            .unwrap();
        assert!(latest.status.success(), "{latest:?}");
        let (listed, names) = branches(root).unwrap();
        assert_eq!(names.len(), 300);
        assert_eq!(names[0], "main");
        assert!(!names.iter().any(|name| name.contains("external")));
        assert_eq!(listed.len(), 2);
        assert_eq!(Path::new(&listed[0].path), root);
        assert_eq!(Path::new(&listed[1].path), tree);
        std::fs::remove_dir_all(&tree).unwrap();
        assert_eq!(branches(root).unwrap().0.len(), 1);
    }

    #[test]
    fn a_branch_has_its_commits_and_the_repository_all_its_checkouts() {
        let folder = Folder::new("branch");
        let root = &folder.shop();
        put(root, "a", "1\n");
        save(root, "a");
        let told = changes(root).unwrap();
        // Without commits of its own: the latest ones.
        assert_eq!((told.base, told.commits[0].title.as_str()), (None, "a"));
        let first = told.commits[0].id.clone();
        assert_eq!(
            names(&commit(root, &first).unwrap()),
            [("a", How::Added, 1, 0)]
        );
        let tree = &folder.0.join("other");
        let path = tree.to_str().unwrap();
        git(root, &["worktree", "add", "-q", "-b", "fix", path]).unwrap();
        put(tree, "b", "1\n");
        save(tree, "b");
        put(tree, "c", "1\n");
        let told = changes(tree).unwrap();
        assert_eq!(names(&told.work), [("c", How::New, 1, 0)]);
        assert_eq!(names(&told.done), [("b", How::Added, 1, 0)]);
        assert_eq!(
            (told.base.as_deref(), told.branch.as_deref()),
            (Some("main"), Some("fix"))
        );
        assert_eq!(
            (told.trees.len(), told.trees[1].branch.as_deref()),
            (2, Some("fix"))
        );
        assert_eq!(told.commits.len(), 1);
        // The side of the branch is its last commit, not the file on the disk.
        put(tree, "b", "2\n");
        assert_eq!(
            lines(&one(tree, Scope::Branch, "b", false)),
            [(Mark::Added, "1")]
        );
        // A commit is a commit, and no option of git.
        let none = one(tree, Scope::Commit("--output=x".into()), "b", false);
        assert!(matches!(none.about[..], [About::Failed(Trouble::Says(_))]));
        // It began from another branch, and it was written down.
        git(tree, &["checkout", "-qb", "more"]).unwrap();
        git(tree, &["config", "branch.more.kit-base", "fix"]).unwrap();
        put(tree, "d", "1\n");
        save(tree, "d");
        let told = changes(tree).unwrap();
        assert_eq!((told.base.as_deref(), told.commits.len()), (Some("fix"), 1));
        // The same line once more: as many came and went, and still another version.
        let was = told.done[0].version.clone();
        put(tree, "d", "2\n");
        save(tree, "d again");
        let now = &changes(tree).unwrap().done;
        let now = now.iter().find(|f| f.path == "d").unwrap();
        assert_eq!((now.added, now.version == was), (1, false));
    }

    #[test]
    fn a_new_name_is_a_file_gone_and_one_come_and_a_submodule_is_one_line() {
        let folder = Folder::new("names");
        let root = &folder.shop();
        put(root, "a", "1\n2\n");
        save(root, "a");
        std::fs::rename(root.join("a"), root.join("b")).unwrap();
        git(root, &["add", "-A"]).unwrap();
        let all = [("a", How::Deleted, 0, 2), ("b", How::Added, 2, 0)];
        assert_eq!(names(&changes(root).unwrap().work), all);
        save(root, "b");
        // Another repository inside, as git keeps one: by its commit.
        folder.init("shop/lib");
        let lib = &root.join("lib");
        put(lib, "c", "1\n");
        save(lib, "c");
        git(root, &["add", "lib"]).unwrap();
        let work = changes(root).unwrap().work;
        assert_eq!(names(&work), [("lib", How::Added, 1, 0)]);
        assert_eq!(one(root, Scope::Work, "lib", false).lines.len(), 1);
    }

    #[test]
    fn a_look_writes_nothing_and_knows_a_touch_from_a_change() {
        use std::os::unix::fs::PermissionsExt;
        let folder = Folder::new("touch");
        let root = &folder.shop();
        put(root, "a", "1\n");
        put(root, "b", "1\n");
        save(root, "a");
        let index = || {
            std::fs::metadata(root.join(".git/index"))
                .unwrap()
                .modified()
                .unwrap()
        };
        let was = index();
        let later = SystemTime::now() + Duration::from_secs(5);
        let touched = std::fs::File::options().write(true).open(root.join("a"));
        touched.unwrap().set_modified(later).unwrap();
        assert_eq!(changes(root).unwrap().work, []);
        assert_eq!(index(), was);
        // Only the right to run it: nothing in the text, and still a change.
        let runs = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(root.join("b"), runs).unwrap();
        assert_eq!(
            names(&changes(root).unwrap().work),
            [("b", How::Changed, 0, 0)]
        );
        let diff = one(root, Scope::Work, "b", false);
        assert_eq!((diff.about, diff.lines), (vec![About::Runs(true)], vec![]));
    }

    #[test]
    fn diffs_arrive_in_order_twelve_at_a_time_even_if_one_file_disappears() {
        let folder = Folder::new("batch");
        let root = &folder.shop();
        let wanted = (0..27)
            .map(|n| {
                let path = format!("a{n:02}.rs");
                put(root, &path, "total\n");
                Wanted {
                    path,
                    new: true,
                    version: format!("v{n}"),
                }
            })
            .collect::<Vec<_>>();
        let mut batches = vec![];
        let mut received = vec![];
        diffs(root, &Scope::Work, wanted, |diffs| {
            batches.push(diffs.len());
            if batches.len() == 1 {
                std::fs::remove_file(root.join("a12.rs")).unwrap();
            }
            received.extend(diffs);
        });
        assert_eq!(batches, [12, 12, 3]);
        for (n, (path, version, diff)) in received.into_iter().enumerate() {
            assert_eq!(path, format!("a{n:02}.rs"));
            assert_eq!(version, format!("v{n}"));
            if n == 12 {
                assert!(matches!(diff.about.as_slice(), [About::Failed(_)]));
            } else {
                assert_eq!(lines(&diff), [(Mark::Added, "total")]);
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_new_file_can_be_replaced_without_changing_its_length_or_modified_time() {
        let folder = Folder::new("line-count");
        let root = &folder.shop();
        let path = root.join("shop");
        let file = || changes(root).unwrap().work.remove(0);
        put(root, "shop", "abc\n");
        let at = path.metadata().unwrap().modified().unwrap();
        let first = file();
        assert_eq!(first.added, 1);
        let replace = |text: &str| {
            let new = folder.0.join("next");
            std::fs::write(&new, text).unwrap();
            std::fs::File::options()
                .write(true)
                .open(&new)
                .unwrap()
                .set_modified(at)
                .unwrap();
            std::fs::rename(new, &path).unwrap();
            file()
        };
        let second = replace("xyz\n");
        assert_ne!(first.version, second.version);
        let third = replace("x\ny\n");
        assert_eq!(third.added, 2);
        assert_ne!(third.version, second.version);
        std::os::unix::fs::symlink(&path, root.join("link")).unwrap();
        let link = changes(root)
            .unwrap()
            .work
            .into_iter()
            .find(|f| f.path == "link")
            .unwrap();
        assert_eq!(link.added, 1);
        assert_eq!(one(root, Scope::Work, "link", true).lines.len(), 1);
    }
    #[test]
    fn what_cannot_be_read_says_why() {
        let folder = Folder::new("why");
        let root = &folder.shop();
        put(root, "log", &"x".repeat(BIG as usize + 1));
        put(root, "bin", "a\0b");
        let of = |file| one(root, Scope::Work, file, true).about;
        assert_eq!(of("log"), [About::Big(BIG + 1)]);
        assert_eq!(of("bin"), [About::NoText]);
        assert_eq!(changes(&folder.0), Err(Trouble::NoRepository));
        assert_eq!(changes(&folder.0.join("no")), Err(Trouble::Gone));
        // Something that holds git.
        git(root, &["config", "alias.hang", "!sleep 5"]).unwrap();
        let slow = run(root, &["hang"], &[0], Duration::from_millis(200));
        assert_eq!(slow, Err(Trouble::Slow("hang".into(), 0)));
    }
}

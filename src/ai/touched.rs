//! What an agent changed: the files as they were when it was opened, against how they are when it ends. Nothing is
//! written in the repository to know it: git keeps those copies in a directory of brash's, that goes away with it.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};

/// More than this that git does not know of (a data set, a build) is not looked at.
const MOST_NEW: u64 = 50 << 20;

/// The files of a repository at a moment.
#[derive(Debug, Clone, PartialEq)]
pub struct Seen {
    pub top: PathBuf,
    tree: String,
    objects: PathBuf,
    /// also those that git does not know of
    new_too: bool,
}

/// Some changes, as a patch.
#[derive(Debug, Clone, PartialEq)]
pub struct Changes {
    pub top: PathBuf,
    pub patch: Vec<u8>,
    pub files: usize,
    pub new: usize,
    pub gone: usize,
}

fn git(top: &Path, seen: Option<&Path>, index: Option<&Path>, args: &[&str]) -> Option<Vec<u8>> {
    let mut c = Command::new("git");
    c.args(["-c", "core.fsmonitor=false", "-c", "core.quotePath=false", "-c", "color.ui=false", "-c", "core.safecrlf=false", "-c", "advice.addEmbeddedRepo=false"]).args(args).current_dir(top).env("GIT_OPTIONAL_LOCKS", "0");
    c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    if let Some(o) = seen {
        c.env("GIT_ALTERNATE_OBJECT_DIRECTORIES", real_objects(top)?).env("GIT_OBJECT_DIRECTORY", o);
    }
    if let Some(i) = index {
        c.env("GIT_INDEX_FILE", i);
    }
    let (status, out) = crate::executor::output_within(&mut c, std::time::Duration::from_secs(60))?;
    status.success().then_some(out)
}

fn line(out: Vec<u8>) -> String {
    String::from_utf8_lossy(&out).trim().to_string()
}

fn real_objects(top: &Path) -> Option<PathBuf> {
    let p = line(git(top, None, None, &["rev-parse", "--git-path", "objects"])?);
    std::fs::canonicalize(top.join(p)).ok()
}

/// See how the repository of `cwd` is now. `as_before`: looking at the same as that time.
pub fn see(cwd: &str, as_before: Option<&Seen>) -> Option<Seen> {
    static TURN: AtomicU32 = AtomicU32::new(0);
    let top = match as_before {
        Some(b) => b.top.clone(),
        None => crate::git::repo_top(cwd)?,
    };
    let base = crate::session::private_dir()?;
    let objects = match as_before {
        Some(b) => b.objects.clone(),
        None => base.join(format!("seen-{}", TURN.fetch_add(1, Ordering::Relaxed))),
    };
    std::fs::create_dir_all(&objects).ok()?;
    let index = objects.join(format!("index-{}", TURN.fetch_add(1, Ordering::Relaxed)));
    // (beginning from the real one, what did not change is not read again)
    let _ = std::fs::copy(top.join(line(git(&top, None, None, &["rev-parse", "--git-path", "index"])?)), &index);
    let new_too = as_before.map_or_else(
        || {
            let all = git(&top, None, None, &["ls-files", "--others", "--exclude-standard", "-z"]).unwrap_or_default();
            let names: Vec<_> = all.split(|b| *b == 0).filter(|n| !n.is_empty()).collect();
            let size: u64 = names.iter().take(20_000).filter_map(|n| std::fs::symlink_metadata(top.join(String::from_utf8_lossy(n).as_ref())).ok()).map(|m| m.len()).sum();
            names.len() < 20_000 && size <= MOST_NEW
        },
        |b| b.new_too,
    );
    git(&top, Some(&objects), Some(&index), &["add", "--ignore-errors", if new_too { "-A" } else { "-u" }, "--", "."])?;
    let tree = line(git(&top, Some(&objects), Some(&index), &["write-tree"])?);
    let _ = std::fs::remove_file(&index);
    (!tree.is_empty()).then_some(Seen { top, tree, objects, new_too })
}

/// From one moment to another (or from a commit, that is a tree too).
fn between(at: &Seen, from: &str, to: &str) -> Option<Changes> {
    let patch = git(&at.top, Some(&at.objects), None, &["diff", "--binary", "--no-ext-diff", "--no-textconv", "--no-renames", "--src-prefix=a/", "--dst-prefix=b/", from, to, "--"])?;
    let diffs = crate::gitrepo::parse_diffs(&patch);
    let (new, gone) = diffs.iter().flat_map(|d| &d.hunks).map(crate::gitrepo::Hunk::counts).fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
    Some(Changes { top: at.top.clone(), files: diffs.len(), patch, new, gone })
}

/// What changed since `before`. `None`: nothing, or it cannot be known.
pub fn since(before: &Seen) -> Option<Changes> {
    let now = see("", Some(before))?;
    between(&now, &before.tree, &now.tree).filter(|c| c.files > 0)
}

/// What there is in a directory that was not in a commit.
pub fn since_commit(dir: &Path, commit: &str) -> Option<Changes> {
    let now = see(&dir.to_string_lossy(), None)?;
    let found = between(&now, commit, &now.tree);
    let _ = std::fs::remove_dir_all(&now.objects);
    found
}

/// Forget the copies.
pub fn forget(seen: &Seen) {
    let _ = std::fs::remove_dir_all(&seen.objects);
}

/// The patch cut in files, as it is written.
pub fn files_of(patch: &[u8]) -> Vec<Vec<u8>> {
    let mut out: Vec<Vec<u8>> = Vec::new();
    for l in patch.split_inclusive(|b| *b == b'\n') {
        if l.starts_with(b"diff --git ") {
            out.push(Vec::new());
        }
        if let Some(last) = out.last_mut() {
            last.extend_from_slice(l);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gitrepo::tests::{git as real, repo};

    #[test]
    fn what_changed_meanwhile_is_known_and_the_repository_is_not_touched() {
        let d = repo("touched");
        std::fs::write(d.join("a"), "one\ntwo\n").unwrap();
        std::fs::write(d.join("gone"), "x\n").unwrap();
        real(&d, &["add", "-A"]);
        real(&d, &["commit", "-qm", "first"]);
        // what was changed before is not of the agent
        std::fs::write(d.join("a"), "one\nmine\n").unwrap();
        std::fs::write(d.join("mine"), "mine\n").unwrap();
        let state = || (real(&d, &["status", "--porcelain"]), real(&d, &["count-objects"]));
        let as_it_was = state();
        let before = see(&d.to_string_lossy(), None).unwrap();
        assert_eq!(since(&before), None);
        assert_eq!(state(), as_it_was);
        std::fs::write(d.join("a"), "one\nmine\nits\n").unwrap();
        std::fs::write(d.join("new file"), "n\n").unwrap();
        std::fs::remove_file(d.join("gone")).unwrap();
        let c = since(&before).unwrap();
        assert_eq!((c.files, c.new, c.gone), (3, 2, 1));
        let files = files_of(&c.patch);
        assert_eq!(files.len(), 3);
        assert_eq!(files.concat(), c.patch);
        assert!(!String::from_utf8_lossy(&c.patch).contains("+mine"));
        // and it can be taken back, leaving the rest
        let o = crate::gitrepo::run(&d, &crate::gitrepo::words(&["apply", "--reverse", "-"]), Some(&c.patch), false);
        assert!(o.ok, "{}", o.err);
        assert_eq!(std::fs::read_to_string(d.join("a")).unwrap(), "one\nmine\n");
        assert!(d.join("gone").exists() && !d.join("new file").exists() && d.join("mine").exists());
        // against a commit, all of it is seen
        assert_eq!(since_commit(&d, "HEAD").unwrap().files, 2);
        forget(&before);
        let _ = std::fs::remove_dir_all(&d);
    }
}

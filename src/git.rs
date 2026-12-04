//! Everything brash knows about the git repository you are in: the branch, the state of the
//! working tree, counts of files, how far ahead/behind the remote you are, stashes, the
//! operation in progress (rebase, merge...), and the names of the repository and its remote.
//!
//! Gathering it takes a few `git` calls, which can be slow in a huge repository, so the app
//! does it in the background (see `App::refresh_git_state`).

use std::path::Path;
use std::process::{Command, Stdio};

/// State of the working tree, for coloring the git branch.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum GitState {
    /// not computed yet, or not a repository
    #[default]
    Unknown,
    /// nothing to commit, working tree 100% clean
    Clean,
    /// changed files that are not staged (new untracked files count too)
    Modified,
    /// staged files, not committed, and nothing else changed
    Staged,
    /// staged files and further changes that are not staged (also merge conflicts)
    Both,
}

/// What brash knows about the repository at the current directory.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct GitInfo {
    pub state: GitState,
    /// commits you have that the upstream branch has not / the other way round
    pub ahead: u32,
    pub behind: u32,
    /// files staged / changed and not staged / not tracked / in conflict (counted in `changed` too)
    pub staged: u32,
    pub changed: u32,
    pub untracked: u32,
    pub conflicts: u32,
    pub stash: u32,
    /// `rebase 2/5`, `merge`, `cherry-pick`, `revert`, `bisect`, `am`
    pub operation: Option<String>,
    /// the name of the repository (its top directory) and where you are inside it
    pub repo: Option<String>,
    /// path of the current directory relative to the repository root; empty at the root
    pub repo_path: String,
    /// nearest tag, like `git describe --tags`: `v1.2` or `v1.2-3-g5c3d8e2`
    pub tag: Option<String>,
    /// the remote, as `github.com/user/repo`
    pub remote: Option<String>,
}

/// Output of a `git` command, trimmed; `None` if it failed or printed nothing.
fn git_out(cwd: &str, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .args(args)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if s.is_empty() { None } else { Some(s) }
}

/// Current branch. Works in a repository without commits (unborn branch) and shows the
/// short hash when HEAD is detached.
pub fn get_git_branch(cwd: &str) -> Option<String> {
    git_out(cwd, &["symbolic-ref", "--short", "-q", "HEAD"])
        .or_else(|| git_out(cwd, &["rev-parse", "--short", "HEAD"]))
}

/// The counts and the state in the output of `git status --porcelain=v2 --branch`.
///
/// Entries start with `1` (changed), `2` (renamed/copied), `u` (unmerged), `?` (untracked) or
/// `!` (ignored); changed entries carry two status letters, index then work tree, with `.`
/// for "nothing". The `# branch.ab +A -B` header gives ahead and behind.
pub fn parse_status_v2(text: &str) -> GitInfo {
    let mut info = GitInfo::default();
    for line in text.lines() {
        if let Some(ab) = line.strip_prefix("# branch.ab ") {
            let mut it = ab.split_whitespace();
            let num = |s: Option<&str>, sign: char| {
                s.and_then(|s| s.strip_prefix(sign)).and_then(|n| n.parse::<u32>().ok()).unwrap_or(0)
            };
            info.ahead = num(it.next(), '+');
            info.behind = num(it.next(), '-');
            continue;
        }
        let b = line.as_bytes();
        match b.first() {
            Some(b'1') | Some(b'2') if b.len() > 4 => {
                if b[2] != b'.' {
                    info.staged += 1;
                }
                if b[3] != b'.' {
                    info.changed += 1;
                }
            }
            Some(b'u') => {
                info.conflicts += 1;
                info.changed += 1;
            }
            Some(b'?') => info.untracked += 1,
            _ => {}
        }
    }
    let unstaged = info.changed > 0 || info.untracked > 0;
    let staged = info.staged > 0 || info.conflicts > 0;
    info.state = match (staged, unstaged) {
        (false, false) => GitState::Clean,
        (false, true) => GitState::Modified,
        (true, false) => GitState::Staged,
        (true, true) => GitState::Both,
    };
    info
}

/// `github.com/user/repo` from any of the ways a remote is written.
pub fn normalize_remote(url: &str) -> String {
    let u = url.trim();
    // scp-like: git@github.com:user/repo.git
    let u = match u.split_once("://") {
        Some((_, rest)) => rest.to_string(),
        None => match u.split_once(':') {
            Some((host, path)) if !host.contains('/') => format!("{}/{}", host, path),
            _ => u.to_string(),
        },
    };
    // drop `user@` and `user:password@`
    let u = match u.split_once('@') {
        Some((cred, rest)) if !cred.contains('/') => rest.to_string(),
        _ => u,
    };
    // drop an explicit port: host:22/user/repo
    let u = match u.split_once('/') {
        Some((host, path)) => {
            let host = host.split(':').next().unwrap_or(host);
            format!("{}/{}", host, path)
        }
        None => u,
    };
    u.trim_end_matches('/').trim_end_matches(".git").to_string()
}

/// The operation in progress, from the files git leaves in its directory.
pub fn operation_in(git_dir: &Path) -> Option<String> {
    let read = |p: &str| std::fs::read_to_string(git_dir.join(p)).ok().map(|s| s.trim().to_string());
    if git_dir.join("rebase-merge").is_dir() {
        let (n, end) = (read("rebase-merge/msgnum"), read("rebase-merge/end"));
        return Some(match (n, end) {
            (Some(n), Some(e)) => format!("rebase {}/{}", n, e),
            _ => "rebase".to_string(),
        });
    }
    if git_dir.join("rebase-apply").is_dir() {
        // `git am` and the older `git rebase` share this directory
        if git_dir.join("rebase-apply/applying").exists() {
            return Some("am".to_string());
        }
        let (n, last) = (read("rebase-apply/next"), read("rebase-apply/last"));
        return Some(match (n, last) {
            (Some(n), Some(l)) => format!("rebase {}/{}", n, l),
            _ => "rebase".to_string(),
        });
    }
    for (file, name) in [
        ("MERGE_HEAD", "merge"),
        ("CHERRY_PICK_HEAD", "cherry-pick"),
        ("REVERT_HEAD", "revert"),
        ("BISECT_LOG", "bisect"),
    ] {
        if git_dir.join(file).exists() {
            return Some(name.to_string());
        }
    }
    None
}

/// Where `cwd` is inside `root`, with `/` separators; empty at the root itself.
pub fn relative_to(root: &Path, cwd: &Path) -> String {
    let (root, cwd) = (root.canonicalize().unwrap_or_else(|_| root.to_path_buf()), cwd.canonicalize().unwrap_or_else(|_| cwd.to_path_buf()));
    cwd.strip_prefix(&root).map(|p| p.to_string_lossy().to_string()).unwrap_or_default()
}

/// Everything about the repository at `cwd` (`GitInfo::default()`, state `Unknown`, outside one).
pub fn gather(cwd: &str) -> GitInfo {
    // top directory and git directory, one per line
    let Some(dirs) = git_out(cwd, &["rev-parse", "--show-toplevel", "--absolute-git-dir"]) else {
        return GitInfo::default();
    };
    let mut lines = dirs.lines();
    let (top, git_dir) = (lines.next().unwrap_or("").to_string(), lines.next().unwrap_or("").to_string());

    let status = Command::new("git")
        .args(["status", "--porcelain=v2", "--branch", "--untracked-files=normal"])
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).to_string());
    let Some(status) = status else { return GitInfo::default() };
    let mut info = parse_status_v2(&status);

    info.repo = Path::new(&top).file_name().map(|n| n.to_string_lossy().to_string());
    info.repo_path = relative_to(Path::new(&top), Path::new(cwd));
    info.operation = operation_in(Path::new(&git_dir));
    info.stash = git_out(cwd, &["rev-list", "--walk-reflogs", "--count", "refs/stash"])
        .and_then(|n| n.parse().ok())
        .unwrap_or(0);
    info.tag = git_out(cwd, &["describe", "--tags"]);
    info.remote = git_out(cwd, &["config", "--get", "remote.origin.url"])
        .or_else(|| {
            let first = git_out(cwd, &["remote"])?.lines().next()?.to_string();
            git_out(cwd, &["remote", "get-url", &first])
        })
        .map(|u| normalize_remote(&u));
    info
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(dir: &Path, args: &[&str]) {
        let ok = Command::new("git")
            .args(["-c", "user.email=a@b.c", "-c", "user.name=t", "-c", "commit.gpgsign=false"])
            .args(args)
            .current_dir(dir)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .unwrap()
            .success();
        assert!(ok, "git {:?} failed", args);
    }

    fn repo(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("brash-git-{}-{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        run(&d, &["init", "-q", "-b", "main"]);
        std::fs::write(d.join("a.txt"), "a\n").unwrap();
        run(&d, &["add", "a.txt"]);
        run(&d, &["commit", "-q", "-m", "init"]);
        d
    }

    #[test]
    fn status_v2_counts_every_kind_of_file() {
        let text = "# branch.oid abc\n# branch.head main\n# branch.upstream origin/main\n# branch.ab +2 -1\n\
                    1 M. N... 100644 100644 100644 h h src/a.rs\n\
                    1 .M N... 100644 100644 100644 h h src/b.rs\n\
                    1 MM N... 100644 100644 100644 h h src/c.rs\n\
                    2 R. N... 100644 100644 100644 h h R100 new.rs\told.rs\n\
                    ? scratch.txt\n? notes.txt\n! target/\n";
        let i = parse_status_v2(text);
        assert_eq!((i.ahead, i.behind), (2, 1));
        assert_eq!(i.staged, 3); // M., MM, R.
        assert_eq!(i.changed, 2); // .M, MM
        assert_eq!(i.untracked, 2);
        assert_eq!(i.conflicts, 0);
        assert_eq!(i.state, GitState::Both);
    }

    #[test]
    fn the_state_comes_from_the_counts() {
        let state = |t: &str| parse_status_v2(t).state;
        assert_eq!(state("# branch.head main\n"), GitState::Clean);
        assert_eq!(state("1 .M N... 1 1 1 h h f\n"), GitState::Modified);
        assert_eq!(state("? new\n"), GitState::Modified); // untracked is not clean
        assert_eq!(state("1 A. N... 1 1 1 h h f\n"), GitState::Staged);
        assert_eq!(state("1 A. N... 1 1 1 h h f\n? new\n"), GitState::Both);
        assert_eq!(state("! ignored\n"), GitState::Clean); // ignored files do not count
        // a conflict needs both kinds of attention
        let c = parse_status_v2("u UU N... 1 1 1 1 h h h f\n");
        assert_eq!((c.state, c.conflicts, c.changed), (GitState::Both, 1, 1));
    }

    #[test]
    fn ahead_and_behind() {
        assert_eq!(parse_status_v2("# branch.ab +0 -0\n").ahead, 0);
        let i = parse_status_v2("# branch.ab +12 -3\n");
        assert_eq!((i.ahead, i.behind), (12, 3));
        // no upstream: the header is absent
        let n = parse_status_v2("# branch.head main\n");
        assert_eq!((n.ahead, n.behind), (0, 0));
    }

    #[test]
    fn remotes_are_written_in_one_way() {
        for (url, want) in [
            ("git@github.com:user/repo.git", "github.com/user/repo"),
            ("https://github.com/user/repo.git", "github.com/user/repo"),
            ("https://github.com/user/repo", "github.com/user/repo"),
            ("ssh://git@host.example:2222/team/proj.git", "host.example/team/proj"),
            ("https://user:secret@gitlab.com/g/p.git", "gitlab.com/g/p"),
            ("git://example.org/x/y.git/", "example.org/x/y"),
            ("/srv/git/local.git", "/srv/git/local"),
        ] {
            assert_eq!(normalize_remote(url), want, "{url}");
        }
        // credentials never end up in a prompt
        assert!(!normalize_remote("https://user:secret@gitlab.com/g/p.git").contains("secret"));
    }

    #[test]
    fn operations_in_progress() {
        let d = std::env::temp_dir().join(format!("brash-gitdir-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        assert_eq!(operation_in(&d), None);
        std::fs::write(d.join("MERGE_HEAD"), "x").unwrap();
        assert_eq!(operation_in(&d).as_deref(), Some("merge"));
        std::fs::remove_file(d.join("MERGE_HEAD")).unwrap();
        for (f, name) in [("CHERRY_PICK_HEAD", "cherry-pick"), ("REVERT_HEAD", "revert"), ("BISECT_LOG", "bisect")] {
            std::fs::write(d.join(f), "x").unwrap();
            assert_eq!(operation_in(&d).as_deref(), Some(name));
            std::fs::remove_file(d.join(f)).unwrap();
        }
        std::fs::create_dir_all(d.join("rebase-merge")).unwrap();
        assert_eq!(operation_in(&d).as_deref(), Some("rebase"));
        std::fs::write(d.join("rebase-merge/msgnum"), "2\n").unwrap();
        std::fs::write(d.join("rebase-merge/end"), "5\n").unwrap();
        assert_eq!(operation_in(&d).as_deref(), Some("rebase 2/5"));
        std::fs::remove_dir_all(d.join("rebase-merge")).unwrap();
        std::fs::create_dir_all(d.join("rebase-apply")).unwrap();
        std::fs::write(d.join("rebase-apply/applying"), "").unwrap();
        assert_eq!(operation_in(&d).as_deref(), Some("am"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_real_repository_end_to_end() {
        let d = repo("real");
        let cwd = d.to_string_lossy().to_string();
        let name = d.file_name().unwrap().to_string_lossy().to_string();

        let clean = gather(&cwd);
        assert_eq!(clean.state, GitState::Clean);
        assert_eq!(clean.repo.as_deref(), Some(name.as_str()));
        assert_eq!(clean.repo_path, ""); // at the root
        assert_eq!((clean.staged, clean.changed, clean.untracked, clean.stash), (0, 0, 0, 0));
        assert_eq!(clean.tag, None);
        assert_eq!(clean.operation, None);
        assert_eq!(clean.remote, None);

        // a tag, a remote, a stash, and one file of each kind
        run(&d, &["tag", "v1.0"]);
        run(&d, &["remote", "add", "origin", "git@github.com:me/proj.git"]);
        std::fs::write(d.join("a.txt"), "changed\n").unwrap();
        run(&d, &["stash"]);
        std::fs::write(d.join("a.txt"), "changed again\n").unwrap(); // not staged
        std::fs::write(d.join("b.txt"), "b\n").unwrap();
        run(&d, &["add", "b.txt"]); // staged
        std::fs::write(d.join("c.txt"), "c\n").unwrap(); // untracked
        std::fs::create_dir_all(d.join("sub/dir")).unwrap();

        let sub = d.join("sub/dir").to_string_lossy().to_string();
        let i = gather(&sub);
        assert_eq!(i.state, GitState::Both);
        assert_eq!((i.staged, i.changed, i.untracked), (1, 1, 1));
        assert_eq!(i.stash, 1);
        assert_eq!(i.tag.as_deref(), Some("v1.0"));
        assert_eq!(i.remote.as_deref(), Some("github.com/me/proj"));
        assert_eq!(i.repo_path, "sub/dir"); // where we are inside the repository
        assert_eq!(i.repo.as_deref(), Some(name.as_str()));

        // outside any repository
        assert_eq!(gather(&std::env::temp_dir().join("brash-no-repo-here").to_string_lossy()), GitInfo::default());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_repository_without_commits_still_works() {
        let d = std::env::temp_dir().join(format!("brash-git-empty-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        run(&d, &["init", "-q", "-b", "trunk"]);
        let cwd = d.to_string_lossy().to_string();
        assert_eq!(get_git_branch(&cwd).as_deref(), Some("trunk"));
        let i = gather(&cwd);
        assert_eq!(i.state, GitState::Clean);
        assert_eq!(i.tag, None);
        let _ = std::fs::remove_dir_all(&d);
    }
}

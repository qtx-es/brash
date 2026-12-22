//! What `brash-git` knows of a repository and how it changes it: the files, their differences cut in pieces that can be
//! staged one by one, the commits, the stashes. All of it is asked to `git`.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// What a `git` said.
#[derive(Debug, Clone, Default)]
pub struct Out {
    pub ok: bool,
    pub out: Vec<u8>,
    pub err: String,
}

impl Out {
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.out).into_owned()
    }

    /// What it printed, wherever it did, without blank ends.
    pub fn said(&self) -> String {
        format!("{}\n{}", self.text().trim_end(), self.err.trim_end()).trim().to_string()
    }
}

/// `git args` in `top`, given `input`. It never asks anything: there is no terminal for it (what has to ask is run again in one).
pub fn run(top: &Path, args: &[String], input: Option<&[u8]>, looks: bool) -> Out {
    run_tool(None, top, args, input, looks)
}

/// The same with another program that knows of repositories (`gh`, `glab`).
pub fn run_tool(tool: Option<&str>, top: &Path, args: &[String], input: Option<&[u8]>, looks: bool) -> Out {
    let name = tool.unwrap_or("git");
    let mut c = Command::new(name);
    if looks && tool.is_none() {
        // (what only looks takes no lock, and starts no programs that a repository could name)
        c.args(["-c", "core.fsmonitor=false"]).env("GIT_OPTIONAL_LOCKS", "0");
    }
    if tool.is_none() {
        // a file called `*.txt` is that file
        c.args(["--literal-pathspecs", "-c", "core.quotePath=false", "-c", "color.ui=false"]);
    } else {
        c.env("GH_PROMPT_DISABLED", "1").env("GH_NO_UPDATE_NOTIFIER", "1").env("NO_PROMPT", "1").env("NO_COLOR", "1").env("GH_PAGER", "cat").env("PAGER", "cat");
    }
    c.args(args);
    c.current_dir(top).env("GIT_EDITOR", "true").env("GIT_PAGER", "cat").env("LANGUAGE", "en");
    c.stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() }).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = match crate::executor::detach_from_tty(&mut c).spawn() {
        Ok(c) => c,
        Err(e) => return Out { ok: false, out: Vec::new(), err: format!("{name}: {e}") },
    };
    // (written apart: git may be printing meanwhile)
    let writer = input.and_then(|text| {
        let (mut stdin, text) = (child.stdin.take()?, text.to_vec());
        Some(std::thread::spawn(move || {
            let _ = stdin.write_all(&text);
        }))
    });
    let done = child.wait_with_output();
    if let Some(w) = writer {
        let _ = w.join();
    }
    match done {
        Ok(o) => Out { ok: o.status.success(), out: o.stdout, err: String::from_utf8_lossy(&o.stderr).into_owned() },
        Err(e) => Out { ok: false, out: Vec::new(), err: e.to_string() },
    }
}

/// It failed because it had to ask (a password, a key, whether to trust a machine) and could not.
pub fn wanted_a_terminal(err: &str) -> bool {
    let e = err.to_lowercase();
    ["could not read username", "could not read password", "terminal prompts disabled", "permission denied (publickey", "host key verification failed", "gpg failed to sign", "inappropriate ioctl", "no tty present", "a terminal is required", "read_passphrase"]
        .iter()
        .any(|w| e.contains(w))
}

pub fn words(args: &[&str]) -> Vec<String> {
    args.iter().map(|a| a.to_string()).collect()
}

fn look(top: &Path, args: &[&str]) -> Out {
    run(top, &words(args), None, true)
}

// ── differences ─────────────────────────────────────────────────────────────

/// A piece of the difference of a file. Its lines have their first sign (` `, `+`, `-` or `\`), as bytes: a file may be in any encoding.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Hunk {
    pub old: usize,
    pub new: usize,
    /// what git says after the `@@` (the function it is in)
    pub about: String,
    pub lines: Vec<Vec<u8>>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Diff {
    /// the lines before the first piece
    pub head: Vec<Vec<u8>>,
    pub hunks: Vec<Hunk>,
}

impl Hunk {
    pub fn counts(&self) -> (usize, usize) {
        let n = |c: u8| self.lines.iter().filter(|l| l.first() == Some(&c)).count();
        (n(b'+'), n(b'-'))
    }

    /// The number of line of `lines[at]` in the file as it is now.
    pub fn line_number(&self, at: usize) -> usize {
        self.new + self.lines.iter().take(at).filter(|l| matches!(l.first(), Some(b' ' | b'+'))).count()
    }
}

fn split_lines(text: &[u8]) -> Vec<&[u8]> {
    let mut lines: Vec<&[u8]> = text.split(|&b| b == b'\n').collect();
    if lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    lines
}

/// `@@ -1,2 +3,4 @@ about` as (1, 2, 3, 4, about).
fn hunk_header(line: &str) -> Option<(usize, usize, usize, usize, &str)> {
    let (ranges, about) = line.strip_prefix("@@ -")?.split_once(" @@")?;
    let (old, new) = ranges.split_once(" +")?;
    let range = |r: &str| -> Option<(usize, usize)> {
        match r.split_once(',') {
            Some((a, n)) => Some((a.parse().ok()?, n.parse().ok()?)),
            None => Some((r.parse().ok()?, 1)),
        }
    };
    let ((a, an), (b, bn)) = (range(old)?, range(new)?);
    Some((a, an, b, bn, about.trim()))
}

/// `@@@ -1,2 -1,3 +1,4 @@@ about`, of a file against several (a conflict, a merge): how many, and (1, 1, 4, about) of
/// the first and the result.
fn combined_header(line: &str) -> Option<(usize, usize, usize, usize, &str)> {
    let marks = line.bytes().take_while(|b| *b == b'@').count();
    let (ranges, about) = line.get(marks..)?.split_once(&line[..marks])?;
    let mut all = ranges.split_whitespace();
    let start = |r: &str| r[1..].split(',').next()?.parse().ok();
    let old = start(all.next().filter(|r| r.starts_with('-'))?)?;
    let last = all.next_back().filter(|r| r.starts_with('+'))?;
    let n = last.split_once(',').map_or(Some(1), |n| n.1.parse().ok())?;
    (marks > 2).then_some((marks - 1, old, start(last)?, n, about.trim()))
}

/// The differences of several files, one after the other.
pub fn parse_diffs(text: &[u8]) -> Vec<Diff> {
    let mut out: Vec<Diff> = Vec::new();
    let mut left = (0, 0);
    // (against several files, each line begins with a mark for each of them)
    let mut several = 0;
    for line in split_lines(text) {
        if several > 0 {
            let marks = &line[..several.min(line.len())];
            let gone = marks.contains(&b'-');
            if line.starts_with(b"\\") || line.starts_with(b"diff --") || (left.1 == 0 && !gone) {
                several = 0;
            } else {
                left.1 -= usize::from(!gone && left.1 > 0);
                let mark: &[u8] = if gone { b"-" } else if marks.contains(&b'+') { b"+" } else { b" " };
                if let Some(h) = out.last_mut().and_then(|d| d.hunks.last_mut()) {
                    h.lines.push([mark, &line[marks.len()..]].concat());
                }
                continue;
            }
        }
        let in_hunk = left.0 > 0 || left.1 > 0;
        if !in_hunk && (line.starts_with(b"diff --git ") || line.starts_with(b"diff --cc ") || line.starts_with(b"diff --combined ")) {
            out.push(Diff { head: vec![line.to_vec()], hunks: Vec::new() });
            continue;
        }
        let Some(d) = out.last_mut() else { continue };
        if in_hunk {
            match line.first() {
                Some(b'+') => left.1 -= usize::from(left.1 > 0),
                Some(b'-') => left.0 -= usize::from(left.0 > 0),
                Some(b'\\') => {}
                _ => left = (left.0.saturating_sub(1), left.1.saturating_sub(1)),
            }
            if let Some(h) = d.hunks.last_mut() {
                h.lines.push(line.to_vec());
            }
        } else if let Some((old, a, new, b, about)) = hunk_header(&String::from_utf8_lossy(line)) {
            left = (a, b);
            d.hunks.push(Hunk { old, new, about: about.to_string(), lines: Vec::new() });
        } else if let Some((n, old, new, lines, about)) = combined_header(&String::from_utf8_lossy(line)) {
            several = n;
            left = (0, lines);
            d.hunks.push(Hunk { old, new, about: about.to_string(), lines: Vec::new() });
        } else if line.starts_with(b"\\") {
            if let Some(h) = d.hunks.last_mut() {
                h.lines.push(line.to_vec());
            }
        } else {
            d.head.push(line.to_vec());
        }
    }
    out
}

/// A patch with the piece `h` of `d`, or only its lines in `only`. `backwards`: it will be applied in reverse (to unstage, to discard),
/// so what is left out has to be there after it and not before.
pub fn patch(d: &Diff, h: usize, only: Option<std::ops::RangeInclusive<usize>>, backwards: bool) -> Option<Vec<u8>> {
    let hunk = d.hunks.get(h)?;
    let mut lines: Vec<Vec<u8>> = Vec::new();
    let mut kept = true;
    let mut partial = false;
    let mut changes = false;
    for (i, line) in hunk.lines.iter().enumerate() {
        let chosen = only.as_ref().is_none_or(|r| r.contains(&i));
        let as_context = || [b" ", &line[1..]].concat();
        match line.first() {
            // (that there is no newline at the end goes with the line before)
            Some(b'\\') => {
                if kept {
                    lines.push(line.clone());
                }
                continue;
            }
            Some(b'+' | b'-') if chosen => {
                changes = true;
                lines.push(line.clone());
                kept = true;
            }
            Some(b'+') => {
                partial = true;
                kept = backwards;
                if backwards {
                    lines.push(as_context());
                }
            }
            Some(b'-') => {
                partial = true;
                kept = !backwards;
                if !backwards {
                    lines.push(as_context());
                }
            }
            _ => {
                kept = true;
                lines.push(line.clone());
            }
        }
    }
    if !changes {
        return None;
    }
    let n = |signs: &[u8]| lines.iter().filter(|l| l.first().is_some_and(|c| signs.contains(c))).count();
    let (old, new) = (n(b" -"), n(b" +"));
    // part of a file that is new, or that goes: it is there before and after
    let mut head = d.head.clone();
    let several = d.hunks.len() > 1;
    if partial || several {
        let name = |from: &[u8], to: &[u8]| -> Option<Vec<u8>> { d.head.iter().find_map(|l| l.strip_prefix(from)).map(|p| [to, p].concat()) };
        if old > 0 && head.iter().any(|l| l == b"--- /dev/null") {
            let own = name(b"+++ b/", b"--- a/")?;
            head.retain(|l| !l.starts_with(b"new file mode") && !l.starts_with(b"index "));
            head.iter_mut().filter(|l| *l == b"--- /dev/null").for_each(|l| *l = own.clone());
        }
        if new > 0 && head.iter().any(|l| l == b"+++ /dev/null") {
            let own = name(b"--- a/", b"+++ b/")?;
            head.retain(|l| !l.starts_with(b"deleted file mode") && !l.starts_with(b"index "));
            head.iter_mut().filter(|l| *l == b"+++ /dev/null").for_each(|l| *l = own.clone());
        }
    }
    let mut out = Vec::new();
    for l in head {
        out.extend(l);
        out.push(b'\n');
    }
    // (a side with nothing is told from line 0)
    let from = |start: usize, n: usize| if n == 0 { 0 } else { start.max(1) };
    out.extend(format!("@@ -{},{old} +{},{new} @@\n", from(hunk.old, old), from(hunk.new, new)).into_bytes());
    for l in lines {
        out.extend(l);
        out.push(b'\n');
    }
    Some(out)
}

// ── the repository ──────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Area {
    Conflict,
    Untracked,
    Unstaged,
    Staged,
}

#[derive(Debug, Clone, PartialEq)]
pub struct File {
    pub path: String,
    /// where it was, if it was renamed or copied
    pub from: Option<String>,
    /// `M`, `A`, `D`, `R`, `C`, `T`, `?` or the two letters of a conflict
    pub state: String,
}

impl File {
    pub fn is_dir(&self) -> bool {
        self.path.ends_with('/')
    }

    pub fn what(&self) -> &'static str {
        match self.state.as_str() {
            "M" => "modified",
            "A" => "new file",
            "D" => "deleted",
            "R" => "renamed",
            "C" => "copied",
            "T" => "type changed",
            "UU" => "both modified",
            "AA" => "both added",
            "DD" => "both deleted",
            "AU" => "added by us",
            "UA" => "added by them",
            "DU" => "deleted by us",
            "UD" => "deleted by them",
            _ => "",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Commit {
    pub hash: String,
    /// `main, origin/main, tag: v1`
    pub refs: String,
    pub subject: String,
    pub author: String,
    pub at: u64,
    /// what `--graph` draws before it (the only thing in a line with no commit)
    pub graph: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Stash {
    pub name: String,
    pub about: String,
    pub at: u64,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Repo {
    /// `None`: the head is not on a branch
    pub branch: Option<String>,
    /// there is no commit yet
    pub empty: bool,
    pub upstream: Option<String>,
    pub ahead: usize,
    pub behind: usize,
    pub files: Vec<(Area, File)>,
    pub stashes: Vec<Stash>,
    pub recent: Vec<Commit>,
    pub unpushed: Vec<Commit>,
    pub unpulled: Vec<Commit>,
    pub operation: Option<String>,
    /// in a rebase: what is still to be done, as `pick 1a2b3c subject`
    pub todo: Vec<String>,
    /// the nearest tag
    pub tag: Option<String>,
    /// lines new and gone of each file
    pub counts: std::collections::HashMap<(Area, String), (usize, usize)>,
}

const FORMAT: &str = "--format=%x1f%h%x1f%D%x1f%s%x1f%an%x1f%ct";

fn commits(text: &str) -> Vec<Commit> {
    text.lines()
        .map(|l| {
            let mut f = l.split('\x1f');
            let mut next = || f.next().unwrap_or("").to_string();
            Commit { graph: next().trim_end().to_string(), hash: next(), refs: next(), subject: next(), author: next(), at: next().parse().unwrap_or(0) }
        })
        .filter(|c| !c.hash.is_empty() || !c.graph.is_empty())
        .collect()
}

/// The commits of `git log args`, `most` at most.
pub fn log(top: &Path, args: &[String], most: usize, graph: bool) -> Vec<Commit> {
    let mut all = words(&["log", FORMAT, "-n", &most.to_string()]);
    if graph {
        all.push("--graph".into());
    }
    all.extend(args.iter().cloned());
    commits(&run(top, &all, None, true).text())
}

/// A commit with what comes before it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Node {
    pub commit: Commit,
    pub parents: Vec<String>,
    pub mine: bool,
}

/// The last `most` commits of all the branches, the newest first.
pub fn nodes(top: &Path, most: usize) -> Vec<Node> {
    let me = run(top, &words(&["config", "user.email"]), None, true).text().trim().to_lowercase();
    // (the branches and the tags: not the stashes, nor what other tools keep)
    let args = words(&["log", "HEAD", "--branches", "--remotes", "--tags", "--date-order", "--format=%x1f%h%x1f%D%x1f%s%x1f%an%x1f%ct%x1f%p%x1f%ae", "-n", &most.to_string()]);
    let text = run(top, &args, None, true).text();
    let all = commits(&text);
    let rest = text.lines().map(|l| {
        let mut f = l.split('\x1f').skip(6);
        let parents = f.next().unwrap_or("").split_whitespace().map(str::to_string).collect();
        (parents, !me.is_empty() && f.next().is_some_and(|e| e.trim().to_lowercase() == me))
    });
    all.into_iter().zip(rest).map(|(commit, (parents, mine))| Node { commit, parents, mine }).collect()
}

/// Read `status --porcelain=v2 -z --branch`.
fn read_status(text: &str, repo: &mut Repo) {
    let mut parts = text.split('\0');
    while let Some(p) = parts.next() {
        let mut put = |area, path: &str, from: Option<&str>, state: &str| repo.files.push((area, File { path: path.into(), from: from.map(str::to_string), state: state.into() }));
        if let Some(h) = p.strip_prefix("# branch.") {
            match h.split_once(' ') {
                Some(("oid", "(initial)")) => repo.empty = true,
                Some(("head", name)) if name != "(detached)" => repo.branch = Some(name.into()),
                Some(("upstream", name)) => repo.upstream = Some(name.into()),
                Some(("ab", ab)) => {
                    let mut n = ab.split(' ').map(|n| n[1..].parse().unwrap_or(0));
                    (repo.ahead, repo.behind) = (n.next().unwrap_or(0), n.next().unwrap_or(0));
                }
                _ => {}
            }
        } else if let Some(path) = p.strip_prefix("? ") {
            put(Area::Untracked, path, None, "?");
        } else if p.starts_with("1 ") || p.starts_with("2 ") {
            let renamed = p.starts_with('2');
            let Some(path) = p.splitn(if renamed { 10 } else { 9 }, ' ').last() else { continue };
            let from = if renamed { parts.next() } else { None };
            let xy: Vec<char> = p[2..].chars().take(2).collect();
            let [x, y] = xy[..] else { continue };
            for (c, area) in [(x, Area::Staged), (y, Area::Unstaged)] {
                if c != '.' {
                    put(area, path, from.filter(|_| matches!(c, 'R' | 'C')), &c.to_string());
                }
            }
        } else if p.starts_with("u ") {
            if let Some(path) = p.splitn(11, ' ').last() {
                put(Area::Conflict, path, None, &p[2..4]);
            }
        }
    }
}

/// `diff --numstat -z`: the lines new and gone of each file. (Of a binary there are none.)
fn read_counts(text: &str, area: Area, repo: &mut Repo) {
    let mut parts = text.split('\0');
    while let Some(p) = parts.next() {
        let f: Vec<&str> = p.splitn(3, '\t').collect();
        let [new, gone, path] = f[..] else { continue };
        // (renamed: the names come after, the old one and the new one)
        let path = if path.is_empty() { parts.nth(1).unwrap_or("") } else { path };
        if let (Ok(a), Ok(b)) = (new.parse(), gone.parse()) {
            repo.counts.insert((area, path.to_string()), (a, b));
        }
    }
}

/// Everything about the repository, asked at the same time.
pub fn load(top: &Path, recent: usize) -> Repo {
    let upstream_log = |range: &str| commits(&look(top, &["log", FORMAT, "-n", "100", range, "--"]).text());
    let mut repo = Repo::default();
    std::thread::scope(|s| {
        let status = s.spawn(|| look(top, &["status", "--porcelain=v2", "-z", "--branch", "--untracked-files=normal"]));
        let stashes = s.spawn(|| look(top, &["stash", "list", "--format=%gd%x1f%gs%x1f%ct"]));
        let last = s.spawn(|| log(top, &[], recent.max(1), false));
        let ahead = s.spawn(|| upstream_log("@{upstream}..HEAD"));
        let behind = s.spawn(|| upstream_log("HEAD..@{upstream}"));
        let tag = s.spawn(|| look(top, &["describe", "--tags", "--always"]));
        let dir = s.spawn(|| look(top, &["rev-parse", "--absolute-git-dir"]));
        let counts = [(Area::Unstaged, None), (Area::Staged, Some("--cached"))].map(|(area, how)| {
            (area, s.spawn(move || {
                let mut args = words(&["diff", "--no-ext-diff", "--numstat", "-z", "-M"]);
                args.extend(how.map(str::to_string));
                run(top, &args, None, true)
            }))
        });
        for (area, c) in counts {
            read_counts(&c.join().unwrap_or_default().text(), area, &mut repo);
        }
        read_status(&status.join().unwrap_or_default().text(), &mut repo);
        repo.stashes = stashes
            .join()
            .unwrap_or_default()
            .text()
            .lines()
            .map(|l| {
                let f: Vec<&str> = l.split('\x1f').collect();
                let at = |i: usize| f.get(i).copied().unwrap_or("");
                Stash { name: at(0).into(), about: at(1).into(), at: at(2).parse().unwrap_or(0) }
            })
            .collect();
        repo.recent = last.join().unwrap_or_default();
        repo.unpushed = ahead.join().unwrap_or_default();
        repo.unpulled = behind.join().unwrap_or_default();
        // (what is to be pushed has its own list)
        let head = repo.recent.first().cloned();
        repo.recent.retain(|c| !repo.unpushed.iter().any(|u| u.hash == c.hash));
        // (without tags it says the commit: that is known)
        repo.tag = tag.join().ok().map(|t| t.text().trim().to_string()).filter(|t| !t.is_empty() && !head.as_ref().is_some_and(|c| t.starts_with(&c.hash) || c.hash.starts_with(t)));
        let dir = PathBuf::from(dir.join().unwrap_or_default().text().trim());
        if !dir.as_os_str().is_empty() {
            repo.operation = crate::git::operation_in(&dir);
            let todo = std::fs::read_to_string(dir.join("rebase-merge/git-rebase-todo")).unwrap_or_default();
            repo.todo = todo.lines().filter(|l| !l.trim().is_empty() && !l.starts_with('#')).map(str::to_string).collect();
        }
    });
    repo.files.sort_by(|a, b| (a.0, &a.1.path).cmp(&(b.0, &b.1.path)));
    repo
}

/// The difference of one file in its area.
pub fn file_diff(top: &Path, area: Area, f: &File) -> Diff {
    let mut args = words(&["diff", "--no-ext-diff", "--src-prefix=a/", "--dst-prefix=b/", "--no-color"]);
    match area {
        // (this one ends with an error: they are different)
        Area::Untracked => args.extend(words(&["--no-index", "--", "/dev/null", &f.path])),
        Area::Staged => args.extend(words(&["--cached", "-M", "--"])),
        Area::Unstaged | Area::Conflict => args.push("--".into()),
    }
    if area != Area::Untracked {
        args.extend(f.from.clone());
        args.push(f.path.clone());
    }
    if f.is_dir() {
        // a directory git does not know: the names of what is in it
        let names = run(top, &words(&["ls-files", "--others", "--exclude-standard", "--", &f.path]), None, true).text();
        let lines: Vec<Vec<u8>> = names.lines().map(|n| format!(" {n}").into_bytes()).collect();
        return Diff { head: lines, hunks: Vec::new() };
    }
    parse_diffs(&run(top, &args, None, true).out).into_iter().next().unwrap_or_default()
}

/// The names there are of something, to choose one.
pub fn names(top: &Path, which: &[&str]) -> Vec<String> {
    let mut args = vec!["for-each-ref", "--sort=-committerdate", "--format=%(refname:short)"];
    args.extend(which);
    // (`origin` alone is the HEAD of the remote)
    look(top, &args).text().lines().filter(|l| !l.is_empty() && (l.contains('/') || !which.contains(&"refs/remotes"))).map(str::to_string).collect()
}

pub fn remotes(top: &Path) -> Vec<String> {
    look(top, &["remote"]).text().lines().map(str::to_string).collect()
}

/// The parts of two lines that changed: what they have in common at the beginning and at the end is not of them. In bytes.
pub fn changed_part(old: &str, new: &str) -> Option<(std::ops::Range<usize>, std::ops::Range<usize>)> {
    let start: usize = old.chars().zip(new.chars()).take_while(|(a, b)| a == b).map(|(a, _)| a.len_utf8()).sum();
    let end: usize = old[start..].chars().rev().zip(new[start..].chars().rev()).take_while(|(a, b)| a == b).map(|(a, _)| a.len_utf8()).sum();
    // (lines with little in common are different lines)
    let common = start + end;
    let blank = old.len() - old.trim_start().len();
    (common > blank && common * 3 >= old.len().max(new.len())).then(|| (start..old.len() - end, start..new.len() - end))
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A new repository, with nothing of the configuration of whoever runs the tests.
    pub fn repo(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("brash-magit-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        for a in [&["init", "-q", "-b", "main"][..], &["config", "user.name", "T"], &["config", "user.email", "t@example.org"], &["config", "commit.gpgsign", "false"], &["config", "core.hooksPath", "/dev/null"], &["config", "core.autocrlf", "false"]] {
            git(&d, a);
        }
        d
    }

    pub fn git(d: &Path, args: &[&str]) -> String {
        let o = run(d, &words(args), None, false);
        assert!(o.ok, "git {args:?}: {}", o.said());
        o.text()
    }

    #[test]
    fn a_piece_becomes_a_patch() {
        let text = b"diff --git a/x b/x\nindex 1..2 100644\n--- a/x\n+++ b/x\n@@ -1,3 +1,4 @@ fn f()\n a\n-b\n+B\n+C\n d\n";
        let d = parse_diffs(text).remove(0);
        assert_eq!((d.hunks.len(), d.hunks[0].counts(), d.hunks[0].about.as_str()), (1, (2, 1), "fn f()"));
        let of = |only, back| String::from_utf8(patch(&d, 0, only, back).unwrap()).unwrap().split_once("@@ ").unwrap().1.to_string();
        assert_eq!(of(None, false), "-1,3 +1,4 @@\n a\n-b\n+B\n+C\n d\n");
        // only `+C`: `b` stays, `B` is not there yet
        assert_eq!(of(Some(3..=3), false), "-1,3 +1,4 @@\n a\n b\n+C\n d\n");
        // to take only `+C` back: `B` is there, `b` is not any more
        assert_eq!(of(Some(3..=3), true), "-1,3 +1,4 @@\n a\n B\n+C\n d\n");
        assert_eq!(patch(&d, 0, Some(0..=0), false), None);
        assert_eq!(d.hunks[0].line_number(3), 3);
    }

    #[test]
    fn a_line_that_looks_like_a_header_is_a_line() {
        let text = b"diff --git a/x b/x\n--- a/x\n+++ b/x\n@@ -1,2 +1,1 @@\n--- a/y\n diff --git\ndiff --git a/z b/z\nBinary files a/z and b/z differ\n";
        let d = parse_diffs(text);
        assert_eq!((d.len(), d[0].hunks[0].lines.len(), d[1].hunks.len()), (2, 2, 0));
    }

    #[test]
    fn what_changed_in_a_line() {
        assert_eq!(changed_part("let a = 1;", "let a = 22;"), Some((8..9, 8..10)));
        assert_eq!(changed_part("año uno", "año dos"), Some((5..8, 5..8)));
        assert_eq!(changed_part("hello", "world"), None);
    }

    #[test]
    fn all_of_a_repository() {
        let d = repo("load");
        assert!(load(&d, 5).empty);
        std::fs::write(d.join("a.txt"), "one\ntwo\n").unwrap();
        std::fs::write(d.join("old name.txt"), "same\nsame\nsame\nsame\n").unwrap();
        git(&d, &["add", "."]);
        git(&d, &["commit", "-qm", "first"]);
        std::fs::write(d.join("a.txt"), "one\n2\n").unwrap();
        git(&d, &["mv", "old name.txt", "new name.txt"]);
        std::fs::create_dir(d.join("dir")).unwrap();
        std::fs::write(d.join("dir/ñ.txt"), "x").unwrap();
        git(&d, &["stash", "list"]);
        let r = load(&d, 5);
        let seen: Vec<(Area, &str, &str)> = r.files.iter().map(|(a, f)| (*a, f.path.as_str(), f.what())).collect();
        assert_eq!(seen, [(Area::Untracked, "dir/", ""), (Area::Unstaged, "a.txt", "modified"), (Area::Staged, "new name.txt", "renamed")]);
        assert_eq!((r.branch.as_deref(), r.recent.len(), r.recent[0].subject.as_str(), r.empty), (Some("main"), 1, "first", false));
        assert_eq!(file_diff(&d, Area::Unstaged, &r.files[1].1).hunks[0].counts(), (1, 1));
        assert_eq!(file_diff(&d, Area::Untracked, &r.files[0].1).head, [" dir/ñ.txt".as_bytes().to_vec()]);
        assert_eq!(names(&d, &["refs/heads"]), ["main"]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_conflict_is_read_too() {
        let t = b"diff --cc a\nindex 1,2..0\n--- a/a\n+++ b/a\n@@@ -1,2 -1,2 +1,6 @@@ fn x\n  same\n++<<<<<<< HEAD\n +mine\n++=======\n+ other\n++>>>>>>> other\n@@@ -9,1 -9,1 +13,1 @@@\n- old\n -gone\n++new\ndiff --git a/b b/b\n--- a/b\n+++ b/b\n@@ -1 +1 @@\n-1\n+2\n";
        let d = parse_diffs(t);
        assert_eq!(d.len(), 2);
        let of = |h: &Hunk| h.lines.iter().map(|l| String::from_utf8_lossy(l).into_owned()).collect::<Vec<_>>();
        assert_eq!(of(&d[0].hunks[0]), [" same", "+<<<<<<< HEAD", "+mine", "+=======", "+other", "+>>>>>>> other"]);
        assert_eq!((d[0].hunks[0].old, d[0].hunks[0].new, d[0].hunks[0].about.as_str()), (1, 1, "fn x"));
        assert_eq!(of(&d[0].hunks[1]), ["-old", "-gone", "+new"]);
        assert_eq!(of(&d[1].hunks[0]), ["-1", "+2"]);
    }
}

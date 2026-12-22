//! `brash-origin FILE`: which command made a file, when, and from which others. After each command that may write, the
//! directory it ran in is looked at for a moment in the background, and what changed is kept in a private file (`origins`).

use std::collections::{HashMap, HashSet};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// How long the directory is looked at, how deep and how many entries.
const PATIENCE: Duration = Duration::from_millis(400);
const DEEP: usize = 6;
const ENTRIES: usize = 20_000;
/// The files that are kept of one command: a build writes thousands that nobody asks for.
const MOST: usize = 60;
/// The size the record is cut at (to its last half).
const FULL: u64 = 2 << 20;
/// Directories that are full of what tools keep for themselves.
const SKIPPED: [&str; 8] = [".git", "node_modules", "target", ".cache", "__pycache__", ".venv", ".hg", ".svn"];

/// One file a command made or changed.
#[derive(Debug, Clone, PartialEq)]
pub struct Made {
    pub path: String,
    /// its size and its date when the command ended, to know if it changed since
    pub size: u64,
    pub mtime: i64,
    /// it is on the line of the command (or it only changed while it ran)
    pub named: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Birth {
    pub at: u64,
    pub code: i32,
    pub ms: u64,
    pub cwd: String,
    pub command: String,
    pub from: Vec<String>,
    pub made: Vec<Made>,
}

fn path() -> Option<PathBuf> {
    Some(dirs::state_dir().or_else(dirs::data_local_dir)?.join("brash").join("origins"))
}

fn stamp(m: &std::fs::Metadata) -> i64 {
    m.mtime().saturating_mul(1_000_000_000).saturating_add(m.mtime_nsec())
}

impl Birth {
    fn line(&self) -> Option<String> {
        let ok = |s: &str| !s.contains(['\t', '\n', '\r', '\x1e', '\x1f']);
        let from: Vec<&str> = self.from.iter().map(String::as_str).filter(|f| ok(f)).collect();
        let made: Vec<String> = self.made.iter().filter(|m| ok(&m.path)).map(|m| format!("{}\x1e{}\x1e{}\x1e{}", m.path, m.size, m.mtime, u8::from(m.named))).collect();
        (ok(&self.cwd) && !made.is_empty()).then(|| format!("{}\t{}\t{}\t{}\t{}\t{}\t{}\n", self.at, self.code, self.ms, self.cwd, from.join("\x1f"), made.join("\x1f"), crate::multiline::kept(&self.command)))
    }

    fn parse(line: &str) -> Option<Birth> {
        let mut f = line.splitn(7, '\t');
        let mut next = || f.next();
        let (at, code, ms, cwd) = (next()?.parse().ok()?, next()?.parse().ok()?, next()?.parse().ok()?, next()?.to_string());
        let from = next()?.split('\x1f').filter(|s| !s.is_empty()).map(str::to_string).collect();
        let made = next()?
            .split('\x1f')
            .filter_map(|m| {
                let mut f = m.split('\x1e');
                Some(Made { path: f.next()?.into(), size: f.next()?.parse().ok()?, mtime: f.next()?.parse().ok()?, named: f.next()? == "1" })
            })
            .collect();
        Some(Birth { at, code, ms, cwd, from, made, command: crate::multiline::restored(next()?) })
    }
}

fn whole(p: &Path) -> PathBuf {
    // (the last part is not followed: a link is what was made)
    match (p.parent().and_then(|d| std::fs::canonicalize(d).ok()), p.file_name()) {
        (Some(d), Some(n)) => d.join(n),
        _ => p.to_path_buf(),
    }
}

/// What the words of the line say that may be a path: `sort a.csv >out/b.csv`, `--output=x`.
fn named(command: &str, cwd: &str) -> Vec<PathBuf> {
    let mut words = vec![String::new()];
    let (mut quote, mut escaped) = (None, false);
    for c in command.chars() {
        let last = words.len() - 1;
        if std::mem::take(&mut escaped) {
            words[last].push(c);
            continue;
        }
        match (quote, c) {
            (Some('\''), '\\') => words[last].push(c),
            (_, '\\') => escaped = true,
            (Some(q), c) if q == c => quote = None,
            (None, '\'' | '"') => quote = Some(c),
            (None, c) if c.is_whitespace() || "|;&<>()=".contains(c) => words.push(String::new()),
            (_, c) => words[last].push(c),
        }
    }
    let home = dirs::home_dir();
    let mut out: Vec<PathBuf> = Vec::new();
    for w in words.iter().filter(|w| !w.is_empty() && !w.starts_with('-') && w.len() < 1024) {
        let p = match (w.strip_prefix("~/"), &home) {
            (Some(rest), Some(h)) => h.join(rest),
            _ => Path::new(cwd).join(w),
        };
        let p = whole(&p);
        if !out.contains(&p) {
            out.push(p);
        }
    }
    out
}

/// Is it worth looking at what this command left? Not after what only reads, moves around or goes to another machine.
pub fn may_write(command: &str, cwd: &str) -> bool {
    let first = command.split_whitespace().find(|w| *w != "sudo" && !w.contains('=')).unwrap_or("");
    let skipped = ["cd", "z", "pushd", "popd", "export", "unset", "alias", "ssh", "less", "more", "man", "top", "htop", "btop", "watch", "exit", "clear", "chmod", "chown", "chgrp", "kill", "rm", "rmdir", "recipe", "sleep", "ping"];
    let alone = !command.contains(['>', '|', ';', '&', '\n']);
    !(alone && skipped.contains(&first)) && !first.starts_with("brash") && !crate::pipes::line_only_reads(command, cwd)
}

/// What changed in `cwd` (and in what the line names) since `began`, in nanoseconds.
pub fn born(command: &str, cwd: &str, began: i64, code: i32, ms: u64) -> Option<Birth> {
    let words = named(command, cwd);
    let mut made: Vec<Made> = Vec::new();
    let mut seen = HashSet::new();
    let mut add = |p: &Path, m: &std::fs::Metadata, named: bool| {
        // (the date something was made or moved here: `tar` and `cp -p` give it the date it had)
        if m.is_file() && stamp(m).max(m.ctime().saturating_mul(1_000_000_000).saturating_add(m.ctime_nsec())) >= began && seen.insert(p.to_path_buf()) {
            made.push(Made { path: p.to_string_lossy().into_owned(), size: m.len(), mtime: stamp(m), named });
        }
    };
    let until = Instant::now() + PATIENCE;
    // first what is named, and what is in the directories that are
    let home = dirs::home_dir().and_then(|h| std::fs::canonicalize(h).ok());
    let here = std::fs::canonicalize(cwd).ok()?;
    let mut dirs = std::collections::VecDeque::new();
    for w in &words {
        match std::fs::symlink_metadata(w) {
            Ok(m) if m.is_dir() && !here.starts_with(w) => dirs.push_back((w.clone(), 1, true)),
            Ok(m) => add(w, &m, true),
            Err(_) => {}
        }
    }
    // (in the home, or in `/`, only what is there: all of it is under them)
    let shallow = here.parent().is_none() || home.as_deref() == Some(&here);
    dirs.push_back((here, if shallow { DEEP } else { 0 }, false));
    let mut left = ENTRIES;
    while let Some((d, deep, named)) = dirs.pop_front() {
        let Ok(entries) = std::fs::read_dir(&d) else { continue };
        for e in entries.flatten() {
            left = left.saturating_sub(1);
            if left == 0 || Instant::now() > until {
                dirs.clear();
                break;
            }
            let Ok(m) = e.metadata() else { continue };
            if m.is_dir() {
                if deep < DEEP && !SKIPPED.iter().any(|s| e.file_name() == *s) {
                    dirs.push_back((e.path(), deep + 1, named));
                }
            } else {
                add(&e.path(), &m, named);
            }
        }
    }
    made.sort_by_key(|m| (!m.named, m.path.matches('/').count()));
    made.truncate(MOST);
    let moves = command.split_whitespace().next() == Some("mv");
    let is_made = |p: &Path| made.iter().any(|m| Path::new(&m.path) == p);
    let from = words.iter().skip(1).filter(|p| !is_made(p) && (p.is_file() || moves && !p.exists())).map(|p| p.to_string_lossy().into_owned()).take(MOST).collect();
    // (it is written as it was run, without what is secret in it)
    let command = crate::secrets::Hider::new(true).text(command);
    (!made.is_empty()).then_some(Birth { at: crate::recall::now(), code, ms, cwd: cwd.to_string(), command, from, made })
}

fn keep(b: &Birth) {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let (Some(path), Some(line)) = (path(), b.line()) else { return };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > FULL) {
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let half = text.len() / 2;
        let from = (half..text.len()).find(|&i| text.as_bytes()[i] == b'\n').map_or(0, |i| i + 1);
        let new = path.with_extension(format!("new{}", std::process::id()));
        let written = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&new).and_then(|mut f| f.write_all(&text.as_bytes()[from..]));
        let _ = if written.is_ok() { std::fs::rename(&new, &path) } else { std::fs::remove_file(&new) };
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().append(true).create(true).mode(0o600).open(&path) {
        let _ = f.write_all(line.as_bytes());
    }
}

/// The time, in nanoseconds, as the files have it.
pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as i64)
}

/// A command that began at `began` (see `now`) has ended: see in the background what it left.
pub fn note(command: String, cwd: String, began: i64, code: i32, ms: u64) {
    if !may_write(&command, &cwd) {
        return;
    }
    // (the clock of the files goes in steps of some thousandths)
    let began = began.saturating_sub(15_000_000);
    std::thread::spawn(move || {
        if let Some(b) = born(&command, &cwd, began, code, ms) {
            keep(&b);
        }
    });
}

fn all() -> Vec<Birth> {
    path().and_then(|p| std::fs::read(p).ok()).map(|t| String::from_utf8_lossy(&t).lines().filter_map(Birth::parse).collect()).unwrap_or_default()
}

/// The last command before `until` that made `file`: if it is on the line of one, that one.
fn of<'a>(births: &'a [Birth], file: &str, until: u64) -> Option<(&'a Birth, &'a Made)> {
    let found = || births.iter().rev().filter(|b| b.at <= until).filter_map(|b| b.made.iter().find(|m| m.path == file).map(|m| (b, m)));
    let last = found().next()?;
    // (something else was running while that one wrote it: the one that names it knows better, if it is still as that one left it)
    Some(found().find(|(_, m)| m.named && (m.size, m.mtime) == (last.1.size, last.1.mtime)).unwrap_or(last))
}

fn tree(births: &[Birth], b: &Birth, before: &str, deep: usize, seen: &mut HashSet<String>, out: &mut Vec<String>) {
    let short = crate::board::short_dir;
    for (i, f) in b.from.iter().enumerate() {
        let last = i + 1 == b.from.len();
        let gone = if Path::new(f).exists() { "" } else { " \x1b[2m(not there now)\x1b[0m" };
        out.push(format!("{before}{} {}{gone}", if last { "└─" } else { "├─" }, short(f)));
        let under = format!("{before}{}", if last { "   " } else { "│  " });
        if deep > 0 && seen.insert(f.clone()) {
            if let Some((b, _)) = of(births, f, b.at) {
                out.push(format!("{under}\x1b[2m{} · {}\x1b[0m", crate::board::ago(b.at), crate::peek::clean(&crate::multiline::one_line(&b.command))));
                tree(births, b, &under, deep - 1, seen, out);
            }
        }
    }
}

pub struct Found {
    pub lines: Vec<String>,
    /// to make it again, if it can be said
    pub again: Result<String, String>,
}

fn told(births: &[Birth], file: &Path, cwd: &str) -> Result<Found, String> {
    let name = crate::board::short_dir(&file.to_string_lossy());
    let Some((b, m)) = of(births, &file.to_string_lossy(), u64::MAX) else {
        let when = std::fs::metadata(file).ok().and_then(|m| u64::try_from(m.mtime()).ok()).map(|t| format!(" (it was last written {})", crate::board::ago(t)));
        return Err(match when {
            Some(w) => format!("{name}: no command run in brash is known to have made it{w}"),
            None => format!("{name}: it is not there, and nothing is known of it"),
        });
    };
    let ended = if b.code == 0 { "\x1b[32m✓\x1b[0m".to_string() } else { format!("\x1b[31m✗ {}\x1b[0m", b.code) };
    let mut lines = vec![
        format!("\x1b[1m{name}\x1b[0m"),
        format!("  {ended} {}", crate::peek::clean(&crate::multiline::one_line(&b.command))),
        format!("  \x1b[2m{} · in {} · took {}\x1b[0m", crate::board::ago(b.at), crate::board::short_dir(&b.cwd), crate::progress::brief(b.ms)),
    ];
    let now = std::fs::metadata(file);
    let state = match &now {
        Err(_) => Some("it is not there now"),
        Ok(n) if (n.len(), stamp(n)) != (m.size, m.mtime) => Some("it has changed since, out of brash"),
        Ok(_) => None,
    };
    lines.extend(state.map(|s| format!("  \x1b[33m{s}\x1b[0m")));
    if !m.named {
        lines.push("  \x1b[33mthe command does not name it: it changed while it ran\x1b[0m".into());
    }
    if !b.from.is_empty() {
        lines.push("  from".into());
        tree(births, b, "  ", 5, &mut HashSet::from([file.to_string_lossy().into_owned()]), &mut lines);
    }
    let others: Vec<&Made> = b.made.iter().filter(|o| o.path != m.path && (o.named || m.named == o.named)).collect();
    if !others.is_empty() {
        let names: Vec<String> = others.iter().take(4).map(|o| Path::new(&o.path).strip_prefix(&b.cwd).map_or(o.path.clone(), |p| p.to_string_lossy().into_owned())).collect();
        let more = if others.len() > 4 { format!(" and {} more", others.len() - 4) } else { String::new() };
        lines.push(format!("  \x1b[2mwith it: {}{more}\x1b[0m", names.join(", ")));
    }
    let again = if b.command.contains('•') {
        Err("the command had a password in it, that was not kept".into())
    } else if b.cwd == cwd {
        Ok(b.command.clone())
    } else {
        Ok(format!("cd {} && {}", crate::executor::shell_quote(&b.cwd), b.command))
    };
    Ok(Found { lines, again })
}

/// `brash-origin FILE`.
pub fn ask(file: &str, cwd: &str) -> Result<Found, String> {
    let name = crate::impact::one_path(file).unwrap_or_else(|| file.to_string());
    told(&all(), &whole(&Path::new(cwd).join(name)), cwd)
}

/// The files that are known and are still there, the newest first: to choose one.
pub fn known() -> Vec<(String, String)> {
    let mut seen: HashMap<String, ()> = HashMap::new();
    let mut out = Vec::new();
    for b in all().into_iter().rev() {
        for m in b.made.iter().filter(|m| m.named) {
            if out.len() < 300 && seen.insert(m.path.clone(), ()).is_none() && Path::new(&m.path).exists() {
                out.push((m.path.clone(), format!("{} · {}", crate::board::ago(b.at), crate::peek::clean(&crate::multiline::one_line(&b.command)))));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_says_where_it_comes_from() {
        let d = std::env::temp_dir().join(format!("brash-origin-{}", std::process::id()));
        std::fs::create_dir_all(d.join("out")).unwrap();
        let d = std::fs::canonicalize(d).unwrap();
        let cwd = d.to_string_lossy().into_owned();
        let old = |p: &str| {
            // (its date is changed: the directory says when it was made, so it is made old by asking from later)
            std::fs::write(d.join(p), "x").unwrap();
        };
        old("data.csv");
        std::thread::sleep(Duration::from_millis(60));
        let began = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos() as i64 - 15_000_000;
        std::fs::write(d.join("clean.csv"), "1").unwrap();
        std::fs::write(d.join("out/other.log"), "2").unwrap();
        let first = born("sort data.csv > clean.csv", &cwd, began, 0, 40).unwrap();
        assert_eq!(first.from, [format!("{cwd}/data.csv")]);
        assert_eq!(first.made.iter().map(|m| (m.path.rsplit('/').next().unwrap(), m.named)).collect::<Vec<_>>(), [("clean.csv", true), ("other.log", false)]);
        std::fs::write(d.join("report.pdf"), "3").unwrap();
        let mut second = born("python make.py --output=report.pdf clean.csv", &cwd, began, 0, 40).unwrap();
        second.made.retain(|m| m.path.ends_with("pdf"));
        second.from = vec![format!("{cwd}/clean.csv")];
        // what is written is read back
        let births: Vec<Birth> = [&first, &second].iter().map(|b| Birth::parse(b.line().unwrap().trim_end()).unwrap()).collect();
        assert_eq!(births, [first, second]);
        let found = told(&births, &d.join("report.pdf"), "/").unwrap();
        let text = found.lines.join("\n");
        assert!(text.contains("python make.py") && text.contains("sort data.csv > clean.csv") && text.contains("   └─ ") && !text.contains("changed"), "{text}");
        assert_eq!(found.again.unwrap(), format!("cd '{cwd}' && python make.py --output=report.pdf clean.csv"));
        std::fs::write(d.join("report.pdf"), "longer").unwrap();
        assert!(told(&births, &d.join("report.pdf"), &cwd).unwrap().lines.join("\n").contains("changed since"));
        assert!(told(&births, &d.join("out/other.log"), &cwd).unwrap().lines.join("\n").contains("does not name it"));
        assert!(told(&births, &d.join("data.csv"), &cwd).is_err_and(|e| e.contains("no command")));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn not_all_commands_are_looked_at() {
        for yes in ["make", "sort a > b", "curl -O x", "cp a b", "cd x && make", "sudo tar xf a", "LANG=C make"] {
            assert!(may_write(yes, "/"), "{yes}");
        }
        for no in ["ls -l", "cat a | grep b", "cd /tmp", "ssh host", "brash-git", "sudo chmod 600 x", "sleep 5"] {
            assert!(!may_write(no, "/"), "{no}");
        }
        assert_eq!(named("sort 'a b' >/x/c --out=/x/d", "/x"), ["sort", "a b", "c", "d"].map(|n| Path::new("/x").join(n)));
        assert!(Birth { at: 1, code: 0, ms: 1, cwd: "/a\nb".into(), command: "x".into(), from: vec![], made: vec![] }.line().is_none());
    }

    #[test]
    fn who_names_it_knows_better() {
        let made = |named| vec![Made { path: "/a".into(), size: 1, mtime: 5, named }];
        let b = |at, command: &str, named| Birth { at, code: 0, ms: 1, cwd: "/".into(), command: command.into(), from: vec![], made: made(named) };
        let all = [b(1, "gcc -o a", true), b(2, "sleep 1; true", false)];
        assert_eq!(of(&all, "/a", u64::MAX).unwrap().0.command, "gcc -o a");
        assert_eq!(of(&all, "/b", u64::MAX), None);
        let mut other = all.clone();
        other[1].made[0].mtime = 9;
        assert_eq!(of(&other, "/a", u64::MAX).unwrap().0.command, "sleep 1; true");
    }
}

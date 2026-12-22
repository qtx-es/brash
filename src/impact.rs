//! What a command that changes files would touch (`rm *.log`, `mv`, `cp`, `chmod`...), seen before it runs. Nothing is
//! run to know it: the line is read, its patterns are looked up, and what is there is counted.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// How long looking may take, and how many files are counted at most.
const PATIENCE: Duration = Duration::from_millis(600);
const MOST: usize = 200_000;

/// A thing that would be touched.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub name: String,
    pub dir: bool,
    /// of all that is inside
    pub bytes: u64,
    /// files inside (of a directory)
    pub files: usize,
    /// `mv a b` with a `b` that is there: it would be lost
    pub over: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Seen {
    /// the program (`rm`)
    pub program: String,
    pub items: Vec<Item>,
    /// what was written and is nowhere
    pub missing: Vec<String>,
    pub files: usize,
    pub dirs: usize,
    pub bytes: u64,
    /// there was more than could be counted
    pub more: bool,
    /// `rm dir` without `-r`: it will not do it
    pub refuses: bool,
}

/// A word of the line: its characters, and whether each was in quotes (and so means only itself).
type Word = Vec<(char, bool)>;

fn text(w: &Word) -> String {
    w.iter().map(|c| c.0).collect()
}

/// The words of a line without anything the shell would have to run to know. `None`: it cannot be told.
fn words(line: &str) -> Option<Vec<Word>> {
    let mut out: Vec<Word> = Vec::new();
    let mut word: Option<Word> = None;
    let mut quote: Option<char> = None;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some('\''), '\'') | (Some('"'), '"') => quote = None,
            (Some('\''), c) => word.get_or_insert_with(Vec::new).push((c, true)),
            (_, '`') => return None,
            (_, '$') => {
                let braces = chars.next_if_eq(&'{').is_some();
                let mut name = String::new();
                while let Some(c) = chars.next_if(|c| c.is_ascii_alphanumeric() || *c == '_') {
                    name.push(c);
                }
                if name.is_empty() || (braces && chars.next() != Some('}')) {
                    return None;
                }
                let value = std::env::var(&name).ok()?;
                // (what has spaces out of quotes would be several words)
                if quote.is_none() && value.contains(char::is_whitespace) {
                    return None;
                }
                word.get_or_insert_with(Vec::new).extend(value.chars().map(|c| (c, true)));
            }
            (Some(_), '\\') => match chars.next() {
                Some(c @ ('"' | '\\' | '$' | '`')) => word.get_or_insert_with(Vec::new).push((c, true)),
                Some(c) => word.get_or_insert_with(Vec::new).extend([('\\', true), (c, true)]),
                None => return None,
            },
            (Some(_), c) => word.get_or_insert_with(Vec::new).push((c, true)),
            (None, '\\') => word.get_or_insert_with(Vec::new).push((chars.next()?, true)),
            (None, '\'' | '"') => {
                quote = Some(c);
                word.get_or_insert_with(Vec::new);
            }
            (None, '<' | '>' | '(' | ')') => return None,
            (None, c) if c.is_whitespace() => out.extend(word.take()),
            (None, c) => word.get_or_insert_with(Vec::new).push((c, false)),
        }
    }
    if quote.is_some() {
        return None; // it is still being written
    }
    out.extend(word);
    Some(out)
}

/// `a{b,c}` as `ab` and `ac`.
fn braces(w: Word) -> Vec<Word> {
    let Some(open) = w.iter().position(|c| *c == ('{', false)) else { return vec![w] };
    let (mut depth, mut commas, mut close) = (0, Vec::new(), None);
    for (i, c) in w.iter().enumerate().skip(open) {
        match c {
            ('{', false) => depth += 1,
            ('}', false) => {
                depth -= 1;
                if depth == 0 {
                    close = Some(i);
                    break;
                }
            }
            (',', false) if depth == 1 => commas.push(i),
            _ => {}
        }
    }
    let Some(close) = close.filter(|_| !commas.is_empty()) else { return vec![w] };
    let mut edges = vec![open];
    edges.extend(commas);
    edges.push(close);
    let mut out = Vec::new();
    for pair in edges.windows(2) {
        let one: Word = w[..open].iter().chain(&w[pair[0] + 1..pair[1]]).chain(&w[close + 1..]).copied().collect();
        out.extend(braces(one));
        if out.len() > 1000 {
            break;
        }
    }
    out
}

/// Does `name` have the form of `p` (`*`, `?`, `[a-z]`)?
fn fits(p: &[(char, bool)], name: &[char]) -> bool {
    match p.first() {
        None => name.is_empty(),
        Some(('*', false)) => (0..=name.len()).any(|i| fits(&p[1..], &name[i..])),
        Some(('?', false)) => !name.is_empty() && fits(&p[1..], &name[1..]),
        Some(('[', false)) => {
            let Some(&c) = name.first() else { return false };
            let not = matches!(p.get(1), Some(('!' | '^', false)));
            let from = if not { 2 } else { 1 };
            let Some(end) = (from + 1..p.len()).find(|&i| p[i].0 == ']') else { return c == '[' && fits(&p[1..], &name[1..]) };
            let set = &p[from..end];
            let mut found = false;
            let mut i = 0;
            while i < set.len() {
                if i + 2 < set.len() && set[i + 1].0 == '-' {
                    found |= (set[i].0..=set[i + 2].0).contains(&c);
                    i += 3;
                } else {
                    found |= set[i].0 == c;
                    i += 1;
                }
            }
            found != not && fits(&p[end + 1..], &name[1..])
        }
        Some((c, _)) => name.first() == Some(c) && fits(&p[1..], &name[1..]),
    }
}

/// The paths a word means: itself, or what its pattern finds. `Err`: its pattern finds nothing.
fn expand(w: &Word, cwd: &Path, until: Instant) -> Result<Vec<String>, String> {
    let mut w = w.clone();
    if w.first() == Some(&('~', false)) && w.get(1).is_none_or(|c| c.0 == '/') {
        if let Some(home) = dirs::home_dir() {
            w.splice(..1, home.to_string_lossy().chars().map(|c| (c, true)));
        }
    }
    if !w.iter().any(|c| matches!(c, ('*' | '?' | '[', false))) {
        return Ok(vec![text(&w)]);
    }
    let absolute = w.first().is_some_and(|c| c.0 == '/');
    let mut found = vec![if absolute { "/".to_string() } else { String::new() }];
    let parts: Vec<&[(char, bool)]> = w.split(|c| c.0 == '/').filter(|p| !p.is_empty()).collect();
    for (k, part) in parts.iter().enumerate() {
        let mut next = Vec::new();
        for base in &found {
            if !part.iter().any(|c| matches!(c, ('*' | '?' | '[', false))) {
                let path = format!("{base}{}", part.iter().map(|c| c.0).collect::<String>());
                if cwd.join(&path).symlink_metadata().is_ok() {
                    next.push(path);
                }
                continue;
            }
            // (`**` is `*` but in a shell set to walk down: what is not known is not said)
            let Ok(dir) = std::fs::read_dir(cwd.join(if base.is_empty() { "." } else { base })) else { continue };
            for e in dir.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if name.starts_with('.') && part[0].0 != '.' {
                    continue;
                }
                if fits(part, &name.chars().collect::<Vec<_>>()) {
                    next.push(format!("{base}{name}"));
                }
                if next.len() >= MOST || Instant::now() > until {
                    break;
                }
            }
        }
        if k + 1 < parts.len() {
            next.retain(|p| cwd.join(p).is_dir());
            next.iter_mut().for_each(|p| p.push('/'));
        }
        next.sort();
        found = next;
    }
    if found.is_empty() { Err(text(&w)) } else { Ok(found) }
}

/// The path a word of the line names, without its quotes and with `~` and its variables read. `None`: it cannot be told.
pub fn one_path(word: &str) -> Option<String> {
    let w = words(word)?;
    let [w] = &w[..] else { return None };
    let t = text(w);
    match t.strip_prefix("~/").filter(|_| w[0] == ('~', false)) {
        Some(rest) => Some(dirs::home_dir()?.join(rest).to_string_lossy().into_owned()),
        None => Some(t),
    }
}

/// The words of one command as its program would get them, with its patterns looked up. `None`: it cannot be told (or it
/// begins with a variable of its own, `A=1 ls`).
pub fn argv(line: &str, cwd: &str) -> Option<Vec<String>> {
    let until = Instant::now() + PATIENCE;
    let mut out = Vec::new();
    for w in words(line)? {
        for w in braces(w) {
            match expand(&w, Path::new(cwd), until) {
                Ok(found) => out.extend(found),
                Err(itself) => out.push(itself),
            }
        }
    }
    (!out.first()?.contains('=')).then_some(out)
}

/// The files and the bytes inside `path`. False: there is more than what was counted.
fn weigh(path: &Path, files: &mut usize, bytes: &mut u64, until: Instant) -> bool {
    use std::os::unix::fs::MetadataExt;
    let mut waiting = vec![path.to_path_buf()];
    while let Some(dir) = waiting.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for e in entries.flatten() {
            let Ok(m) = e.metadata() else { continue };
            if m.is_dir() {
                waiting.push(e.path());
            } else {
                *files += 1;
                *bytes += m.size();
            }
            if *files >= MOST || Instant::now() > until {
                return false;
            }
        }
    }
    true
}

/// The files and bytes inside a folder, and whether that is all of it.
pub fn weight(path: &Path, patience: Duration) -> (usize, u64, bool) {
    let (mut files, mut bytes) = (0, 0);
    let all = weigh(path, &mut files, &mut bytes, Instant::now() + patience);
    (files, bytes, all)
}

fn item(path: &str, cwd: &Path, until: Instant, more: &mut bool) -> Option<Item> {
    use std::os::unix::fs::MetadataExt;
    let full = cwd.join(path);
    let m = full.symlink_metadata().ok()?;
    let mut i = Item { name: path.to_string(), dir: m.is_dir(), bytes: 0, files: 0, over: false };
    if i.dir {
        *more |= !weigh(&full, &mut i.files, &mut i.bytes, until);
    } else {
        i.bytes = m.size();
    }
    Some(i)
}

/// The program of the last command of the line, if it is one to look at: what is asked while it is written.
pub fn program(line: &str, known: &[String]) -> Option<String> {
    let mut found = None;
    for part in parts(line) {
        let words = words(part)?;
        let mut w = words.iter().map(text).skip_while(|w| matches!(w.as_str(), "sudo" | "doas" | "command" | "env" | "nice"));
        let Some(p) = w.next() else { continue };
        let p = p.rsplit('/').next().unwrap_or(&p).to_string();
        // (of git, only what throws files away)
        let looks = known.contains(&p) && (p != "git" || w.next().as_deref() == Some("clean"));
        match (looks, &found) {
            (true, None) => found = Some(p),
            (true, Some(_)) => return None, // two of them: what the second finds depends on the first
            _ => {}
        }
    }
    found
}

/// The commands of a line, as far as `;`, `&&`, `|` out of quotes.
fn parts(line: &str) -> Vec<&str> {
    let (mut out, mut from, mut quote, mut escaped) = (Vec::new(), 0, None, false);
    for (i, c) in line.char_indices() {
        if std::mem::take(&mut escaped) {
            continue;
        }
        match (quote, c) {
            (Some('\''), '\\') => {}
            (_, '\\') => escaped = true,
            (Some(q), c) if q == c => quote = None,
            (None, '\'' | '"') => quote = Some(c),
            (None, ';' | '&' | '|' | '\n') => {
                out.push(&line[from..i]);
                from = i + 1;
            }
            _ => {}
        }
    }
    out.push(&line[from..]);
    out.retain(|p| !p.trim().is_empty());
    out
}

/// What `line` would touch, run in `cwd`. `None`: nothing, or it cannot be told.
pub fn look(line: &str, cwd: &str, known: &[String]) -> Option<Seen> {
    let program = program(line, known)?;
    // (after a `cd` the files are others)
    let all = parts(line);
    let first = |p: &&str| p.split_whitespace().next().is_some_and(|w| w == "cd" || w == "pushd");
    if all.iter().any(first) {
        return None;
    }
    let part = all.into_iter().find(|p| crate::impact::program(p, known).is_some())?;
    let until = Instant::now() + PATIENCE;
    let dir = PathBuf::from(cwd);
    let words = words(part)?;
    let at = words.iter().position(|w| text(w).rsplit('/').next() == Some(&program))?;
    if program == "git" {
        return git_clean(&words[at + 1..], cwd);
    }
    let (mut flags, mut args, mut only_args) = (Vec::new(), Vec::new(), false);
    for w in &words[at + 1..] {
        let t = text(w);
        if only_args || t == "-" || !t.starts_with('-') {
            args.push(w.clone());
        } else if t == "--" {
            only_args = true;
        } else {
            flags.push(t);
        }
    }
    let short = |c: char| flags.iter().any(|f| !f.starts_with("--") && f.contains(c));
    let long = |n: &str| flags.iter().any(|f| f == n || f.starts_with(&format!("{n}=")));
    let mut seen = Seen { program: program.clone(), ..Seen::default() };
    // the first word that is not a file: a mode, an owner
    if matches!(program.as_str(), "chmod" | "chown" | "chgrp") && !long("--reference") && !args.is_empty() {
        args.remove(0);
    }
    if program == "truncate" && short('s') && !args.is_empty() {
        args.remove(0);
    }
    let moves = matches!(program.as_str(), "mv" | "cp");
    if moves && (short('t') || long("--target-directory")) {
        return None;
    }
    let to = if moves { if args.len() > 1 { args.pop() } else { return None } } else { None };
    let recursive = short('r') || short('R') || long("--recursive");
    for w in args.into_iter().flat_map(braces) {
        match expand(&w, &dir, until) {
            Ok(paths) => {
                for p in paths {
                    if p.is_empty() {
                        continue;
                    }
                    match item(&p, &dir, until, &mut seen.more) {
                        Some(i) if !seen.items.iter().any(|x| x.name == i.name) => seen.items.push(i),
                        Some(_) => {}
                        None => seen.missing.push(p),
                    }
                }
            }
            Err(p) => seen.missing.push(p),
        }
    }
    if let Some(to) = to {
        let to = braces(to).into_iter().next().and_then(|w| expand(&w, &dir, until).ok()).filter(|t| t.len() == 1)?.remove(0);
        let place = dir.join(&to);
        // (what is over is only a loss if it is there and nothing keeps it)
        let kept = short('n') || short('i') || short('b') || long("--no-clobber") || long("--backup") || long("--interactive");
        for i in &mut seen.items {
            let name = Path::new(&i.name).file_name().unwrap_or_default().to_os_string();
            let target = if place.is_dir() { place.join(name) } else { place.clone() };
            i.over = !kept && target.symlink_metadata().is_ok_and(|m| !m.is_dir()) && !i.dir;
        }
        // of a copy or a move that loses nothing there is nothing to warn of, but how much it is
        if seen.items.len() < 2 && !seen.items.iter().any(|i| i.over || i.dir) && seen.missing.is_empty() {
            return None;
        }
    }
    let deep = recursive || moves;
    for i in &seen.items {
        if i.dir {
            seen.dirs += 1;
            seen.files += if deep { i.files } else { 0 };
        } else {
            seen.files += 1;
        }
        seen.bytes += if i.dir && !deep { 0 } else { i.bytes };
    }
    seen.refuses = program == "rm" && !recursive && !short('d') && seen.dirs > 0;
    (!seen.items.is_empty() || !seen.missing.is_empty()).then_some(seen)
}

/// `git clean`: it is asked to say it without doing it.
fn git_clean(words: &[Word], cwd: &str) -> Option<Seen> {
    let mut c = std::process::Command::new("git");
    c.args(["-c", "core.quotePath=false", "clean", "-n"]);
    for w in words.iter().skip(1) {
        let t = text(w);
        // (nothing that is not known to only choose)
        match t.strip_prefix('-') {
            Some(f) if !f.starts_with('-') && f.chars().all(|c| "fdxXqn".contains(c)) => {
                c.args(f.chars().filter(|c| "dxX".contains(*c)).map(|c| format!("-{c}")));
            }
            Some("-force" | "-dry-run" | "-") => {}
            Some(_) => return None,
            None if t.contains(['*', '?', '[']) => return None,
            None => {
                c.args(["--", &t]);
            }
        }
    }
    c.current_dir(cwd).env("GIT_OPTIONAL_LOCKS", "0").stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null());
    let (status, out) = crate::executor::output_within(&mut c, Duration::from_secs(3))?;
    if !status.success() {
        return None;
    }
    let until = Instant::now() + PATIENCE;
    let mut seen = Seen { program: "git clean".into(), ..Seen::default() };
    for line in String::from_utf8_lossy(&out).lines() {
        let Some(name) = line.strip_prefix("Would remove ") else { continue };
        if let Some(i) = item(name, Path::new(cwd), until, &mut seen.more) {
            seen.files += if i.dir { i.files } else { 1 };
            seen.dirs += usize::from(i.dir);
            seen.bytes += i.bytes;
            seen.items.push(i);
        }
    }
    (!seen.items.is_empty()).then_some(seen)
}

pub fn bytes(n: u64) -> String {
    let (mut n, mut i) = (n as f64, 0);
    while n >= 1000.0 && i < 4 {
        n /= 1000.0;
        i += 1;
    }
    if i == 0 { format!("{n} B") } else { format!("{n:.1} {}", ["", "KB", "MB", "GB", "TB"][i]) }
}

impl Seen {
    /// All of it in a few words: `12 files · 3 folders · 4.2 MB`.
    pub fn summary(&self) -> String {
        let count = |n: usize, one: &str, many: &str| format!("{n}{} {}", if self.more { "+" } else { "" }, if n == 1 { one } else { many });
        let mut out = Vec::new();
        if self.items.is_empty() {
            return "nothing matches".into();
        }
        if self.files > 0 || self.dirs == 0 {
            out.push(count(self.files, "file", "files"));
        }
        if self.dirs > 0 {
            out.push(count(self.dirs, "folder", "folders"));
        }
        if self.bytes > 0 {
            out.push(bytes(self.bytes));
        }
        let over = self.items.iter().filter(|i| i.over).count();
        if over > 0 {
            out.push(format!("{over} overwritten"));
        }
        if self.refuses {
            out.push("folders need -r".into());
        }
        if !self.missing.is_empty() {
            out.push(format!("{} not found", self.missing.len()));
        }
        out.join(" · ")
    }

    /// Is it something that is lost, and not only changed or moved?
    pub fn loses(&self) -> bool {
        matches!(self.program.as_str(), "rm" | "rmdir" | "shred" | "truncate" | "unlink" | "git clean") || self.items.iter().any(|i| i.over)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("brash-impact-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("dir/deep")).unwrap();
        for (f, n) in [("a.log", 10), ("b.log", 20), ("c.txt", 5), (".hidden.log", 1), ("with space.log", 7), ("dir/x", 100), ("dir/deep/y", 200)] {
            std::fs::write(d.join(f), "x".repeat(n)).unwrap();
        }
        d
    }

    fn see(line: &str, d: &Path) -> Option<Seen> {
        look(line, d.to_str().unwrap(), &crate::extras::Extras::default().impact_commands)
    }

    fn names(line: &str, d: &Path) -> Vec<String> {
        see(line, d).map(|s| s.items.iter().map(|i| i.name.clone()).collect()).unwrap_or_default()
    }

    #[test]
    fn the_files_of_a_pattern() {
        let d = place("glob");
        assert_eq!(names("rm *.log", &d), ["a.log", "b.log", "with space.log"]);
        assert_eq!(names("rm -f ./?.log", &d), ["./a.log", "./b.log"]);
        assert_eq!(names("rm {a,b}.log c.txt", &d), ["a.log", "b.log", "c.txt"]);
        assert_eq!(names("rm [!a].log", &d), ["b.log"]);
        assert_eq!(names("rm [a-b].log", &d), ["a.log", "b.log"]);
        assert_eq!(names("rm .h*", &d), [".hidden.log"]);
        assert_eq!(names("rm 'with space.log'", &d), ["with space.log"]);
        assert_eq!(names("rm with\\ space.log", &d), ["with space.log"]);
        assert_eq!(names("rm d*/x", &d), ["dir/x"]);
        assert_eq!(names("echo hi && sudo rm a.log", &d), ["a.log"]);
        // in quotes it is no pattern
        let s = see("rm '*.log'", &d).unwrap();
        assert!(s.items.is_empty() && s.missing == ["*.log"], "{s:?}");
        assert_eq!(s.summary(), "nothing matches");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn it_is_counted_with_what_is_inside() {
        let d = place("count");
        let s = see("rm -rf dir *.log", &d).unwrap();
        assert_eq!((s.files, s.dirs, s.bytes), (5, 1, 337));
        assert_eq!(s.summary(), "5 files · 1 folder · 337 B");
        assert!(s.loses() && !s.refuses);
        let s = see("rm dir", &d).unwrap();
        assert!(s.refuses && s.summary().contains("folders need -r"), "{}", s.summary());
        let s = see("rm a.log nope", &d).unwrap();
        assert_eq!(s.summary(), "1 file · 10 B · 1 not found");
        // a mode is not a file
        let s = see("chmod -R 644 dir", &d).unwrap();
        assert_eq!((s.files, s.dirs, s.loses()), (2, 1, false));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn what_would_be_overwritten() {
        let d = place("over");
        let s = see("mv a.log b.log", &d).unwrap();
        assert!(s.items[0].over && s.loses() && s.summary().contains("1 overwritten"), "{}", s.summary());
        assert!(see("mv -n a.log b.log", &d).is_none());
        assert!(see("cp a.log new.log", &d).is_none());
        std::fs::write(d.join("dir/a.log"), "old").unwrap();
        let s = see("cp *.log dir/", &d).unwrap();
        assert_eq!(s.items.iter().filter(|i| i.over).map(|i| i.name.as_str()).collect::<Vec<_>>(), ["a.log"]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn what_cannot_be_known_is_not_said() {
        let d = place("unknown");
        for line in ["rm $(ls)", "rm `ls`", "rm $NOT_THERE_X/a.log", "rm 'a", "ls *.log", "echo rm a.log", "cd dir && rm x", "rm a.log; rm b.log", "rm", "rm a.log > x", "git status", "mv a.log", ""] {
            assert_eq!(see(line, &d), None, "{line}");
        }
        let _ = std::fs::remove_dir_all(&d);
    }
}

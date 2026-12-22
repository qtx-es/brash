//! A line with pipes, seen while it is written: how many lines go through each `|`, and some of them. The commands are run
//! to know it, so only those that do nothing but read, one by one and without a shell, for a moment and up to a size.
//! What is not known to be harmless is not run, and neither is what comes after it.

use std::hash::{Hash, Hasher};
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::app::App;

/// How long each command may take, and how much of what it says is taken.
const PATIENCE: Duration = Duration::from_millis(1200);
const MOST: usize = 8 << 20;
/// How long the line has to be still before it is looked at.
const STILL: Duration = Duration::from_millis(220);

#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    /// as it was written
    pub text: String,
    pub lines: usize,
    /// there was more than what was taken
    pub more: bool,
    /// it is not run until you press Enter
    pub not_run: bool,
    pub failed: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Flow {
    pub steps: Vec<Step>,
    /// the first lines that come out
    pub sample: Vec<String>,
}

#[derive(Default)]
pub struct Looked {
    line: String,
    cwd: String,
    since: Option<Instant>,
    asked: bool,
    flow: Option<Arc<Flow>>,
    /// what each command said, not to run it again while the next one is written
    kept: Vec<(u64, Instant, Arc<Said>)>,
}

pub type Shared = Arc<Mutex<Looked>>;

struct Said {
    out: Vec<u8>,
    more: bool,
    failed: bool,
}

/// The parts of a line between `|`, if there is nothing else in it that joins commands.
fn parts(line: &str) -> Option<Vec<&str>> {
    let (mut out, mut from, mut quote, mut escaped) = (Vec::new(), 0, None, false);
    for (i, c) in line.char_indices() {
        if std::mem::take(&mut escaped) {
            continue;
        }
        match (quote, c) {
            (Some('\''), '\\') => {}
            (_, '\\') => escaped = true,
            (Some(q), c) if q == c => quote = None,
            (Some(_), _) => {}
            (None, '\'' | '"') => quote = Some(c),
            (None, ';' | '&' | '\n' | '<' | '>' | '(' | ')' | '#') => return None,
            (None, '|') => {
                out.push(&line[from..i]);
                from = i + 1;
            }
            _ => {}
        }
    }
    out.push(&line[from..]);
    // (`||` is not a pipe)
    let n = out.len();
    (n > 1 && out[..n - 1].iter().all(|p| !p.trim().is_empty())).then_some(out)
}

/// Is any of the short options in `letters`, alone or with others (`-ro`), or a long one that begins like these?
fn has(args: &[String], letters: &str, long: &[&str]) -> bool {
    args.iter().take_while(|a| *a != "--").any(|a| match a.strip_prefix("--") {
        // (a long option can be written cut)
        Some(l) => !l.is_empty() && long.iter().any(|x| x.starts_with(l.split('=').next().unwrap_or(l))),
        None => a.strip_prefix('-').is_some_and(|s| s.chars().any(|c| letters.contains(c))),
    })
}

/// A script of `sed` that only prints, deletes or replaces.
fn plain_sed(script: &str) -> bool {
    static FORM: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let form = FORM.get_or_init(|| regex::Regex::new(r"^\s*(?:(?:\d+|\$|/[^/\\]*/)(?:,(?:\d+|\$|/[^/\\]*/))?)?\s*[pdq]\s*$").unwrap());
    if form.is_match(script) {
        return true;
    }
    // `s/a/b/g`: with no `w` nor `e` after it
    let mut c = script.trim().chars();
    let (Some('s'), Some(end)) = (c.next(), c.next()) else { return false };
    if end.is_alphanumeric() || end.is_whitespace() || end == '\\' {
        return false;
    }
    let (mut left, mut escaped, mut flags) = (2, false, String::new());
    for ch in c {
        if left == 0 {
            flags.push(ch);
        } else if std::mem::take(&mut escaped) {
        } else if ch == '\\' {
            escaped = true;
        } else if ch == end {
            left -= 1;
        } else if ch == '\n' {
            return false;
        }
    }
    left == 0 && flags.chars().all(|f| f.is_ascii_digit() || "gpiI".contains(f))
}

/// Does this command only read? (Its program, its options and its files: when in doubt, no.)
pub fn only_reads(argv: &[String], cwd: &str) -> bool {
    let Some((program, args)) = argv.split_first() else { return false };
    let words: Vec<&str> = args.iter().filter(|a| !a.starts_with('-') || *a == "-").map(String::as_str).collect();
    // a pipe or a device: looking at it would take what is for somebody else
    let odd = |a: &str| std::fs::metadata(Path::new(cwd).join(a)).is_ok_and(|m| !m.is_file() && !m.is_dir());
    if args.iter().any(|a| odd(a) || a.split_once('=').is_some_and(|(_, v)| odd(v))) {
        return false;
    }
    match program.as_str() {
        "cat" | "tac" | "nl" | "wc" | "cut" | "tr" | "rev" | "fold" | "fmt" | "paste" | "join" | "comm" | "column" | "seq" | "expand" | "unexpand" | "strings" | "od" | "hexdump" | "md5sum" | "sha1sum"
        | "sha256sum" | "sha512sum" | "cksum" | "jq" | "ls" | "du" | "df" | "ps" | "echo" | "printf" | "stat" | "realpath" | "readlink" | "dirname" | "basename" | "pwd" | "whoami" | "id" | "uname" | "uptime" | "free" | "printenv" | "grep" | "egrep"
        | "fgrep" | "lsblk" | "lscpu" | "tree" => program != "tree" || !has(args, "oR", &["output"]),
        "head" => true,
        // (`-o` writes in macOS, and `-C` compiles)
        "base64" => !has(args, "o", &["output"]),
        "file" => !has(args, "C", &["compile"]),
        "tail" => !has(args, "fF", &["follow", "retry", "pid"]),
        "sort" => !has(args, "oT", &["output", "temporary-directory", "compress-program", "files0-from"]),
        // (a second file is where it writes)
        "uniq" => words.len() <= 1,
        "rg" => !has(args, "", &["pre", "pre-glob", "hostname-bin", "search-zip"]),
        "date" => !has(args, "s", &["set"]) && words.iter().all(|w| w.starts_with('+')),
        "find" => !args.iter().any(|a| ["-exec", "-ok", "-delete", "-fprint", "-fls"].iter().any(|x| a.starts_with(x))),
        "fd" | "fdfind" => !has(args, "xXl", &["exec", "exec-batch", "list-details"]),
        "sed" => {
            let mut scripts = Vec::new();
            let mut it = args.iter();
            while let Some(a) = it.next() {
                match a.as_str() {
                    "-n" | "-E" | "-r" | "-u" => {}
                    "-e" => scripts.extend(it.next()),
                    a if a.starts_with('-') => return false,
                    _ if scripts.is_empty() => scripts.push(a),
                    _ => {}
                }
            }
            !scripts.is_empty() && scripts.iter().all(|s| plain_sed(s))
        }
        "awk" | "gawk" | "mawk" => {
            let mut it = args.iter();
            let script = loop {
                match it.next().map(String::as_str) {
                    Some("-F" | "-v") => {
                        it.next();
                    }
                    Some(a) if a.starts_with("-F") => {}
                    Some(a) if a.starts_with('-') => return false,
                    other => break other,
                }
            };
            // (what it can run or write: `system`, `| "cmd"`, `> "file"`; so a `>` that compares is left out too, but in `NR > 1`)
            script.is_some_and(|s| {
                let bare = regex::Regex::new(r"(?:\bNR|\bNF|\bFNR|\$\d+|\blength)\s*>=?\s*\d+").map_or(s.to_string(), |r| r.replace_all(s, "").into_owned());
                !["system", "getline", "|", ">", "@", "close", "fflush"].iter().any(|x| bare.replace("||", "").contains(x))
            })
        }
        "git" => {
            let rest = &args[1.min(args.len())..];
            let safe = !rest.iter().any(|a| (a.starts_with("--o") && a != "--oneline") || a.starts_with("--ext") || a.starts_with("-O") || a.starts_with("--open"));
            safe && match args.first().map(String::as_str) {
                Some("log" | "show" | "status" | "diff" | "ls-files" | "blame" | "rev-parse" | "rev-list" | "shortlog" | "describe" | "cat-file") => true,
                Some("branch") => rest.iter().all(|a| matches!(a.as_str(), "-a" | "-r" | "-v" | "-vv" | "--list" | "--all" | "--remotes" | "--show-current")),
                Some("tag") => rest.is_empty() || rest[0] == "-l" || rest[0] == "--list",
                Some("remote") => rest.is_empty() || rest == ["-v"],
                Some("stash") => rest.first().is_some_and(|a| a == "list"),
                _ => false,
            }
        }
        _ => false,
    }
}

/// Is all of `line` made of commands that only read?
pub fn line_only_reads(line: &str, cwd: &str) -> bool {
    let one = [line];
    let all = parts(line);
    let all: &[&str] = match &all {
        Some(p) => p,
        None if !line.contains([';', '&', '<', '>', '(', '`', '\n', '|']) => &one,
        None => return false,
    };
    all.iter().all(|p| crate::impact::argv(p, cwd).is_some_and(|a| only_reads(&a, cwd)))
}

/// Run one command with `input`, for a moment.
fn run(argv: &[String], cwd: &str, input: Option<Arc<Said>>, alive: &dyn Fn() -> bool) -> Said {
    let failed = Said { out: Vec::new(), more: false, failed: true };
    let mut c = Command::new(&argv[0]);
    c.args(&argv[1..]).current_dir(cwd).env("GIT_OPTIONAL_LOCKS", "0").env("GIT_PAGER", "cat").stdout(Stdio::piped()).stderr(Stdio::null());
    c.stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() });
    let Ok(mut child) = c.spawn() else { return failed };
    if let (Some(mut to), Some(said)) = (child.stdin.take(), input) {
        std::thread::spawn(move || {
            let _ = to.write_all(&said.out);
        });
    }
    let Some(mut from) = child.stdout.take() else { return failed };
    let (tx, rx) = std::sync::mpsc::sync_channel::<Vec<u8>>(4);
    std::thread::spawn(move || {
        let mut buf = vec![0u8; 1 << 16];
        while let Ok(n @ 1..) = from.read(&mut buf) {
            if tx.send(buf[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    let until = Instant::now() + PATIENCE;
    let (mut out, mut more) = (Vec::new(), false);
    loop {
        match rx.recv_timeout(Duration::from_millis(40)) {
            Ok(b) => out.extend(b),
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            Err(_) => {}
        }
        if out.len() >= MOST || Instant::now() > until || !alive() {
            more = true;
            break;
        }
    }
    if more {
        let _ = child.kill();
    }
    let status = child.wait();
    // (`grep` that finds nothing ends with 1: it did not fail)
    let failed = !more && status.map_or(true, |s| s.code().is_none_or(|c| c > 1 || c == 1 && !argv[0].contains("grep") && argv[0] != "rg"));
    Said { out, more, failed }
}

/// Go through the line. `alive`: it is still the line that is there.
fn look(line: &str, cwd: &str, secrets: bool, shared: &Shared, alive: &dyn Fn() -> bool) -> Option<Flow> {
    let parts = parts(line)?;
    let mut flow = Flow::default();
    let mut before: Option<Arc<Said>> = None;
    let mut key = 0u64;
    let mut stopped = false;
    // (what is in a file that keeps passwords is counted, not shown)
    let mut hidden = false;
    for text in &parts {
        let text = text.trim();
        if text.is_empty() {
            break; // it is about to be written
        }
        let first = text.split_whitespace().next().unwrap_or("");
        let other = crate::executor::alias_command(first).is_some_and(|c| c.split_whitespace().next() != Some(first));
        let argv = crate::impact::argv(text, cwd).filter(|a| !stopped && !other && only_reads(a, cwd) && crate::completion::on_path(&a[0]));
        let Some(argv) = argv else {
            stopped = true;
            flow.steps.push(Step { text: text.into(), lines: 0, more: false, not_run: true, failed: false });
            continue;
        };
        hidden |= !secrets && argv.iter().skip(1).any(|a| crate::peek::is_secret(Path::new(a)));
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (key, &argv, cwd).hash(&mut h);
        key = h.finish();
        let kept = {
            let mut st = shared.lock().unwrap_or_else(|e| e.into_inner());
            st.kept.retain(|k| k.1.elapsed() < Duration::from_secs(10));
            st.kept.iter().find(|k| k.0 == key).map(|k| k.2.clone())
        };
        let said = match kept {
            Some(s) => s,
            None => {
                let s = Arc::new(run(&argv, cwd, before.take(), alive));
                if !alive() {
                    return None;
                }
                let mut st = shared.lock().unwrap_or_else(|e| e.into_inner());
                st.kept.push((key, Instant::now(), s.clone()));
                let extra = st.kept.len().saturating_sub(6);
                st.kept.drain(..extra);
                s
            }
        };
        let lines = said.out.iter().filter(|b| **b == b'\n').count() + usize::from(said.out.last().is_some_and(|b| *b != b'\n'));
        let more = said.more || flow.steps.last().is_some_and(|s| s.more);
        flow.steps.push(Step { text: text.into(), lines, more, not_run: false, failed: said.failed });
        flow.sample = said.out.split(|b| *b == b'\n').take(40).map(|l| crate::peek::clean(&String::from_utf8_lossy(&l[..l.len().min(2000)]))).collect();
        while flow.sample.last().is_some_and(String::is_empty) {
            flow.sample.pop();
        }
        before = Some(said);
    }
    if hidden {
        flow.sample = vec!["it keeps passwords: not shown".into()];
    }
    flow.steps.iter().any(|s| !s.not_run).then_some(flow)
}

static TURN: AtomicU64 = AtomicU64::new(0);

impl App {
    /// Look at the pipes of the line once it has been still for a moment (once per turn).
    pub fn tick_pipes(&mut self) {
        let mut st = self.piped.lock().unwrap_or_else(|e| e.into_inner());
        if !self.config.extras.pipe_view || self.is_running() || !self.input_chars.contains(&'|') {
            if !st.line.is_empty() {
                *st = Looked::default();
                TURN.fetch_add(1, Ordering::Relaxed);
            }
            return;
        }
        let line: String = self.input_chars.iter().collect();
        if st.line != line || st.cwd != self.cwd {
            // (what is being run for the line before is of no use)
            TURN.fetch_add(1, Ordering::Relaxed);
            (st.line, st.cwd, st.since, st.asked) = (line, self.cwd.clone(), Some(Instant::now()), false);
            if parts(&st.line).is_none() {
                st.flow = None;
            }
            return;
        }
        if st.asked || st.since.is_none_or(|t| t.elapsed() < STILL) {
            return;
        }
        st.asked = true;
        // (a line that begins with the output of before, a sum, a question...)
        if parts(&st.line).is_none() {
            return;
        }
        let (line, cwd, shared, turn) = (st.line.clone(), st.cwd.clone(), self.piped.clone(), TURN.load(Ordering::Relaxed));
        let secrets = self.config.extras.preview_secrets;
        std::thread::spawn(move || {
            let alive = || TURN.load(Ordering::Relaxed) == turn;
            let flow = look(&line, &cwd, secrets, &shared, &alive).map(Arc::new);
            if alive() {
                shared.lock().unwrap_or_else(|e| e.into_inner()).flow = flow;
                crate::wake::wake();
            }
        });
    }

    /// What goes through the pipes of the line, if it is known.
    pub fn flow(&self) -> Option<Arc<Flow>> {
        if !self.config.extras.pipe_view || self.is_running() || self.input_chars.is_empty() || self.search_view().is_some() {
            return None;
        }
        self.piped.lock().unwrap_or_else(|e| e.into_inner()).flow.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn argv(s: &str) -> Vec<String> {
        s.split_whitespace().map(str::to_string).collect()
    }

    #[test]
    fn only_what_reads_is_run() {
        for good in ["cat a", "sort -rn", "grep -c x", "head -5", "tail -n 3", "find . -name x", "uniq -c", "sed -n 1,5p", "sed s/a/b/g", "sed -E s|a|b|", "awk {print$1}", "awk NR>1", "awk $3>=10", "file x", "git log --oneline", "git branch -a", "date +%F", "jq .a"] {
            assert!(only_reads(&argv(good), "/"), "{good}");
        }
        for bad in ["rm a", "tee x", "xargs rm", "sort -o x", "sort -ro x", "sort --outp=x", "tail -f x", "tail -nf x", "find . -delete", "find . -exec rm", "uniq a b", "sed -i s/a/b/", "sed w/x", "sed s/a/b/w", "sed s/a/b/e", "sed 1e", "awk system(1)", "awk print>1", "awk -f x", "gawk -i inplace", "git push", "git branch new", "git -c x log", "git log --output=x", "git diff --o=x", "getent hosts x", "date -s x", "sh", "curl x", "cat /dev/tty", "fd -x rm", "rg --pre=x y", "env rm", "file -C", "base64 -o x"] {
            assert!(!only_reads(&argv(bad), "/"), "{bad}");
        }
        assert!(line_only_reads("ls -l | sort", "/") && line_only_reads("ls", "/"));
        assert!(!line_only_reads("ls > x", "/") && !line_only_reads("ls; rm x", "/") && !line_only_reads("a=1 ls", "/"));
    }

    #[test]
    fn the_parts_of_a_line() {
        assert_eq!(parts("cat a | grep 'x|y' | wc"), Some(vec!["cat a ", " grep 'x|y' ", " wc"]));
        assert_eq!(parts("cat a | "), Some(vec!["cat a ", " "]));
        for no in ["cat a", "a || b", "a | b > c", "a | b; c", "a | $(b)", "| grep x", "a |& b"] {
            assert_eq!(parts(no), None, "{no}");
        }
    }

    #[test]
    fn how_much_goes_through_each() {
        let shared = Shared::default();
        let of = |line: &str| look(line, "/", false, &shared, &|| true);
        let f = of("seq 1 100 | grep 7 | sort -rn | head -n 2").unwrap();
        assert_eq!(f.steps.iter().map(|s| s.lines).collect::<Vec<_>>(), [100, 19, 19, 2]);
        assert_eq!(f.sample, ["97", "87"]);
        // what is not known is not run, nor what goes after it
        let f = of("seq 1 3 | tee /nowhere | wc -l").unwrap();
        assert_eq!(f.steps.iter().map(|s| s.not_run).collect::<Vec<_>>(), [false, true, true]);
        assert_eq!(f.sample, ["1", "2", "3"]);
        // being written, wrong, and with no end
        assert_eq!(of("seq 1 3 | ").unwrap().steps.len(), 1);
        assert!(of("seq 1 3 | grep -E '('").unwrap().steps[1].failed);
        assert_eq!(of("rm x | wc -l"), None);
        let f = of("seq 1 99999999 | head -n 1").unwrap();
        assert!(f.steps[0].more && f.sample == ["1"]);
        assert_eq!(of("seq 1 2 | cat - .env | wc -l").map(|f| f.sample), Some(vec!["it keeps passwords: not shown".to_string()]));
        assert!(shared.lock().unwrap().kept.len() <= 6);
    }
}

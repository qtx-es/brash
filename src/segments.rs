//! Custom segments: shell commands whose output you can show in any prompt with `\x{name}`.
//!
//! ```text
//! [segments]
//! kube = "kubectl config current-context"
//! ttl  = 30                      # seconds a result is reused (default 30)
//! copy = "kube"                  # the segments whose output a click copies (none by default)
//! ```
//!
//! A segment never makes the prompt wait: its command runs in the background, with a time
//! limit, and the prompt shows the last result (nothing until the first one arrives). The
//! command runs again when its result is older than `ttl` or when you change directory.
//! Only the first line of the output is used, cleaned of control characters.

use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// A command that takes longer than this is killed.
const TIMEOUT: Duration = Duration::from_secs(3);
/// Longest result shown, in characters.
const MAX_LEN: usize = 60;
const DEFAULT_TTL: u64 = 30;

struct Entry {
    name: String,
    command: String,
    value: String,
    /// directory the value was computed in
    cwd: String,
    at: Option<Instant>,
    fetching: bool,
}

struct Registry {
    entries: Vec<Entry>,
    ttl: Duration,
    /// the segments whose output a click copies (`copy` in `[segments]`)
    copy: Vec<String>,
    /// words that make a value dangerous (`danger` in `[segments]`)
    danger: Vec<String>,
    /// the names that come from a `.brash`
    project: Vec<String>,
}

static REGISTRY: Mutex<Registry> = Mutex::new(Registry { entries: Vec::new(), ttl: Duration::from_secs(DEFAULT_TTL), copy: Vec::new(), danger: Vec::new(), project: Vec::new() });

/// The segments of the project you are in (`.brash`, once trusted): they replace the ones of the last one.
pub fn set_project(defs: &[(String, String)]) {
    let mut r = REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
    let old = std::mem::take(&mut r.project);
    r.entries.retain(|e| !old.contains(&e.name));
    for (n, c) in defs {
        r.entries.retain(|e| &e.name != n);
        r.entries.push(Entry { name: n.clone(), command: c.clone(), value: String::new(), cwd: String::new(), at: None, fetching: false });
    }
    r.project = defs.iter().map(|(n, _)| n.clone()).collect();
}

/// The words (lowercase) that make a value dangerous: a context called `prod` shows in red.
pub fn set_danger(words: &[String]) {
    REGISTRY.lock().unwrap_or_else(|e| e.into_inner()).danger = words.to_vec();
}

/// Is a segment in the prompts showing a dangerous value (a `prod` context) right now?
pub fn any_danger() -> bool {
    let values: Vec<String> = REGISTRY.lock().unwrap_or_else(|e| e.into_inner()).entries.iter().map(|e| e.value.clone()).collect();
    values.iter().any(|v| is_danger(v))
}

/// Does `value` hold one of the words, as a word of its own (`prod-eu`, `eks/production`; not `reproduce`)?
pub fn is_danger(value: &str) -> bool {
    let r = REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
    let lower = value.to_lowercase();
    lower.split(|c: char| !c.is_alphanumeric()).any(|w| r.danger.iter().any(|d| d == w))
}

/// Does a click on the output of segment `name` copy it? Only if `copy` in `[segments]` names it.
pub fn copyable(name: &str) -> bool {
    REGISTRY.lock().unwrap_or_else(|e| e.into_inner()).copy.iter().any(|n| n == name)
}

/// Define the segments (name, command) from `[segments]`. Call once at startup.
pub fn init(defs: &[(String, String)], ttl_secs: Option<u64>, copy: &[String]) {
    let mut r = REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
    r.copy = copy.to_vec();
    r.ttl = Duration::from_secs(ttl_secs.unwrap_or(DEFAULT_TTL).clamp(1, 3600));
    r.entries = defs
        .iter()
        .map(|(n, c)| Entry { name: n.clone(), command: c.clone(), value: String::new(), cwd: String::new(), at: None, fetching: false })
        .collect();
}

/// Run `command` with the shell brash wraps and return the first line of what it prints
/// (control characters removed, cut to `MAX_LEN`). `None` if it fails, prints nothing, or
/// does not finish within `timeout`.
pub fn run(command: &str, cwd: &str, timeout: Duration) -> Option<String> {
    let mut c = Command::new(crate::executor::shell());
    c.args(["-c", command]).current_dir(cwd).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    // its own session: no terminal to fight over, and the whole group can be killed
    let mut child = crate::executor::detach_from_tty(&mut c).spawn().ok()?;
    let mut stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = (&mut stdout).take(8192).read_to_end(&mut buf);
        buf
    });

    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break Some(s),
            Ok(None) if start.elapsed() < timeout => std::thread::sleep(Duration::from_millis(10)),
            _ => {
                unsafe { libc::kill(-(child.id() as libc::pid_t), libc::SIGKILL) };
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        }
    };
    let out = reader.join().unwrap_or_default();
    if !status?.success() {
        return None;
    }
    let first = String::from_utf8_lossy(&out).lines().next()?.to_string();
    let clean: String = first.chars().filter(|c| !c.is_control()).collect();
    let clean = clean.trim();
    if clean.is_empty() {
        return None;
    }
    Some(clean.chars().take(MAX_LEN).collect())
}

/// Names of the defined segments.
pub fn names() -> Vec<String> {
    REGISTRY.lock().unwrap_or_else(|e| e.into_inner()).entries.iter().map(|e| e.name.clone()).collect()
}

/// The last result of segment `name` (empty if unknown, failed, or not computed yet). Starts
/// a refresh in the background when the result is old or was computed in another directory.
pub fn value(name: &str, cwd: &str) -> String {
    let mut r = REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
    let ttl = r.ttl;
    let Some(e) = r.entries.iter_mut().find(|e| e.name == name) else { return String::new() };
    let stale = e.at.is_none_or(|t| t.elapsed() > ttl) || e.cwd != cwd;
    // `cargo test` must not run commands behind the tests' back
    if stale && !e.fetching && !cfg!(test) {
        e.fetching = true;
        let (name, command, cwd) = (e.name.clone(), e.command.clone(), cwd.to_string());
        std::thread::spawn(move || {
            let found = run(&command, &cwd, TIMEOUT);
            let mut r = REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(e) = r.entries.iter_mut().find(|e| e.name == name) {
                e.value = found.unwrap_or_default();
                e.cwd = cwd;
                e.at = Some(Instant::now());
                e.fetching = false;
            }
        });
    }
    e.value.clone()
}

/// Ask for every segment and wait up to `max` for their first results (for the banner,
/// which is printed once).
pub fn wait_all(max: Duration, cwd: &str) {
    let start = Instant::now();
    for n in names() {
        value(&n, cwd);
    }
    while start.elapsed() < max {
        let pending = REGISTRY.lock().unwrap_or_else(|e| e.into_inner()).entries.iter().any(|e| e.at.is_none());
        if !pending {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Tests share the global registry: they take this lock while they use it.
#[cfg(test)]
pub static TEST_LOCK: Mutex<()> = Mutex::new(());

#[cfg(test)]
pub fn set_for_test(name: &str, value: &str, cwd: &str) {
    let mut r = REGISTRY.lock().unwrap();
    if let Some(e) = r.entries.iter_mut().find(|e| e.name == name) {
        e.value = value.to_string();
        e.cwd = cwd.to_string();
        e.at = Some(Instant::now());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CWD: &str = "/tmp";
    /// Plenty for a shell to start, even on a slow machine (CI).
    const SHORT: Duration = Duration::from_secs(5);
    /// The commands that must be killed: how long they get before that.
    const KILL_AFTER: Duration = Duration::from_millis(400);

    #[test]
    fn a_segment_is_the_first_line_of_a_command() {
        assert_eq!(run("echo hello", CWD, SHORT).as_deref(), Some("hello"));
        assert_eq!(run("printf 'one\\ntwo\\n'", CWD, SHORT).as_deref(), Some("one"));
        assert_eq!(run("echo '  padded  '", CWD, SHORT).as_deref(), Some("padded"));
        // it runs where the shell is
        assert_eq!(run("pwd", "/usr", SHORT).as_deref(), Some("/usr"));
    }

    #[test]
    fn nothing_useful_gives_none() {
        assert_eq!(run("true", CWD, SHORT), None); // prints nothing
        assert_eq!(run("echo   ", CWD, SHORT), None);
        assert_eq!(run("echo oops; exit 3", CWD, SHORT), None); // failed: its output is not trusted
        assert_eq!(run("no-such-command-xyz", CWD, SHORT), None);
        assert_eq!(run("echo hi", "/no/such/dir", SHORT), None);
    }

    #[test]
    fn the_output_is_cleaned_and_cut() {
        // control characters and escape sequences cannot repaint the screen
        let out = run("printf 'a\\033[31mb\\007c\\n'", CWD, SHORT).unwrap();
        assert!(!out.contains('\x1b') && !out.contains('\x07'), "{out:?}");
        assert_eq!(out, "a[31mbc");
        let long = run("printf 'x%.0s' $(seq 1 200)", CWD, SHORT).unwrap();
        assert_eq!(long.chars().count(), MAX_LEN);
    }

    #[test]
    fn a_command_that_hangs_is_killed() {
        let t = Instant::now();
        assert_eq!(run("sleep 30; echo late", CWD, KILL_AFTER), None);
        assert!(t.elapsed() < Duration::from_secs(4), "took {:?}", t.elapsed());
        // and so are the children it started (the whole group)
        let t = Instant::now();
        assert_eq!(run("(sleep 30; echo x) & wait", CWD, KILL_AFTER), None);
        assert!(t.elapsed() < Duration::from_secs(4), "took {:?}", t.elapsed());
    }

    #[test]
    fn the_registry_returns_the_last_result() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        init(&[("kube".into(), "echo prod".into()), ("empty".into(), "true".into())], Some(60), &[]);
        assert_eq!(names(), vec!["kube".to_string(), "empty".to_string()]);
        assert_eq!(value("kube", CWD), ""); // nothing computed yet, and nothing started in tests
        set_for_test("kube", "prod-cluster", CWD);
        assert_eq!(value("kube", CWD), "prod-cluster");
        assert_eq!(value("nope", CWD), ""); // an undefined segment is empty, not an error here
        init(&[], None, &[]);
        assert!(names().is_empty());
    }
}

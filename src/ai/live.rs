//! The agents that are open on this machine: where, since when, and whether they work, wait for an answer or have ended.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum State {
    /// it needs somebody
    Asks,
    Works,
    Rests,
    /// it does not say
    Unknown,
}

impl State {
    pub fn text(self) -> (&'static str, &'static str) {
        match self {
            State::Asks => ("?", "waits for you"),
            State::Works => ("⏳", "works"),
            State::Rests => ("✓", "has ended"),
            State::Unknown => ("·", "open"),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Live {
    pub pid: i32,
    pub name: String,
    pub cwd: String,
    pub state: State,
    /// when it was opened, in seconds since 1970
    pub since: u64,
    pub pane: Option<String>,
    /// what it is about, if it says it
    pub title: String,
    /// the tokens in its context, and how many fit (0: not known)
    pub context: (u64, u64),
    /// in a tmux that is not the one of this brash
    pub elsewhere: bool,
}

#[derive(Debug, Clone)]
struct Process {
    pid: i32,
    parent: i32,
    since: u64,
    args: Vec<String>,
}

/// Which agent a process is, if it is one that somebody talks to (not one that was asked a single thing).
fn agent_of(args: &[String]) -> Option<&'static str> {
    let base = |s: &String| s.rsplit('/').next().unwrap_or("").to_string();
    let first = base(args.first()?);
    let (name, rest) = match first.as_str() {
        // (`node /usr/bin/qwen`: some of them are scripts)
        "node" | "bun" | "deno" | "python" | "python3" => {
            let i = args.iter().skip(1).position(|a| !a.starts_with('-'))? + 1;
            (base(&args[i]), &args[i + 1..])
        }
        // (`sh /home/me/bin/claude`, but not `sh -c "claude"`: that one is only its parent)
        "sh" | "bash" | "zsh" | "dash" if args.get(1).is_some_and(|a| a.contains('/')) => (base(&args[1]), &args[2..]),
        _ => (first, &args[1..]),
    };
    let name = name.trim_end_matches(".js").trim_end_matches(".exe");
    let a = super::AGENTS.iter().find(|a| a.name == name)?;
    // (what is asked by brash and by scripts is not open anywhere)
    if a.name == "opencode2" {
        // (there `--prompt` opens it, and what does something else has a name of its own)
        let other = rest.iter().any(|w| matches!(w.as_str(), "run" | "serve" | "service" | "acp" | "api" | "auth" | "mcp" | "models" | "session" | "stats" | "upgrade" | "plugin" | "debug"));
        return (!other).then_some(a.name);
    }
    let once = rest.iter().any(|w| matches!(w.as_str(), "-p" | "--print" | "exec" | "--prompt" | "--output-format" | "-o" | "mcp" | "serve" | "daemon"));
    (!once).then_some(a.name)
}

#[cfg(target_os = "linux")]
fn processes() -> Vec<Process> {
    // SAFETY: a call that only asks
    let hz = unsafe { libc::sysconf(libc::_SC_CLK_TCK) }.max(1) as u64;
    let boot = std::fs::read_to_string("/proc/stat").ok().and_then(|t| t.lines().find_map(|l| l.strip_prefix("btime ").and_then(|n| n.trim().parse::<u64>().ok()))).unwrap_or(0);
    let mut all = Vec::new();
    for e in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
        let Some(pid) = e.file_name().to_str().and_then(|n| n.parse::<i32>().ok()) else { continue };
        let Ok(stat) = std::fs::read_to_string(e.path().join("stat")) else { continue };
        // (the name may have spaces and brackets: what comes after the last one is numbers)
        let Some(f) = stat.rsplit_once(')').map(|r| r.1.split_whitespace().map(str::to_string).collect::<Vec<_>>()) else { continue };
        let number = |i: usize| f.get(i).and_then(|n| n.parse::<u64>().ok()).unwrap_or(0);
        let args = std::fs::read(e.path().join("cmdline")).unwrap_or_default();
        let args: Vec<String> = String::from_utf8_lossy(&args).split('\0').take(12).filter(|a| !a.is_empty()).map(str::to_string).collect();
        all.push(Process { pid, parent: number(1) as i32, since: boot + number(19) / hz, args });
    }
    all
}

#[cfg(not(target_os = "linux"))]
fn processes() -> Vec<Process> {
    use std::process::{Command, Stdio};
    let mut c = Command::new("ps");
    c.args(["-axo", "pid=,ppid=,etime=,args="]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    let Some((_, out)) = crate::executor::output_within(&mut c, Duration::from_secs(2)) else { return Vec::new() };
    let now = crate::recall::now();
    String::from_utf8_lossy(&out).lines().filter_map(|l| ps_line(l, now)).collect()
}

/// `  12  1  01-02:03:04 /usr/bin/x --y`.
#[cfg_attr(target_os = "linux", allow(dead_code))]
fn ps_line(line: &str, now: u64) -> Option<Process> {
    let mut f = line.split_whitespace();
    let (pid, parent, time) = (f.next()?.parse().ok()?, f.next()?.parse().ok()?, f.next()?);
    let (days, time) = time.split_once('-').unwrap_or(("0", time));
    let seconds = time.split(':').fold(0, |a, n| a * 60 + n.parse::<u64>().unwrap_or(0)) + days.parse::<u64>().unwrap_or(0) * 86_400;
    Some(Process { pid, parent, since: now.saturating_sub(seconds), args: f.take(12).map(str::to_string).collect() })
}

fn cwd_of(pid: i32) -> String {
    if cfg!(target_os = "linux") {
        return std::fs::read_link(format!("/proc/{pid}/cwd")).map(|c| c.to_string_lossy().into_owned()).unwrap_or_default();
    }
    let mut c = std::process::Command::new("lsof");
    c.args(["-a", "-d", "cwd", "-Fn", "-p", &pid.to_string()]).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null());
    let out = crate::executor::output_within(&mut c, Duration::from_secs(1)).map(|o| o.1).unwrap_or_default();
    String::from_utf8_lossy(&out).lines().find_map(|l| l.strip_prefix('n').map(str::to_string)).unwrap_or_default()
}

/// How it is, from the last lines of what it shows.
pub fn state_of_screen(text: &str) -> State {
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let end = lines[lines.len().saturating_sub(24)..].join("\n").to_lowercase();
    let has = |all: &[&str]| all.iter().any(|w| end.contains(w));
    if has(&["do you want to", "waiting for user confirmation", "(y/n)", "yes, allow", "allow once", "allow execution", "requires approval", "would you like to run", "apply this change?"]) {
        State::Asks
    } else if has(&["esc to interrupt", "esc to cancel", "ctrl+c to interrupt", "ctrl+c to stop"]) {
        State::Works
    } else {
        State::Rests
    }
}

/// The end of a file, from the beginning of a line.
pub fn tail(path: &Path, most: u64) -> String {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut f) = std::fs::File::open(path) else { return String::new() };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let from = len.saturating_sub(most);
    let mut out = Vec::new();
    if f.seek(SeekFrom::Start(from)).is_err() || f.take(most).read_to_end(&mut out).is_err() {
        return String::new();
    }
    let text = String::from_utf8_lossy(&out).into_owned();
    if from > 0 { text.split_once('\n').map(|t| t.1.to_string()).unwrap_or_default() } else { text }
}

/// Where `claude` keeps what was said in a directory.
fn claude_dir(home: &Path, cwd: &str) -> PathBuf {
    let name: String = cwd.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    home.join(".claude/projects").join(name)
}

/// The tokens in the context at the end of a conversation, and how many fit.
pub fn context_of(text: &str) -> (u64, u64) {
    for l in text.lines().rev().filter(|l| l.contains("\"assistant\"") && !l.contains("\"isSidechain\":true")) {
        let Some(n) = crate::json::parse(l) else { continue };
        let sum = |of: &str, names: &[&str]| names.iter().map(|k| n.number(&format!("{of}.{k}")) as u64).sum::<u64>();
        let used = sum("message.usage", &["input_tokens", "cache_read_input_tokens", "cache_creation_input_tokens", "output_tokens"]) + sum("usageMetadata", &["totalTokenCount"]);
        if used > 0 {
            return (used, n.number("contextWindowSize") as u64);
        }
    }
    (0, 0)
}

/// `84k`, `1.2M`.
pub fn tokens(n: u64) -> String {
    match n {
        0..=999 => n.to_string(),
        1000..=999_999 => format!("{}k", (n + 500) / 1000),
        _ => format!("{:.1}M", n as f64 / 1e6),
    }
}

pub fn list() -> Vec<Live> {
    let all = processes();
    let parents: HashMap<i32, i32> = all.iter().map(|p| (p.pid, p.parent)).collect();
    let agents: HashMap<i32, &'static str> = all.iter().filter_map(|p| Some((p.pid, agent_of(&p.args)?))).collect();
    let above = |pid: i32| std::iter::successors(parents.get(&pid).copied(), |p| parents.get(p).copied()).take(40);
    let panes: Vec<(i32, String)> = if agents.is_empty() || crate::tmux::pane().is_none() {
        Vec::new()
    } else {
        let said = crate::tmux::tmux(&["list-panes", "-a", "-F", "#{pane_pid} #{pane_id}"]).unwrap_or_default();
        said.lines().filter_map(|l| l.split_once(' ')).filter_map(|(p, id)| Some((p.parse().ok()?, id.to_string()))).collect()
    };
    let home = dirs::home_dir().unwrap_or_default();
    let mut out: Vec<Live> = Vec::new();
    for p in &all {
        let Some(name) = agents.get(&p.pid) else { continue };
        // (one that opened itself again is one)
        if above(p.pid).any(|a| agents.get(&a) == Some(name)) {
            continue;
        }
        let pane = std::iter::once(p.pid).chain(above(p.pid)).find_map(|a| panes.iter().find(|x| x.0 == a).map(|x| x.1.clone()));
        let mut l = Live { pid: p.pid, name: name.to_string(), cwd: cwd_of(p.pid), state: State::Unknown, since: p.since, pane, title: String::new(), context: (0, 0), elsewhere: false };
        let own = if *name == "claude" { std::fs::read_to_string(home.join(format!(".claude/sessions/{}.json", p.pid))).ok().and_then(|t| crate::json::parse(&t)) } else { None };
        if let Some(n) = own {
            let status = n.say("status");
            l.state = match status.as_str() {
                "busy" => State::Works,
                "idle" => State::Rests,
                "" => State::Unknown,
                // (waiting, blocked...: whatever it is called, it is not going on alone)
                _ => State::Asks,
            };
            l.title = super::tidy(&n.say("name"));
            l.elsewhere = l.pane.is_none() && !n.say("tmux").is_empty();
            if l.cwd.is_empty() {
                l.cwd = n.say("cwd");
            }
            let file = claude_dir(&home, &n.say("cwd")).join(format!("{}.jsonl", n.say("sessionId")));
            l.context = context_of(&tail(&file, 512 << 10));
        }
        if l.state == State::Unknown {
            if let Some(text) = l.pane.as_ref().and_then(|p| crate::tmux::tmux(&["capture-pane", "-p", "-t", p])) {
                l.state = state_of_screen(&text);
            }
        }
        out.push(l);
    }
    out.sort_by_key(|l| (l.state, std::cmp::Reverse(l.since)));
    out
}

pub fn board(items: impl Fn() -> Vec<Live> + Send + Sync + 'static) -> crate::board::Board {
    use crate::board::{ago, cell, short_dir, Board, Do, Item, Outcome};
    use crossterm::event::KeyCode;
    let load = move || {
        let th = crate::theme::colors();
        items()
            .into_iter()
            .map(|l| {
                let (mark, what) = l.state.text();
                let color = match l.state {
                    State::Asks => Some(th.warn),
                    State::Works => Some(th.accent),
                    State::Rests => Some(th.success),
                    State::Unknown => None,
                };
                let context = match l.context {
                    (0, _) => String::new(),
                    (n, 0) => tokens(n),
                    (n, of) => format!("{} · {}%", tokens(n), n * 100 / of),
                };
                Item {
                    id: format!("{}|{}", l.pid, l.pane.clone().unwrap_or_default()),
                    cells: vec![cell(l.name, None), cell(format!("{mark} {what}"), color), cell(context, None), cell(short_dir(&l.cwd), Some(th.path)), cell(l.title, None)],
                    right: ago(l.since),
                    more: Vec::new(),
                }
            })
            .collect()
    };
    Board {
        title: "agents".into(),
        keys: vec![("⏎", "go to it"), ("t", "tell it something"), ("x", "end it")],
        empty: "no agent is open: claude, qwen, agy, codex, gemini or opencode2".into(),
        load: std::sync::Arc::new(load),
        act: Box::new(|k, i| {
            let Some((pid, pane)) = i.id.split_once('|') else { return Do::Nothing };
            let (pid, pane) = (pid.to_string(), pane.to_string());
            match k {
                KeyCode::Enter | KeyCode::Char('t') if pane.is_empty() => Do::Fail("it is not in a tmux pane: brash cannot go there".into()),
                KeyCode::Enter => Do::Leave(Outcome::Pane(pane)),
                KeyCode::Char('t') => Do::Ask("tell it".into(), Box::new(move |t| match super::tell::type_in(&pane, t, true) {
                    Ok(()) => Do::Say("told".into()),
                    Err(e) => Do::Fail(e),
                })),
                KeyCode::Char('x') => {
                    let name = i.cells[0].0.clone();
                    Do::Sure(
                        format!("End {name} ({pid})?"),
                        Box::new(Do::Work(format!("ending {name}"), Box::new(move || {
                            let Ok(n) = pid.parse::<i32>() else { return Err("it is gone".into()) };
                            // (the number may be of another program by now)
                            if !processes().iter().any(|p| p.pid == n && agent_of(&p.args) == Some(name.as_str())) {
                                return Err("it is gone".into());
                            }
                            // SAFETY: a signal to a process that was just seen to be that agent
                            unsafe { libc::kill(n, libc::SIGTERM) };
                            std::thread::sleep(Duration::from_millis(300));
                            Ok(format!("{name} was told to end"))
                        }))),
                    )
                }
                _ => Do::Nothing,
            }
        }),
        every: Duration::from_secs(2),
        deep: None,
    }
}

// ── on the bar ──────────────────────────────────────────────────────────────

struct Kept {
    at: Option<Instant>,
    asking: bool,
    agents: Vec<Live>,
    used: String,
    cwd: String,
}

/// What was used is on the bar: it is looked for (it means reading the end of the conversations of today).
static WANTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

static KEPT: Mutex<Kept> = Mutex::new(Kept { at: None, asking: false, agents: Vec::new(), used: String::new(), cwd: String::new() });

/// The agents and what was used, as they were a moment ago; read again apart.
fn kept(cwd: &str) -> (Vec<Live>, String) {
    let mut g = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    let stale = g.at.is_none_or(|t| t.elapsed() > Duration::from_secs(if g.agents.is_empty() { 6 } else { 3 })) || g.cwd != cwd;
    if stale && !g.asking && !cfg!(test) {
        g.asking = true;
        let cwd = cwd.to_string();
        std::thread::spawn(move || {
            let (agents, used) = crate::timings::of("the agents that are open", || (list(), dirs::home_dir().filter(|_| WANTED.load(std::sync::atomic::Ordering::Relaxed)).map(|h| used(&h, &cwd)).unwrap_or_default()));
            let mut g = KEPT.lock().unwrap_or_else(|e| e.into_inner());
            let new = g.agents != agents || g.used != used;
            (g.agents, g.used, g.cwd, g.at, g.asking) = (agents, used, cwd, Some(Instant::now()), false);
            drop(g);
            if new {
                crate::wake::wake();
            }
        });
    }
    (g.agents.clone(), g.used.clone())
}

/// `\F{agents}`: how many need you, work and have ended.
pub fn on_the_bar(cwd: &str) -> Vec<(String, State)> {
    let (all, _) = kept(cwd);
    [State::Asks, State::Works, State::Rests].into_iter().filter_map(|s| {
        let n = all.iter().filter(|l| l.state == s).count();
        (n > 0).then(|| (format!("{n}{}", s.text().0), s))
    }).collect()
}

/// `\F{ai}`: what the last conversation of this directory holds, and what those of today cost.
pub fn used_on_the_bar(cwd: &str) -> String {
    if !WANTED.swap(true, std::sync::atomic::Ordering::Relaxed) {
        KEPT.lock().unwrap_or_else(|e| e.into_inner()).at = None;
    }
    kept(cwd).1
}

/// Seconds since 1970 at which today began here.
fn today() -> u64 {
    let now = crate::recall::now() as libc::time_t;
    // SAFETY: `tm` is only written by the call, that is given a time that is there
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    unsafe { libc::localtime_r(&now, &mut tm) };
    (now as i64 - tm.tm_hour as i64 * 3600 - tm.tm_min as i64 * 60 - tm.tm_sec as i64).max(0) as u64
}

fn changed(path: &Path) -> u64 {
    std::fs::metadata(path).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs())
}

fn files_in(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "jsonl")).collect()
}

fn used(home: &Path, cwd: &str) -> String {
    let mut parts = Vec::new();
    // the last one here
    let slug: String = cwd.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let here = files_in(&claude_dir(home, cwd)).into_iter().chain(files_in(&home.join(".qwen/projects").join(slug).join("chats"))).max_by_key(|p| changed(p));
    if let Some(p) = here.filter(|p| crate::recall::now().saturating_sub(changed(p)) < 86_400) {
        let (n, of) = context_of(&tail(&p, 512 << 10));
        if n > 0 {
            let name = if p.starts_with(home.join(".claude")) { "claude" } else { "qwen" };
            parts.push(match (n * 100).checked_div(of) {
                Some(part) => format!("{name} {} {part}%", tokens(n)),
                None => format!("{name} {}", tokens(n)),
            });
        }
    }
    // what claude says that the conversations of today cost
    let begin = today();
    let cost: f64 = std::fs::read_dir(home.join(".claude/projects"))
        .into_iter()
        .flatten()
        .flatten()
        .flat_map(|d| files_in(&d.path()))
        .filter(|p| changed(p) >= begin)
        .filter_map(|p| tail(&p, 512 << 10).lines().rev().find(|l| l.contains("\"totalCostUSD\"")).and_then(crate::json::parse))
        .map(|n| n.number("totalCostUSD"))
        .sum();
    if cost >= 0.005 {
        parts.push(format!("${cost:.2} today"));
    }
    parts.join(" · ")
}

// ── telling that one needs you ──────────────────────────────────────────────

/// Sees the agents go from working to waiting. Of all the brash that are open in a tmux, or outside, one does it.
#[derive(Default)]
pub struct Watcher {
    before: HashMap<i32, State>,
    /// since when it looks, in seconds since 1970
    begun: u64,
    lock: Option<std::fs::File>,
    tried: Option<Instant>,
}

impl Watcher {
    /// What happened since the last time.
    pub fn look(&mut self, cwd: &str) -> Vec<(Live, State)> {
        use std::os::fd::AsRawFd;
        if self.lock.is_none() {
            if self.tried.is_some_and(|t| t.elapsed() < Duration::from_secs(20)) {
                return Vec::new();
            }
            self.tried = Some(Instant::now());
            let server: String = std::env::var("TMUX").unwrap_or_default().split(',').next().unwrap_or("").chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
            let dir = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).or_else(dirs::cache_dir).unwrap_or_else(std::env::temp_dir);
            let Ok(f) = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(dir.join(format!("brash-agents{server}.lock"))) else { return Vec::new() };
            // SAFETY: the descriptor of a file that is open
            if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
                return Vec::new();
            }
            self.lock = Some(f);
            self.begun = crate::recall::now();
        }
        // (those of the others are told by them)
        let inside = crate::tmux::pane().is_some();
        let all: Vec<Live> = kept(cwd).0.into_iter().filter(|l| if inside { l.pane.is_some() } else { !l.elsewhere }).collect();
        self.compare(&all)
    }

    fn compare(&mut self, all: &[Live]) -> Vec<(Live, State)> {
        let mut out = Vec::new();
        for l in all {
            let old = self.before.get(&l.pid).copied();
            if old == Some(l.state) {
                continue;
            }
            self.before.insert(l.pid, l.state);
            // (one that was opened after, and waits already the first time it is seen, was not told)
            let Some(was) = old.or((l.state == State::Asks && l.since >= self.begun).then_some(State::Works)) else { continue };
            // (one that ended at once was asked a trifle: whoever asked is still looking)
            let long = crate::recall::now().saturating_sub(l.since) > 10;
            if l.state == State::Asks || l.state == State::Rests && was == State::Works && long {
                out.push((l.clone(), l.state));
            }
        }
        self.before.retain(|pid, _| all.iter().any(|l| l.pid == *pid));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(s: &str) -> Vec<String> {
        s.split(' ').map(str::to_string).collect()
    }

    #[test]
    fn which_processes_are_agents() {
        assert_eq!(agent_of(&args("claude --resume 12")), Some("claude"));
        assert_eq!(agent_of(&args("/usr/bin/node --no-warnings /usr/bin/qwen -i hello")), Some("qwen"));
        assert_eq!(agent_of(&args("/bin/sh /home/me/bin/claude")), Some("claude"));
        assert_eq!(agent_of(&args("sh -c claude")), None);
        assert_eq!(agent_of(&args("claude -p hello")), None);
        assert_eq!(agent_of(&args("vim claude")), None);
        assert_eq!(agent_of(&args("/usr/lib/bin/opencode2.exe --prompt hello")), Some("opencode2"));
        assert_eq!(agent_of(&args("opencode2 serve --stdio")), None);
        assert_eq!(agent_of(&args("node")), None);
        let p = ps_line("  12   1 01-02:03:04 /opt/bin/agy -c", 1_000_000).unwrap();
        assert_eq!((p.pid, p.parent, p.since, agent_of(&p.args)), (12, 1, 1_000_000 - 93_784, Some("agy")));
    }

    #[test]
    fn how_one_is_from_its_screen() {
        assert_eq!(state_of_screen("✻ Thinking… (12s · esc to interrupt)\n\n> \n"), State::Works);
        assert_eq!(state_of_screen("Do you want to make this edit?\n❯ 1. Yes\n  2. No\nesc to cancel"), State::Asks);
        assert_eq!(state_of_screen("done\n> \n"), State::Rests);
    }

    #[test]
    fn the_context_is_that_of_the_last_answer() {
        let a = r#"{"type":"assistant","message":{"usage":{"input_tokens":10,"cache_read_input_tokens":80000,"cache_creation_input_tokens":3000,"output_tokens":990}}}"#;
        let old = a.replace("80000", "1");
        assert_eq!(context_of(&format!("{old}\n{a}\n{{\"type\":\"user\"}}\n")), (84_000, 0));
        assert_eq!(context_of(r#"{"type":"assistant","contextWindowSize":100000,"usageMetadata":{"totalTokenCount":25000}}"#), (25_000, 100_000));
        assert_eq!((tokens(84_000), tokens(1_250_000), tokens(12)), ("84k".into(), "1.2M".into(), "12".into()));
    }

    #[test]
    fn what_was_used_is_read_from_where_they_keep_it() {
        let home = std::env::temp_dir().join(format!("brash-ai-used-{}", std::process::id()));
        let d = home.join(".claude/projects/-w-a-b");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("x.jsonl"), "{\"type\":\"assistant\",\"message\":{\"usage\":{\"input_tokens\":12000}}}\n{\"type\":\"cost-state\",\"totalCostUSD\":1.254}\n").unwrap();
        assert_eq!(used(&home, "/w/a.b"), "claude 12k · $1.25 today");
        assert_eq!(used(&home, "/other"), "$1.25 today");
        assert_eq!(used(&home.join("none"), "/w"), "");
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn it_is_told_once_that_one_waits() {
        let one = |state| Live { pid: 1, name: "claude".into(), cwd: "/".into(), state, since: 5, pane: None, title: String::new(), context: (0, 0), elsewhere: false };
        let mut w = Watcher { begun: 100, ..Watcher::default() };
        assert_eq!(w.compare(&[Live { since: 200, pid: 2, ..one(State::Asks) }]).len(), 1, "it was opened after");
        assert!(w.compare(&[one(State::Asks)]).is_empty(), "it was already so");
        assert!(w.compare(&[one(State::Works)]).is_empty());
        assert_eq!(w.compare(&[one(State::Asks)]).len(), 1);
        assert!(w.compare(&[one(State::Asks)]).is_empty());
        w.compare(&[one(State::Works)]);
        assert_eq!(w.compare(&[one(State::Rests)])[0].1, State::Rests);
    }
}

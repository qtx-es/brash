//! The name of the tmux window: the program brash is running, with a mark that says it is brash.
//!
//! tmux names a window after the program in the foreground of the pane's terminal, which is
//! always brash (commands run in a terminal of its own). So brash leaves the name it wants in a
//! variable of tmux's with the number of the pane, and makes the window's `automatic-rename-format`
//! use it. tmux goes on naming the window: it follows the active pane, and a name given by hand stays.
//!
//! A variable and not an option of the pane, which would be simpler: tmux paints the whole window again,
//! with all its panes, each time any option is set.

use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

const OPTION: &str = "@brash_title";
/// The program which, in the foreground of the pane, means that brash is gone.
const GONE: &str = "@brash_gone";

/// The variable of tmux's that has what `option` had, for the pane `%N`: `BRASH_TITLE_N`.
fn variable(option: &str, pane: &str) -> String {
    format!("{}_{}", option.trim_start_matches('@').to_uppercase(), pane.trim_start_matches('%'))
}

/// What is left there, in a format: the variable of the pane, or the option (a tmux without hidden variables, or an older brash).
fn left(option: &str) -> String {
    format!("#{{{option}}}#{{E:##{{{}_#{{s/%//:pane_id}}#}}}}", option.trim_start_matches('@').to_uppercase())
}

/// Leave `values` for the pane (`None`: take it away).
fn leave(pane: &str, values: &[(&str, Option<&str>)]) {
    let names: Vec<String> = values.iter().map(|(o, _)| variable(o, pane)).collect();
    let (mut hidden, mut option) = (Vec::new(), Vec::new());
    for ((o, value), name) in values.iter().zip(&names) {
        if !hidden.is_empty() {
            hidden.push(";");
            option.push(";");
        }
        match value {
            Some(v) => {
                hidden.extend(["set-environment", "-gh", "--", name, v]);
                option.extend(["set-option", "-p", "-t", pane, "--", o, v]);
            }
            None => {
                hidden.extend(["set-environment", "-gu", "--", name]);
                option.extend(["set-option", "-p", "-u", "-t", pane, "--", o]);
            }
        }
    }
    // (tmux before 3.2 has no hidden variables; taking one away does not fail there, so the option goes too)
    if tmux(&hidden).is_none() || values.iter().all(|v| v.1.is_none()) {
        tmux(&option);
    }
}

/// The name was changed: tmux looks at it when the pane prints something.
static RENAMED: AtomicBool = AtomicBool::new(false);

/// Has the main loop to print something for tmux to look at the name?
pub fn renamed() -> bool {
    RENAMED.swap(false, Ordering::Relaxed)
}
/// Longest program name shown.
const MAX_NAME: usize = 30;

/// What the main loop tells. The one who talks to tmux is a thread of its own: each thing said is a
/// program that runs, and nobody should wait for it when a command begins or ends.
pub struct Title {
    /// `None`: not in tmux, or turned off
    line: Option<(std::sync::mpsc::Sender<Told>, std::thread::JoinHandle<()>)>,
    /// what was told last, to tell only what changes
    told: Option<Option<String>>,
    /// the name says that a command ended while the window was out of sight
    marked: std::sync::Arc<std::sync::atomic::AtomicBool>,
    stated: bool,
    /// what the pane says of itself, and what it was made from: the command running and the directory
    state: Option<State>,
    seen_state: Option<(Option<String>, String)>,
}

enum Told {
    Running(Option<String>),
    Ended(bool, String),
    Seen,
    State(String),
}

impl Title {
    /// `named`: the window has the name of what runs; `stated`: the pane says what brash does (`STATE`).
    pub fn new(named: bool, stated: bool, mark: &str) -> Self {
        let marked = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let line = pane().filter(|_| named || stated).map(|pane| {
            let (tx, rx) = std::sync::mpsc::channel();
            let (mark, marked) = (mark.to_string(), marked.clone());
            let talk = std::thread::spawn(move || {
                let mut teller = Teller::new(pane, &mark, named, stated);
                loop {
                    match rx.recv_timeout(Duration::from_secs(if teller.marked { 2 } else { 3600 })) {
                        Ok(first) => {
                            // a command that ends at once is told once, not when it begins and when it ends
                            let mut said = vec![first];
                            let until = std::time::Instant::now() + Duration::from_millis(40);
                            while let Ok(more) = rx.recv_timeout(until.saturating_duration_since(std::time::Instant::now())) {
                                said.push(more);
                            }
                            teller.hear(said);
                        }
                        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => teller.tick(),
                        // brash is leaving
                        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                    }
                    marked.store(teller.marked, std::sync::atomic::Ordering::Relaxed);
                }
            });
            (tx, talk)
        });
        Self { line, told: None, marked, stated, state: None, seen_state: None }
    }

    /// What this brash does, for the other panes: `running` (and since when is known by when it is first said), or how the last one went.
    pub fn state(&mut self, running: Option<&str>, last: Option<(i32, u64)>, dir: &str) {
        if !self.stated || self.line.is_none() || self.seen_state.as_ref().is_some_and(|(r, d)| r.as_deref() == running && d == dir) {
            return;
        }
        let before = self.seen_state.replace((running.map(str::to_string), dir.to_string())).and_then(|s| s.0);
        let mut s = self.state.take().unwrap_or_else(|| State { pid: std::process::id() as i32, socket: crate::grab::socket(), ..State::default() });
        s.dir = dir.to_string();
        let now = crate::recall::now();
        match (running, before) {
            (Some(command), was) if was.as_deref() != Some(command) => (s.start, s.end, s.command) = (now, 0, command.to_string()),
            (None, Some(_)) => {
                let (code, ms) = last.unwrap_or_default();
                (s.end, s.code, s.ms) = (now, code, ms);
            }
            _ => {}
        }
        self.tell(Told::State(s.text()));
        self.state = Some(s);
    }

    fn tell(&self, what: Told) {
        if let Some((tx, _)) = &self.line {
            let _ = tx.send(what);
        }
    }

    /// `command` is running (`None`: nothing is). It is told only when that changes.
    pub fn show(&mut self, command: Option<&str>) {
        if self.line.is_none() || self.told.as_ref().is_some_and(|t| t.as_deref() == command) {
            return;
        }
        self.told = Some(command.map(str::to_string));
        self.tell(Told::Running(command.map(str::to_string)));
    }

    /// A long command ended: see `Teller::ended`.
    pub fn ended(&mut self, ok: bool, command: &str) {
        self.tell(Told::Ended(ok, command.to_string()));
    }

    /// You are here: the name is the usual one again.
    pub fn seen(&mut self) {
        if self.marked.swap(false, std::sync::atomic::Ordering::Relaxed) {
            self.tell(Told::Seen);
        }
    }
}

/// brash is leaving: what was being told is finished, and the name taken away, before it does.
impl Drop for Title {
    fn drop(&mut self) {
        if let Some((tx, talk)) = self.line.take() {
            drop(tx);
            let _ = talk.join();
        }
    }
}

struct Teller {
    /// the pane, if it is to say what brash does
    stated: Option<String>,
    /// the pane brash is in; `None`: not in tmux, or turned off
    pane: Option<String>,
    mark: String,
    /// the program brash was started from (a shell, as a rule)
    parent: String,
    /// what was told last: the command running, if any
    told: Option<Option<String>>,
    /// the name says that a command ended while the window was out of sight
    marked: bool,
    checked: std::time::Instant,
}

/// What tmux says to `args`, or `None` if it fails or does not answer.
pub(crate) fn tmux(args: &[&str]) -> Option<String> {
    let mut c = Command::new("tmux");
    c.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    let (status, out) = crate::executor::output_within(&mut c, Duration::from_millis(500))?;
    status.success().then(|| String::from_utf8_lossy(&out).trim_end_matches('\n').to_string())
}

/// The window's format: brash's name, and otherwise what it was. The name is not used when the
/// shell brash was started from is back, so a brash that was killed leaves nothing behind. (Not
/// "while brash is in the foreground": some programs, like emacs, take the foreground.)
fn format_with(old: &str) -> String {
    let (title, gone) = (left(OPTION), left(GONE));
    format!("#{{?#{{&&:{title},#{{!=:#{{pane_current_command}},{gone}}}}},{title},{old}}}")
}

/// The name of the process that started brash, as tmux would say it ("" if it is brash).
fn parent_name() -> String {
    let mut c = Command::new("ps");
    c.args(["-o", "comm=", "-p", &std::os::unix::process::parent_id().to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let out = crate::executor::output_within(&mut c, Duration::from_millis(500)).map(|(_, o)| o);
    let out = String::from_utf8_lossy(&out.unwrap_or_default()).trim().to_string();
    let name = out.rsplit('/').next().unwrap_or("").trim_start_matches('-');
    if name == "brash" { String::new() } else { name.to_string() }
}

/// The name for `command` (`None`: waiting for one).
fn title(mark: &str, command: Option<&str>) -> String {
    let name = command.and_then(crate::executor::program_name).unwrap_or("brash");
    // (an argument ending in `;` would end tmux's command)
    let name: String = name.chars().filter(|c| !c.is_control() && *c != ';').take(MAX_NAME).collect();
    if mark.is_empty() {
        name
    } else {
        format!("{} {}", mark, name)
    }
}

impl Teller {
    fn new(pane: String, mark: &str, named: bool, stated: bool) -> Self {
        let stated = stated.then(|| pane.clone());
        let pane = Some(pane).filter(|p| named && Self::prepare(p).is_some());
        let parent = if pane.is_some() { parent_name() } else { String::new() };
        Self { stated, pane, mark: mark.replace(';', ""), parent, told: None, marked: false, checked: std::time::Instant::now() }
    }

    /// Several things said almost at once: of what replaces what was said before, only the last counts.
    fn hear(&mut self, said: Vec<Told>) {
        let last_state = said.iter().rposition(|t| matches!(t, Told::State(_)));
        let last_name = said.iter().rposition(|t| matches!(t, Told::Running(_)));
        for (i, what) in said.into_iter().enumerate() {
            match what {
                Told::State(text) if Some(i) == last_state => {
                    if let Some(pane) = &self.stated {
                        leave(pane, &[(STATE, Some(&argument(&text)))]);
                    }
                }
                Told::Running(command) if Some(i) == last_name => self.show(command.as_deref()),
                Told::Ended(ok, command) => self.ended(ok, &command),
                Told::Seen => self.seen(),
                Told::State(_) | Told::Running(_) => {}
            }
        }
    }

    fn prepare(pane: &str) -> Option<()> {
        let old = tmux(&["show-options", "-wAqv", "-t", pane, "automatic-rename-format"])?;
        if !old.contains(&left(OPTION)) {
            tmux(&["set-option", "-w", "-t", pane, "automatic-rename-format", &format_with(&old)])?;
        }
        Some(())
    }

    /// `command` is running (`None`: nothing is). tmux is told only when that changes.
    fn show(&mut self, command: Option<&str>) {
        let Some(pane) = &self.pane else { return };
        if self.told.as_ref().is_some_and(|t| t.as_deref() == command) {
            return;
        }
        // (that shell run from brash is not brash being gone)
        let gone = match command.and_then(crate::executor::program_name) {
            Some(program) if program == self.parent => "",
            _ => &self.parent,
        };
        let title = title(&self.mark, command);
        leave(pane, &[(GONE, Some(gone)), (OPTION, Some(&title))]);
        RENAMED.store(true, Ordering::Relaxed);
        crate::wake::wake();
        self.told = Some(command.map(str::to_string));
    }

    /// A long command ended: if the window is not the one in front, its name says how it went until you are back.
    fn ended(&mut self, ok: bool, command: &str) {
        let Some(pane) = &self.pane else { return };
        if in_front(pane) {
            return;
        }
        let title = done_title(&self.mark, ok, command);
        leave(pane, &[(OPTION, Some(&title))]);
        RENAMED.store(true, Ordering::Relaxed);
        crate::wake::wake();
        // (what is told is the same as when nothing runs, so the name stays until something else is told)
        self.told = Some(None);
        self.marked = true;
        self.checked = std::time::Instant::now();
    }

    fn seen(&mut self) {
        if std::mem::take(&mut self.marked) {
            self.told = None;
            self.show(None);
        }
    }

    /// Once in a while, while the name is marked: is the window in front now?
    fn tick(&mut self) {
        if !self.marked || self.checked.elapsed() < Duration::from_secs(2) {
            return;
        }
        self.checked = std::time::Instant::now();
        if self.pane.as_deref().is_some_and(in_front) {
            self.seen();
        }
    }
}

/// Is the window of `pane` the one in front, in a session that a terminal is looking at?
pub(crate) fn in_front(pane: &str) -> bool {
    tmux(&["display-message", "-p", "-t", pane, "#{window_active}#{session_attached}"]).is_some_and(|a| a.trim() == "11")
}

/// The name for a command that ended while out of sight: `◆ ✓ make`.
fn done_title(mark: &str, ok: bool, command: &str) -> String {
    let name = crate::executor::program_name(command).unwrap_or("command");
    let name: String = name.chars().filter(|c| !c.is_control() && *c != ';').take(MAX_NAME).collect();
    let result = if ok { "✓" } else { "✗" };
    if mark.is_empty() { format!("{result} {name}") } else { format!("{mark} {result} {name}") }
}

/// Everything of `[style]` that says how brash works with tmux (but the name of the window, which is older).
#[derive(Debug, Clone, PartialEq)]
pub struct Options {
    /// `tmux_state`: what runs in this pane, and how the last command went, can be seen from the others.
    pub state: bool,
    /// `tmux_windows`: where the windows of the session go on the bar.
    pub windows: Option<Spot>,
    /// `tmux_windows_format`: `{index}`, `{name}` and `{state}`.
    pub format: String,
    /// `tmux_windows_separator`
    pub separator: String,
    /// `tmux_windows_states`: running, ended well (out of sight), failed.
    pub states: [String; 3],
    /// `tmux_windows_max`: 0 is all of them.
    pub max: usize,
    /// `tmux_windows_every`: seconds between two looks.
    pub every: f32,
    /// `tmux_windows_click`
    pub click: bool,
    /// `tmux_windows_keys`: what is held with the number of a window to go to it.
    pub keys: Option<crossterm::event::KeyModifiers>,
    /// `tmux_panes_all`: `brash-panes` has those without brash too.
    pub all: bool,
    /// `tmux_beside`: where a line that is run beside goes.
    pub beside: Side,
    /// `tmux_beside_size`: of the pane, in cells or in `%`.
    pub size: String,
    /// `tmux_beside_keep`: when that pane stays after the command.
    pub keep: Keep,
    /// `tmux_beside_tell`: where it says how it went.
    pub tell: Tell,
    /// `tmux_grab_lines`: how many lines above the screen `brash-grab` takes of a pane without brash.
    pub grab_lines: usize,
}

/// Where on the bar: around it (above, under) or on its lines (top, bottom), and which of the six.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spot {
    pub around: bool,
    pub at: usize,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Side {
    Right,
    Left,
    Below,
    Above,
    Window,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Keep {
    Failed,
    Always,
    Never,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Tell {
    Bar,
    Output,
    Both,
}

const SPOTS: [&str; 12] = [
    "above_left", "above_center", "above_right", "under_left", "under_center", "under_right", "top_left", "top_center", "top_right", "bottom_left", "bottom_center",
    "bottom_right",
];
const SIDES: [(&str, Side); 5] = [("right", Side::Right), ("left", Side::Left), ("below", Side::Below), ("above", Side::Above), ("window", Side::Window)];
const KEEPS: [(&str, Keep); 3] = [("failed", Keep::Failed), ("always", Keep::Always), ("never", Keep::Never)];
const TELLS: [(&str, Tell); 3] = [("bar", Tell::Bar), ("output", Tell::Output), ("both", Tell::Both)];

impl Default for Options {
    fn default() -> Self {
        Self {
            state: true,
            windows: None,
            format: "{index} {name} {state}".into(),
            separator: " · ".into(),
            states: ["⏳".into(), "✓".into(), "✗".into()],
            max: 9,
            every: 2.0,
            click: true,
            keys: Some(crossterm::event::KeyModifiers::ALT),
            all: false,
            beside: Side::Right,
            size: "40%".into(),
            keep: Keep::Failed,
            tell: Tell::Bar,
            grab_lines: 200,
        }
    }
}

impl Options {
    pub const KEYS: [&str; 15] = [
        "tmux_state", "tmux_windows", "tmux_windows_format", "tmux_windows_separator", "tmux_windows_states", "tmux_windows_max", "tmux_windows_every", "tmux_windows_click",
        "tmux_windows_keys", "tmux_panes_all", "tmux_beside", "tmux_beside_size", "tmux_beside_keep", "tmux_beside_tell", "tmux_grab_lines",
    ];

    /// `key = value` of the file. The error is what is wrong with the value.
    pub fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        let word = value.trim().to_ascii_lowercase();
        let bool = || crate::config::parse_bool_opt(value).ok_or_else(|| format!("{key} must be 0 or 1, not \"{value}\""));
        let number = || word.parse::<usize>().map_err(|_| format!("{key} must be a number, not \"{value}\""));
        fn one<T: Copy>(key: &str, word: &str, list: &[(&str, T)]) -> Result<T, String> {
            let names: Vec<&str> = list.iter().map(|l| l.0).collect();
            list.iter().find(|l| l.0 == word).map(|l| l.1).ok_or_else(|| format!("{key} must be one of {}, not \"{word}\"", names.join(", ")))
        }
        match key {
            "tmux_state" => self.state = bool()?,
            "tmux_windows" => {
                self.windows = match word.as_str() {
                    "0" | "off" | "none" | "" => None,
                    w => {
                        let i = SPOTS.iter().position(|s| *s == w).ok_or_else(|| format!("tmux_windows must be 0 or one of {}, not \"{value}\"", SPOTS.join(", ")))?;
                        Some(Spot { around: i < 6, at: i % 6 })
                    }
                }
            }
            "tmux_windows_format" if ["{index}", "{name}", "{state}"].iter().any(|w| value.contains(w)) => self.format = value.to_string(),
            "tmux_windows_format" => return Err(format!("tmux_windows_format needs {{index}}, {{name}} or {{state}}, not \"{value}\"")),
            "tmux_windows_separator" => self.separator = value.to_string(),
            "tmux_windows_states" => {
                let mut words = value.split_whitespace().map(|w| if w == "-" { String::new() } else { w.to_string() });
                self.states = match (words.next(), words.next(), words.next(), words.next()) {
                    (Some(a), Some(b), Some(c), None) => [a, b, c],
                    _ => return Err(format!("tmux_windows_states are three, for running, ended and failed (- for nothing), not \"{value}\"")),
                };
            }
            "tmux_windows_max" => self.max = number()?,
            "tmux_windows_every" => {
                self.every = word.parse::<f32>().ok().filter(|n| (0.2..=3600.0).contains(n)).ok_or_else(|| format!("tmux_windows_every is seconds (0.2 at least), not \"{value}\""))?;
            }
            "tmux_windows_click" => self.click = bool()?,
            "tmux_windows_keys" => {
                use crossterm::event::KeyModifiers as M;
                self.keys = one(key, &word, &[("alt", Some(M::ALT)), ("ctrl+alt", Some(M::CONTROL.union(M::ALT))), ("none", None)])?;
            }
            "tmux_panes_all" => self.all = bool()?,
            "tmux_beside" => self.beside = one(key, &word, &SIDES)?,
            "tmux_beside_size" => {
                let digits = word.strip_suffix('%').unwrap_or(&word);
                if digits.parse::<u16>().is_ok_and(|n| n > 0 && (n < 100 || !word.ends_with('%'))) {
                    self.size = word;
                } else {
                    return Err(format!("tmux_beside_size is a number of columns or rows, or 40%, not \"{value}\""));
                }
            }
            "tmux_beside_keep" => self.keep = one(key, &word, &KEEPS)?,
            "tmux_beside_tell" => self.tell = one(key, &word, &TELLS)?,
            "tmux_grab_lines" => self.grab_lines = number()?,
            _ => return Err(format!("unknown key \"{key}\"")),
        }
        Ok(())
    }

    /// The value of `key`, as it would be written.
    pub fn text(&self, key: &str) -> String {
        fn name<T: PartialEq>(v: &T, list: &[(&'static str, T)]) -> String {
            list.iter().find(|l| l.1 == *v).map_or(String::new(), |l| l.0.to_string())
        }
        let b = |v: bool| if v { "1" } else { "0" }.to_string();
        match key {
            "tmux_state" => b(self.state),
            "tmux_windows" => self.windows.map_or("0", |s| SPOTS[s.at + if s.around { 0 } else { 6 }]).to_string(),
            "tmux_windows_format" => self.format.clone(),
            "tmux_windows_separator" => self.separator.clone(),
            "tmux_windows_states" => self.states.iter().map(|s| if s.is_empty() { "-" } else { s }).collect::<Vec<_>>().join(" "),
            "tmux_windows_max" => self.max.to_string(),
            "tmux_windows_every" => self.every.to_string(),
            "tmux_windows_click" => b(self.click),
            "tmux_windows_keys" => match self.keys {
                None => "none",
                Some(m) if m.contains(crossterm::event::KeyModifiers::CONTROL) => "ctrl+alt",
                Some(_) => "alt",
            }
            .to_string(),
            "tmux_panes_all" => b(self.all),
            "tmux_beside" => name(&self.beside, &SIDES),
            "tmux_beside_size" => self.size.clone(),
            "tmux_beside_keep" => name(&self.keep, &KEEPS),
            "tmux_beside_tell" => name(&self.tell, &TELLS),
            "tmux_grab_lines" => self.grab_lines.to_string(),
            _ => String::new(),
        }
    }
}

/// The pane brash is in, if it runs in tmux.
pub fn pane() -> Option<String> {
    std::env::var("TMUX_PANE").ok().filter(|p| !p.is_empty() && std::env::var_os("TMUX").is_some())
}

/// Text to give to tmux as an argument: one that ends in `;` would end the command of tmux there.
pub(crate) fn argument(text: &str) -> String {
    match text.strip_suffix(';') {
        Some(t) => format!("{t}\\;"),
        None => text.to_string(),
    }
}

/// Go to a window (`@3`, `:2`) or a pane (`%5`), of this session or of another. False: there is no such thing.
pub fn go(target: &str) -> bool {
    if tmux(&["select-window", "-t", target]).is_none() {
        return false;
    }
    if target.starts_with('%') {
        // (each on its own: that no terminal looks at the session is no reason not to choose the pane)
        tmux(&["select-pane", "-t", target]);
        tmux(&["switch-client", "-t", target]);
    }
    true
}

// ── what a pane says of itself ──────────────────────────────────────────────

/// Where brash says, for its pane, what it runs: `PID|START|END|CODE|MS|SOCKET|DIRECTORY|COMMAND`.
const STATE: &str = "@brash_state";

#[derive(Debug, Clone, PartialEq, Default)]
pub struct State {
    pub pid: i32,
    /// when the command began, in seconds since 1970 (0: none ran yet)
    pub start: u64,
    /// when it ended (0: it is running)
    pub end: u64,
    pub code: i32,
    pub ms: u64,
    /// where it answers `brash-grab`
    pub socket: String,
    pub dir: String,
    pub command: String,
}

impl State {
    fn text(&self) -> String {
        // (`|` is what separates, and the last one may be cut)
        let clean = |s: &str| s.chars().map(|c| if c == '|' { '¦' } else if c.is_control() { ' ' } else { c }).take(300).collect::<String>();
        format!("{}|{}|{}|{}|{}|{}|{}|{}", self.pid, self.start, self.end, self.code, self.ms, clean(&self.socket), clean(&self.dir), clean(&self.command))
    }

    /// `None`: there is no brash there (or it is gone, without the time to say so).
    fn parse(text: &str) -> Option<State> {
        let f: Vec<&str> = text.splitn(8, '|').collect();
        let [pid, start, end, code, ms, socket, dir, command] = f[..] else { return None };
        let back = |s: &str| s.replace('¦', "|");
        let s = State {
            pid: pid.parse().ok().filter(|p| *p > 0)?,
            start: start.parse().ok()?,
            end: end.parse().ok()?,
            code: code.parse().ok()?,
            ms: ms.parse().ok()?,
            socket: back(socket),
            dir: back(dir),
            command: back(command),
        };
        // SAFETY: signal 0 sends nothing, it only says whether the process is there
        let gone = unsafe { libc::kill(s.pid, 0) } != 0 && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH);
        (!gone).then_some(s)
    }

    pub fn runs(&self) -> bool {
        self.start > 0 && self.end == 0
    }

    fn failed(&self) -> bool {
        self.end > 0 && self.code != 0
    }
}

// ── the windows of the session, on the bar ──────────────────────────────────

/// How a window looks on the bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Look {
    Here,
    Running,
    Done,
    Failed,
    Quiet,
}

#[derive(Debug, Clone, PartialEq)]
struct Window {
    id: u32,
    index: String,
    name: String,
    look: Look,
}

const WINDOWS: &str = "#{window_id}|#{window_index}|#{window_active}|#{s/[|]/ /:window_name}|";

/// The windows in what `list-panes -s` says with that format: a line for each pane.
fn windows_of(text: &str, mark: &str) -> Vec<Window> {
    let mut all: Vec<(Window, u64)> = Vec::new();
    for line in text.lines() {
        let f: Vec<&str> = line.splitn(5, '|').collect();
        let [id, index, active, name, state] = f[..] else { continue };
        let Some(id) = id.strip_prefix('@').and_then(|n| n.parse().ok()) else { continue };
        let state = State::parse(state);
        if all.last().is_none_or(|w| w.0.id != id) {
            // brash's own marks in the name are said by the state
            let mut plain = name.trim();
            if !mark.is_empty() {
                plain = plain.strip_prefix(mark).unwrap_or(plain).trim_start();
            }
            let unseen = plain.starts_with("✓ ");
            let plain = plain.strip_prefix("✓ ").or_else(|| plain.strip_prefix("✗ ")).unwrap_or(plain);
            let look = if active == "1" { Look::Here } else if unseen { Look::Done } else { Look::Quiet };
            all.push((Window { id, index: index.to_string(), name: plain.to_string(), look }, 0));
        }
        let (Some((w, newest)), Some(s)) = (all.last_mut(), state) else { continue };
        if w.look == Look::Here || w.look == Look::Running {
            continue;
        }
        if s.runs() {
            w.look = Look::Running;
        } else if s.end > *newest {
            // (of several panes, the one that ended last)
            *newest = s.end;
            match (s.failed(), w.look) {
                (true, _) => w.look = Look::Failed,
                (false, Look::Failed) => w.look = Look::Quiet,
                _ => {}
            }
        }
    }
    all.into_iter().map(|w| w.0).collect()
}

/// At most `max` windows (0: all), around the current one, and whether there are more before and after.
fn some_of(all: &[Window], max: usize) -> (&[Window], bool, bool) {
    if max == 0 || all.len() <= max {
        return (all, false, false);
    }
    let here = all.iter().position(|w| w.look == Look::Here).unwrap_or(0);
    let from = here.saturating_sub(max / 2).min(all.len() - max);
    (&all[from..from + max], from > 0, from + max < all.len())
}

fn write_windows(all: &[Window], o: &Options) -> crate::prompt::Prompt {
    use crate::prompt::{Role, Seg};
    let plain = |t: &str| Seg { text: t.to_string(), role: Role::Plain };
    let (shown, before, after) = some_of(all, o.max);
    let mut out = Vec::new();
    if before {
        out.push(plain("… "));
    }
    for (i, w) in shown.iter().enumerate() {
        if i > 0 && !o.separator.is_empty() {
            out.push(plain(&o.separator));
        }
        let state = match w.look {
            Look::Running => &o.states[0],
            Look::Done => &o.states[1],
            Look::Failed => &o.states[2],
            Look::Here | Look::Quiet => "",
        };
        let name: String = w.name.chars().filter(|c| !c.is_control()).take(20).collect();
        let text = o.format.replace("{index}", &w.index).replace("{state}", state).replace("{name}", &name);
        // (without a state there is no hole for it)
        let text = if state.is_empty() { text.trim_end() } else { &text };
        out.push(Seg { text: text.to_string(), role: Role::Window(w.id, w.look) });
    }
    if after {
        out.push(plain(" …"));
    }
    out
}

/// The windows of a session made up, for `brash-config`.
pub fn example(o: &Options) -> crate::prompt::Prompt {
    let w = |id: u32, name: &str, look: Look| Window { id, index: id.to_string(), name: name.to_string(), look };
    write_windows(&[w(1, "brash", Look::Here), w(2, "make", Look::Running), w(3, "test", Look::Failed), w(4, "build", Look::Done)], o)
}

static OPTIONS: std::sync::RwLock<Option<(Options, String)>> = std::sync::RwLock::new(None);

/// What `\F{windows}` goes by.
pub fn use_options(o: &Options, mark: &str) {
    *OPTIONS.write().unwrap_or_else(|e| e.into_inner()) = Some((o.clone(), mark.to_string()));
}

/// The windows of the session, asked in the background (`\F{windows}` and `tmux_windows`). Empty outside tmux.
pub fn windows() -> crate::prompt::Prompt {
    use std::sync::Mutex;
    use std::time::Instant;
    struct Ask {
        at: Option<Instant>,
        all: Vec<Window>,
        asking: bool,
    }
    static ASK: Mutex<Ask> = Mutex::new(Ask { at: None, all: Vec::new(), asking: false });
    // `cargo test` must not run programs of the machine
    let Some(pane) = pane().filter(|_| !cfg!(test)) else { return Vec::new() };
    let (o, mark) = OPTIONS.read().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_default();
    let mut g = ASK.lock().unwrap_or_else(|e| e.into_inner());
    if !g.asking && g.at.is_none_or(|t| t.elapsed().as_secs_f32() > o.every) {
        g.asking = true;
        std::thread::spawn(move || {
            // (`-u`: names as they are, whatever the locale)
            let all = tmux(&["-u", "list-panes", "-s", "-t", &pane, "-F", &format!("{WINDOWS}{}", left(STATE))]).map(|t| windows_of(&t, &mark)).unwrap_or_default();
            let mut g = ASK.lock().unwrap_or_else(|e| e.into_inner());
            let changed = g.all != all;
            (g.all, g.at, g.asking) = (all, Some(Instant::now()), false);
            drop(g);
            if changed {
                crate::wake::wake();
            }
        });
    }
    write_windows(&g.all, &o)
}

// ── the panes, for `brash-panes` ────────────────────────────────────────────

/// A pane: where to go, and what is said of it.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub pane: String,
    pub text: String,
    /// at the right: how long, or when
    pub when: String,
}

const PANES: &str = "#{pane_id}|#{s/[|]/ /:session_name}:#{window_index}.#{pane_index}|#{s/[|]/ /:pane_current_command}|#{s/[|]/ /:pane_current_path}|";

fn rows_of(text: &str, o: &Options, own: &str, home: &str, now: u64) -> Vec<Row> {
    let mut rows = Vec::new();
    for line in text.lines() {
        let f: Vec<&str> = line.splitn(5, '|').collect();
        let [pane, place, program, path, state] = f[..] else { continue };
        let state = State::parse(state);
        if state.is_none() && !o.all {
            continue;
        }
        let (mark, what, dir, when) = match &state {
            Some(s) if s.runs() => ("⏳", s.command.clone(), s.dir.clone(), crate::progress::time(now.saturating_sub(s.start) * 1000)),
            Some(s) if s.end > 0 => {
                let result = if s.code == 0 { "✓" } else { "✗" };
                let exit = if s.code == 0 { String::new() } else { format!("exit {} · ", s.code) };
                let took = if s.ms >= 1000 { format!("{} · ", crate::progress::time(s.ms)) } else { String::new() };
                (result, s.command.clone(), s.dir.clone(), format!("{exit}{took}{} ago", crate::progress::time(now.saturating_sub(s.end) * 1000)))
            }
            Some(s) => ("·", String::new(), s.dir.clone(), String::new()),
            None => (" ", program.to_string(), path.to_string(), "no brash".to_string()),
        };
        let dir = match dir.strip_prefix(home).filter(|r| !home.is_empty() && (r.is_empty() || r.starts_with('/'))) {
            Some(rest) => format!("~{rest}"),
            None => dir,
        };
        let when = if pane == own { "here".to_string() } else { when };
        rows.push((pane.to_string(), place.to_string(), mark, what, dir, when));
    }
    let cut = |s: &str, n: usize| if s.chars().count() > n { s.chars().take(n - 1).chain(['…']).collect() } else { s.to_string() };
    let wide = |f: &dyn Fn(usize) -> usize, most: usize| (0..rows.len()).map(f).max().unwrap_or(0).min(most);
    let (a, b) = (wide(&|i| rows[i].1.chars().count(), 24), wide(&|i| rows[i].3.chars().count(), 36));
    let mut out: Vec<Row> = rows
        .iter()
        .map(|(pane, place, mark, what, dir, when)| Row { pane: pane.clone(), text: format!("{:<a$}  {mark}{} {:<b$}  {}", cut(place, 24), if *mark == "⏳" { "" } else { " " }, cut(what, 36), cut(dir, 40)), when: when.clone() })
        .collect();
    // (this one is of no use to go to: it is the last)
    out.sort_by_key(|r| r.pane == own);
    out
}

pub fn panes(o: &Options) -> Result<Vec<Row>, String> {
    let own = pane().ok_or("brash-panes works inside tmux")?;
    let text = tmux(&["-u", "list-panes", "-a", "-F", &format!("{PANES}{}", left(STATE))]).ok_or("tmux does not say what panes there are")?;
    let home = dirs::home_dir().map(|h| h.to_string_lossy().into_owned()).unwrap_or_default();
    Ok(rows_of(&text, o, &own, &home, crate::recall::now()))
}

/// The pane `target` names, and what its brash says of itself.
pub(crate) fn pane_of(target: &str) -> Option<(String, Option<State>)> {
    let said = tmux(&["-u", "display-message", "-p", "-t", target, &format!("#{{pane_id}}|{}", left(STATE))])?;
    let (pane, state) = said.split_once('|')?;
    pane.starts_with('%').then(|| (pane.to_string(), State::parse(state)))
}

/// `work:2`: the session and the number of the window, asked in the background (`\F{tmux}`).
pub fn place() -> String {
    use std::sync::Mutex;
    use std::time::Instant;
    struct Ask {
        at: Option<Instant>,
        value: String,
        asking: bool,
    }
    static ASK: Mutex<Ask> = Mutex::new(Ask { at: None, value: String::new(), asking: false });
    let Some(pane) = pane() else { return String::new() };
    let mut g = ASK.lock().unwrap_or_else(|e| e.into_inner());
    let stale = g.at.is_none_or(|t| t.elapsed() > Duration::from_secs(3));
    // `cargo test` must not run programs of the machine
    if stale && !g.asking && !cfg!(test) {
        g.asking = true;
        std::thread::spawn(move || {
            let value = tmux(&["display-message", "-p", "-t", &pane, "#{session_name}:#{window_index}"]).unwrap_or_default();
            let mut g = ASK.lock().unwrap_or_else(|e| e.into_inner());
            g.value = value;
            g.at = Some(Instant::now());
            g.asking = false;
        });
    }
    g.value.clone()
}

/// brash is leaving: the pane has no name of brash's any more.
impl Drop for Teller {
    fn drop(&mut self) {
        if let Some(pane) = &self.pane {
            leave(pane, &[(OPTION, None), (GONE, None)]);
        }
        if let Some(pane) = &self.stated {
            leave(pane, &[(STATE, None)]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_that_ended_out_of_sight_says_how_it_went() {
        assert_eq!(done_title("◆", true, "make test"), "◆ ✓ make");
        assert_eq!(done_title("◆", false, "cargo build"), "◆ ✗ cargo");
        assert_eq!(done_title("", true, "ls"), "✓ ls");
    }

    #[test]
    fn the_name_is_the_program_with_the_mark() {
        assert_eq!(title("◆", None), "◆ brash");
        assert_eq!(title("◆", Some("emacs -nw x")), "◆ emacs");
        assert_eq!(title("", Some("/usr/bin/yay")), "yay");
        assert_eq!(title("*", Some("LANG=C sudo -u bob pacman -Syu")), "* pacman");
        assert_eq!(title("*", Some("sudo -i")), "* sudo");
        assert_eq!(title("*", Some("make; echo")), "* make");
        assert_eq!(title("*", Some("A=1")), "* brash");
    }

    fn own_state(start: u64, end: u64, code: i32, command: &str) -> String {
        State { pid: std::process::id() as i32, start, end, code, ms: 1500, dir: "/home/me/a|b".into(), command: command.into(), ..State::default() }.text()
    }

    #[test]
    fn what_a_pane_says_is_read_back() {
        let s = State::parse(&own_state(10, 0, 0, "cat x | grep 'a;b'")).unwrap();
        assert!(s.runs());
        assert_eq!((s.command.as_str(), s.dir.as_str()), ("cat x | grep 'a;b'", "/home/me/a|b"));
        // nobody there, something else, a process that is gone
        assert_eq!(State::parse(""), None);
        assert_eq!(State::parse("a|b|c"), None);
        assert_eq!(State::parse("2147483600|1|2|0|3|||make"), None);
        assert_eq!((argument("a; b;"), argument("a;b")), ("a; b\\;".to_string(), "a;b".to_string()));
    }

    #[test]
    fn the_windows_say_how_they_are() {
        let text = format!(
            "@1|1|1|◆ brash|{a}\n@2|2|0|◆ make|\n@2|2|0|◆ make|{run}\n@3|3|0|◆ brash|{bad}\n@4|4|0|◆ ✓ build|{good}\n@5|5|0|logs|\n@6|6|0|◆ x|{bad}\n@6|6|0|◆ x|{later}\nnonsense\n",
            a = own_state(1, 0, 0, "x"),
            run = own_state(5, 0, 0, "make"),
            bad = own_state(5, 9, 2, "test"),
            good = own_state(5, 9, 0, "build"),
            later = own_state(9, 12, 0, "ls"),
        );
        let all = windows_of(&text, "◆");
        let seen: Vec<(&str, Look)> = all.iter().map(|w| (w.name.as_str(), w.look)).collect();
        assert_eq!(seen, [("brash", Look::Here), ("make", Look::Running), ("brash", Look::Failed), ("build", Look::Done), ("logs", Look::Quiet), ("x", Look::Quiet)]);
        let mut o = Options::default();
        let written = |o: &Options| crate::prompt::plain(&write_windows(&all, o));
        assert_eq!(written(&o), "1 brash · 2 make ⏳ · 3 brash ✗ · 4 build ✓ · 5 logs · 6 x");
        o.max = 3;
        assert_eq!(written(&o), "1 brash · 2 make ⏳ · 3 brash ✗ …");
        o.set("tmux_windows_format", "{index}:{name}{state}").unwrap();
        o.set("tmux_windows_states", "* + -").unwrap();
        o.set("tmux_windows_separator", " ").unwrap();
        assert_eq!(written(&o), "1:brash 2:make* 3:brash …");
        // the current one is always among them
        let mut far = all.clone();
        far[0].look = Look::Quiet;
        far[5].look = Look::Here;
        assert_eq!(some_of(&far, 3).0.last().unwrap().index, "6");
        assert_eq!(some_of(&far, 3).1, true);
    }

    #[test]
    fn the_panes_are_listed_with_what_they_do() {
        let text = format!(
            "%1|w:1.1|brash|/x|{here}\n%2|w:2.1|brash|/x|{run}\n%3|w:3.1|vim|/home/me|\n%4|w:4.1|brash|/x|{bad}\n",
            here = own_state(1, 2, 0, "ls"),
            run = own_state(40, 0, 0, "make | tee log"),
            bad = own_state(40, 90, 2, "test"),
        );
        let mut o = Options::default();
        let rows = rows_of(&text, &o, "%1", "/home/me", 100);
        assert_eq!(rows.iter().map(|r| r.pane.as_str()).collect::<Vec<_>>(), ["%2", "%4", "%1"]);
        assert!(rows[0].text.contains("w:2.1  ⏳ make | tee log") && rows[0].text.ends_with("~/a|b"), "{:?}", rows[0]);
        assert_eq!((rows[0].when.as_str(), rows[1].when.as_str(), rows[2].when.as_str()), ("1m0s", "exit 2 · 2s · 10s ago", "here"));
        o.all = true;
        assert!(rows_of(&text, &o, "%1", "/home/me", 100).iter().any(|r| r.pane == "%3" && r.text.contains("vim") && r.when == "no brash"));
    }

    #[test]
    fn every_option_is_read_back_as_it_was_written() {
        let d = Options::default();
        for k in Options::KEYS {
            let mut o = Options::default();
            o.set(k, &d.text(k)).unwrap();
            assert_eq!(o, d, "{k}");
        }
        let mut o = Options::default();
        for (k, v) in [("tmux_windows", "bottom_right"), ("tmux_windows", "0"), ("tmux_beside", "window"), ("tmux_beside_size", "20"), ("tmux_windows_keys", "ctrl+alt"), ("tmux_windows_states", "- ok -"), ("tmux_windows_every", "0.5")] {
            o.set(k, v).unwrap();
            assert_eq!(o.text(k), v, "{k}");
        }
        for (k, v) in [("tmux_windows", "here"), ("tmux_beside", "up"), ("tmux_beside_size", "140%"), ("tmux_beside_size", "big"), ("tmux_windows_states", "a b"), ("tmux_windows_every", "0"), ("tmux_windows_format", "x"), ("tmux_state", "maybe")] {
            assert!(o.set(k, v).is_err(), "{k} = {v}");
        }
    }

    #[test]
    fn the_old_format_is_kept_for_when_brash_is_not_there() {
        assert_eq!(
            format_with("#{pane_current_command}"),
            "#{?#{&&:#{@brash_title}#{E:##{BRASH_TITLE_#{s/%//:pane_id}#}},#{!=:#{pane_current_command},#{@brash_gone}#{E:##{BRASH_GONE_#{s/%//:pane_id}#}}}},#{@brash_title}#{E:##{BRASH_TITLE_#{s/%//:pane_id}#}},#{pane_current_command}}"
        );
    }
}

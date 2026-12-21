//! The name of the tmux window: the program brash is running, with a mark that says it is brash.
//!
//! tmux names a window after the program in the foreground of the pane's terminal, which is
//! always brash (commands run in a terminal of its own). So brash leaves the name it wants in a
//! pane option, and makes the window's `automatic-rename-format` use it. tmux goes on naming
//! the window: it follows the active pane, and a name given by hand stays.

use std::process::{Command, Stdio};
use std::time::Duration;

const OPTION: &str = "@brash_title";
/// The program which, in the foreground of the pane, means that brash is gone.
const GONE: &str = "@brash_gone";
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
}

enum Told {
    Running(Option<String>),
    Ended(bool, String),
    Seen,
}

impl Title {
    pub fn new(enabled: bool, mark: &str) -> Self {
        let marked = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let pane = std::env::var("TMUX_PANE").ok().filter(|p| enabled && !p.is_empty() && std::env::var_os("TMUX").is_some());
        let line = pane.map(|pane| {
            let (tx, rx) = std::sync::mpsc::channel();
            let (mark, marked) = (mark.to_string(), marked.clone());
            let talk = std::thread::spawn(move || {
                let mut teller = Teller::new(pane, &mark);
                loop {
                    match rx.recv_timeout(Duration::from_secs(if teller.marked { 2 } else { 3600 })) {
                        Ok(Told::Running(command)) => teller.show(command.as_deref()),
                        Ok(Told::Ended(ok, command)) => teller.ended(ok, &command),
                        Ok(Told::Seen) => teller.seen(),
                        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => teller.tick(),
                        // brash is leaving
                        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                    }
                    marked.store(teller.marked, std::sync::atomic::Ordering::Relaxed);
                }
            });
            (tx, talk)
        });
        Self { line, told: None, marked }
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
    format!("#{{?#{{&&:#{{{OPTION}}},#{{!=:#{{pane_current_command}},#{{{GONE}}}}}}},#{{{OPTION}}},{old}}}")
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
    fn new(pane: String, mark: &str) -> Self {
        let pane = Some(pane).filter(|p| Self::prepare(p).is_some());
        let parent = if pane.is_some() { parent_name() } else { String::new() };
        Self { pane, mark: mark.replace(';', ""), parent, told: None, marked: false, checked: std::time::Instant::now() }
    }

    fn prepare(pane: &str) -> Option<()> {
        let old = tmux(&["show-options", "-wAqv", "-t", pane, "automatic-rename-format"])?;
        if !old.contains(OPTION) {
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
        tmux(&["set-option", "-p", "-t", pane, "--", GONE, gone, ";", "set-option", "-p", "-t", pane, "--", OPTION, &title]);
        self.told = Some(command.map(str::to_string));
    }

    /// A long command ended: if the window is not the one in front, its name says how it went until you are back.
    fn ended(&mut self, ok: bool, command: &str) {
        let Some(pane) = &self.pane else { return };
        if in_front(pane) {
            return;
        }
        let title = done_title(&self.mark, ok, command);
        tmux(&["set-option", "-p", "-t", pane, "--", OPTION, &title]);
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
fn in_front(pane: &str) -> bool {
    tmux(&["display-message", "-p", "-t", pane, "#{window_active}#{session_attached}"]).is_some_and(|a| a.trim() == "11")
}

/// The name for a command that ended while out of sight: `◆ ✓ make`.
fn done_title(mark: &str, ok: bool, command: &str) -> String {
    let name = crate::executor::program_name(command).unwrap_or("command");
    let name: String = name.chars().filter(|c| !c.is_control() && *c != ';').take(MAX_NAME).collect();
    let result = if ok { "✓" } else { "✗" };
    if mark.is_empty() { format!("{result} {name}") } else { format!("{mark} {result} {name}") }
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
    let (Some(pane), true) = (std::env::var("TMUX_PANE").ok().filter(|p| !p.is_empty()), std::env::var_os("TMUX").is_some()) else { return String::new() };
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
            tmux(&["set-option", "-p", "-u", "-t", pane, OPTION]);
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

    #[test]
    fn the_old_format_is_kept_for_when_brash_is_not_there() {
        assert_eq!(
            format_with("#{pane_current_command}"),
            "#{?#{&&:#{@brash_title},#{!=:#{pane_current_command},#{@brash_gone}}},#{@brash_title},#{pane_current_command}}"
        );
    }
}

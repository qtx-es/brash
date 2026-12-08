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

pub struct Title {
    /// the pane brash is in; `None`: not in tmux, or turned off
    pane: Option<String>,
    mark: String,
    /// the program brash was started from (a shell, as a rule)
    parent: String,
    /// what was told last: the command running, if any
    told: Option<Option<String>>,
}

/// What tmux says to `args`, or `None` if it fails or does not answer.
fn tmux(args: &[&str]) -> Option<String> {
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

impl Title {
    pub fn new(enabled: bool, mark: &str) -> Self {
        let pane = std::env::var("TMUX_PANE")
            .ok()
            .filter(|p| enabled && !p.is_empty() && std::env::var_os("TMUX").is_some())
            .filter(|p| Self::prepare(p).is_some());
        let parent = if pane.is_some() { parent_name() } else { String::new() };
        Self { pane, mark: mark.replace(';', ""), parent, told: None }
    }

    fn prepare(pane: &str) -> Option<()> {
        let old = tmux(&["show-options", "-wAqv", "-t", pane, "automatic-rename-format"])?;
        if !old.contains(OPTION) {
            tmux(&["set-option", "-w", "-t", pane, "automatic-rename-format", &format_with(&old)])?;
        }
        Some(())
    }

    /// `command` is running (`None`: nothing is). tmux is told only when that changes.
    pub fn show(&mut self, command: Option<&str>) {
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

}

/// brash is leaving: the pane has no name of brash's any more.
impl Drop for Title {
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

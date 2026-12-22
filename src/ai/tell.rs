//! Giving something to an agent that is open in another pane of tmux: an output, a file, some changes. It is left
//! written in it, without sending it: whoever is there adds what they want and presses Enter.

use std::io::Write;
use std::process::{Command, Stdio};

/// Write `text` in a pane as if it were pasted; `enter`: and send it.
pub fn type_in(pane: &str, text: &str, enter: bool) -> Result<(), String> {
    let failed = || "tmux could not write in that pane".to_string();
    // (by its input: an output may be longer than what fits in an argument)
    let mut c = Command::new("tmux");
    c.args(["load-buffer", "-b", "brash-tell", "-"]).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null());
    let mut child = c.spawn().map_err(|_| failed())?;
    child.stdin.take().ok_or_else(failed)?.write_all(super::tidy(text).as_bytes()).map_err(|_| failed())?;
    if !child.wait().is_ok_and(|s| s.success()) {
        return Err(failed());
    }
    // (-p: marked as a paste, so that its line ends do not send it in pieces)
    crate::tmux::tmux(&["paste-buffer", "-p", "-d", "-b", "brash-tell", "-t", pane]).ok_or_else(failed)?;
    if enter {
        // (a paste takes a moment to be read, and an Enter that comes with it is part of it)
        std::thread::sleep(std::time::Duration::from_millis(150));
        crate::tmux::tmux(&["send-keys", "-t", pane, "Enter"]).ok_or_else(failed)?;
    }
    Ok(())
}

/// The command that opens an agent with something said already.
pub fn opened_with(agent: &super::Agent, text: &str) -> String {
    let mut words: Vec<String> = vec![agent.name.to_string()];
    words.extend(agent.begin.iter().map(|w| w.to_string()));
    // (what begins with `-` would be an option)
    let text = if text.starts_with('-') { format!(" {text}") } else { text.to_string() };
    words.push(crate::executor::shell_quote(&super::shortened(&super::tidy(&text), 100_000)));
    words.join(" ")
}

/// Open an agent in a pane beside this one, with that.
pub fn beside(agent: &str, text: &str, cwd: &str) -> Result<(), String> {
    let a = super::agent(agent).ok_or("that agent is not known")?;
    let own = crate::tmux::pane().ok_or("it works inside tmux")?;
    let line = opened_with(a, text);
    crate::tmux::tmux(&["split-window", "-h", "-t", &own, "-c", cwd, &crate::tmux::argument(&line)]).map(|_| ()).ok_or_else(|| "tmux could not open a pane".into())
}

/// An output as it is given: which command it is of, and it.
pub fn of_block(command: &str, ok: bool, output: &str, words: &str) -> (String, usize) {
    let (out, hidden) = super::to_send(output);
    let (command, h) = super::to_send(command);
    // (a fence longer than any in it)
    let fence = "`".repeat(out.split(|c| c != '`').map(str::len).max().unwrap_or(0).max(2) + 1);
    let head = if words.is_empty() { String::new() } else { format!("{words}\n\n") };
    (format!("{head}`{command}` {}:\n{fence}\n{out}\n{fence}\n", if ok { "printed" } else { "failed and printed" }), hidden + h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_given() {
        let (t, hidden) = of_block("env", false, "TOKEN=abcdef123\n```\nx", "fix it");
        assert!(t.starts_with("fix it\n\n`env` failed and printed:\n````\n") && t.ends_with("\n````\n") && !t.contains("abcdef123"), "{t}");
        assert_eq!(hidden, 1);
        let q = super::super::agent("qwen").unwrap();
        assert_eq!(opened_with(q, "it's -x"), "qwen -i 'it'\\''s -x'");
        assert_eq!(opened_with(super::super::agent("claude").unwrap(), "--help"), "claude ' --help'");
    }
}

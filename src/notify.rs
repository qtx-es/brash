//! A command that took long ends while you are somewhere else: the terminal is told (a bell,
//! a desktop notification) or a command of yours is run.

/// `[system] notify`: how brash tells you.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum How {
    Off,
    /// The terminal's bell: it marks the tab, or the window, in most terminals and in tmux.
    Bell,
    /// A desktop notification, as kitty, WezTerm, iTerm2, Ghostty and others take it (OSC 9).
    Osc,
    /// `notify_command`.
    Command,
}

impl How {
    pub fn parse(text: &str) -> Option<How> {
        Some(match text.trim().to_ascii_lowercase().as_str() {
            "0" | "off" | "none" | "no" => How::Off,
            "bell" => How::Bell,
            "osc" | "osc9" | "desktop" => How::Osc,
            "command" | "cmd" => How::Command,
            _ => return None,
        })
    }
}

/// What is written to the terminal to say it (`None` for the others).
pub fn sequence(how: How, title: &str, body: &str) -> Option<Vec<u8>> {
    let clean = |s: &str| s.chars().filter(|c| !c.is_control()).collect::<String>();
    match how {
        How::Bell => Some(b"\x07".to_vec()),
        How::Osc => Some(format!("\x1b]9;{}: {}\x07", clean(title), clean(body)).into_bytes()),
        _ => None,
    }
}

/// What it says: the title, and the command with how long it took and how it ended.
pub fn message(command: &str, code: i32, ms: u128) -> (String, String) {
    let title = if code == 0 { "brash: done".to_string() } else { format!("brash: failed ({code})") };
    let first = command.lines().next().unwrap_or("");
    let shown: String = if first.chars().count() > 60 { first.chars().take(59).collect::<String>() + "…" } else { first.to_string() };
    (title, format!("{shown} · {}", crate::prompt::format_duration(ms)))
}

/// Run `notify_command` (with `sh -c`) telling it everything in its environment.
pub fn run(command: &str, title: &str, body: &str, code: i32, ran: &str) {
    let mut c = std::process::Command::new("sh");
    c.arg("-c")
        .arg(command)
        .env("BRASH_TITLE", title)
        .env("BRASH_BODY", body)
        .env("BRASH_CODE", code.to_string())
        .env("BRASH_COMMAND", ran)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    if let Ok(mut child) = c.spawn() {
        // (it is waited for, away from the loop, so that it does not stay a zombie)
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ways_to_tell() {
        assert_eq!(How::parse("Bell"), Some(How::Bell));
        assert_eq!(How::parse("osc"), Some(How::Osc));
        assert_eq!(How::parse("0"), Some(How::Off));
        assert_eq!(How::parse("command"), Some(How::Command));
        assert_eq!(How::parse("smoke"), None);
    }

    #[test]
    fn what_is_written() {
        assert_eq!(sequence(How::Bell, "t", "b").unwrap(), b"\x07");
        assert_eq!(sequence(How::Osc, "brash: done", "make\x1b[31m").unwrap(), b"\x1b]9;brash: done: make[31m\x07");
        assert_eq!(sequence(How::Command, "t", "b"), None);
        assert_eq!(sequence(How::Off, "t", "b"), None);
    }

    #[test]
    fn what_is_said() {
        let (t, b) = message("cargo build --release\nmore", 0, 95_000);
        assert_eq!(t, "brash: done");
        assert!(b.starts_with("cargo build --release · "), "{b}");
        assert_eq!(message("x", 2, 1000).0, "brash: failed (2)");
    }
}

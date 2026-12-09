//! `brash-doctor`, the terminal part: what this terminal does, so that what is not working (a copy,
//! the mouse, the colors) has a reason and a way out.

/// What brash can tell of the terminal it runs in. `env` reads the variables (and, for the question
/// to tmux, `"@tmux set-clipboard"`); `own_selection`: brash selects text with the mouse.
pub fn terminal_report(env: &dyn Fn(&str) -> Option<String>, size: (u16, u16), fixed_bar: bool, own_selection: bool) -> Vec<String> {
    let has = |k: &str| env(k).is_some_and(|v| !v.is_empty());
    let term = env("TERM").unwrap_or_default();
    let program = env("TERM_PROGRAM").unwrap_or_default();
    let inside = if has("TMUX") {
        " inside tmux"
    } else if has("STY") || term.starts_with("screen") {
        " inside screen"
    } else if has("SSH_CONNECTION") {
        " over ssh"
    } else {
        ""
    };
    let mut out = vec![format!("terminal:   {}{}{inside}, {}x{}", if term.is_empty() { "TERM not set" } else { &term }, if program.is_empty() { String::new() } else { format!(" ({program})") }, size.0, size.1)];
    let colorterm = env("COLORTERM").unwrap_or_default();
    out.push(if matches!(colorterm.as_str(), "truecolor" | "24bit") {
        "colors:     24-bit (COLORTERM says so)".to_string()
    } else if term.contains("256") {
        "colors:     256. For 24-bit, a terminal with COLORTERM=truecolor shows the themes as they are meant".to_string()
    } else {
        "colors:     few: set TERM=xterm-256color, or use a theme with the basic colors".to_string()
    });
    let copy = crate::selection::osc52_supported(env);
    out.push(if copy {
        "copy:       the terminal takes copies from programs (OSC 52): selection = auto works".to_string()
    } else if has("TMUX") {
        "copy:       tmux does not pass copies on: `set -g set-clipboard on` in ~/.tmux.conf".to_string()
    } else if program == "iTerm.app" {
        "copy:       iTerm2: Settings > General > Selection > \"Applications in terminal may access clipboard\", then selection = 1".to_string()
    } else {
        "copy:       not known to take copies from programs: with the mouse, Shift+drag selects; selection = 1 if yours does".to_string()
    });
    out.push(if !fixed_bar {
        "mouse:      the terminal's (fixed_bar = 0): its wheel, its selection".to_string()
    } else if own_selection {
        "mouse:      brash's: wheel, selection, clicks that copy".to_string()
    } else {
        "mouse:      brash has the wheel; the terminal selects with Shift held (or selection = 1)".to_string()
    });
    let smooth = term.contains("kitty") || term.starts_with("foot") || term.starts_with("alacritty") || term.starts_with("wezterm") || matches!(program.as_str(), "WezTerm" | "ghostty" | "iTerm.app" | "vscode") || has("WT_SESSION") || has("KITTY_WINDOW_ID") || has("TMUX");
    out.push(if smooth {
        "redraw:     the terminal waits for a whole drawing (synchronized updates): no flicker".to_string()
    } else {
        "redraw:     synchronized updates not known here: a flicker is possible with fast output (animations = 0 helps)".to_string()
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(vars: &[(&str, &str)], fixed: bool, own: bool) -> String {
        let vars: Vec<(String, String)> = vars.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
        terminal_report(&|k| vars.iter().find(|(a, _)| a == k).map(|(_, b)| b.clone()), (120, 40), fixed, own).join("\n")
    }

    #[test]
    fn it_says_what_the_terminal_does() {
        let kitty = report(&[("TERM", "xterm-kitty"), ("COLORTERM", "truecolor")], true, true);
        assert!(kitty.contains("xterm-kitty"), "{kitty}");
        assert!(kitty.contains("24-bit") && kitty.contains("selection = auto works") && kitty.contains("no flicker"), "{kitty}");
        assert!(kitty.contains("mouse:      brash's"), "{kitty}");
    }

    #[test]
    fn and_how_to_fix_what_does_not() {
        let tmux = report(&[("TERM", "screen-256color"), ("TMUX", "/tmp/x")], true, false);
        assert!(tmux.contains("inside tmux") && tmux.contains("set-clipboard on") && tmux.contains("Shift held"), "{tmux}");
        let iterm = report(&[("TERM", "xterm-256color"), ("TERM_PROGRAM", "iTerm.app")], true, false);
        assert!(iterm.contains("Applications in terminal may access clipboard"), "{iterm}");
        let plain = report(&[("TERM", "dumb")], false, false);
        assert!(plain.contains("colors:     few") && plain.contains("the terminal's (fixed_bar = 0)"), "{plain}");
        assert!(report(&[], true, false).contains("TERM not set"));
    }
}

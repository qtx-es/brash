//! How far along a running command says it is: the percentage of its progress line, shown on the
//! bar.

/// The last percentage of `text` (`45%`, `45.2%`), or what a bar like cargo's says
/// (`[=====>    ] 45/120`). The text must have no escape sequences.
pub fn percent(text: &str) -> Option<u8> {
    for (i, _) in text.rmatch_indices('%') {
        let before = &text[..i];
        let start = before.rfind(|c: char| !c.is_ascii_digit() && c != '.').map_or(0, |k| k + before[k..].chars().next().map_or(1, char::len_utf8));
        if let Ok(n) = before[start..].parse::<f64>() {
            if (0.0..=100.0).contains(&n) {
                return Some(n as u8);
            }
        }
    }
    // `[3/10]`, `(3/10)` and `Step 3/10`: how far it is, the way many programs say it
    let counted = |from: usize| {
        let rest = &text[from..];
        let done: String = rest.chars().take_while(char::is_ascii_digit).collect();
        let total: String = rest[done.len()..].strip_prefix('/')?.chars().take_while(char::is_ascii_digit).collect();
        let (done, total): (u64, u64) = (done.parse().ok()?, total.parse().ok()?);
        (total > 0 && done <= total).then(|| (done * 100 / total) as u8)
    };
    for open in ["[", "(", "Step ", "step "] {
        if let Some(found) = text.rmatch_indices(open).find_map(|(i, _)| counted(i + open.len())) {
            // (a `[` that is the end of `] ` is the other form, below)
            return Some(found);
        }
    }
    // `] done/total`
    let after = &text[text.rfind("] ")? + 2..];
    let (done, rest) = after.split_once('/')?;
    let total: String = rest.chars().take_while(char::is_ascii_digit).collect();
    let (done, total): (u64, u64) = (done.trim().parse().ok()?, total.parse().ok()?);
    (total > 0 && done <= total).then(|| (done * 100 / total) as u8)
}

#[cfg(test)]
mod counted_tests {
    use super::percent;

    #[test]
    fn how_far_a_count_says_it_is() {
        assert_eq!(percent("[3/10] Compiling foo"), Some(30));
        assert_eq!(percent("(5/5) done"), Some(100));
        assert_eq!(percent("Step 2/8 : RUN make"), Some(25));
        assert_eq!(percent("[=====>    ] 45/120"), Some(37));
        assert_eq!(percent("[12/3] nonsense"), None);
        assert_eq!(percent("see [docs] for 1/2 cup"), None);
    }
}

/// The same, to the thousandth when it is less than a second.
pub fn brief(ms: u64) -> String {
    if ms < 1000 { format!("{ms}ms") } else { time(ms) }
}

/// `45s`, `1m20s`, `2h5m`.
pub fn time(ms: u64) -> String {
    let s = (ms + 500) / 1000;
    match s {
        0..=59 => format!("{s}s"),
        60..=3599 => format!("{}m{}s", s / 60, s % 60),
        _ => format!("{}h{}m", s / 3600, s % 3600 / 60),
    }
}

/// What is said of a command that took `took` and usually takes `usual`, if it is at least `times` as much (and it was
/// noticed: a second more is nothing).
pub fn slower(usual: u64, took: u64, times: f32) -> Option<String> {
    let ratio = took as f32 / usual.max(1) as f32;
    (times > 0.0 && ratio >= times && took >= usual + 2000).then(|| {
        let much = if ratio < 10.0 { format!("{ratio:.1}") } else { format!("{ratio:.0}") };
        format!("usually {} ({}× slower)", time(usual), much.trim_end_matches(".0"))
    })
}

/// What the bar says of a command that usually takes `usual`, `elapsed` after it started.
pub fn estimate(usual: u64, elapsed: u64) -> String {
    if elapsed < usual {
        format!("usually {} · {} left", time(usual), time((usual - elapsed).max(1000)))
    } else {
        format!("usually {} · taking longer", time(usual))
    }
}

/// Does the terminal show progress on its tab or its icon (`OSC 9;4`)? Only those known to:
/// others may take the sequence for a notification.
pub fn terminal_shows_it(env: &dyn Fn(&str) -> Option<String>) -> bool {
    let set = |k: &str| env(k).is_some_and(|v| !v.is_empty());
    !set("TMUX") && (set("WT_SESSION") || set("ConEmuPID") || matches!(env("TERM_PROGRAM").as_deref(), Some("ghostty" | "WezTerm")))
}

/// The sequence for `percent`, or to take the progress away.
pub fn sequence(percent: Option<u8>) -> String {
    match percent {
        Some(p) => format!("\x1b]9;4;1;{p}\x07"),
        None => "\x1b]9;4;0\x07".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_lines_of_real_programs() {
        assert_eq!(percent(" gcc-16   43.5 MiB  16.8 MiB/s 00:00 [########--------]  75%"), Some(75));
        assert_eq!(percent("Receiving objects:  45% (450/1000), 1.2 MiB"), Some(45));
        assert_eq!(percent("######                    23.9%"), Some(23));
        assert_eq!(percent("    Building [=====>      ] 45/120: serde"), Some(37));
        assert_eq!(percent("100%"), Some(100));
        assert_eq!(percent("▕███▏ 7%"), Some(7));
        assert_eq!(percent("cpu 250% busy"), None);
        assert_eq!(percent("date +%Y"), None);
        assert_eq!(percent("[x] 3/0"), None);
        assert_eq!(percent("plain text"), None);
    }

    #[test]
    fn only_terminals_known_to_take_it() {
        let env = |pairs: &'static [(&str, &str)]| move |k: &str| pairs.iter().find(|p| p.0 == k).map(|p| p.1.to_string());
        assert!(terminal_shows_it(&env(&[("WT_SESSION", "x")])));
        assert!(terminal_shows_it(&env(&[("TERM_PROGRAM", "ghostty")])));
        assert!(!terminal_shows_it(&env(&[("TERM_PROGRAM", "iTerm.app")])));
        assert!(!terminal_shows_it(&env(&[("WT_SESSION", "x"), ("TMUX", "y")])));
        assert_eq!(sequence(Some(5)), "\x1b]9;4;1;5\x07");
    }
}

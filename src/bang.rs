//! `!!`, `!$`, `!^`, `!*`, `!-2`, `!git` and `^old^new` of bash, but shown before they run: `Enter` puts what it
//! became on the line and a second `Enter` runs it, so that you see what is going to be executed (also as root,
//! in `sudo !!`).

/// What an expansion says: the line as it becomes, or why it cannot.
#[derive(Debug, PartialEq)]
pub enum Expanded {
    /// nothing to expand
    Same,
    Line(String),
    /// `!xyz: event not found`
    Missing(String),
}

/// The words of a command, as the shell would split them on spaces (quotes keep their spaces together).
fn words(command: &str) -> Vec<String> {
    let (mut out, mut cur, mut quote) = (Vec::new(), String::new(), None::<char>);
    for c in command.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => {
                quote = None;
                cur.push(c);
            }
            (Some(_), c) => cur.push(c),
            (None, '\'' | '"') => {
                quote = Some(c);
                cur.push(c);
            }
            (None, c) if c.is_whitespace() => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            (None, c) => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// `line` with its `!` references replaced from `history` (the newest last).
pub fn expand(line: &str, history: &[String]) -> Expanded {
    // `^old^new`: the last command with the first `old` changed
    if let Some(rest) = line.strip_prefix('^') {
        let mut parts = rest.splitn(3, '^');
        if let (Some(old), Some(new)) = (parts.next(), parts.next()) {
            let tail = parts.next().unwrap_or("");
            let Some(last) = history.last() else { return Expanded::Missing("^".into()) };
            if old.is_empty() || !last.contains(old) {
                return Expanded::Missing(format!("^{old}"));
            }
            return Expanded::Line(format!("{}{tail}", last.replacen(old, new, 1)));
        }
    }
    let chars: Vec<char> = line.chars().collect();
    let mut out = String::new();
    let (mut i, mut single, mut changed) = (0, false, false);
    while i < chars.len() {
        let c = chars[i];
        match c {
            '\\' => {
                out.push(c);
                if let Some(&next) = chars.get(i + 1) {
                    out.push(next);
                }
                i += 2;
                continue;
            }
            '\'' => single = !single,
            '!' if !single => {
                let next = chars.get(i + 1).copied();
                let word_end = |from: usize| chars[from..].iter().position(|c| c.is_whitespace() || "|&;<>()\"'".contains(*c)).map_or(chars.len(), |n| from + n);
                let Some(last) = history.last() else {
                    if matches!(next, Some('!' | '$' | '^' | '*')) {
                        return Expanded::Missing("!".into());
                    }
                    out.push(c);
                    i += 1;
                    continue;
                };
                let w = words(last);
                let (text, used): (Option<String>, usize) = match next {
                    Some('!') => (Some(last.clone()), 2),
                    Some('$') => (Some(w.last().cloned().unwrap_or_default()), 2),
                    Some('^') => (Some(w.get(1).cloned().unwrap_or_default()), 2),
                    Some('*') => (Some(w.iter().skip(1).cloned().collect::<Vec<_>>().join(" ")), 2),
                    Some('-') if chars.get(i + 2).is_some_and(char::is_ascii_digit) => {
                        let end = chars[i + 2..].iter().position(|c| !c.is_ascii_digit()).map_or(chars.len(), |n| i + 2 + n);
                        let n: usize = chars[i + 2..end].iter().collect::<String>().parse().unwrap_or(0);
                        let found = n.checked_sub(1).and_then(|k| history.len().checked_sub(1 + k)).and_then(|k| history.get(k)).cloned();
                        match found {
                            Some(f) => (Some(f), end - i),
                            None => return Expanded::Missing(chars[i..end].iter().collect()),
                        }
                    }
                    // `!git`: the last command that began so
                    Some(n) if n.is_alphanumeric() || n == '_' || n == '.' || n == '/' => {
                        let end = word_end(i + 1);
                        let prefix: String = chars[i + 1..end].iter().collect();
                        match history.iter().rev().find(|h| h.starts_with(&prefix)) {
                            Some(f) => (Some(f.clone()), end - i),
                            None => return Expanded::Missing(format!("!{prefix}")),
                        }
                    }
                    // `!` alone, before a space or `=`, is just an exclamation mark
                    _ => (None, 1),
                };
                match text {
                    Some(t) => {
                        out.push_str(&t);
                        i += used;
                        changed = true;
                    }
                    None => {
                        out.push(c);
                        i += 1;
                    }
                }
                continue;
            }
            _ => {}
        }
        out.push(c);
        i += 1;
    }
    if changed {
        Expanded::Line(out)
    } else {
        Expanded::Same
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h() -> Vec<String> {
        ["ls /etc", "git commit -m 'a b' file.rs", "cargo build --release"].map(String::from).into()
    }

    #[test]
    fn the_last_command_and_its_words() {
        assert_eq!(expand("sudo !!", &h()), Expanded::Line("sudo cargo build --release".into()));
        assert_eq!(expand("echo !$", &h()), Expanded::Line("echo --release".into()));
        assert_eq!(expand("echo !^", &h()), Expanded::Line("echo build".into()));
        assert_eq!(expand("echo !*", &h()), Expanded::Line("echo build --release".into()));
        // quotes keep their words together
        assert_eq!(expand("echo !$", &["git commit -m 'a b'".to_string()]), Expanded::Line("echo 'a b'".into()));
    }

    #[test]
    fn older_ones_and_prefixes() {
        assert_eq!(expand("!-2", &h()), Expanded::Line("git commit -m 'a b' file.rs".into()));
        assert_eq!(expand("!ls", &h()), Expanded::Line("ls /etc".into()));
        assert_eq!(expand("!git | head", &h()), Expanded::Line("git commit -m 'a b' file.rs | head".into()));
        assert_eq!(expand("!nothing", &h()), Expanded::Missing("!nothing".into()));
        assert_eq!(expand("!-9", &h()), Expanded::Missing("!-9".into()));
    }

    #[test]
    fn a_quick_substitution() {
        assert_eq!(expand("^release^debug", &h()), Expanded::Line("cargo build --debug".into()));
        assert_eq!(expand("^zzz^x", &h()), Expanded::Missing("^zzz".into()));
    }

    #[test]
    fn what_is_not_a_reference_is_left_alone() {
        for line in ["echo hi!", "echo 'a !! b'", "echo \\!!", "echo ! x", "[ a != b ]", "echo !", "git commit -m \"wow!\""] {
            assert_eq!(expand(line, &h()), Expanded::Same, "{line}");
        }
        assert_eq!(expand("!!", &[]), Expanded::Missing("!".into()));
        assert_eq!(expand("echo hi!", &[]), Expanded::Same);
    }
}

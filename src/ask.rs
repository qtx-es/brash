//! A command that waits for you (`Continue? [y/N]`, a password, a menu): what it asks and what can
//! be answered, to show it on the bar. It is read from the line the command left unfinished, once
//! it has been quiet for a moment.

/// One of the answers a question lists (`y` in `[y/N]`).
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    pub key: String,
    /// the one that `Enter` alone gives (written in capitals: `[Y/n]`)
    pub default: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    /// `[y/n]`, `(yes/no)`, `[y,n,q,a,d,/,e,?]`
    Choices(Vec<Choice>),
    /// `Port [8080]:`
    Default(String),
    /// `Choose [1-3]:`
    Range(String, String),
    /// `Press Enter to continue`
    Enter,
    /// `Press any key`
    AnyKey,
    /// what is typed is not shown
    Secret,
    /// anything else that asks
    Text,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Ask {
    /// what the command had written when it was seen (what follows it is what you type)
    pub prompt: String,
    pub kind: Kind,
    /// the terminal sends a line when `Enter` is pressed (else every key goes at once)
    pub line_mode: bool,
    /// where the list of answers is in `prompt`, in characters
    pub group: Option<(usize, usize)>,
}

/// The `[...]` and `(...)` of `text`: where each one begins and ends (characters, the brackets
/// included) and what is inside.
fn groups(text: &str) -> Vec<(usize, usize, String)> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let close = match chars[i] {
            '[' => ']',
            '(' => ')',
            _ => {
                i += 1;
                continue;
            }
        };
        match chars[i + 1..].iter().position(|&c| c == close || c == '[' || c == '(') {
            Some(n) if chars[i + 1 + n] == close => {
                out.push((i, i + 2 + n, chars[i + 1..i + 1 + n].iter().collect()));
                i += 2 + n;
            }
            _ => i += 1,
        }
    }
    out
}

fn answer_like(item: &str) -> bool {
    !item.is_empty() && item.chars().count() <= 12 && item.chars().all(|c| c.is_alphanumeric() || "?/.-+*".contains(c))
}

fn choices(inner: &str) -> Option<Vec<Choice>> {
    // (`[y,n,q,a,d,/,e,?]` has a `/` among its answers: commas first)
    let items: Vec<&str> = if inner.contains(',') { inner.split(',').collect() } else { inner.split('/').collect() };
    let items: Vec<&str> = items.into_iter().map(str::trim).collect();
    if items.len() < 2 || !items.iter().all(|i| answer_like(i)) {
        return None;
    }
    let mut seen: Vec<&str> = Vec::new();
    items.iter().for_each(|i| {
        if !seen.contains(i) {
            seen.push(i)
        }
    });
    let capital = |i: &str| i.chars().any(char::is_alphabetic) && i.chars().filter(|c| c.is_alphabetic()).all(char::is_uppercase);
    let caps = seen.iter().filter(|i| capital(i)).count();
    let one_default = caps == 1 && seen.iter().any(|i| !capital(i));
    Some(seen.iter().map(|i| Choice { key: (*i).to_string(), default: one_default && capital(i) }).collect())
}

fn range(inner: &str) -> Option<(String, String)> {
    let (a, b) = inner.split_once('-')?;
    (!a.is_empty() && !b.is_empty() && a.chars().all(|c| c.is_ascii_digit()) && b.chars().all(|c| c.is_ascii_digit())).then(|| (a.to_string(), b.to_string()))
}

/// What the unfinished line `plain` asks, if it asks anything. `echo`: what is typed is shown;
/// `canonical`: lines, not keys.
pub fn detect(plain: &str, echo: bool, canonical: bool) -> Option<Ask> {
    let text = plain.trim_end();
    if text.trim().is_empty() {
        return None;
    }
    let ask = |kind, group| Some(Ask { prompt: plain.to_string(), kind, line_mode: canonical, group });
    let lower = text.to_lowercase();
    // (what has the list: the last one that is a list of answers)
    let all = groups(text);
    let total = text.chars().count();
    let listed = all.iter().rev().find_map(|(a, b, inner)| {
        if let Some(c) = choices(inner) {
            return Some((Kind::Choices(c), (*a, *b)));
        }
        if let Some((x, y)) = range(inner) {
            return Some((Kind::Range(x, y), (*a, *b)));
        }
        // a value that is taken if you only press Enter: it ends the question (`Port [8080]:`)
        let at_end = total.saturating_sub(*b) <= 2;
        let value = at_end && !inner.is_empty() && inner.chars().count() <= 40 && !inner.contains([' ', '/', ',']);
        value.then(|| (Kind::Default(inner.clone()), (*a, *b)))
    });
    if !echo {
        return ask(Kind::Secret, None);
    }
    if let Some((kind, group)) = listed {
        return ask(kind, Some(group));
    }
    if lower.contains("press any key") {
        return ask(Kind::AnyKey, None);
    }
    if lower.contains("press enter") || lower.contains("press return") || lower.contains("hit enter") {
        return ask(Kind::Enter, None);
    }
    if lower.contains("password") || lower.contains("passphrase") {
        return ask(Kind::Secret, None);
    }
    if text.ends_with(['?', ':', '>', ']', ')']) {
        return ask(Kind::Text, None);
    }
    None
}

impl Ask {
    /// What `Enter` alone answers, if it says something.
    fn default_answer(&self) -> Option<String> {
        match &self.kind {
            Kind::Choices(c) => c.iter().find(|c| c.default).map(|c| c.key.clone()),
            Kind::Default(v) => Some(v.clone()),
            _ => None,
        }
    }

    /// What can be answered, in a few words.
    pub fn hint(&self) -> String {
        let enter = if self.line_mode { "⏎" } else { "" };
        // (only a letter needs saying what it is: `yes` and `no` say it)
        let label = |k: &str| match k.to_lowercase().as_str() {
            "y" => " yes",
            "n" => " no",
            "q" => " quit",
            "?" => " help",
            _ => "",
        };
        let mut parts: Vec<String> = match &self.kind {
            Kind::Choices(c) => c.iter().map(|c| format!("{}{enter}{}", c.key, label(&c.key))).collect(),
            Kind::Range(a, b) => vec![format!("{a}–{b}{enter}")],
            Kind::Enter => return "⏎ continue".to_string(),
            Kind::AnyKey => return "any key".to_string(),
            Kind::Secret => return "🔒 hidden · ⏎ send".to_string(),
            Kind::Default(_) | Kind::Text => Vec::new(),
        };
        match self.default_answer() {
            Some(d) => parts.push(format!("⏎ = {d}")),
            None if matches!(self.kind, Kind::Text | Kind::Default(_)) => parts.push("⏎ send".to_string()),
            None => {}
        }
        parts.join(" · ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(text: &str) -> Option<Kind> {
        detect(text, true, true).map(|a| a.kind)
    }

    fn keys(text: &str) -> Vec<(String, bool)> {
        match kind(text) {
            Some(Kind::Choices(c)) => c.into_iter().map(|c| (c.key, c.default)).collect(),
            other => panic!("{text}: {other:?}"),
        }
    }

    #[test]
    fn yes_and_no() {
        assert_eq!(keys("Continue? [y/n] "), vec![("y".into(), false), ("n".into(), false)]);
        assert_eq!(keys("Do you want to continue? [Y/n] "), vec![("Y".into(), true), ("n".into(), false)]);
        assert_eq!(keys("Overwrite? (y/N)"), vec![("y".into(), false), ("N".into(), true)]);
        assert_eq!(keys("Sure? (yes/no) "), vec![("yes".into(), false), ("no".into(), false)]);
        // all capitals: none is the default
        assert_eq!(keys("Go on? [Y/N]"), vec![("Y".into(), false), ("N".into(), false)]);
    }

    #[test]
    fn lists_of_letters() {
        let k = keys("Stage this hunk [y,n,q,a,d,/,e,?]? ");
        assert_eq!(k.len(), 8);
        assert_eq!(k[5].0, "/");
        assert!(k.iter().all(|c| !c.1));
        assert_eq!(keys("rm: remove regular file 'a'? [y/n/a/q]").len(), 4);
    }

    #[test]
    fn values_ranges_and_keys() {
        assert_eq!(kind("Port [8080]: "), Some(Kind::Default("8080".into())));
        assert_eq!(kind("Choose [1-3]: "), Some(Kind::Range("1".into(), "3".into())));
        assert_eq!(kind("Press Enter to continue..."), Some(Kind::Enter));
        assert_eq!(kind("Press any key to exit"), Some(Kind::AnyKey));
        // `[sudo]` is not an answer, and the line asks for a password
        assert_eq!(kind("[sudo] password for me: "), Some(Kind::Secret));
        // a bracket in the middle of a line is not a default
        assert_eq!(kind("[info] Building the thing..."), None);
        assert_eq!(kind("Your name: "), Some(Kind::Text));
    }

    #[test]
    fn what_does_not_ask() {
        assert_eq!(kind("Downloading 45%"), None);
        assert_eq!(kind("working..."), None);
        assert_eq!(kind("   "), None);
        assert_eq!(kind(""), None);
    }

    #[test]
    fn nothing_typed_is_shown() {
        assert_eq!(detect("Passphrase: ", false, true).map(|a| a.kind), Some(Kind::Secret));
        assert_eq!(detect("anything", false, true).map(|a| a.kind), Some(Kind::Secret));
    }

    #[test]
    fn where_the_list_is() {
        let a = detect("Go on? [Y/n] ", true, true).unwrap();
        assert_eq!(a.group, Some((7, 12)));
        assert_eq!(a.prompt, "Go on? [Y/n] ");
    }

    #[test]
    fn the_hints() {
        let hint = |t: &str, canonical: bool| detect(t, true, canonical).unwrap().hint();
        assert_eq!(hint("Continue? [Y/n] ", false), "Y yes · n no · ⏎ = Y");
        assert_eq!(hint("Continue? [Y/n] ", true), "Y⏎ yes · n⏎ no · ⏎ = Y");
        assert_eq!(hint("Continue? [y/n] ", false), "y yes · n no");
        assert_eq!(hint("Sure? (yes/no) ", false), "yes · no");
        assert_eq!(hint("Port [8080]: ", true), "⏎ = 8080");
        assert_eq!(hint("Choose [1-3]: ", true), "1–3⏎");
        assert_eq!(hint("Your name: ", true), "⏎ send");
        assert_eq!(hint("Press any key", false), "any key");
        assert_eq!(detect("Password: ", false, true).unwrap().hint(), "🔒 hidden · ⏎ send");
        assert!(hint("Stage [y,n,q,a,d,/,e,?]? ", false).contains("q quit"));
    }
}

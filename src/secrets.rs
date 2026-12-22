//! What looks like a password or a token, written as `••••` in what is made to be shown to others
//! (`brash-share`, `brash-save`). It goes by the shape of things: it cannot know every secret.

use std::ops::Range;
use std::sync::OnceLock;

use ratatui::text::{Line, Span};
use regex::Regex;

const MASK: char = '•';

/// The patterns, and whether the value found has to have a digit (words that are not secrets
/// come after `token:` or `Basic` too).
fn patterns() -> &'static [(Regex, bool)] {
    static ALL: OnceLock<Vec<(Regex, bool)>> = OnceLock::new();
    ALL.get_or_init(|| {
        let name = r"(?:password|passwd|secret|token|api[_-]?key|access[_-]?key|private[_-]?key)";
        [
            // keys that say what they are
            (r"\b((?:gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,}|glpat-[A-Za-z0-9_-]{16,}|sk-[A-Za-z0-9_-]{20,}|xox[abprs]-[A-Za-z0-9-]{10,}|AKIA[0-9A-Z]{16}|AIza[0-9A-Za-z_-]{30,}|npm_[A-Za-z0-9]{30,}|hf_[A-Za-z0-9]{30,}|eyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}))".to_string(), false),
            // API_TOKEN=..., --password=...
            (format!(r#"(?i){name}[A-Za-z0-9_]*["']?\s*=\s*(?:"([^"]+)"|'([^']+)'|([^\s&;|"']+))"#), false),
            // "password": "...", token: abc123def
            (format!(r#"(?i){name}[A-Za-z0-9_]*["']?\s*:\s*(?:"([^"]{{4,}})"|'([^']{{4,}})')"#), false),
            (format!(r#"(?i){name}[A-Za-z0-9_]*\s*:\s*([^\s,"'(){{}}\[\]]{{8,}})"#), true),
            (r#"(?i)--(?:password|passwd|token|secret|api-key)\s+(?:"([^"]+)"|'([^']+)'|([^\s"'-]\S*))"#.to_string(), false),
            (r"(?i)\b(?:bearer|basic)\s+([A-Za-z0-9._~+/=-]{16,})".to_string(), true),
            // the short ways some programs have: mysql -pPASSWORD, curl -u user:PASSWORD, sshpass -p PASSWORD
            (r#"\b(?:mysql|mysqldump|mysqladmin|mariadb|mariadb-dump)\s(?:[^|;&]*\s)?-p(?:"([^"]+)"|'([^']+)'|([^\s"']+))"#.to_string(), false),
            (r#"\bcurl\s(?:[^|;&]*\s)?(?:-u|--user)[\s=]*["']?[^\s:"']+:([^\s"']+)"#.to_string(), false),
            (r#"\bsshpass\s+-p\s*(?:"([^"]+)"|'([^']+)'|([^\s"']+))"#.to_string(), false),
            // https://user:password@host
            (r"://[^/\s:@]+:([^@/\s]+)@".to_string(), false),
        ]
        .into_iter()
        .filter_map(|(p, digit)| Some((Regex::new(&p).ok()?, digit)))
        .collect()
    })
}

/// Where the secrets of a line are.
fn found(line: &str) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    for (pattern, digit) in patterns() {
        for caught in pattern.captures_iter(line) {
            let Some(value) = caught.iter().skip(1).flatten().next() else { continue };
            let text = value.as_str();
            // (`$TOKEN`, `<token>` and the holes of a recipe are not secrets)
            if text.starts_with(['$', '<', '‹', '{', MASK]) || (*digit && !text.chars().any(|c| c.is_ascii_digit())) {
                continue;
            }
            out.push(value.range());
        }
    }
    out
}

/// Takes the secrets out, line by line (a private key takes several), and counts them.
pub struct Hider {
    on: bool,
    in_key: bool,
    pub hidden: usize,
}

impl Hider {
    pub fn new(on: bool) -> Hider {
        Hider { on, in_key: false, hidden: 0 }
    }

    fn ranges(&mut self, line: &str) -> Vec<Range<usize>> {
        if !self.on {
            return Vec::new();
        }
        let edge = line.contains("PRIVATE KEY-----");
        if self.in_key {
            self.in_key = !(edge && line.contains("-----END"));
            let whole = 0..line.trim_end().len();
            return if self.in_key && !whole.is_empty() { vec![whole] } else { Vec::new() };
        }
        if edge && line.contains("-----BEGIN") {
            self.in_key = true;
            self.hidden += 1;
            return Vec::new();
        }
        let ranges = found(line);
        // (the same value may be caught by two patterns)
        let mut end = 0;
        let mut sorted = ranges.clone();
        sorted.sort_by_key(|r| r.start);
        for r in sorted {
            if r.start >= end {
                self.hidden += 1;
            }
            end = end.max(r.end);
        }
        ranges
    }

    pub fn text(&mut self, text: &str) -> String {
        text.split('\n')
            .map(|line| {
                let ranges = self.ranges(line);
                mask(line, 0, &ranges)
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The same of a line as it looks: its colors stay.
    pub fn line(&mut self, line: &Line<'static>) -> Line<'static> {
        let whole: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
        let ranges = self.ranges(&whole);
        if ranges.is_empty() {
            return line.clone();
        }
        let mut at = 0;
        let spans: Vec<Span<'static>> = line
            .spans
            .iter()
            .map(|s| {
                let text = mask(&s.content, at, &ranges);
                at += s.content.len();
                Span::styled(text, s.style)
            })
            .collect();
        Line::from(spans).style(line.style)
    }
}

/// `text`, which starts at byte `from` of its line, with what is in `ranges` masked.
fn mask(text: &str, from: usize, ranges: &[Range<usize>]) -> String {
    text.char_indices().map(|(i, c)| if ranges.iter().any(|r| r.contains(&(from + i))) { MASK } else { c }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hide(s: &str) -> String {
        Hider::new(true).text(s)
    }

    #[test]
    fn what_looks_like_a_secret() {
        assert_eq!(hide("export API_TOKEN=abc123 && x"), "export API_TOKEN=•••••• && x");
        assert_eq!(hide("DB_PASSWORD=\"a b\""), "DB_PASSWORD=\"•••\"");
        assert_eq!(hide("  \"client_secret\": \"s3cr3t\","), "  \"client_secret\": \"••••••\",");
        assert_eq!(hide("login --password hunter2 -v"), "login --password ••••••• -v");
        assert_eq!(hide("git clone https://ana:pw1@x.org/r"), "git clone https://ana:•••@x.org/r");
        assert!(!hide("Authorization: Bearer abcdef0123456789XYZ").contains("abcdef"));
        assert!(!hide("key ghp_0123456789abcdefghij0123 end").contains("ghp_"));
        assert_eq!(hide("mysql -u root -phunter2 app"), "mysql -u root -p••••••• app");
        assert_eq!(hide("curl -s -u ana:pw1 https://x.org"), "curl -s -u ana:••• https://x.org");
        assert_eq!(hide("sshpass -p 'a b' ssh x"), "sshpass -p '•••' ssh x");
        let mut h = Hider::new(true);
        h.text("TOKEN=a password=b");
        assert_eq!(h.hidden, 2);
    }

    #[test]
    fn what_does_not() {
        for s in ["error: unexpected token: `}`", "export TOKEN=$OTHER", "PWD=/home/ana", "basic understanding of things", "mysql -u root -p app", "mkdir -p mysql", "ls mysql; mkdir -pv x", "curl -u ana https://x.org:80/", "see https://x.org:8080/a"] {
            assert_eq!(hide(s), s);
        }
        assert_eq!(Hider::new(false).text("TOKEN=a"), "TOKEN=a");
    }

    #[test]
    fn a_private_key_and_the_colors() {
        let out = hide("-----BEGIN RSA PRIVATE KEY-----\nMIIE\nabc\n-----END RSA PRIVATE KEY-----\nafter");
        assert_eq!(out, "-----BEGIN RSA PRIVATE KEY-----\n••••\n•••\n-----END RSA PRIVATE KEY-----\nafter");
        let red = ratatui::style::Style::default().fg(ratatui::style::Color::Red);
        let line = Line::from(vec![Span::raw("TOKEN="), Span::styled("xy", red), Span::raw("z ok")]);
        let hidden = Hider::new(true).line(&line);
        assert_eq!((hidden.spans[1].content.as_ref(), hidden.spans[1].style, hidden.spans[2].content.as_ref()), ("••", red, "• ok"));
    }
}

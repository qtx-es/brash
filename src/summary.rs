//! What a command printed, in a few words next to its result: how many lines, and how many of them
//! are warnings and errors (`842 lines · 12 warnings · 2 errors`).

use regex::Regex;
use std::sync::OnceLock;

#[derive(Debug, Default, PartialEq)]
pub struct Summary {
    pub lines: usize,
    pub warnings: usize,
    pub errors: usize,
}

/// From this many lines, a summary is worth saying even if nothing is wrong.
const LONG: usize = 30;

fn patterns() -> &'static (Regex, Regex, Regex) {
    static P: OnceLock<(Regex, Regex, Regex)> = OnceLock::new();
    P.get_or_init(|| {
        (
            // `warning: x`, `file.rs:3:4: warning: x`, `warning[E0001]: x`
            Regex::new(r"(?i)(^|[\s:])warning(\[[A-Za-z0-9_-]+\])?:").expect("regex"),
            // `error: x`, `error[E0432]: x`, `fatal error: x`, `npm ERR! x`
            Regex::new(r"(?i)((^|[\s:])error(\[[A-Za-z0-9_-]+\])?:|\bnpm ERR!)").expect("regex"),
            // the lines that only add up the others
            Regex::new(r"(?i)(generated \d+ warnings?|could not compile|aborting due to|for more information about this error|\d+ errors? generated)").expect("regex"),
        )
    })
}

/// Could it be a warning or an error? (Almost no line is, and this is much quicker to see than the patterns.)
fn may_be(line: &str) -> bool {
    line.as_bytes().windows(3).any(|w| w[2] | 32 == b'r' && matches!([w[0] | 32, w[1] | 32], [b'e', b'r'] | [b'w', b'a']))
}

pub fn of<S: AsRef<str>>(lines: impl Iterator<Item = S>) -> Summary {
    let (warning, error, total) = patterns();
    let mut s = Summary::default();
    for line in lines {
        let line = line.as_ref();
        s.lines += usize::from(!line.trim().is_empty());
        if !may_be(line) || total.is_match(line) {
            continue;
        }
        if error.is_match(line) {
            s.errors += 1;
        } else if warning.is_match(line) {
            s.warnings += 1;
        }
    }
    s
}

impl Summary {
    /// The words for the result line, if there is something worth saying.
    pub fn text(&self) -> Option<String> {
        if self.lines < LONG && self.warnings == 0 && self.errors == 0 {
            return None;
        }
        let plural = |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
        let mut parts = vec![plural(self.lines, "line", "lines")];
        if self.warnings > 0 {
            parts.push(plural(self.warnings, "warning", "warnings"));
        }
        if self.errors > 0 {
            parts.push(plural(self.errors, "error", "errors"));
        }
        Some(parts.join(" · "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    #[test]
    fn it_counts_warnings_and_errors() {
        let out = "   Compiling x v0.1.0\nwarning: unused variable: `a`\n --> src/a.rs:3:5\nsrc/b.c:4:2: warning: implicit declaration\nerror[E0432]: unresolved import\n  --> src/c.rs:1:1\nerror: could not compile `x` due to 1 previous error; 2 warnings emitted\nwarning: `x` generated 2 warnings\nnpm ERR! code 1\n";
        let s = of(lines(out).iter());
        assert_eq!((s.warnings, s.errors), (2, 2), "{s:?}");
        assert_eq!(s.lines, 9);
    }

    #[test]
    fn only_what_is_worth_saying() {
        assert_eq!(of(lines("hello\nworld").iter()).text(), None);
        let many: Vec<String> = (0..40).map(|i| format!("line {i}")).collect();
        assert_eq!(of(many.iter()).text().as_deref(), Some("40 lines"));
        assert_eq!(of(lines("error: boom").iter()).text().as_deref(), Some("1 line · 1 error"));
        assert_eq!(of(lines("a\nwarning: x\nwarning: y").iter()).text().as_deref(), Some("3 lines · 2 warnings"));
        // a word is not a warning
        assert_eq!(of(lines("this is a warning to you\nno errors found").iter()).text(), None);
    }
}

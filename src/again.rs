//! The output that remembers: when a command runs again in the same place, what is not as the last time is lit as it comes.
//! It is kept in memory only, and goes away with brash.

use std::collections::HashMap;
use std::ops::Range;

use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;

/// The longest output that is remembered, and of how many commands.
const LINES: usize = 3000;
const COMMANDS: usize = 40;
const BYTES: usize = 512 << 10;
/// If the first lines are all different, everything is: nothing stands out by lighting it.
const ENOUGH: usize = 12;

/// Is an output of `lines` lines remembered?
pub fn fits(lines: usize) -> bool {
    (1..=LINES).contains(&lines)
}

#[derive(Default)]
pub struct Memory {
    kept: Vec<((String, String), Vec<String>)>,
}

impl Memory {
    pub fn keep(&mut self, command: &str, cwd: &str, lines: Vec<String>) {
        let key = (command.to_string(), cwd.to_string());
        self.kept.retain(|k| k.0 != key);
        if fits(lines.len()) && lines.iter().map(String::len).sum::<usize>() <= BYTES {
            self.kept.push((key, lines));
            let extra = self.kept.len().saturating_sub(COMMANDS);
            self.kept.drain(..extra);
        }
    }

    /// What it printed the last time, to compare what comes now.
    pub fn before(&self, command: &str, cwd: &str) -> Option<Before> {
        self.kept.iter().find(|k| k.0 .0 == command && k.0 .1 == cwd).map(|k| Before::new(k.1.clone()))
    }
}

#[derive(Debug, PartialEq)]
pub enum Look {
    Same,
    New,
    /// these letters are other (as bytes of the line)
    Part(Vec<Range<usize>>),
}

pub struct Before {
    lines: Vec<String>,
    /// how many of each are left to be seen again
    left: HashMap<String, usize>,
    /// where the first word of each line was
    first: HashMap<String, usize>,
    at: usize,
    pub changed: usize,
    same: usize,
}

fn tokens(s: &str) -> Vec<Range<usize>> {
    let mut out: Vec<Range<usize>> = Vec::new();
    for (i, c) in s.char_indices().filter(|(_, c)| !c.is_whitespace()) {
        let end = i + c.len_utf8();
        match out.last_mut() {
            Some(r) if r.end == i => r.end = end,
            _ => out.push(i..end),
        }
    }
    out
}

fn name(s: &str) -> &str {
    s.split_whitespace().next().unwrap_or("")
}

impl Before {
    fn new(lines: Vec<String>) -> Before {
        let (mut left, mut first) = (HashMap::new(), HashMap::new());
        for (i, l) in lines.iter().enumerate() {
            *left.entry(l.clone()).or_insert(0) += 1;
            first.entry(name(l).to_string()).or_insert(i);
        }
        Before { lines, left, first, at: 0, changed: 0, same: 0 }
    }

    /// The next line that is printed.
    pub fn see(&mut self, line: &str) -> Look {
        let line = line.trim_end();
        let at = self.at;
        self.at += 1;
        if line.trim().is_empty() {
            return Look::Same;
        }
        if let Some(n) = self.left.get_mut(line).filter(|n| **n > 0) {
            *n -= 1;
            self.same += 1;
            return Look::Same;
        }
        self.changed += 1;
        if self.same == 0 && self.changed > ENOUGH {
            return Look::Same;
        }
        // the one it was: the one in its place, or the one that began by the same word
        let now = tokens(line);
        let shares = |old: &str| {
            let was: Vec<&str> = tokens(old).into_iter().map(|r| &old[r]).collect();
            let other: Vec<Range<usize>> = now.iter().enumerate().filter(|(i, r)| if was.len() == now.len() { was[*i] != &line[(*r).clone()] } else { !was.contains(&&line[(*r).clone()]) }).map(|(_, r)| r.clone()).collect();
            (other.len() * 5 <= now.len() * 3 && !other.is_empty()).then_some(other)
        };
        let there = self.lines.get(at).filter(|l| self.left.get(*l).is_some_and(|n| *n > 0));
        let named = self.first.get(name(line)).map(|i| &self.lines[*i]);
        match there.and_then(|l| shares(l)).or_else(|| named.and_then(|l| shares(l))) {
            Some(parts) => Look::Part(parts),
            None => Look::New,
        }
    }

    /// What is said next to the result.
    pub fn summary(&self) -> Option<String> {
        let gone: usize = self.left.iter().filter(|(l, _)| !l.trim().is_empty()).map(|(_, n)| n).sum();
        let gone = gone.saturating_sub(self.changed);
        match (self.changed, gone) {
            (0, 0) => Some("as last time".into()),
            (0, g) => Some(format!("{g} line{} less than last time", if g == 1 { "" } else { "s" })),
            (_, _) if self.same == 0 => None,
            (c, 0) => Some(format!("{c} other than last time")),
            (c, g) => Some(format!("{c} other than last time, {g} gone")),
        }
    }
}

/// `line` with what is other than the last time over a faint color.
pub fn light(line: Line<'static>, look: &Look) -> Line<'static> {
    let th = crate::theme::colors();
    let lit = match crate::look::rgb_of(th.accent) {
        Some(c @ Color::Rgb(..)) => Style::default().bg(crate::look::mix(crate::look::terminal_background(), c, 0.28)),
        _ => Style::default().add_modifier(Modifier::UNDERLINED),
    };
    let all = std::slice::from_ref(&(0..usize::MAX));
    let parts: &[Range<usize>] = match look {
        Look::Same => return line,
        Look::New => all,
        Look::Part(p) => p,
    };
    crate::heat::over(line, parts.iter().map(|r| (r.clone(), lit)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::text::Span;

    fn memory(lines: &[&str]) -> Memory {
        let mut m = Memory::default();
        m.keep("ps", "/", lines.iter().map(|l| l.to_string()).collect());
        m
    }

    #[test]
    fn what_is_other_is_found() {
        let m = memory(&["web-1  Running  0", "web-2  Pending  0", "", "old gone line here"]);
        assert!(m.before("ps", "/tmp").is_none() && m.before("ls", "/").is_none());
        let mut b = m.before("ps", "/").unwrap();
        assert_eq!(b.see("web-1  Running  0"), Look::Same);
        assert_eq!(b.see("web-2  Running  0"), Look::Part(vec![7..14]));
        assert_eq!(b.see(""), Look::Same);
        assert_eq!(b.see("something that was not there"), Look::New);
        assert_eq!(b.summary().unwrap(), "2 other than last time");
        // moved lines are the same lines, and a line that comes twice where there was one is not
        let mut b = memory(&["a", "b"]).before("ps", "/").unwrap();
        assert_eq!([b.see("b"), b.see("a"), b.see("a")], [Look::Same, Look::Same, Look::New]);
        let mut b = memory(&["a", "b"]).before("ps", "/").unwrap();
        b.see("a");
        assert_eq!(b.summary().unwrap(), "1 line less than last time");
    }

    #[test]
    fn if_all_is_other_nothing_is_lit() {
        let old: Vec<String> = (0..50).map(|i| format!("x{i}")).collect();
        let mut b = memory(&old.iter().map(String::as_str).collect::<Vec<_>>()).before("ps", "/").unwrap();
        let looks: Vec<Look> = (0..50).map(|i| b.see(&format!("y{i}"))).collect();
        assert_eq!(looks.iter().filter(|l| **l == Look::New).count(), ENOUGH);
        assert_eq!(b.summary(), None);
        let mut m = Memory::default();
        (0..60).for_each(|i| m.keep(&i.to_string(), "/", vec!["x".into()]));
        assert_eq!(m.kept.len(), COMMANDS);
    }

    #[test]
    fn only_the_background_is_put() {
        let l = Line::from(vec![Span::styled("web-2  Pen", Style::default().fg(Color::Red)), Span::raw("ding")]);
        let out = light(l, &Look::Part(vec![7..14]));
        let text: String = out.spans.iter().map(|s| s.content.as_ref()).collect();
        assert_eq!(text, "web-2  Pending");
        assert_eq!(out.spans.len(), 3);
        assert_eq!(out.spans[1].style.fg, Some(Color::Red));
        assert_ne!(out.spans[1].style, Style::default().fg(Color::Red));
        assert_eq!(out.spans[0].style, Style::default().fg(Color::Red));
    }
}

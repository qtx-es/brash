//! Searching the output brash remembers: which lines have what is typed.

use ratatui::buffer::Buffer;
use ratatui::style::{Color, Modifier};
use ratatui::text::Line;

#[derive(Default)]
pub struct Find {
    pub query: String,
    /// the lines of the history that have it, the oldest first
    pub hits: Vec<usize>,
    /// which of them is being looked at
    pub current: usize,
    /// the command each of the `hits` belongs to
    owners: Vec<Option<usize>>,
}

/// Lower case matches both cases; a capital in what is looked for asks for the case as it is.
fn folded(c: char, exact: bool) -> char {
    if exact {
        c
    } else {
        c.to_lowercase().next().unwrap_or(c)
    }
}

/// Where `query` is in `text`, every time: (where it begins, how long it is), counted in characters.
/// `re:` before it makes it a regular expression (a capital in it asks for the case as it is).
fn places(text: &[char], query: &str) -> Vec<(usize, usize)> {
    if let Some(pattern) = query.strip_prefix("re:") {
        let flags = if pattern.chars().any(char::is_uppercase) { "" } else { "(?i)" };
        let Ok(re) = regex::Regex::new(&format!("{flags}{pattern}")) else { return Vec::new() };
        if pattern.is_empty() {
            return Vec::new();
        }
        let string: String = text.iter().collect();
        // byte offsets to character positions
        let at: std::collections::HashMap<usize, usize> = string.char_indices().enumerate().map(|(n, (b, _))| (b, n)).chain(std::iter::once((string.len(), text.len()))).collect();
        return re.find_iter(&string).filter(|m| !m.is_empty()).filter_map(|m| Some((*at.get(&m.start())?, m.as_str().chars().count()))).collect();
    }
    let exact = query.chars().any(char::is_uppercase);
    let q: Vec<char> = query.chars().map(|c| folded(c, exact)).collect();
    let n = q.len();
    if n == 0 || text.len() < n {
        return Vec::new();
    }
    (0..=text.len() - n).filter(|&i| (0..n).all(|k| folded(text[i + k], exact) == q[k])).map(|i| (i, n)).collect()
}

/// The lines that have `query` (as `Find` reads it), command by command, the newest last:
/// `$ command` and then its matching lines. At most `MAX` lines are said.
pub fn only_matching(query: &str, commands: &[(String, String)]) -> Vec<String> {
    const MAX: usize = 400;
    let mut out = Vec::new();
    let (mut found, mut hidden) = (0, 0);
    for (command, output) in commands {
        let hits: Vec<&str> = output.lines().filter(|l| !places(&l.chars().collect::<Vec<_>>(), query).is_empty()).collect();
        if hits.is_empty() {
            continue;
        }
        found += hits.len();
        if out.len() >= MAX {
            hidden += hits.len();
            continue;
        }
        out.push(format!("$ {command}"));
        out.extend(hits.into_iter().map(|l| format!("  {l}")));
    }
    if out.is_empty() {
        return vec![format!("nothing has \"{query}\" in the output that is remembered")];
    }
    if hidden > 0 {
        out.push(format!("… and {hidden} more lines in later commands ({found} in all)"));
    }
    out
}

impl Find {
    /// Look again, from the newest match.
    pub fn search(&mut self, history: &[Line<'static>]) {
        self.hits = history
            .iter()
            .enumerate()
            .filter(|(_, l)| {
                let text: Vec<char> = l.spans.iter().flat_map(|s| s.content.chars()).collect();
                !places(&text, &self.query).is_empty()
            })
            .map(|(i, _)| i)
            .collect();
        self.current = self.hits.len().saturating_sub(1);
    }

    /// Say which command each match is in (`base`: the position of `history[0]`).
    pub fn index(&mut self, blocks: &crate::blocks::Blocks) {
        let base = blocks.base;
        self.owners = self
            .hits
            .iter()
            .map(|&h| {
                let at = base + h;
                (0..blocks.len()).find(|&i| blocks.get(i).is_some_and(|b| b.start <= at && at < b.end))
            })
            .collect();
    }

    /// In how many commands there are matches.
    pub fn commands(&self) -> usize {
        let mut seen: Vec<Option<usize>> = self.owners.clone();
        seen.sort();
        seen.dedup();
        seen.len()
    }

    /// To the first match of the command before (`older`) or after the one being looked at, going round.
    pub fn step_command(&mut self, older: bool) {
        let n = self.hits.len();
        if n == 0 || self.owners.len() != n {
            return self.step(older);
        }
        let here = self.owners[self.current];
        let mut at = self.current;
        for _ in 0..n {
            at = (at + if older { n - 1 } else { 1 }) % n;
            if self.owners[at] != here {
                let owner = self.owners[at];
                self.current = self.owners.iter().position(|o| *o == owner).unwrap_or(at);
                return;
            }
        }
    }

    /// To the match before (`older`) or after, going round.
    pub fn step(&mut self, older: bool) {
        let n = self.hits.len();
        if n > 0 {
            self.current = (self.current + if older { n - 1 } else { 1 }) % n;
        }
    }

    pub fn line(&self) -> Option<usize> {
        self.hits.get(self.current).copied()
    }

    /// Mark what is looked for in row `y` of `buf`; with `color` behind it, if it is a row of the
    /// match being looked at. (A match cut in two by the end of a row is not marked.)
    pub fn mark(&self, buf: &mut Buffer, y: u16, color: Option<Color>) {
        // the characters of the row, and the column where each is
        let mut text = Vec::new();
        let mut columns = Vec::new();
        let mut skip = 0;
        for x in 0..buf.area.width {
            if skip > 0 {
                skip -= 1;
                continue;
            }
            let symbol = buf[(x, y)].symbol();
            skip = ratatui::text::Span::raw(symbol).width().saturating_sub(1);
            if let Some(c) = symbol.chars().next() {
                text.push(c);
                columns.push(x);
            }
        }
        for (at, n) in places(&text, &self.query) {
            for &x in &columns[at..(at + n).min(columns.len())] {
                let cell = &mut buf[(x, y)];
                cell.modifier.insert(Modifier::REVERSED);
                if let Some(color) = color {
                    cell.set_fg(color);
                    cell.modifier.insert(Modifier::BOLD);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(of: &[&str]) -> Vec<Line<'static>> {
        of.iter().map(|s| Line::from(s.to_string())).collect()
    }

    #[test]
    fn the_newest_match_comes_first_and_it_goes_round() {
        let h = lines(&["Error: one", "fine", "another error", "the end"]);
        let mut f = Find { query: "error".into(), ..Find::default() };
        f.search(&h);
        assert_eq!((f.hits.clone(), f.line()), (vec![0, 2], Some(2)));
        f.step(true);
        assert_eq!(f.line(), Some(0));
        f.step(true);
        assert_eq!(f.line(), Some(2));
        // a capital asks for a capital
        f.query = "Error".into();
        f.search(&h);
        assert_eq!(f.hits, [0]);
        f.query = String::new();
        f.search(&h);
        assert_eq!((f.hits.len(), f.line()), (0, None));
    }

    #[test]
    fn it_goes_from_command_to_command() {
        let mut f = Find { hits: vec![1, 2, 5, 8, 9], current: 4, owners: vec![Some(0), Some(0), Some(1), Some(2), Some(2)], ..Find::default() };
        assert_eq!(f.commands(), 3);
        // from the newest command to the one before: its first match
        f.step_command(true);
        assert_eq!(f.current, 2);
        f.step_command(true);
        assert_eq!(f.current, 0);
        // round, to the newest
        f.step_command(true);
        assert_eq!(f.current, 3);
        f.step_command(false);
        assert_eq!(f.current, 0);
    }

    #[test]
    fn the_places_in_a_line() {
        let t: Vec<char> = "abABab".chars().collect();
        assert_eq!(places(&t, "ab"), [(0, 2), (2, 2), (4, 2)]);
        assert_eq!(places(&t, "AB"), [(2, 2)]);
        assert_eq!(places(&t, "abababab"), Vec::<(usize, usize)>::new());
        // a regular expression: how long each match is is its own
        let line: Vec<char> = "error 42 and Error 7".chars().collect();
        assert_eq!(places(&line, "re:error \\d+"), [(0, 8), (13, 7)]);
        assert_eq!(places(&line, "re:Error \\d+"), [(13, 7)]);
        assert!(places(&line, "re:(").is_empty() && places(&line, "re:").is_empty());
    }
}

#[cfg(test)]
mod only_tests {
    use super::*;

    #[test]
    fn only_the_lines_that_match_by_command() {
        let c = |a: &str, b: &str| (a.to_string(), b.to_string());
        let out = only_matching("error", &[c("make", "ok\nan ERROR here\nfine"), c("ls", "a\nb"), c("make", "Error: again")]);
        assert_eq!(out, vec!["$ make", "  an ERROR here", "$ make", "  Error: again"]);
        // a capital asks for the case as it is
        assert_eq!(only_matching("Error", &[c("make", "an ERROR here\nError: x")]), vec!["$ make", "  Error: x"]);
        assert!(only_matching("zzz", &[c("ls", "a")])[0].contains("nothing has"));
    }
}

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
}

/// Lower case matches both cases; a capital in what is looked for asks for the case as it is.
fn folded(c: char, exact: bool) -> char {
    if exact {
        c
    } else {
        c.to_lowercase().next().unwrap_or(c)
    }
}

/// Where `query` begins in `text` (counted in characters), every time.
fn places(text: &[char], query: &str) -> Vec<usize> {
    let exact = query.chars().any(char::is_uppercase);
    let q: Vec<char> = query.chars().map(|c| folded(c, exact)).collect();
    let n = q.len();
    if n == 0 || text.len() < n {
        return Vec::new();
    }
    (0..=text.len() - n).filter(|&i| (0..n).all(|k| folded(text[i + k], exact) == q[k])).collect()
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
        let n = self.query.chars().count();
        for at in places(&text, &self.query) {
            for &x in &columns[at..at + n] {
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
    fn the_places_in_a_line() {
        let t: Vec<char> = "abABab".chars().collect();
        assert_eq!(places(&t, "ab"), [0, 2, 4]);
        assert_eq!(places(&t, "AB"), [2]);
        assert_eq!(places(&t, "abababab"), Vec::<usize>::new());
    }
}

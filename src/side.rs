//! Two outputs side by side, what differs marked (`v` on two blocks, `brash-side`), in a screen of
//! its own.

use std::io;

use crossterm::event::{self, Event, KeyCode, KeyModifiers};
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::diff::Change;

/// A row: what is at each side, and whether it is the same.
#[derive(Debug, PartialEq)]
struct Row {
    left: Option<String>,
    right: Option<String>,
    same: bool,
}

/// The lines of both in rows: what they share at the same height, and what is only in one next to
/// what took its place.
fn rows(left: &str, right: &str) -> Vec<Row> {
    let (a, b): (Vec<&str>, Vec<&str>) = (left.lines().collect(), right.lines().collect());
    let mut out = Vec::new();
    let (mut gone, mut new): (Vec<&str>, Vec<&str>) = (Vec::new(), Vec::new());
    let flush = |out: &mut Vec<Row>, gone: &mut Vec<&str>, new: &mut Vec<&str>| {
        for i in 0..gone.len().max(new.len()) {
            out.push(Row { left: gone.get(i).map(|s| s.to_string()), right: new.get(i).map(|s| s.to_string()), same: false });
        }
        gone.clear();
        new.clear();
    };
    for (change, line) in crate::diff::changes(&a, &b) {
        match change {
            Change::Gone => gone.push(line),
            Change::New => new.push(line),
            Change::Same => {
                flush(&mut out, &mut gone, &mut new);
                out.push(Row { left: Some(line.to_string()), right: Some(line.to_string()), same: true });
            }
        }
    }
    flush(&mut out, &mut gone, &mut new);
    out
}

pub struct View {
    titles: [String; 2],
    rows: Vec<Row>,
    top: usize,
    /// how many columns the lines are moved to the left
    shift: usize,
}

/// `text` from column `shift`, in exactly `width` columns.
fn cut(text: &str, shift: usize, width: usize) -> String {
    let mut out = String::new();
    for c in text.chars().map(|c| if c == '\t' { ' ' } else { c }).filter(|c| !c.is_control()).skip(shift) {
        out.push(c);
        if Span::raw(out.as_str()).width() > width {
            out.pop();
            break;
        }
    }
    let fill = width.saturating_sub(Span::raw(out.as_str()).width());
    out + &" ".repeat(fill)
}

impl View {
    pub fn new(left: (String, &str), right: (String, &str)) -> View {
        View { rows: rows(left.1, right.1), titles: [left.0, right.0], top: 0, shift: 0 }
    }

    /// The row where the next (or the one before) stretch of differences begins.
    fn difference(&self, back: bool) -> Option<usize> {
        let begins = |i: &usize| !self.rows[*i].same && (*i == 0 || self.rows[*i - 1].same);
        if back {
            (0..self.top.min(self.rows.len())).rev().find(begins)
        } else {
            (self.top + 1..self.rows.len()).find(begins)
        }
    }

    /// A key. False: it is over.
    fn key(&mut self, code: KeyCode, ctrl: bool, page: usize) -> bool {
        let last = self.rows.len().saturating_sub(1);
        match code {
            KeyCode::Char('c' | 'g') if ctrl => return false,
            KeyCode::Esc | KeyCode::Char('q') => return false,
            KeyCode::Up | KeyCode::Char('k') => self.top = self.top.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => self.top = (self.top + 1).min(last),
            KeyCode::PageUp => self.top = self.top.saturating_sub(page),
            KeyCode::PageDown | KeyCode::Char(' ') => self.top = (self.top + page).min(last),
            KeyCode::Home => self.top = 0,
            KeyCode::End => self.top = self.rows.len().saturating_sub(page),
            KeyCode::Left | KeyCode::Char('h') => self.shift = self.shift.saturating_sub(8),
            KeyCode::Right | KeyCode::Char('l') => self.shift += 8,
            KeyCode::Char(c @ ('n' | 'p')) => self.top = self.difference(c == 'p').unwrap_or(self.top),
            _ => {}
        }
        true
    }

    fn lines(&self, width: u16, height: u16) -> Vec<Line<'static>> {
        let half = (width.saturating_sub(3) / 2) as usize;
        let theme = crate::theme::colors();
        let between = Span::styled(" │ ", Style::default().fg(theme.border));
        let title = Style::default().fg(theme.accent).add_modifier(Modifier::BOLD | Modifier::UNDERLINED);
        let mut out = vec![Line::from(vec![Span::styled(cut(&self.titles[0], 0, half), title), between.clone(), Span::styled(cut(&self.titles[1], 0, half), title)])];
        for row in self.rows.iter().skip(self.top).take(height.saturating_sub(1) as usize) {
            let style = |color| if row.same { Style::default() } else { Style::default().fg(color) };
            let side = |text: &Option<String>, color| Span::styled(cut(text.as_deref().unwrap_or(""), self.shift, half), style(color));
            out.push(Line::from(vec![side(&row.left, theme.error), between.clone(), side(&row.right, theme.success)]));
        }
        out
    }

    fn footer(&self) -> String {
        let different = self.rows.iter().filter(|r| !r.same).count();
        let said = match different {
            0 => "the same".to_string(),
            1 => "1 row differs".to_string(),
            n => format!("{n} rows differ"),
        };
        format!("{said} · ↑↓ ←→ move · n p next/previous difference · q leave")
    }

    /// Show it on the alternate screen until it is left.
    pub fn show(mut self) -> io::Result<()> {
        use crossterm::terminal::{EnterAlternateScreen, LeaveAlternateScreen};
        crossterm::execute!(io::stdout(), EnterAlternateScreen)?;
        let result = self.run();
        crossterm::execute!(io::stdout(), LeaveAlternateScreen)?;
        result
    }

    fn run(&mut self) -> io::Result<()> {
        let mut terminal = ratatui::Terminal::new(ratatui::backend::CrosstermBackend::new(io::stdout()))?;
        terminal.clear()?;
        loop {
            let mut page = 1;
            terminal.draw(|f| {
                let area = f.area();
                page = (area.height.saturating_sub(2) as usize).max(1);
                let above = area.height.saturating_sub(1);
                f.render_widget(Paragraph::new(self.lines(area.width, above)), Rect::new(0, 0, area.width, above));
                f.render_widget(Paragraph::new(self.footer().dim()), Rect::new(0, above, area.width, 1));
            })?;
            if let Event::Key(k) = event::read()? {
                if !self.key(k.code, k.modifiers.contains(KeyModifiers::CONTROL), page) {
                    return Ok(());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_changed_is_next_to_what_it_was() {
        let r = rows("a\nb\nc\nd", "a\nB\nc\nd\ne");
        let short: Vec<(&str, &str, bool)> = r.iter().map(|r| (r.left.as_deref().unwrap_or("-"), r.right.as_deref().unwrap_or("-"), r.same)).collect();
        assert_eq!(short, [("a", "a", true), ("b", "B", false), ("c", "c", true), ("d", "d", true), ("-", "e", false)]);
        let mut v = View::new(("one".into(), "a\nb\nc\nd"), ("two".into(), "a\nB\nc\nd\ne"));
        v.key(KeyCode::Char('n'), false, 3);
        assert_eq!(v.top, 1);
        v.key(KeyCode::Char('n'), false, 3);
        assert_eq!(v.top, 4);
        v.key(KeyCode::Char('p'), false, 3);
        assert_eq!(v.top, 1);
        assert_eq!(cut("abcdef", 2, 3), "cde");
        assert_eq!(cut("ab", 0, 4), "ab  ");
    }
}

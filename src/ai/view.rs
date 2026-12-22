//! An answer on a screen of its own: first what is going to be sent, then what is said of it, with the commands to take
//! and room to ask something more.

use std::io;

use crossterm::event::{Event, KeyCode, KeyEventKind, KeyModifiers, MouseEventKind};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Widget};

use super::{bold, keys_line, spinner, Asking, Who};

enum Now {
    /// this is what goes: does it?
    Look,
    Wait(Asking),
    Read,
}

pub struct View {
    title: String,
    who: Who,
    /// the whole question, as it is sent
    question: String,
    /// what of it is shown before: not the instructions
    about: String,
    hidden: usize,
    now: Now,
    /// what was asked after, and each answer
    said: Vec<(String, String)>,
    commands: Vec<String>,
    chosen: usize,
    /// something more, being written
    more: Option<String>,
    top: usize,
    page: usize,
    note: Option<(String, bool)>,
}

/// What is taken from it.
#[derive(Debug, PartialEq)]
pub enum Taken {
    Line(String),
    Copy(String),
}

impl View {
    /// `first`: look at what is sent before it goes.
    pub fn new(title: &str, who: Who, question: String, about: String, hidden: usize, first: bool) -> View {
        let now = if first { Now::Look } else { Now::Wait(Asking::start(&who, question.clone())) };
        View { title: title.into(), who, question, about, hidden, now, said: Vec::new(), commands: Vec::new(), chosen: 0, more: None, top: 0, page: 1, note: None }
    }

    fn send(&mut self) {
        // (each is asked apart: what was said goes with it)
        let mut q = self.question.clone();
        for (asked, answer) in &self.said {
            if !asked.is_empty() {
                q.push_str(&format!("\n\nThe user asks now: {asked}\n"));
            }
            if !answer.is_empty() {
                q.push_str(&format!("\nYou answered:\n{answer}\n"));
            }
        }
        self.now = Now::Wait(Asking::start(&self.who, super::shortened(&q, 120_000)));
    }

    /// True if there is something new.
    fn tick(&mut self) -> bool {
        let Now::Wait(a) = &self.now else { return false };
        let Some(said) = a.poll() else { return false };
        self.now = Now::Read;
        match said {
            Ok(text) => {
                self.commands = super::commands_of(&text);
                self.chosen = 0;
                match self.said.last_mut().filter(|l| l.1.is_empty()) {
                    Some(last) => last.1 = text,
                    None => self.said.push((String::new(), text)),
                }
                self.top = if self.said.len() > 1 { usize::MAX / 2 } else { 0 };
            }
            Err(e) => {
                if self.said.last().is_some_and(|l| l.1.is_empty()) {
                    self.said.pop();
                }
                self.note = Some((e, false));
            }
        }
        true
    }

    fn body(&self, cols: usize) -> Vec<Line<'static>> {
        let th = crate::theme::colors();
        let faint = Style::default().add_modifier(Modifier::DIM);
        let mut out = Vec::new();
        if matches!(self.now, Now::Look) {
            out.push(Line::from(vec![Span::raw("This goes to "), Span::styled(self.who.name.clone(), bold(th.accent)), Span::raw(":")]));
            if self.hidden > 0 {
                out.push(Line::from(Span::styled(format!("{} that looked like a password {} out", self.hidden, if self.hidden == 1 { "is left" } else { "are left" }), Style::default().fg(th.warn))));
            }
            out.push(Line::default());
            for l in self.about.lines() {
                let chars: Vec<char> = l.replace('\t', "    ").chars().collect();
                if chars.is_empty() {
                    out.push(Line::default());
                }
                out.extend(chars.chunks(cols.max(8) - 2).map(|c| Line::from(Span::styled(format!("  {}", c.iter().collect::<String>()), faint))));
            }
            return out;
        }
        for (asked, answer) in &self.said {
            if !asked.is_empty() {
                out.push(Line::default());
                out.push(Line::from(vec![Span::styled("❯ ", bold(th.accent)), Span::styled(asked.clone(), Style::default().add_modifier(Modifier::BOLD))]));
                out.push(Line::default());
            }
            out.extend(crate::peek::markdown_lines(answer, cols));
        }
        out
    }

    fn draw(&mut self, area: Rect, buf: &mut Buffer) {
        let th = crate::theme::colors();
        let faint = Style::default().add_modifier(Modifier::DIM);
        if area.height < 8 || area.width < 24 {
            return Paragraph::new("too small").render(area, buf);
        }
        let row = |y: u16| Rect::new(area.x + 1, y, area.width - 2, 1);
        let room = area.width as usize - 2;
        Paragraph::new(Line::from(Span::styled(crate::peek::cut(&self.title, room.saturating_sub(self.who.name.len() + 2)), bold(th.accent)))).render(row(area.y), buf);
        Paragraph::new(Line::from(Span::styled(self.who.name.clone(), faint)).right_aligned()).render(row(area.y), buf);
        // the commands to take, under the answer
        let list = if matches!(self.now, Now::Read) && self.more.is_none() { self.commands.len().min(6) } else { 0 };
        let floor = area.bottom() - 2 - if list > 0 { list as u16 + 1 } else { 0 };
        for y in [area.y + 1, area.bottom() - 2].into_iter().chain((list > 0).then_some(floor)) {
            Paragraph::new(Line::from(Span::styled("─".repeat(area.width as usize), Style::default().fg(th.border)))).render(Rect::new(area.x, y, area.width, 1), buf);
        }
        let body = Rect::new(area.x + 1, area.y + 2, area.width - 2, floor.saturating_sub(area.y + 2));
        let lines = self.body(body.width as usize);
        self.page = body.height.max(1) as usize;
        self.top = self.top.min(lines.len().saturating_sub(self.page));
        let n = lines.len();
        Paragraph::new(lines.into_iter().skip(self.top).take(self.page).collect::<Vec<_>>()).render(body, buf);
        let first = self.chosen.saturating_sub(list.saturating_sub(1));
        for (k, c) in self.commands.iter().enumerate().skip(first).take(list) {
            let on = k == self.chosen;
            let mark = if on { "▸ " } else { "  " };
            let line = Line::from(vec![Span::styled(mark, bold(th.accent)), Span::styled(crate::peek::cut(c, room - 2), if on { bold(th.success) } else { Style::default() })]);
            Paragraph::new(line).render(row(floor + 1 + (k - first) as u16), buf);
        }
        let foot = area.bottom() - 1;
        let whole = Rect::new(area.x, foot, area.width, 1);
        if let Some(t) = &self.more {
            let shown: String = t.chars().skip(t.chars().count().saturating_sub(room.saturating_sub(4))).collect();
            return Paragraph::new(Line::from(vec![Span::styled(" ❯ ", bold(th.accent)), Span::raw(shown), Span::styled(" ", Style::default().fg(th.accent).add_modifier(Modifier::REVERSED))])).render(whole, buf);
        }
        if let Some((t, good)) = &self.note {
            let c = if *good { th.success } else { th.error };
            return Paragraph::new(Line::from(Span::styled(crate::peek::cut(t, room), Style::default().fg(c)))).render(row(foot), buf);
        }
        let keys: Vec<(&str, &str)> = match &self.now {
            Now::Look => vec![("⏎", "send it"), ("↑↓", "see all of it"), ("esc", "leave it")],
            Now::Wait(a) => {
                let line = Line::from(vec![Span::styled(format!(" {} ", spinner(a.since)), bold(th.warn)), Span::styled(a.waiting(), faint)]);
                return Paragraph::new(line).render(whole, buf);
            }
            Now::Read if self.said.is_empty() => vec![("⏎", "ask again"), ("q", "leave")],
            Now::Read => {
                let mut k = Vec::new();
                if !self.commands.is_empty() {
                    k.push(("⏎", "put it on the line"));
                    if self.commands.len() > 1 {
                        k.push(("⇥", "another"));
                    }
                }
                k.extend([("a", "ask more"), ("y", "copy"), ("q", "leave")]);
                k
            }
        };
        Paragraph::new(keys_line(&keys, area.width as usize)).render(whole, buf);
        if n > self.page {
            let of = format!("{}%", (self.top + self.page).min(n) * 100 / n);
            Paragraph::new(Line::from(Span::styled(of, faint)).right_aligned()).render(row(foot), buf);
        }
    }

    /// `Some`: leave, with what was taken.
    fn key(&mut self, code: KeyCode, mods: KeyModifiers) -> Option<Option<Taken>> {
        let ctrl = mods.contains(KeyModifiers::CONTROL);
        self.note = None;
        if let Some(t) = self.more.as_mut() {
            match code {
                KeyCode::Esc => self.more = None,
                KeyCode::Char('c' | 'g') if ctrl => self.more = None,
                KeyCode::Char('u') if ctrl => t.clear(),
                KeyCode::Char(c) if !ctrl => t.push(c),
                KeyCode::Backspace => {
                    t.pop();
                }
                KeyCode::Enter => {
                    let asked = self.more.take().unwrap_or_default().trim().to_string();
                    if !asked.is_empty() {
                        self.said.push((asked, String::new()));
                        self.send();
                        self.top = usize::MAX / 2;
                    }
                }
                _ => {}
            }
            return None;
        }
        match code {
            KeyCode::Esc | KeyCode::Char('q') => return Some(None),
            KeyCode::Char('c' | 'd') if ctrl => return Some(None),
            KeyCode::Enter => match self.now {
                Now::Look => self.send(),
                Now::Read if self.said.is_empty() => self.send(),
                Now::Read => return self.commands.get(self.chosen).cloned().map(|c| Some(Taken::Line(c))),
                Now::Wait(_) => {}
            },
            KeyCode::Tab if !self.commands.is_empty() => self.chosen = (self.chosen + 1) % self.commands.len(),
            KeyCode::BackTab if !self.commands.is_empty() => self.chosen = (self.chosen + self.commands.len() - 1) % self.commands.len(),
            KeyCode::Char('a') if matches!(self.now, Now::Read) && !self.said.is_empty() => self.more = Some(String::new()),
            KeyCode::Char('y') if matches!(self.now, Now::Read) && !self.said.is_empty() => {
                let text = self.commands.get(self.chosen).cloned().or(self.said.last().map(|l| l.1.clone())).unwrap_or_default();
                return Some(Some(Taken::Copy(text)));
            }
            KeyCode::Down | KeyCode::Char('j') => self.top += 1,
            KeyCode::Up | KeyCode::Char('k') => self.top = self.top.saturating_sub(1),
            KeyCode::PageDown | KeyCode::Char(' ') => self.top += self.page.saturating_sub(1).max(1),
            KeyCode::PageUp => self.top = self.top.saturating_sub(self.page.saturating_sub(1).max(1)),
            KeyCode::Home | KeyCode::Char('g') => self.top = 0,
            KeyCode::End | KeyCode::Char('G') => self.top = usize::MAX / 2,
            _ => {}
        }
        None
    }

    pub fn show(mut self) -> io::Result<Option<Taken>> {
        use crossterm::terminal::{EnterAlternateScreen, LeaveAlternateScreen};
        crossterm::execute!(io::stdout(), EnterAlternateScreen)?;
        let result = self.run();
        crossterm::execute!(io::stdout(), LeaveAlternateScreen)?;
        result
    }

    fn run(&mut self) -> io::Result<Option<Taken>> {
        let mut terminal = ratatui::Terminal::new(ratatui::backend::CrosstermBackend::new(io::stdout()))?;
        terminal.clear()?;
        let mut dirty = true;
        loop {
            let waits = matches!(self.now, Now::Wait(_));
            dirty |= self.tick();
            if dirty || waits {
                terminal.draw(|f| self.draw(f.area(), f.buffer_mut()))?;
                dirty = false;
            }
            if !crate::wake::poll_event(if waits { 90 } else { 1000 })? {
                continue;
            }
            dirty = true;
            match crossterm::event::read()? {
                Event::Key(k) if k.kind != KeyEventKind::Release => {
                    if let Some(taken) = self.key(k.code, k.modifiers) {
                        return Ok(taken);
                    }
                }
                Event::Paste(t) => {
                    if let Some(m) = self.more.as_mut() {
                        m.extend(t.chars().filter(|c| !c.is_control()));
                    }
                }
                Event::Mouse(m) if m.kind == MouseEventKind::ScrollDown => self.top += 3,
                Event::Mouse(m) if m.kind == MouseEventKind::ScrollUp => self.top = self.top.saturating_sub(3),
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(o: &str, first: bool) -> View {
        let x = crate::extras::Extras { ai: o.into(), ..Default::default() };
        View::new("why", super::super::who(&x).unwrap(), "the question".into(), "ls /nowhere".into(), 1, first)
    }

    fn wait(v: &mut View) {
        let since = std::time::Instant::now();
        while !v.tick() {
            assert!(since.elapsed().as_secs() < 10);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    fn text(v: &mut View) -> String {
        let area = Rect::new(0, 0, 70, 20);
        let mut buf = Buffer::empty(area);
        v.draw(area, &mut buf);
        (0..20).map(|y| (0..70).map(|x| buf[(x, y)].symbol()).collect::<String>() + "\n").collect()
    }

    #[test]
    fn it_is_looked_at_sent_and_a_command_is_taken() {
        let press = |v: &mut View, c| v.key(c, KeyModifiers::NONE);
        let mut v = view("cat >/dev/null; printf 'It is **not** there.\\n```sh\\nls /\\nls /tmp\\n```\\n'", true);
        let t = text(&mut v);
        assert!(t.contains("This goes to cat") && t.contains("ls /nowhere") && t.contains("1 that looked like a password"), "{t}");
        assert_eq!(press(&mut v, KeyCode::Enter), None);
        wait(&mut v);
        let t = text(&mut v);
        assert!(t.contains("It is not there.") && t.contains("▸ ls /") && !t.contains("This goes"), "{t}");
        press(&mut v, KeyCode::Tab);
        assert_eq!(press(&mut v, KeyCode::Enter), Some(Some(Taken::Line("ls /tmp".into()))));
        // something more is asked with what was said before
        let mut v = view("cat", false);
        wait(&mut v);
        for c in [KeyCode::Char('a'), KeyCode::Char('q'), KeyCode::Char('?'), KeyCode::Enter] {
            assert_eq!(press(&mut v, c), None);
        }
        wait(&mut v);
        let last = &v.said.last().unwrap().1;
        assert!(last.contains("You answered:") && last.contains("The user asks now: q?"), "{last}");
        // one that fails can be asked again
        let mut v = view("exit 1", false);
        wait(&mut v);
        assert!(text(&mut v).contains("it failed"));
        press(&mut v, KeyCode::Char('x'));
        assert!(text(&mut v).contains("ask again"));
    }
}

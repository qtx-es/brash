//! `brash-tour`: a menu of what brash does, and on a screen of its own a short tour of each thing.
//! Each page plays a small demonstration, and `Enter` takes its example to your line. Nothing is
//! run by the tour.

use std::cell::Cell;
use std::io;
use std::time::{Duration, Instant};

use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Paragraph, Widget, Wrap};

use crate::tour_pages::TOPICS;

/// One moment of a demonstration.
#[derive(Clone, Copy)]
pub enum Step {
    /// typed at the prompt, letter by letter
    Type(&'static str),
    /// a key of its own is pressed
    Key(&'static str),
    /// what was typed runs: it goes up with the output
    Run,
    /// a line of output; its first character says the color: `+` good, `!` bad, `~` faint,
    /// `*` chosen, anything else (a space) plain
    Out(&'static str),
    Pause(u64),
}
use Step::*;

#[derive(Clone, Copy)]
pub struct Page {
    pub title: &'static str,
    /// what it is, in a few words
    pub text: &'static str,
    /// the key or command, and what it does
    pub keys: &'static [(&'static str, &'static str)],
    pub demo: &'static [Step],
    /// what `Enter` puts on the line
    pub example: &'static str,
}

/// A thing brash does, with a few pages about it.
pub struct Topic {
    pub name: &'static str,
    /// the heading of the menu it is under
    pub group: &'static str,
    /// what it is, for the menu
    pub about: &'static str,
    pub pages: &'static [Page],
}

/// Between letters, and what a key, a run and a line of output take, in milliseconds.
const LETTER: u64 = 35;
const KEY: u64 = 450;
const RUN: u64 = 300;
const OUT: u64 = 110;

/// The demonstration at some moment.
#[derive(Default, PartialEq, Debug)]
struct Shown {
    /// what has gone up, with its color character
    above: Vec<(char, String)>,
    typed: String,
    key: Option<&'static str>,
    done: bool,
}

fn at(demo: &[Step], mut ms: u64) -> Shown {
    let mut s = Shown::default();
    for step in demo {
        let takes = match step {
            Type(t) => t.chars().count() as u64 * LETTER,
            Key(_) => KEY,
            Run => RUN,
            Out(_) => OUT,
            Pause(p) => *p,
        };
        match step {
            Type(t) => {
                s.key = None;
                // (a new line is the same command going on; anything else starts one)
                if !t.starts_with('\n') && !s.typed.ends_with(' ') {
                    s.typed.clear();
                }
                s.typed.extend(t.chars().take((ms / LETTER) as usize));
            }
            Key(k) => s.key = Some(k),
            Run => {
                for (i, line) in std::mem::take(&mut s.typed).split('\n').enumerate() {
                    s.above.push((if i == 0 { '$' } else { '>' }, line.to_string()));
                }
                s.key = None;
            }
            Out(line) => {
                let mut c = line.chars();
                let color = c.next().unwrap_or(' ');
                s.above.push((color, c.as_str().to_string()));
            }
            Pause(_) => {}
        }
        if ms < takes {
            return s;
        }
        ms -= takes;
    }
    s.done = true;
    s
}

struct Colors {
    accent: Color,
    good: Color,
    bad: Color,
    border: Color,
}

fn demo_lines(shown: &Shown, c: &Colors, height: usize) -> Vec<Line<'static>> {
    let prompt = Style::default().fg(c.accent).add_modifier(Modifier::BOLD);
    let command = Style::default().add_modifier(Modifier::BOLD);
    let faint = Style::default().add_modifier(Modifier::DIM);
    let mut lines: Vec<Line<'static>> = shown
        .above
        .iter()
        .map(|(color, text)| {
            let text = text.clone();
            match color {
                '$' => Line::from(vec![Span::styled("❯ ", prompt), Span::styled(text, command)]),
                '>' => Line::from(vec![Span::styled("> ", faint), Span::styled(text, command)]),
                '+' => Line::from(Span::styled(text, Style::default().fg(c.good))),
                '!' => Line::from(Span::styled(text, Style::default().fg(c.bad))),
                '~' => Line::from(Span::styled(text, faint)),
                '*' => Line::from(Span::styled(text, Style::default().fg(c.accent).add_modifier(Modifier::REVERSED))),
                _ => Line::from(text),
            }
        })
        .collect();
    // the line being written, with its cursor and the key just pressed
    let typed: Vec<&str> = shown.typed.split('\n').collect();
    for (i, text) in typed.iter().enumerate() {
        let mut spans = vec![Span::styled(if i == 0 { "❯ " } else { "> " }, if i == 0 { prompt } else { faint }), Span::styled(text.to_string(), command)];
        if i + 1 == typed.len() {
            spans.push(Span::styled(" ", Style::default().add_modifier(Modifier::REVERSED)));
            if let Some(k) = shown.key {
                spans.push(Span::raw("   "));
                spans.push(Span::styled(format!(" {k} "), Style::default().fg(c.accent).add_modifier(Modifier::REVERSED | Modifier::BOLD)));
            }
        }
        lines.push(Line::from(spans));
    }
    let extra = lines.len().saturating_sub(height);
    lines.split_off(extra)
}


enum Row {
    Group(&'static str),
    Topic(usize),
}

pub struct Tour {
    /// the topic being toured; none while the menu shows
    topic: Option<usize>,
    page: usize,
    /// the topic the menu has chosen
    sel: usize,
    /// what the menu is narrowed to, and whether it is being written
    filter: String,
    typing: bool,
    /// where the list starts, so that it moves only when the choice leaves it
    scroll: Cell<usize>,
    /// when the demonstration on show began
    since: Instant,
    logo: Vec<Line<'static>>,
}

/// What a key asks for: `Some` ends the tour, with what goes on the line.
type Done = Option<Option<&'static str>>;

/// What a page or a topic takes to fade in, and the logo to be swept, in milliseconds.
const FADE_MS: u64 = 240;
const SWEEP_MS: u64 = 900;

/// Everything in `rect` goes faint (it is about to come into its colors).
fn dim_area(buf: &mut Buffer, rect: Rect) {
    let rect = rect.intersection(buf.area);
    for y in rect.top()..rect.bottom() {
        for x in rect.left()..rect.right() {
            buf[(x, y)].modifier.insert(Modifier::DIM);
        }
    }
}

/// The logo is lit from the left: what the light has not reached is faint, and it shines at the front.
fn sweep(buf: &mut Buffer, rect: Rect, elapsed: u64, accent: Color) {
    let rect = rect.intersection(buf.area);
    let reach = (elapsed.min(SWEEP_MS) * (u64::from(rect.width) + 8) / SWEEP_MS) as i64 - 4;
    for y in rect.top()..rect.bottom() {
        for x in rect.left()..rect.right() {
            let col = i64::from(x - rect.left());
            let cell = &mut buf[(x, y)];
            if cell.symbol().trim().is_empty() {
                continue;
            }
            if (col - reach).abs() <= 2 {
                cell.set_fg(accent);
                cell.modifier.insert(Modifier::BOLD);
            } else if col > reach {
                cell.modifier.insert(Modifier::DIM);
            }
        }
    }
}

const PANE_FROM: u16 = 76;
const LIST_WIDE: u16 = 32;

fn has(hay: &str, words: &str) -> bool {
    let hay = hay.to_lowercase();
    words.to_lowercase().split_whitespace().all(|w| hay.contains(w))
}

/// The topic is about those words.
fn matches(topic: &Topic, words: &str) -> bool {
    has(&format!("{} {} {}", topic.name, topic.about, topic.group), words)
}

/// The page of a topic that has those words, in what it says or in its keys.
fn page_with(topic: &Topic, words: &str) -> Option<usize> {
    topic.pages.iter().position(|p| {
        let keys: String = p.keys.iter().map(|(k, what)| format!("{k} {what} ")).collect();
        has(&format!("{} {} {keys}", p.title, p.text), words)
    })
}

impl Tour {
    /// `ask` is what `brash-tour` was given: a topic opens at once if it is the only one that
    /// fits, otherwise the menu shows those that do.
    pub fn new(logo: Vec<Line<'static>>, ask: &str) -> Tour {
        let mut tour = Tour { topic: None, page: 0, sel: 0, filter: String::new(), typing: false, scroll: Cell::new(0), since: Instant::now(), logo };
        let ask = ask.trim();
        if !ask.is_empty() {
            let exact = TOPICS.iter().position(|t| t.name.eq_ignore_ascii_case(ask));
            let about: Vec<usize> = (0..TOPICS.len()).filter(|&i| matches(&TOPICS[i], ask)).collect();
            if let Some(i) = exact {
                tour.open(i);
                return tour;
            }
            tour.filter = ask.to_string();
            match (about.as_slice(), tour.visible().as_slice()) {
                (&[i], _) | ([], &[i]) => tour.open(i),
                _ => tour.fit(),
            }
        }
        tour
    }

    /// The topics the menu shows now: first those about what is looked for, then those that say it somewhere.
    fn visible(&self) -> Vec<usize> {
        let (mut about, rest): (Vec<usize>, Vec<usize>) = (0..TOPICS.len()).partition(|&i| matches(&TOPICS[i], &self.filter));
        about.extend(rest.into_iter().filter(|&i| page_with(&TOPICS[i], &self.filter).is_some()));
        about
    }

    /// The page a topic opens at: the one that has what is looked for.
    fn first_page(&self, topic: usize) -> usize {
        page_with(&TOPICS[topic], &self.filter).unwrap_or(0)
    }

    fn rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        let mut last = "";
        for i in self.visible() {
            let group = if matches(&TOPICS[i], &self.filter) { TOPICS[i].group } else { "Also in" };
            if group != last {
                last = group;
                rows.push(Row::Group(last));
            }
            rows.push(Row::Topic(i));
        }
        rows
    }

    /// The choice is one of those shown: once what is looked for has changed, the one with that name, or the first.
    fn fit(&mut self) {
        let shown = self.visible();
        if !shown.contains(&self.sel) || !self.filter.is_empty() {
            let first = shown.iter().copied().find(|&i| has(TOPICS[i].name, &self.filter)).or(shown.first().copied()).unwrap_or(0);
            if first != self.sel {
                (self.sel, self.since) = (first, Instant::now());
            }
        }
    }

    fn step(&mut self, by: isize) {
        let shown = self.visible();
        if let Some(at) = shown.iter().position(|&i| i == self.sel) {
            let to = (at as isize + by).clamp(0, shown.len() as isize - 1) as usize;
            if shown[to] != self.sel {
                (self.sel, self.since) = (shown[to], Instant::now());
            }
        }
    }

    fn open(&mut self, topic: usize) {
        (self.topic, self.page, self.sel, self.since) = (Some(topic), self.first_page(topic), topic, Instant::now());
    }

    fn menu(&mut self) {
        (self.topic, self.since) = (None, Instant::now());
    }

    fn go(&mut self, page: usize) {
        if page != self.page {
            (self.page, self.since) = (page, Instant::now());
        }
    }

    /// The demonstration that plays now.
    fn demo(&self) -> &'static [Step] {
        match self.topic {
            Some(t) => TOPICS[t].pages[self.page].demo,
            None if self.visible().contains(&self.sel) => TOPICS[self.sel].pages[self.first_page(self.sel)].demo,
            None => &[],
        }
    }

    fn key(&mut self, k: KeyEvent) -> Done {
        if k.modifiers.contains(KeyModifiers::CONTROL) && matches!(k.code, KeyCode::Char('c' | 'g' | 'd')) {
            return Some(None);
        }
        match self.topic {
            None => self.menu_key(k),
            Some(t) => self.page_key(t, k),
        }
    }

    fn menu_key(&mut self, k: KeyEvent) -> Done {
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        if self.typing {
            match k.code {
                KeyCode::Esc => {
                    self.filter.clear();
                    self.typing = false;
                }
                KeyCode::Enter => {
                    self.typing = false;
                    if self.visible().contains(&self.sel) {
                        self.open(self.sel);
                    }
                }
                KeyCode::Backspace => {
                    self.filter.pop();
                    self.typing = !self.filter.is_empty();
                }
                KeyCode::Down | KeyCode::Up => {
                    self.step(if k.code == KeyCode::Down { 1 } else { -1 });
                    return None;
                }
                KeyCode::Char(c) if !ctrl => self.filter.push(c),
                _ => {}
            }
            self.fit();
            return None;
        }
        match k.code {
            KeyCode::Esc if !self.filter.is_empty() => {
                self.filter.clear();
                self.fit();
            }
            KeyCode::Esc | KeyCode::Char('q') => return Some(None),
            KeyCode::Down | KeyCode::Char('j' | 'n') | KeyCode::Tab => self.step(1),
            KeyCode::Up | KeyCode::Char('k' | 'p') | KeyCode::BackTab => self.step(-1),
            KeyCode::PageDown => self.step(8),
            KeyCode::PageUp => self.step(-8),
            KeyCode::Home => self.step(-(TOPICS.len() as isize)),
            KeyCode::End => self.step(TOPICS.len() as isize),
            KeyCode::Char('/') => self.typing = true,
            KeyCode::Enter | KeyCode::Right | KeyCode::Char('l' | ' ') if self.visible().contains(&self.sel) => self.open(self.sel),
            // the introduction, from anywhere
            KeyCode::Char('i') => {
                self.filter.clear();
                self.open(0);
            }
            _ => {}
        }
        None
    }

    fn page_key(&mut self, t: usize, k: KeyEvent) -> Done {
        let pages = TOPICS[t].pages;
        match k.code {
            KeyCode::Char('q') => return Some(None),
            KeyCode::Esc | KeyCode::Char('m') => self.menu(),
            KeyCode::Right | KeyCode::Down | KeyCode::PageDown | KeyCode::Char(' ' | 'l' | 'j' | 'n') | KeyCode::Tab => {
                if self.page + 1 == pages.len() {
                    self.menu();
                } else {
                    self.go(self.page + 1);
                }
            }
            KeyCode::Left | KeyCode::Up | KeyCode::PageUp | KeyCode::Backspace | KeyCode::BackTab | KeyCode::Char('h' | 'k' | 'p') => {
                if self.page == 0 {
                    self.menu();
                } else {
                    self.go(self.page - 1);
                }
            }
            KeyCode::Home => self.go(0),
            KeyCode::End => self.go(pages.len() - 1),
            KeyCode::Char(c @ '1'..='9') => self.go((c as usize - '1' as usize).min(pages.len() - 1)),
            // again
            KeyCode::Char('r') => self.since = Instant::now(),
            KeyCode::Enter => {
                let example = pages[self.page].example;
                if example.is_empty() {
                    return self.page_key(t, KeyEvent::new(KeyCode::Right, KeyModifiers::NONE));
                }
                return Some(Some(example));
            }
            _ => {}
        }
        None
    }

    fn colors() -> Colors {
        let theme = crate::theme::colors();
        Colors { accent: theme.accent, good: theme.success, bad: theme.error, border: theme.border }
    }

    fn draw(&self, area: Rect, buf: &mut Buffer, elapsed: u64) {
        match self.topic {
            None => self.draw_menu(area, buf, elapsed),
            Some(t) => self.draw_page(t, area, buf, elapsed),
        }
    }

    /// The box where a demonstration plays.
    fn demo_box(frame: Rect, demo: &'static [Step], c: &Colors, elapsed: u64, buf: &mut Buffer) {
        let shown = at(demo, elapsed);
        let mark = if shown.done { " r: again " } else { "" };
        Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(c.border))
            .title_bottom(Line::from(Span::styled(mark, Style::default().add_modifier(Modifier::DIM))).right_aligned())
            .render(frame, buf);
        let inside = Rect::new(frame.x + 2, frame.y + 1, frame.width.saturating_sub(4), frame.height.saturating_sub(2));
        Paragraph::new(demo_lines(&shown, c, inside.height as usize)).render(inside, buf);
    }

    fn footer(area: Rect, buf: &mut Buffer, c: &Colors, left: String, right: String) {
        let line = Line::from(vec![Span::styled(left, Style::default().fg(c.accent)), Span::styled(right, Style::default().add_modifier(Modifier::DIM))]);
        Paragraph::new(line).render(Rect::new(area.x, area.bottom().saturating_sub(1), area.width, 1), buf);
    }

    fn draw_menu(&self, area: Rect, buf: &mut Buffer, elapsed: u64) {
        let c = Self::colors();
        let faint = Style::default().add_modifier(Modifier::DIM);
        let bold = Style::default().fg(c.accent).add_modifier(Modifier::BOLD);
        // (too small for a list: it says so)
        if area.height < 8 || area.width < 24 {
            Paragraph::new(Span::styled("brash tour: more room, please", faint)).render(Rect::new(area.x, area.y, area.width, area.height.min(1)), buf);
            return;
        }
        let width = area.width.saturating_sub(4).min(100);
        let left = area.x + (area.width - width) / 2;
        let bottom = area.bottom().saturating_sub(1);
        let pane = width >= PANE_FROM;
        let list_w = if pane { LIST_WIDE } else { width };

        let mut y = area.y + 1;
        if y < bottom {
            let title = Line::from(vec![Span::styled("brash tour", bold), Span::styled("   what would you like to see?", faint)]);
            Paragraph::new(title).render(Rect::new(left, y, width, 1), buf);
        }
        y += 2;
        // (without a pane, the line about the choice goes under the list)
        let list_h = bottom.saturating_sub(y).saturating_sub(if pane { 1 } else { 3 }).max(1) as usize;

        let rows = self.rows();
        let sel_row = rows.iter().position(|r| matches!(r, Row::Topic(i) if *i == self.sel)).unwrap_or(0);
        let want = if sel_row > 0 && matches!(rows[sel_row - 1], Row::Group(_)) { sel_row - 1 } else { sel_row };
        let mut top = self.scroll.get().min(rows.len().saturating_sub(1));
        if want < top {
            top = want;
        }
        if sel_row >= top + list_h {
            top = sel_row + 1 - list_h;
        }
        self.scroll.set(top);

        if rows.is_empty() {
            Paragraph::new(Span::styled("nothing matches", faint)).render(Rect::new(left, y, list_w, 1), buf);
        }
        for (n, row) in rows.iter().skip(top).take(list_h).enumerate() {
            let at = Rect::new(left, y + n as u16, list_w, 1);
            if at.y >= bottom {
                break;
            }
            let line = match row {
                Row::Group(g) => Line::from(Span::styled(g.to_uppercase(), faint.add_modifier(Modifier::BOLD))),
                Row::Topic(i) if *i == self.sel => {
                    let text = format!(" ▸ {:<w$}", TOPICS[*i].name, w = list_w.saturating_sub(3) as usize);
                    Line::from(Span::styled(text, Style::default().fg(c.accent).add_modifier(Modifier::REVERSED | Modifier::BOLD)))
                }
                Row::Topic(i) => Line::from(Span::raw(format!("   {}", TOPICS[*i].name))),
            };
            Paragraph::new(line).render(at, buf);
        }
        // there is more above or below
        if top > 0 {
            Paragraph::new(Span::styled("↑", faint)).render(Rect::new(left + list_w.saturating_sub(2), y, 1, 1), buf);
        }
        if top + list_h < rows.len() && y + (list_h as u16) <= bottom {
            Paragraph::new(Span::styled("↓", faint)).render(Rect::new(left + list_w.saturating_sub(2), y + list_h as u16 - 1, 1, 1), buf);
        }

        let chosen = if rows.is_empty() { None } else { Some(&TOPICS[self.sel]) };
        if let Some(topic) = chosen {
            let pages = format!("{} {}", topic.pages.len(), if topic.pages.len() == 1 { "page" } else { "pages" });
            if pane {
                let x = left + list_w + 3;
                let w = width - list_w - 3;
                for row in y..bottom.saturating_sub(1) {
                    Paragraph::new(Span::styled("│", faint)).render(Rect::new(left + list_w + 1, row, 1, 1), buf);
                }
                let mut py = y;
                Paragraph::new(Span::styled(topic.name, bold)).render(Rect::new(x, py, w, 1), buf);
                py += 2;
                let rows_about = Paragraph::new(topic.about).wrap(Wrap { trim: true }).line_count(w.max(1)) as u16;
                let h = rows_about.min(bottom.saturating_sub(py));
                Paragraph::new(topic.about).wrap(Wrap { trim: true }).render(Rect::new(x, py, w, h), buf);
                py += rows_about + 1;
                let room = bottom.saturating_sub(1).saturating_sub(py).saturating_sub(2);
                let boxed = room.min(11);
                let first = &topic.pages[self.first_page(self.sel)];
                if first.demo.is_empty() {
                    // (an index: its first rows)
                    let wide = first.keys.iter().map(|(k, _)| k.chars().count()).max().unwrap_or(0);
                    for (k, what) in first.keys.iter().take(room as usize) {
                        let line = Line::from(vec![Span::styled(format!("{k:<wide$}  "), Style::default().fg(c.accent)), Span::raw(*what)]);
                        Paragraph::new(line).render(Rect::new(x, py, w, 1), buf);
                        py += 1;
                    }
                    py += 1;
                } else if boxed >= 4 {
                    Self::demo_box(Rect::new(x, py, w, boxed), first.demo, &c, elapsed, buf);
                    py += boxed + 1;
                }
                if py < bottom {
                    Paragraph::new(Span::styled(format!("{pages} · Enter to start"), faint)).render(Rect::new(x, py, w, 1), buf);
                }
                // (a new choice comes in from faint)
                if elapsed < FADE_MS && crate::look::get().fade {
                    dim_area(buf, Rect::new(x, y, w, bottom.saturating_sub(1).saturating_sub(y)));
                }
            } else {
                let at = Rect::new(left, bottom.saturating_sub(2), width, 1);
                Paragraph::new(Span::styled(format!("{} · {pages}", topic.about), faint)).render(at, buf);
            }
        }

        let where_ = rows.iter().filter(|r| matches!(r, Row::Topic(_))).position(|r| matches!(r, Row::Topic(i) if *i == self.sel)).map_or(0, |p| p + 1);
        let total = rows.iter().filter(|r| matches!(r, Row::Topic(_))).count();
        if self.typing || !self.filter.is_empty() {
            let cursor = if self.typing { "▏" } else { "" };
            Self::footer(area, buf, &c, format!(" / {}{cursor}  ", self.filter), format!("{where_}/{total} · ↑↓ choose · Enter open · Esc clear"));
        } else {
            Self::footer(area, buf, &c, format!(" {where_}/{total}  "), "↑↓ choose · Enter open · / find · i introduction · q leave".to_string());
        }
    }

    fn draw_page(&self, t: usize, area: Rect, buf: &mut Buffer, elapsed: u64) {
        let c = Self::colors();
        let topic = &TOPICS[t];
        let page = &topic.pages[self.page];
        let width = area.width.saturating_sub(4).min(76);
        let left = area.x + (area.width - width) / 2;
        let bottom = area.bottom().saturating_sub(1);
        let mut y = area.y;
        let mut put = |y: u16, h: u16, lines: Vec<Line<'static>>| {
            let h = h.min(bottom.saturating_sub(y));
            if h > 0 {
                Paragraph::new(lines).wrap(Wrap { trim: false }).render(Rect::new(left, y, width, h), buf);
            }
        };

        // the logo, only where it leaves room for the rest
        let mut logo_at = None;
        if t == 0 && self.page == 0 && !self.logo.is_empty() && area.height as usize >= self.logo.len() + 19 && width >= 50 {
            y += 1;
            put(y, self.logo.len() as u16, self.logo.clone());
            logo_at = Some(Rect::new(left, y, width, self.logo.len() as u16));
            y += self.logo.len() as u16;
        }
        let content_top = y;
        y += 1;
        let badge = format!(" {}/{} ", self.page + 1, topic.pages.len());
        let mut title = vec![
            Span::styled(badge, Style::default().fg(c.accent).add_modifier(Modifier::REVERSED | Modifier::BOLD)),
            Span::raw(" "),
            Span::styled(page.title, Style::default().fg(c.accent).add_modifier(Modifier::BOLD)),
        ];
        // (which tour it is of, where it fits)
        if topic.name != page.title && page.title.chars().count() + topic.name.chars().count() + 12 < width as usize {
            title.push(Span::styled(format!("   {}", topic.name), Style::default().add_modifier(Modifier::DIM)));
        }
        put(y, 1, vec![Line::from(title)]);
        y += 2;
        let text = Paragraph::new(page.text).wrap(Wrap { trim: true });
        let rows = text.line_count(width.max(1)) as u16;
        put(y, rows, vec![Line::from(page.text)]);
        y += rows + 1;

        // the demonstration takes what the keys leave
        let keys = page.keys.len() as u16;
        let room = bottom.saturating_sub(y).saturating_sub(keys + 1);
        let boxed = room.clamp(0, 11);
        if boxed >= 4 && !page.demo.is_empty() {
            Self::demo_box(Rect::new(left, y, width, boxed), page.demo, &c, elapsed, buf);
            y += boxed + 1;
        }

        let wide = page.keys.iter().map(|(k, _)| k.chars().count()).max().unwrap_or(0);
        let lines: Vec<Line> = page
            .keys
            .iter()
            .map(|(k, what)| Line::from(vec![Span::styled(format!("{k:<wide$}  "), Style::default().fg(c.accent).add_modifier(Modifier::BOLD)), Span::raw(*what)]))
            .collect();
        let h = keys.min(bottom.saturating_sub(y));
        if h > 0 {
            Paragraph::new(lines).render(Rect::new(left, y, width, h), buf);
        }

        // (a page comes in from faint, and the logo is lit from the left)
        if crate::look::get().fade {
            if elapsed < FADE_MS {
                dim_area(buf, Rect::new(left, content_top, width, bottom.saturating_sub(content_top)));
            }
            if let Some(at) = logo_at.filter(|_| elapsed < SWEEP_MS) {
                sweep(buf, at, elapsed, c.accent);
            }
        }

        // where you are, and how to move
        let dots: String = (0..topic.pages.len()).map(|i| if i == self.page { '●' } else { '·' }).collect();
        let enter = if page.example.is_empty() { "" } else { "Enter try it · " };
        let last = if self.page + 1 == topic.pages.len() { "→ menu" } else { "← → pages" };
        Self::footer(area, buf, &c, format!(" {dots}  "), format!("{enter}{last} · m menu · q leave"));
    }

    /// Show it until it is left. Returns what is to be put on the line.
    pub fn show(mut self) -> io::Result<Option<&'static str>> {
        use crossterm::terminal::{EnterAlternateScreen, LeaveAlternateScreen};
        crossterm::execute!(io::stdout(), EnterAlternateScreen)?;
        let result = self.run();
        crossterm::execute!(io::stdout(), LeaveAlternateScreen)?;
        result
    }

    fn run(&mut self) -> io::Result<Option<&'static str>> {
        let mut terminal = ratatui::Terminal::new(ratatui::backend::CrosstermBackend::new(io::stdout()))?;
        terminal.clear()?;
        self.since = Instant::now();
        loop {
            let elapsed = self.since.elapsed().as_millis() as u64;
            terminal.draw(|f| {
                let area = f.area();
                self.draw(area, f.buffer_mut(), elapsed);
            })?;
            // while it plays, a frame every little while; then only keys move it
            let wait = if at(self.demo(), elapsed).done && elapsed > SWEEP_MS { 3_600_000 } else { 30 };
            if event::poll(Duration::from_millis(wait))? {
                match event::read()? {
                    Event::Key(k) if k.kind != KeyEventKind::Release => {
                        if let Some(done) = self.key(k) {
                            return Ok(done);
                        }
                    }
                    // (the size changed: the next turn draws it again)
                    _ => {}
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tour_pages::INTRO;

    fn drawn(tour: &Tour, w: u16, h: u16, elapsed: u64) -> String {
        let area = Rect::new(0, 0, w, h);
        let mut buf = Buffer::empty(area);
        tour.draw(area, &mut buf, elapsed);
        (0..h).map(|y| (0..w).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>() + "\n").collect()
    }

    fn press(t: &mut Tour, code: KeyCode) -> Done {
        t.key(KeyEvent::new(code, KeyModifiers::NONE))
    }

    #[test]
    fn a_demonstration_is_typed_and_then_runs() {
        let demo = &[Type("ls -l"), Pause(100), Run, Out("+ok")];
        assert_eq!(at(demo, 2 * LETTER).typed, "ls");
        let end = at(demo, 60_000);
        assert!(end.done && end.typed.is_empty());
        assert_eq!(end.above, [('$', "ls -l".to_string()), ('+', "ok".to_string())]);
    }

    #[test]
    fn lines_of_one_command_stay_together() {
        let demo = &[Type("for x; do"), Key("Enter"), Type("\ndone"), Run];
        assert_eq!(at(demo, 60_000).above, [('$', "for x; do".to_string()), ('>', "done".to_string())]);
    }

    #[test]
    fn every_page_of_every_topic_fits_in_a_small_terminal_and_none_breaks_in_a_tiny_one() {
        let mut tour = Tour::new(Vec::new(), "");
        for (t, topic) in TOPICS.iter().enumerate() {
            assert!(!topic.pages.is_empty() && !topic.about.is_empty(), "{}", topic.name);
            for (i, page) in topic.pages.iter().enumerate() {
                (tour.topic, tour.page) = (Some(t), i);
                let screen = drawn(&tour, 80, 24, 60_000);
                assert!(screen.contains(page.title) && screen.contains("q leave"), "{}: {screen}", topic.name);
                // all of its keys are in sight, and its demonstration has room
                // (a wide character takes two cells)
                let bare = |s: &str| s.replace(' ', "");
                for (k, what) in page.keys {
                    assert!(bare(&screen).contains(&bare(k)) && screen.contains(what), "{}: {k} {what}: {screen}", topic.name);
                }
                assert!(page.keys.len() <= if page.demo.is_empty() { 14 } else { 5 }, "{}", page.title);
                assert!(page.demo.is_empty() || screen.contains('╭'), "{}: {screen}", page.title);
                for (w, h) in [(40, 12), (20, 5), (4, 1), (1, 1)] {
                    drawn(&tour, w, h, 500);
                }
            }
        }
    }

    #[test]
    fn the_menu_shows_every_group_and_fits_where_it_can() {
        let mut tour = Tour::new(Vec::new(), "");
        let screen = drawn(&tour, 100, 40, 60_000);
        for group in ["START", "WRITING", "OUTPUT"] {
            assert!(screen.contains(group), "{screen}");
        }
        assert!(screen.contains("Introduction") && screen.contains("Enter to start"), "{screen}");
        // every topic is reached by moving down, and each is drawn at its turn
        for i in 0..TOPICS.len() {
            assert_eq!(tour.sel, i);
            let screen = drawn(&tour, 100, 24, 60_000);
            assert!(screen.contains(TOPICS[i].name), "{}: {screen}", TOPICS[i].name);
            press(&mut tour, KeyCode::Down);
        }
        for (w, h) in [(100, 9), (100, 8), (100, 7), (76, 10), (60, 20), (40, 12), (30, 8), (24, 8), (20, 5), (4, 1), (1, 1)] {
            drawn(&tour, w, h, 500);
        }
        // narrow: the line about the choice is under the list
        tour.sel = 1;
        assert!(drawn(&tour, 60, 24, 60_000).contains(&TOPICS[1].about[..20]));
    }

    #[test]
    fn the_menu_opens_a_topic_and_comes_back() {
        let mut tour = Tour::new(Vec::new(), "");
        assert_eq!(press(&mut tour, KeyCode::Enter), None);
        assert_eq!(tour.topic, Some(0));
        // → goes on through the pages, and after the last one comes the menu
        for _ in 0..INTRO.len() {
            assert_eq!(tour.topic, Some(0));
            press(&mut tour, KeyCode::Right);
        }
        assert_eq!(tour.topic, None);
        // Esc in a topic is the menu; in the menu it is leaving
        press(&mut tour, KeyCode::Enter);
        assert_eq!(press(&mut tour, KeyCode::Esc), None);
        assert_eq!(tour.topic, None);
        assert_eq!(press(&mut tour, KeyCode::Esc), Some(None));
        // q leaves from anywhere
        press(&mut tour, KeyCode::Enter);
        assert_eq!(press(&mut tour, KeyCode::Char('q')), Some(None));
    }

    #[test]
    fn an_example_goes_to_the_line() {
        let mut tour = Tour::new(Vec::new(), "");
        press(&mut tour, KeyCode::Enter);
        press(&mut tour, KeyCode::Right);
        assert_eq!(tour.page, 1);
        assert_eq!(press(&mut tour, KeyCode::Enter), Some(Some("git status")));
        assert_eq!(press(&mut tour, KeyCode::Left), None);
        assert_eq!(tour.page, 0);
        // back from the first page is the menu
        assert_eq!(press(&mut tour, KeyCode::Left), None);
        assert_eq!(tour.topic, None);
    }

    #[test]
    fn typing_narrows_the_menu_and_asking_opens_a_topic() {
        let mut tour = Tour::new(Vec::new(), "");
        press(&mut tour, KeyCode::Char('/'));
        for c in "json".chars() {
            press(&mut tour, KeyCode::Char(c));
        }
        // the one with that name is chosen; under those about it, the ones that say it somewhere
        assert_eq!(TOPICS[tour.sel].name, "JSON as a tree");
        assert!(tour.visible().len() > 1 && drawn(&tour, 100, 30, 60_000).contains("ALSO IN"));
        assert!(drawn(&tour, 100, 30, 60_000).contains("JSON as a tree"));
        // Enter opens the one that is chosen
        press(&mut tour, KeyCode::Enter);
        assert_eq!(tour.topic.map(|t| TOPICS[t].name), Some("JSON as a tree"));

        // nothing fits: the menu says so, and nothing breaks
        let mut none = Tour::new(Vec::new(), "zzzz");
        assert!(none.visible().is_empty() && none.topic.is_none());
        assert!(drawn(&none, 100, 30, 60_000).contains("nothing matches"));
        press(&mut none, KeyCode::Enter);
        assert_eq!(none.topic, None);

        // by name, exactly, or by a piece that only one has
        assert_eq!(Tour::new(Vec::new(), "tables").topic.map(|t| TOPICS[t].name), Some("Tables"));
        assert_eq!(Tour::new(Vec::new(), "Introduction").topic, Some(0));
        // several fit: the menu shows them
        let some = Tour::new(Vec::new(), "output");
        assert!(some.topic.is_none() && some.visible().len() > 1);
    }

    #[test]
    fn a_word_that_only_a_page_has_opens_that_page() {
        let tour = Tour::new(Vec::new(), "compact_below");
        let t = tour.topic.expect("one topic says it");
        assert_eq!(TOPICS[t].pages[tour.page].title, "Small panes, other machines");
        // and the arrows move while it is being written
        let mut tour = Tour::new(Vec::new(), "");
        for c in "/git".chars() {
            press(&mut tour, KeyCode::Char(c));
        }
        let before = tour.sel;
        press(&mut tour, KeyCode::Down);
        let now = tour.sel;
        assert_ne!(now, before);
        press(&mut tour, KeyCode::Enter);
        assert_eq!(tour.topic, Some(now));
    }

    #[test]
    fn every_command_and_every_key_is_in_the_tour_twice_in_its_index_and_where_it_is_told() {
        let said = |index: bool| -> String {
            let topics = TOPICS.iter().filter(|t| t.name.starts_with("Every ") == index);
            topics.flat_map(|t| t.pages).map(|p| format!("{} {} {:?} {}\n", p.title, p.text, p.keys, p.example)).collect()
        };
        let (index, told) = (said(true), said(false));
        let mut missing: Vec<String> = Vec::new();
        for name in crate::builtins::NAMES {
            let word = regex::Regex::new(&format!(r"(^|[^\w-]){}($|[^\w-])", regex::escape(name))).unwrap();
            if !word.is_match(&index) {
                missing.push(format!("{name} (index)"));
            }
            if name.starts_with("brash-") && *name != "brash-tour" && !word.is_match(&told) {
                missing.push(name.to_string());
            }
        }
        // the keys as they are written here: Alt+Z, Alt+↑
        for (_, name, key) in crate::keymap::ACTIONS {
            let key = key.replace("alt+", "Alt+").replace("left", "←").replace("right", "→").replace("up", "↑").replace("down", "↓");
            let key = match key.strip_prefix("Alt+") {
                Some(k) => format!("Alt+{}", k.to_uppercase()),
                None => key,
            };
            for (where_, text) in [("index", &index), ("told", &told)] {
                if !text.contains(&key) {
                    missing.push(format!("{name} {key} ({where_})"));
                }
            }
        }
        assert!(missing.is_empty(), "{missing:?}");
    }

    #[test]
    fn the_options_it_names_are_in_brash_conf() {
        let conf = include_str!("../brash.conf");
        let option = regex::Regex::new(r"^([a-z]+(?:_[a-z]+)*) = |\b([a-z]+_[a-z_]+)\b").unwrap();
        let mut missing: Vec<&str> = Vec::new();
        for (key, _) in TOPICS.iter().flat_map(|t| t.pages).flat_map(|p| p.keys) {
            for c in option.captures_iter(key) {
                let name = c.get(1).or(c.get(2)).unwrap().as_str();
                let there = regex::Regex::new(&format!(r"(?m)^[# ]*{name}\s*=")).unwrap();
                // (`under_center` is a value)
                if !there.is_match(conf) && !key.contains(&format!("= {name}")) {
                    missing.push(name);
                }
            }
        }
        assert!(missing.is_empty(), "{missing:?}");
    }

    #[test]
    fn the_names_are_unique_and_the_groups_are_together() {
        let mut names: Vec<&str> = TOPICS.iter().map(|t| t.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), TOPICS.len());
        let mut seen: Vec<&str> = Vec::new();
        for t in TOPICS {
            if seen.last() != Some(&t.group) {
                assert!(!seen.contains(&t.group), "{} is in two places", t.group);
                seen.push(t.group);
            }
        }
    }
}

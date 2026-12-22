//! A list on a screen of its own that keeps itself up to date: the repositories, the agents that are open, their
//! conversations, the tries. What is in it and what its keys do is told by whoever opens it.

use std::collections::HashSet;
use std::io;
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crossterm::event::{Event, KeyCode, KeyEventKind, KeyModifiers, MouseEventKind};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Widget};

use crate::ai::{bold, keys_line, spinner};

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Item {
    /// the same after it is read again
    pub id: String,
    /// its columns
    pub cells: Vec<(String, Style)>,
    /// faint, at the right edge
    pub right: String,
    /// more of it, seen while it is the one chosen
    pub more: Vec<String>,
}

/// What a key asks for.
pub enum Do {
    Nothing,
    Say(String),
    Fail(String),
    Sure(String, Box<Do>),
    /// in the background, with what is said meanwhile
    Work(String, Box<dyn FnOnce() -> Result<String, String> + Send>),
    /// a line to write, and what is done with it
    Ask(String, Box<dyn Fn(&str) -> Do>),
    Leave(Outcome),
}

/// What is left to do when the screen is closed.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    Run(String),
    Pane(String),
    /// open `brash-git` there
    Git(std::path::PathBuf),
    /// see these changes, and whose they are
    Changes(String, crate::ai::touched::Changes),
}

type Load = Arc<dyn Fn() -> Vec<Item> + Send + Sync>;
type Act = Box<dyn Fn(KeyCode, &Item) -> Do>;
/// Which of them have these words inside.
type Deep = Arc<dyn Fn(&str) -> HashSet<String> + Send + Sync>;

pub struct Board {
    pub title: String,
    pub keys: Vec<(&'static str, &'static str)>,
    /// what is said when there is nothing
    pub empty: String,
    pub load: Load,
    pub act: Act,
    /// how often it is read again (zero: only with `g`)
    pub every: Duration,
    pub deep: Option<Deep>,
}

/// What is being done: what is said meanwhile, since when, and how it ends.
type Working = (String, Instant, Receiver<Result<String, String>>);
/// A line being written: its title, it, and what is done with it.
type Asked = (String, String, Box<dyn Fn(&str) -> Do>);

struct State {
    items: Vec<Item>,
    known: bool,
    loading: Option<Receiver<Vec<Item>>>,
    loaded: Instant,
    working: Option<Working>,
    chosen: usize,
    top: usize,
    page: usize,
    filter: String,
    typing: bool,
    /// what was found by looking inside, and with which words
    inside: Option<(String, HashSet<String>)>,
    looking: Option<(String, Receiver<HashSet<String>>)>,
    sure: Option<(String, Do)>,
    ask: Option<Asked>,
    said: Option<(String, bool, Instant)>,
}

fn background<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Receiver<T> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let _ = tx.send(work());
        crate::wake::wake();
    });
    rx
}

impl State {
    fn new() -> State {
        State { items: Vec::new(), known: false, loading: None, loaded: Instant::now(), working: None, chosen: 0, top: 0, page: 1, filter: String::new(), typing: false, inside: None, looking: None, sure: None, ask: None, said: None }
    }

    fn shown(&self) -> Vec<usize> {
        let words: Vec<String> = self.filter.to_lowercase().split_whitespace().map(str::to_string).collect();
        let found = self.inside.as_ref().filter(|i| i.0 == self.filter).map(|i| &i.1);
        (0..self.items.len())
            .filter(|&i| {
                let it = &self.items[i];
                let text = format!("{} {} {}", it.cells.iter().map(|c| c.0.as_str()).collect::<Vec<_>>().join(" "), it.right, it.more.join(" ")).to_lowercase();
                words.iter().all(|w| text.contains(w)) || found.is_some_and(|f| f.contains(&it.id))
            })
            .collect()
    }

    fn here(&self) -> Option<&Item> {
        self.shown().get(self.chosen).map(|&i| &self.items[i])
    }

    fn say(&mut self, text: String, good: bool) {
        self.said = Some((text, good, Instant::now()));
    }
}

impl Board {
    fn load(&self, s: &mut State) {
        if s.loading.is_none() {
            let load = self.load.clone();
            s.loading = Some(background(move || load()));
        }
    }

    /// True if there is something new to show.
    fn tick(&self, s: &mut State) -> bool {
        let mut new = false;
        if let Some(items) = s.loading.as_ref().and_then(|r| r.try_recv().ok()) {
            s.loading = None;
            s.loaded = Instant::now();
            // (the one chosen stays chosen, wherever it is now)
            let id = s.here().map(|i| i.id.clone());
            new = items != s.items || !s.known;
            s.items = items;
            s.known = true;
            let shown = s.shown();
            s.chosen = id.and_then(|id| shown.iter().position(|&i| s.items[i].id == id)).unwrap_or(s.chosen).min(shown.len().saturating_sub(1));
        }
        if let Some(done) = s.working.as_ref().and_then(|w| w.2.try_recv().ok()) {
            s.working = None;
            match done {
                Ok(t) => s.say(t, true),
                Err(e) => s.say(e, false),
            }
            self.load(s);
            new = true;
        }
        if let Some((words, found)) = s.looking.as_ref().and_then(|(w, r)| Some((w.clone(), r.try_recv().ok()?))) {
            s.looking = None;
            s.say(format!("{} with that inside", found.len()), true);
            s.inside = Some((words, found));
            new = true;
        }
        if s.said.as_ref().is_some_and(|t| t.2.elapsed().as_secs() > if t.1 { 4 } else { 10 }) {
            s.said = None;
            new = true;
        }
        if !self.every.is_zero() && s.loaded.elapsed() > self.every {
            self.load(s);
        }
        new
    }

    fn act(&self, s: &mut State, what: Do) -> Option<Outcome> {
        match what {
            Do::Nothing => {}
            Do::Say(t) => s.say(t, true),
            Do::Fail(t) => s.say(t, false),
            Do::Sure(q, then) => s.sure = Some((q, *then)),
            Do::Work(..) if s.working.is_some() => s.say("wait for what is running to end first".into(), false),
            Do::Work(said, work) => s.working = Some((said, Instant::now(), background(work))),
            Do::Ask(title, then) => s.ask = Some((title, String::new(), then)),
            Do::Leave(o) => return Some(o),
        }
        None
    }

    /// `Some`: leave.
    fn key(&self, s: &mut State, code: KeyCode, mods: KeyModifiers) -> Option<Option<Outcome>> {
        let ctrl = mods.contains(KeyModifiers::CONTROL);
        s.said = None;
        if let Some((_, step)) = s.sure.take() {
            return if matches!(code, KeyCode::Char('y' | 'Y') | KeyCode::Enter) { self.act(s, step).map(Some) } else { None };
        }
        if let Some((_, text, then)) = s.ask.as_mut() {
            match code {
                KeyCode::Esc => s.ask = None,
                KeyCode::Char('c' | 'g') if ctrl => s.ask = None,
                KeyCode::Char('u') if ctrl => text.clear(),
                KeyCode::Char(c) if !ctrl => text.push(c),
                KeyCode::Backspace => {
                    text.pop();
                }
                KeyCode::Enter if !text.trim().is_empty() => {
                    let step = then(text.trim());
                    s.ask = None;
                    return self.act(s, step).map(Some);
                }
                _ => {}
            }
            return None;
        }
        let n = s.shown().len();
        match code {
            KeyCode::Down => s.chosen = (s.chosen + 1).min(n.saturating_sub(1)),
            KeyCode::Up => s.chosen = s.chosen.saturating_sub(1),
            KeyCode::PageDown => s.chosen = (s.chosen + s.page).min(n.saturating_sub(1)),
            KeyCode::PageUp => s.chosen = s.chosen.saturating_sub(s.page),
            KeyCode::Char('c' | 'd') if ctrl => return Some(None),
            KeyCode::Char('u') if ctrl => (s.filter, s.chosen) = (String::new(), 0),
            _ if s.typing => match code {
                KeyCode::Char(c) if !ctrl => {
                    s.filter.push(c);
                    s.chosen = 0;
                }
                KeyCode::Backspace => {
                    s.typing = s.filter.pop().is_some();
                    s.chosen = 0;
                }
                KeyCode::Esc => (s.typing, s.filter, s.chosen) = (false, String::new(), 0),
                KeyCode::Enter => {
                    s.typing = false;
                    if let Some(deep) = self.deep.clone().filter(|_| !s.filter.trim().is_empty()) {
                        let words = s.filter.clone();
                        let w = words.clone();
                        s.looking = Some((words, background(move || deep(&w))));
                    }
                }
                _ => {}
            },
            KeyCode::Esc if !s.filter.is_empty() => (s.filter, s.chosen) = (String::new(), 0),
            KeyCode::Esc | KeyCode::Char('q') => return Some(None),
            KeyCode::Char('/') => s.typing = true,
            KeyCode::Char('j') => s.chosen = (s.chosen + 1).min(n.saturating_sub(1)),
            KeyCode::Char('k') if !self.keys.iter().any(|k| k.0 == "k") => s.chosen = s.chosen.saturating_sub(1),
            KeyCode::Home => s.chosen = 0,
            KeyCode::End => s.chosen = n.saturating_sub(1),
            KeyCode::Char('g') => {
                s.say("read again".into(), true);
                self.load(s);
            }
            _ => {
                let here = s.here().cloned();
                // (some keys are for all of them: they work on an empty list too)
                let step = (self.act)(code, &here.unwrap_or_default());
                return self.act(s, step).map(Some);
            }
        }
        None
    }

    fn draw(&self, s: &mut State, area: Rect, buf: &mut Buffer) {
        let th = crate::theme::colors();
        let faint = Style::default().add_modifier(Modifier::DIM);
        if area.height < 7 || area.width < 24 {
            return Paragraph::new("too small").render(area, buf);
        }
        let room = area.width as usize - 2;
        let row = |y: u16| Rect::new(area.x + 1, y, area.width - 2, 1);
        let shown = s.shown();
        let head = Line::from(vec![Span::styled(self.title.clone(), bold(th.accent)), Span::styled(if s.known { format!("  {}", shown.len()) } else { String::new() }, faint)]);
        Paragraph::new(head).render(row(area.y), buf);
        if s.typing || !s.filter.is_empty() {
            let line = Line::from(vec![Span::styled("/ ", bold(th.warn)), Span::raw(s.filter.clone()), Span::styled(if s.typing { "▏" } else { "" }, bold(th.accent))]);
            Paragraph::new(line.right_aligned()).render(row(area.y), buf);
        }
        let more: Vec<String> = s.here().map(|i| i.more.clone()).unwrap_or_default();
        let under = if more.is_empty() { 0 } else { (more.len() as u16).min(area.height / 3) + 1 };
        let rule = |y: u16, buf: &mut Buffer| Paragraph::new(Line::from(Span::styled("─".repeat(area.width as usize), Style::default().fg(th.border)))).render(Rect::new(area.x, y, area.width, 1), buf);
        rule(area.y + 1, buf);
        rule(area.bottom() - 2, buf);
        let body = Rect::new(area.x, area.y + 2, area.width, area.height - 4 - under);
        if under > 0 {
            rule(body.bottom(), buf);
            for (k, l) in more.iter().take(under as usize - 1).enumerate() {
                Paragraph::new(Line::from(Span::styled(crate::peek::cut(l, room), faint))).render(row(body.bottom() + 1 + k as u16), buf);
            }
        }
        s.page = body.height.max(1) as usize;
        s.chosen = s.chosen.min(shown.len().saturating_sub(1));
        s.top = s.top.clamp((s.chosen + 1).saturating_sub(s.page), s.chosen);
        if shown.is_empty() {
            let text = if !s.known { "looking…" } else if s.items.is_empty() { self.empty.as_str() } else { "nothing matches" };
            Paragraph::new(text.to_string()).style(faint).wrap(ratatui::widgets::Wrap { trim: true }).render(Rect::new(body.x + 2, body.y + 1, body.width - 4, body.height.saturating_sub(1)), buf);
        }
        // the columns are as wide as what is in them, and the last one takes what is left
        let wide = |c: &str| Span::raw(c.to_string()).width();
        let n = s.items.iter().map(|i| i.cells.len()).max().unwrap_or(0);
        let mut widths: Vec<usize> = (0..n).map(|k| shown.iter().filter_map(|&i| s.items[i].cells.get(k)).map(|c| wide(&c.0)).max().unwrap_or(0).min(if k == 0 { 34 } else { 40 })).collect();
        let side = shown.iter().map(|&i| wide(&s.items[i].right)).max().unwrap_or(0);
        let side = if room > 60 { side } else { 0 };
        // (what does not fit is taken from the widest)
        let space = room.saturating_sub(2 + side + 2 * n);
        while widths.iter().sum::<usize>() > space {
            let Some(w) = widths.iter_mut().max() else { break };
            if *w <= 4 {
                break;
            }
            *w -= 1;
        }
        if let Some(last) = widths.len().checked_sub(1) {
            widths[last] += space.saturating_sub(widths.iter().sum());
        }
        let back = crate::look::rgb_of(th.accent).map(|c| crate::look::mix(crate::look::terminal_background(), c, 0.22));
        for (k, &i) in shown.iter().enumerate().skip(s.top).take(s.page) {
            let y = body.y + (k - s.top) as u16;
            let on = k == s.chosen;
            if on {
                buf.set_style(Rect::new(area.x, y, area.width, 1), back.map_or(Style::default().add_modifier(Modifier::REVERSED), |b| Style::default().bg(b)));
            }
            let mut spans = vec![Span::styled(if on { "▌ " } else { "  " }, bold(th.accent))];
            for (c, w) in s.items[i].cells.iter().zip(&widths) {
                // (of a path, what tells it from the others is its end)
                let text = if c.0.starts_with(['/', '~']) { cut_left(&c.0, *w) } else { crate::peek::cut(&c.0, *w) };
                let pad = " ".repeat(w.saturating_sub(wide(&text)) + 2);
                spans.extend([Span::styled(text, c.1), Span::raw(pad)]);
            }
            Paragraph::new(Line::from(spans)).render(Rect::new(area.x, y, area.width, 1), buf);
            if side > 0 {
                Paragraph::new(Line::from(Span::styled(s.items[i].right.clone(), faint)).right_aligned()).render(row(y), buf);
            }
        }
        let foot = Rect::new(area.x, area.bottom() - 1, area.width, 1);
        let line = if let Some((q, _)) = &s.sure {
            Line::from(vec![Span::styled(format!(" {q} "), bold(th.warn)), Span::styled(" y ", bold(th.warn).add_modifier(Modifier::REVERSED)), Span::raw(" yes  "), Span::styled(" n ", bold(th.border).add_modifier(Modifier::REVERSED)), Span::raw(" no")])
        } else if let Some((title, text, _)) = &s.ask {
            Line::from(vec![Span::styled(format!(" {title} ❯ "), bold(th.accent)), Span::raw(text.clone()), Span::styled(" ", Style::default().fg(th.accent).add_modifier(Modifier::REVERSED))])
        } else if let Some((what, since, _)) = &s.working {
            Line::from(vec![Span::styled(format!(" {} ", spinner(*since)), bold(th.warn)), Span::raw(what.clone()), Span::styled(format!("  {}s", since.elapsed().as_secs()), faint)])
        } else if s.looking.is_some() {
            Line::from(Span::styled(" looking inside…", faint))
        } else if let Some((t, good, _)) = &s.said {
            Line::from(Span::styled(format!(" {}", crate::peek::cut(t, room)), Style::default().fg(if *good { th.success } else { th.error })))
        } else {
            let mut keys = if s.items.is_empty() { Vec::new() } else { self.keys.clone() };
            keys.extend([("/", if self.deep.is_some() { "search (⏎: inside too)" } else { "search" }), ("q", "leave")]);
            keys_line(&keys, area.width as usize)
        };
        Paragraph::new(line).render(foot, buf);
    }

    pub fn show(self) -> io::Result<Option<Outcome>> {
        use crossterm::terminal::{EnterAlternateScreen, LeaveAlternateScreen};
        crossterm::execute!(io::stdout(), EnterAlternateScreen)?;
        let result = self.run();
        crossterm::execute!(io::stdout(), LeaveAlternateScreen)?;
        result
    }

    fn run(&self) -> io::Result<Option<Outcome>> {
        let mut terminal = ratatui::Terminal::new(ratatui::backend::CrosstermBackend::new(io::stdout()))?;
        terminal.clear()?;
        let mut s = State::new();
        self.load(&mut s);
        let mut dirty = true;
        loop {
            dirty |= self.tick(&mut s);
            if dirty || s.working.is_some() {
                terminal.draw(|f| self.draw(&mut s, f.area(), f.buffer_mut()))?;
                dirty = false;
            }
            if !crate::wake::poll_event(if s.working.is_some() { 90 } else { 250 })? {
                continue;
            }
            dirty = true;
            match crossterm::event::read()? {
                Event::Key(k) if k.kind != KeyEventKind::Release => {
                    if let Some(out) = self.key(&mut s, k.code, k.modifiers) {
                        return Ok(out);
                    }
                }
                Event::Paste(t) => {
                    let t = t.chars().filter(|c| !c.is_control());
                    match s.ask.as_mut() {
                        Some(a) => a.1.extend(t),
                        None if s.typing => s.filter.extend(t),
                        None => {}
                    }
                }
                Event::Mouse(m) if m.kind == MouseEventKind::ScrollDown => s.chosen = (s.chosen + 1).min(s.shown().len().saturating_sub(1)),
                Event::Mouse(m) if m.kind == MouseEventKind::ScrollUp => s.chosen = s.chosen.saturating_sub(1),
                _ => {}
            }
        }
    }
}

/// A cell in a color, or as the text is.
pub fn cell(text: impl Into<String>, color: Option<Color>) -> (String, Style) {
    (text.into(), color.map_or(Style::default(), |c| Style::default().fg(c)))
}

/// The end of `text`, in `room` columns.
fn cut_left(text: &str, room: usize) -> String {
    let wide = |s: &str| Span::raw(s.to_string()).width();
    if wide(text) <= room {
        return text.to_string();
    }
    let from = text.char_indices().map(|(i, _)| i).find(|&i| wide(&text[i..]) < room).unwrap_or(text.len());
    format!("…{}", &text[from..])
}

/// How long ago, in a word.
pub fn ago(at: u64) -> String {
    let s = crate::recall::now().saturating_sub(at);
    match s {
        0..=59 => "now".into(),
        60..=3599 => format!("{} min", s / 60),
        3600..=86_399 => format!("{} h", s / 3600),
        _ => format!("{} d", s / 86_400),
    }
}

/// `~/x` for what is in the home directory.
pub fn short_dir(dir: &str) -> String {
    let home = dirs::home_dir().map(|h| h.to_string_lossy().into_owned()).unwrap_or_default();
    dir.strip_prefix(&home).filter(|r| !home.is_empty() && (r.is_empty() || r.starts_with('/'))).map_or(dir.to_string(), |r| format!("~{r}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board() -> Board {
        let item = |id: &str, more: &str| Item { id: id.into(), cells: vec![cell(id, None), cell("main", None)], right: "2 d".into(), more: vec![more.into()] };
        Board {
            title: "things".into(),
            keys: vec![("⏎", "go"), ("x", "delete")],
            empty: "none".into(),
            load: Arc::new(move || vec![item("alpha", "one"), item("beta", "two")]),
            act: Box::new(|k, i| match k {
                KeyCode::Enter => Do::Leave(Outcome::Run(i.id.clone())),
                KeyCode::Char('x') => Do::Sure(format!("Delete {}?", i.id), Box::new(Do::Work("deleting".into(), Box::new(|| Ok("deleted".into()))))),
                _ => Do::Nothing,
            }),
            every: Duration::ZERO,
            deep: Some(Arc::new(|_| ["alpha".to_string()].into())),
        }
    }

    fn wait(b: &Board, s: &mut State, done: impl Fn(&State) -> bool) {
        let since = Instant::now();
        while !done(s) {
            b.tick(s);
            assert!(since.elapsed().as_secs() < 10);
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn a_path_keeps_its_end() {
        assert_eq!(cut_left("~/repos/brash", 13), "~/repos/brash");
        assert_eq!(cut_left("~/repos/brash", 8), "…s/brash");
        assert_eq!(cut_left("~/ñandú", 1), "…");
    }

    #[test]
    fn it_is_filtered_asked_and_left() {
        let (b, mut s) = (board(), State::new());
        let press = |s: &mut State, c| b.key(s, c, KeyModifiers::NONE);
        b.load(&mut s);
        wait(&b, &mut s, |s| s.known);
        press(&mut s, KeyCode::Down);
        assert_eq!(press(&mut s, KeyCode::Enter), Some(Some(Outcome::Run("beta".into()))));
        press(&mut s, KeyCode::Char('x'));
        assert!(s.sure.is_some());
        press(&mut s, KeyCode::Char('n'));
        assert!(s.sure.is_none() && s.working.is_none());
        press(&mut s, KeyCode::Char('x'));
        press(&mut s, KeyCode::Char('y'));
        wait(&b, &mut s, |s| s.said.is_some());
        // the letters of a search are letters, and Enter looks inside
        for c in "/xyz".chars() {
            press(&mut s, KeyCode::Char(c));
        }
        assert!(s.shown().is_empty() && s.sure.is_none());
        press(&mut s, KeyCode::Enter);
        wait(&b, &mut s, |s| s.inside.is_some());
        assert_eq!(s.here().unwrap().id, "alpha");
        assert_eq!(press(&mut s, KeyCode::Esc), None);
        assert_eq!(press(&mut s, KeyCode::Esc), Some(None));
        for w in [24, 40, 100] {
            let area = Rect::new(0, 0, w, 12);
            let mut buf = Buffer::empty(area);
            b.draw(&mut s, area, &mut buf);
            let text: String = buf.content.iter().map(|c| c.symbol()).collect();
            assert!(text.contains("alpha") && text.contains("leave"), "{text}");
        }
    }
}

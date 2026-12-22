//! A screen of brash's own: what is common to those that are drawn whole (the river, the sky, the script, the review of a
//! rehearsal). Each says how it is drawn and what its keys do.

use std::io::{self, Write};

use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Widget};

/// What is left to do when one of them is closed.
#[derive(Debug, Clone, PartialEq)]
pub enum Out {
    /// put it on the line
    Line(String),
    Copy(String),
    /// say it; false: it went wrong
    Say(String, bool),
    /// put it on the line again, and say this
    Back(String, String),
    /// see this commit in `brash-git`, and come back
    Commit(String),
}

pub enum Next {
    Stay,
    Leave(Option<Out>),
}

pub trait Scene {
    fn draw(&mut self, area: Rect, buf: &mut Buffer);
    fn key(&mut self, key: KeyEvent) -> Next;
    fn click(&mut self, _x: u16, _y: u16) {}
    /// True if there is something new to show (asked for after each wait).
    fn tick(&mut self) -> bool {
        false
    }
    /// How long to wait for a key, in ms.
    fn wait(&self) -> u64 {
        250
    }
}

pub fn show(scene: &mut dyn Scene) -> io::Result<Option<Out>> {
    use crossterm::terminal::{EnterAlternateScreen, LeaveAlternateScreen};
    let mouse = |on: bool| {
        let end = if on { 'h' } else { 'l' };
        let _ = write!(io::stdout(), "\x1b[?1000{end}\x1b[?1006{end}").and_then(|()| io::stdout().flush());
    };
    crossterm::execute!(io::stdout(), EnterAlternateScreen)?;
    mouse(true);
    let result = run(scene);
    mouse(false);
    crossterm::execute!(io::stdout(), LeaveAlternateScreen)?;
    result
}

fn run(scene: &mut dyn Scene) -> io::Result<Option<Out>> {
    let mut terminal = ratatui::Terminal::new(ratatui::backend::CrosstermBackend::new(io::stdout()))?;
    terminal.clear()?;
    let mut dirty = true;
    loop {
        if dirty {
            terminal.draw(|f| {
                let (area, buf) = (f.area(), f.buffer_mut());
                if area.width < 30 || area.height < 9 {
                    Paragraph::new("too small").render(area, buf);
                } else {
                    scene.draw(area, buf);
                }
            })?;
        }
        if !crate::wake::poll_event(scene.wait())? {
            dirty = scene.tick();
            continue;
        }
        dirty = true;
        let key = match crossterm::event::read()? {
            Event::Key(k) if k.kind != KeyEventKind::Release => k,
            Event::Mouse(m) => match m.kind {
                MouseEventKind::ScrollDown => KeyEvent::new(KeyCode::Down, KeyModifiers::NONE),
                MouseEventKind::ScrollUp => KeyEvent::new(KeyCode::Up, KeyModifiers::NONE),
                MouseEventKind::Down(MouseButton::Left) => {
                    scene.click(m.column, m.row);
                    continue;
                }
                _ => continue,
            },
            _ => continue,
        };
        if let Next::Leave(out) = scene.key(key) {
            return Ok(out);
        }
    }
}

/// `q`, `Esc` and `Ctrl+C` leave.
pub fn leaves(key: &KeyEvent) -> bool {
    matches!(key.code, KeyCode::Esc | KeyCode::Char('q')) || key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL)
}

pub fn faint() -> Style {
    Style::default().add_modifier(Modifier::DIM)
}

/// The title at the left and something faint at the right, with a fine line under them (in the gradient, if there is one).
pub fn head(area: Rect, buf: &mut Buffer, title: Vec<Span<'static>>, right: &str) {
    let th = crate::theme::colors();
    let line = Line::from(title);
    let left = line.width() as u16;
    Paragraph::new(line).render(Rect::new(area.x + 1, area.y, area.width - 2, 1), buf);
    let w = Span::raw(right).width() as u16;
    if left + w + 4 < area.width {
        Paragraph::new(Span::styled(right.to_string(), faint())).render(Rect::new(area.right() - 1 - w, area.y, w, 1), buf);
    }
    rule(area, area.y + 1, buf, th.border);
}

pub fn rule(area: Rect, y: u16, buf: &mut Buffer, color: Color) {
    for x in 0..area.width {
        let c = crate::look::along(x.into(), area.width.into()).unwrap_or(color);
        buf[(area.x + x, y)].set_symbol("─").set_fg(c);
    }
}

pub fn foot(area: Rect, buf: &mut Buffer, keys: &[(&str, &str)]) {
    Paragraph::new(crate::ai::keys_line(keys, area.width as usize)).render(Rect::new(area.x, area.bottom() - 1, area.width, 1), buf);
}

/// The background of what is chosen.
pub fn lit(area: Rect, buf: &mut Buffer) {
    let th = crate::theme::colors();
    let back = crate::look::rgb_of(th.accent).map(|c| crate::look::mix(crate::look::terminal_background(), c, 0.22));
    buf.set_style(area, back.map_or(Style::default().add_modifier(Modifier::REVERSED), |b| Style::default().bg(b)));
}

/// A color of its own for each thing, always the same, in the family of the theme.
pub fn hue(of: &str) -> Color {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    of.hash(&mut h);
    let turn = (h.finish() % 360) as f32;
    let (_, s, l) = match crate::look::rgb_of(crate::theme::colors().accent) {
        Some(Color::Rgb(r, g, b)) => crate::gallery::to_hsl(u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b)),
        _ => (0.0, 0.6, 0.65),
    };
    let light = matches!(crate::look::terminal_background(), Color::Rgb(r, _, _) if r > 128);
    let c = crate::gallery::from_hsl(turn, s.clamp(0.4, 0.75), if light { l.clamp(0.3, 0.45) } else { l.clamp(0.55, 0.7) });
    Color::Rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

#[cfg(test)]
pub fn drawn(scene: &mut dyn Scene, w: u16, h: u16) -> String {
    let area = Rect::new(0, 0, w, h);
    let mut buf = Buffer::empty(area);
    scene.draw(area, &mut buf);
    (0..h).map(|y| (0..w).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>().trim_end().to_string()).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
pub fn press(scene: &mut dyn Scene, code: KeyCode) -> Next {
    scene.key(KeyEvent::new(code, KeyModifiers::NONE))
}

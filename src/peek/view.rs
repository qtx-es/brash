//! `brash-peek` (`Alt+I`): a file on a screen of its own, all of it, and with the arrows the ones beside it.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crossterm::event::{Event, KeyCode, KeyEventKind, KeyModifiers, MouseEventKind};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Widget};

use crate::extras::{Extras, Pictures};
use crate::picture::{Picture, Viewer, Want};

pub struct View {
    path: PathBuf,
    /// the files of its folder, in order
    beside: Vec<PathBuf>,
    viewer: Viewer,
    images: Pictures,
    secrets: bool,
    top: usize,
    /// how far to the right
    left: usize,
    /// the rows of text that are seen
    page: usize,
    said: Option<String>,
}

/// The same place without its `.` and its last `/`.
fn plain(p: &Path) -> PathBuf {
    p.components().collect()
}

impl View {
    pub fn new(path: PathBuf, o: &Extras) -> View {
        let path = plain(&path);
        let mut beside: Vec<PathBuf> = path.parent().and_then(|d| std::fs::read_dir(d).ok()).map(|all| all.flatten().take(20_000).map(|e| plain(&e.path())).collect()).unwrap_or_default();
        let hidden = |p: &PathBuf| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.'));
        beside.retain(|p| !hidden(p) || *p == path);
        beside.sort_by_cached_key(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()));
        // (what was turned off for the list is shown when it is asked for)
        let images = if o.images == Pictures::Off { Pictures::Auto } else { o.images };
        View { path, beside, viewer: Viewer::default(), images, secrets: o.preview_secrets, top: 0, left: 0, page: 1, said: None }
    }

    fn want(&self, area: Rect, cell: (u16, u16)) -> Want {
        let text = (area.width.saturating_sub(2), area.height.saturating_sub(3));
        Want {
            path: self.path.clone(),
            cols: text.0.min(crate::picture::MOST),
            rows: text.1.min(crate::picture::MOST),
            cell,
            setting: self.images,
            text,
            kinds: (1 << super::KINDS.len()) - 1,
            secrets: self.secrets,
            full: true,
            stamp: Want::stamp_of(&self.path),
        }
    }

    fn go(&mut self, on: bool) {
        let n = self.beside.len();
        let Some(i) = self.beside.iter().position(|p| *p == self.path) else { return };
        let to = if on { i + 1 } else { i.wrapping_sub(1) };
        if to < n {
            self.path = self.beside[to].clone();
            (self.top, self.left) = (0, 0);
        } else {
            self.said = Some(if on { "it is the last one".into() } else { "it is the first one".into() });
        }
    }

    /// Draw it. Where the picture goes, if there is one.
    fn draw(&mut self, seen: Option<&Arc<Picture>>, buf: &mut Buffer) -> Option<Rect> {
        let area = buf.area;
        let th = crate::theme::colors();
        let faint = Style::default().add_modifier(Modifier::DIM);
        if area.height < 5 || area.width < 16 {
            Paragraph::new("too small").render(area, buf);
            return None;
        }
        let row = |y: u16| Rect::new(area.x + 1, y, area.width - 2, 1);
        let name = self.path.file_name().map_or("/".into(), |n| n.to_string_lossy().into_owned());
        let about = seen.map_or("…".to_string(), |p| p.about.clone());
        let room = area.width as usize - 2;
        let name = super::cut(&format!("{}{}", crate::look::icon(&name, self.path.is_dir()), super::clean(&name)), room);
        let about = super::cut(&about, room.saturating_sub(super::width(&name) + 2));
        Paragraph::new(Line::from(Span::styled(name, Style::default().fg(th.accent).add_modifier(Modifier::BOLD)))).render(row(area.y), buf);
        Paragraph::new(Line::from(Span::styled(about, faint)).right_aligned()).render(row(area.y), buf);
        let line = Line::from(Span::styled("─".repeat(area.width as usize), Style::default().fg(th.border)));
        Paragraph::new(line).render(Rect::new(area.x, area.y + 1, area.width, 1), buf);
        let body = Rect::new(area.x + 1, area.y + 2, area.width - 2, area.height - 3);
        self.page = body.height as usize;
        let mut at = None;
        let mut lines = 0;
        if let Some(p) = seen {
            if p.rows > 0 {
                let r = Rect::new(body.x + (body.width.saturating_sub(p.cols)) / 2, body.y, p.cols.min(body.width), p.rows.min(body.height));
                p.draw(r, buf);
                at = Some(r);
            }
            let under = Rect::new(body.x, body.y + p.rows.min(body.height), body.width, body.height.saturating_sub(p.rows));
            self.page = under.height.max(1) as usize;
            lines = p.lines.len();
            self.top = self.top.min(lines.saturating_sub(self.page));
            let widest = usize::from(p.text_cols()).saturating_sub(under.width as usize);
            self.left = self.left.min(widest);
            let text: Vec<Line<'static>> = if p.lines.is_empty() && p.rows == 0 { vec![Line::from(Span::styled(p.about.clone(), faint))] } else { p.lines.iter().skip(self.top).take(self.page).cloned().collect() };
            let text = Paragraph::new(text).scroll((0, self.left as u16));
            if p.rows > 0 { text.centered().render(under, buf) } else { text.render(under, buf) }
        }
        let foot = area.bottom() - 1;
        if let Some(s) = &self.said {
            Paragraph::new(Line::from(Span::styled(s.clone(), Style::default().fg(th.warn)))).render(row(foot), buf);
        } else {
            let key = Style::default().fg(th.accent).add_modifier(Modifier::BOLD);
            let mut spans = Vec::new();
            let mut keys = vec![("← →", "the ones beside"), ("q", "leave")];
            if !self.path.is_dir() {
                keys.insert(1, ("e", "edit"));
            }
            if lines > self.page {
                keys.insert(0, ("↑ ↓", "move"));
            }
            if self.path.is_dir() {
                keys.insert(0, ("⏎", "go in"));
            }
            for (k, what) in keys {
                spans.extend([Span::styled(k, key), Span::styled(format!(" {what}   "), faint)]);
            }
            Paragraph::new(Line::from(spans)).render(row(foot), buf);
        }
        if lines > self.page {
            let of = format!("{}%", (self.top + self.page) * 100 / lines);
            Paragraph::new(Line::from(Span::styled(of, faint)).right_aligned()).render(row(foot), buf);
        }
        at
    }

    pub fn show(mut self, editor: &str, cwd: &str) -> io::Result<()> {
        use crossterm::terminal::{EnterAlternateScreen, LeaveAlternateScreen};
        crossterm::execute!(io::stdout(), EnterAlternateScreen)?;
        let mut sent = None;
        let result = self.run(editor, cwd, &mut sent);
        if let Some((id, tmux)) = sent {
            io::stdout().write_all(&crate::picture::forget(id, tmux))?;
        }
        crossterm::execute!(io::stdout(), LeaveAlternateScreen)?;
        result
    }

    fn run(&mut self, editor: &str, cwd: &str, sent: &mut Option<(u32, bool)>) -> io::Result<()> {
        use crossterm::terminal::{EnterAlternateScreen, LeaveAlternateScreen};
        let new = || ratatui::Terminal::new(ratatui::backend::CrosstermBackend::new(io::stdout()));
        let mut terminal = new()?;
        terminal.clear()?;
        let mut drawn = None;
        loop {
            let size = terminal.size()?;
            let want = self.want(Rect::new(0, 0, size.width, size.height), crate::cell_size());
            let seen = self.viewer.get(&want);
            let now = (seen.as_ref().map(|p| (p.id, p.ready)), self.path.clone(), self.top, self.left, size, self.said.clone());
            if drawn.as_ref() != Some(&now) {
                let sends = seen.as_ref().and_then(|p| Some((p.id, p.to_send()?)));
                let before = sent.take();
                if let Some((id, (data, tmux))) = &sends {
                    if before != Some((*id, *tmux)) {
                        io::stdout().write_all(data)?;
                    }
                    *sent = Some((*id, *tmux));
                }
                // (what another terminal drew over the cells goes only with the cells)
                if drawn.as_ref().is_some_and(|d| d.0 != now.0) {
                    terminal.clear()?;
                }
                let mut at = None;
                terminal.draw(|f| at = self.draw(seen.as_ref(), f.buffer_mut()))?;
                if let Some(data) = seen.as_ref().and_then(|p| p.to_write(at?)) {
                    io::stdout().write_all(&data)?;
                }
                if let Some((id, tmux)) = before.filter(|b| *sent != Some(*b)) {
                    io::stdout().write_all(&crate::picture::forget(id, tmux))?;
                }
                io::stdout().flush()?;
                // (drawing puts it back in its limits)
                drawn = Some((now.0, now.1, self.top, self.left, size, now.5));
            }
            if !crate::wake::poll_event(500)? {
                continue;
            }
            let event = crossterm::event::read()?;
            match event {
                Event::Key(k) if k.kind != KeyEventKind::Release => {
                    self.said = None;
                    if k.code == KeyCode::Char('e') && !self.path.is_dir() {
                        let command = crate::links::editor_command(editor, &self.path, None, None);
                        crossterm::execute!(io::stdout(), LeaveAlternateScreen)?;
                        crate::run_passthrough(&command, cwd);
                        crossterm::execute!(io::stdout(), EnterAlternateScreen)?;
                        terminal = new()?;
                        terminal.clear()?;
                        drawn = None;
                    } else if !self.key(k.code, k.modifiers) {
                        return Ok(());
                    }
                }
                Event::Mouse(m) if m.kind == MouseEventKind::ScrollDown => self.top += 3,
                Event::Mouse(m) if m.kind == MouseEventKind::ScrollUp => self.top = self.top.saturating_sub(3),
                Event::Resize(..) => {
                    terminal.autoresize()?;
                    drawn = None;
                }
                _ => {}
            }
        }
    }

    /// False: leave.
    fn key(&mut self, code: KeyCode, mods: KeyModifiers) -> bool {
        let ctrl = mods.contains(KeyModifiers::CONTROL);
        match code {
            KeyCode::Char('q') | KeyCode::Esc => return false,
            KeyCode::Char('c' | 'd') if ctrl => return false,
            // (the key that opened it closes it)
            KeyCode::Char('i') if mods.contains(KeyModifiers::ALT) => return false,
            KeyCode::Right if mods.contains(KeyModifiers::SHIFT) => self.left += 10,
            KeyCode::Left if mods.contains(KeyModifiers::SHIFT) => self.left = self.left.saturating_sub(10),
            KeyCode::Right | KeyCode::Char('n') => self.go(true),
            KeyCode::Left | KeyCode::Char('p') => self.go(false),
            KeyCode::Down | KeyCode::Char('j') => self.top += 1,
            KeyCode::Up | KeyCode::Char('k') => self.top = self.top.saturating_sub(1),
            KeyCode::PageDown | KeyCode::Char(' ') => self.top += self.page.saturating_sub(1).max(1),
            KeyCode::PageUp => self.top = self.top.saturating_sub(self.page.saturating_sub(1).max(1)),
            KeyCode::Home | KeyCode::Char('g') => self.top = 0,
            KeyCode::End | KeyCode::Char('G') => self.top = usize::MAX / 2,
            KeyCode::Enter if self.path.is_dir() => {
                let inside = std::fs::read_dir(&self.path).ok().and_then(|all| all.flatten().map(|e| plain(&e.path())).filter(|p| p.file_name().is_some_and(|n| !n.to_string_lossy().starts_with('.'))).min_by_key(|p| p.to_string_lossy().to_lowercase()));
                match inside {
                    Some(p) => {
                        let new = View::new(p, &Extras { images: self.images, preview_secrets: self.secrets, ..Extras::default() });
                        (self.path, self.beside, self.top, self.left) = (new.path, new.beside, 0, 0);
                    }
                    None => self.said = Some("it is empty".into()),
                }
            }
            KeyCode::Backspace => {
                if let Some(up) = self.path.parent().filter(|p| !p.as_os_str().is_empty()).map(Path::to_path_buf) {
                    let new = View::new(up, &Extras::default());
                    (self.path, self.beside, self.top, self.left) = (new.path, new.beside, 0, 0);
                }
            }
            _ => {}
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_arrows_go_through_the_folder() {
        let d = std::env::temp_dir().join(format!("brash-peek-view-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("sub")).unwrap();
        for n in ["b.txt", "a.txt", ".hidden"] {
            std::fs::write(d.join(n), "x\n".repeat(100)).unwrap();
        }
        let mut v = View::new(d.join("a.txt"), &Extras::default());
        assert_eq!(v.beside.len(), 3);
        v.key(KeyCode::Right, KeyModifiers::NONE);
        assert!(v.path.ends_with("b.txt"));
        v.key(KeyCode::Right, KeyModifiers::NONE);
        v.key(KeyCode::Right, KeyModifiers::NONE);
        assert!(v.path.ends_with("sub") && v.said.is_some());
        v.key(KeyCode::Enter, KeyModifiers::NONE);
        assert!(v.path.ends_with("sub"));
        v.key(KeyCode::Backspace, KeyModifiers::NONE);
        assert_eq!(v.path, d);
        assert!(!v.key(KeyCode::Char('q'), KeyModifiers::NONE));
        let _ = std::fs::remove_dir_all(&d);
    }
}

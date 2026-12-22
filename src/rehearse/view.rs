//! What a rehearsal would have changed, to keep it, keep some of it or throw it away.

use std::path::Path;

use crossterm::event::{KeyCode, KeyEvent};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Widget};

use super::{Change, Kind, Rehearsal};
use crate::ai::bold;
use crate::stage::{self, faint, Next, Out, Scene};

/// The biggest file whose lines are compared.
const MOST: u64 = 1 << 20;

pub struct View {
    of: Rehearsal,
    code: i32,
    changes: Vec<Change>,
    pub elsewhere: usize,
    wanted: Vec<bool>,
    chosen: usize,
    top: usize,
    page: usize,
    /// how far down the differences are read
    down: usize,
    /// those of the one chosen
    shown: Option<(usize, Vec<Line<'static>>)>,
    /// where it ran, if it is to be kept which command made each file
    pub origin: Option<String>,
}

impl View {
    pub fn new(of: Rehearsal, code: i32, changes: Vec<Change>, elsewhere: usize) -> View {
        let wanted = vec![true; changes.len()];
        View { of, code, changes, elsewhere, wanted, chosen: 0, top: 0, page: 1, down: 0, shown: None, origin: None }
    }

    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }

    pub fn command(&self) -> &str {
        &self.of.command
    }

    fn differences(&self, c: &Change) -> Vec<Line<'static>> {
        let say = |t: String| vec![Line::from(Span::styled(t, faint()))];
        let (real, new) = self.of.both(&c.path);
        let files = |n: usize| format!("{n} file{}", if n == 1 { "" } else { "s" });
        match c.kind {
            Kind::Date => return say("only its date would change".into()),
            Kind::Mode => {
                use std::os::unix::fs::PermissionsExt;
                let of = |p: &Path| std::fs::symlink_metadata(p).map_or("?".to_string(), |m| format!("{:03o}", m.permissions().mode() & 0o7777));
                return say(format!("permissions {} → {}", of(&real), of(&new)));
            }
            _ if c.dir => return say(format!("a folder with {} · {}", files(c.files), crate::impact::bytes(c.before.max(c.after)))),
            _ => {}
        }
        if c.before > MOST || c.after > MOST {
            return say(format!("{} → {}", crate::impact::bytes(c.before), crate::impact::bytes(c.after)));
        }
        if crate::peek::is_secret(&c.path) {
            return say("it keeps secrets: not shown".into());
        }
        let read = |p: &Path, is: bool| -> Option<String> {
            if !is {
                return Some(String::new());
            }
            if std::fs::symlink_metadata(p).ok()?.is_symlink() {
                return Some(format!("→ {}", std::fs::read_link(p).ok()?.display()));
            }
            String::from_utf8(std::fs::read(p).ok()?).ok().filter(|t| !t.contains('\0'))
        };
        let (Some(a), Some(b)) = (read(&real, c.kind != Kind::New), read(&new, c.kind != Kind::Gone)) else {
            return say(format!("not text · {} → {}", crate::impact::bytes(c.before), crate::impact::bytes(c.after)));
        };
        let clean = |t: &str| t.lines().map(crate::peek::clean).collect::<Vec<_>>().join("\n");
        let lines = crate::diff::report(&clean(&a), &clean(&b));
        if lines.is_empty() {
            return say(if a.is_empty() && b.is_empty() { "empty".into() } else { "only the ends of its lines are different".into() });
        }
        lines.iter().map(|l| crate::ui::ansi_line(l)).collect()
    }

    fn keep(&mut self) -> Next {
        let chosen: Vec<&Change> = self.changes.iter().zip(&self.wanted).filter(|c| *c.1).map(|c| c.0).collect();
        if chosen.is_empty() {
            return Next::Leave(Some(Out::Back(self.of.command.clone(), "nothing was kept".into())));
        }
        let kept = self.of.keep(&chosen);
        if let (Ok(_), Some(cwd)) = (&kept, &self.origin) {
            crate::origin::note(self.of.command.clone(), cwd.clone(), crate::origin::now() - 1_000_000_000, self.code, 1000);
        }
        Next::Leave(Some(match kept {
            Ok(left) if left.is_empty() => Out::Say(format!("done for real: {} change{}", chosen.len(), if chosen.len() == 1 { "" } else { "s" }), true),
            Ok(left) => Out::Say(format!("{} kept; not {}: it changed meanwhile", chosen.len() - left.len(), left.join(", ")), false),
            Err(e) => Out::Say(format!("it could not be finished: {e}"), false),
        }))
    }
}

fn mark(k: Kind) -> (&'static str, ratatui::style::Color) {
    let th = crate::theme::colors();
    match k {
        Kind::New => ("+", th.success),
        Kind::Changed => ("~", th.warn),
        Kind::Gone => ("−", th.error),
        Kind::Mode | Kind::Date => ("·", th.accent),
    }
}

impl Scene for View {
    fn draw(&mut self, area: Rect, buf: &mut Buffer) {
        let th = crate::theme::colors();
        let count = |k: &[Kind]| self.changes.iter().filter(|c| k.contains(&c.kind)).count();
        let ok = self.code == 0;
        let mut title = vec![
            Span::styled("rehearsal ", bold(th.accent)),
            Span::styled(if ok { "✓ " } else { "✗ " }, Style::default().fg(if ok { th.success } else { th.error })),
            Span::raw(crate::peek::cut(&crate::multiline::one_line(&self.of.command), (area.width as usize).saturating_sub(40).max(10))),
        ];
        if !ok {
            title.push(Span::styled(format!("  exit {}", self.code), Style::default().fg(th.error)));
        }
        let sums = format!("+{} ~{} −{}", count(&[Kind::New]), count(&[Kind::Changed, Kind::Mode, Kind::Date]), count(&[Kind::Gone]));
        stage::head(area, buf, title, &sums);
        let body = Rect::new(area.x, area.y + 2, area.width, area.height - 4);
        // (beside, or under if it is narrow)
        let wide = area.width >= 100;
        let names = self.changes.iter().map(|c| c.path.to_string_lossy().chars().count()).max().unwrap_or(0) as u16 + 20;
        let (list, text) = if wide {
            let w = names.clamp(36, area.width * 45 / 100);
            (Rect { width: w, ..body }, Rect { x: body.x + w + 2, width: body.width - w - 3, ..body })
        } else {
            let h = (self.changes.len() as u16).clamp(2, body.height / 2);
            (Rect { height: h, ..body }, Rect { y: body.y + h + 1, height: body.height - h - 1, x: body.x + 1, width: body.width - 2 })
        };
        if wide {
            (body.y..body.bottom()).for_each(|y| {
                buf[(list.right(), y)].set_symbol("│").set_fg(th.border);
            });
        } else {
            stage::rule(area, list.bottom(), buf, th.border);
        }
        self.page = list.height as usize;
        self.top = self.top.clamp((self.chosen + 1).saturating_sub(self.page), self.chosen);
        for (k, c) in self.changes.iter().enumerate().skip(self.top).take(self.page) {
            let y = list.y + (k - self.top) as u16;
            if k == self.chosen {
                stage::lit(Rect::new(list.x, y, list.width, 1), buf);
            }
            let (sign, color) = mark(c.kind);
            let about = if c.dir && c.files > 0 {
                format!("{} file{}", c.files, if c.files == 1 { "" } else { "s" })
            } else if matches!(c.kind, Kind::Mode | Kind::Date) {
                (if c.kind == Kind::Mode { "permissions" } else { "date" }).to_string()
            } else {
                crate::impact::bytes(if c.kind == Kind::Gone { c.before } else { c.after })
            };
            let on = self.wanted[k];
            let room = (list.width as usize).saturating_sub(about.chars().count() + 8);
            let name = crate::peek::cut(&format!("{}{}", c.path.display(), if c.dir { "/" } else { "" }), room);
            let style = if on { Style::default().fg(color) } else { faint() };
            Paragraph::new(Line::from(vec![Span::styled(if on { " ● " } else { " ○ " }, style), Span::styled(format!("{sign} "), style), Span::styled(name, if on { Style::default() } else { faint() })])).render(Rect::new(list.x, y, list.width, 1), buf);
            Paragraph::new(Line::from(Span::styled(format!("{about} "), faint())).right_aligned()).render(Rect::new(list.x, y, list.width, 1), buf);
        }
        if self.shown.as_ref().is_none_or(|s| s.0 != self.chosen) {
            self.shown = self.changes.get(self.chosen).map(|c| (self.chosen, self.differences(c)));
        }
        if let Some((_, lines)) = &self.shown {
            self.down = self.down.min(lines.len().saturating_sub(1));
            let seen: Vec<Line> = lines.iter().skip(self.down).take(text.height as usize).cloned().collect();
            Paragraph::new(seen).render(text, buf);
        }
        let wanted = self.wanted.iter().filter(|w| **w).count();
        if self.elsewhere > 0 {
            let note = format!(" it also wrote {} file{} out of here, in your home: not kept ", self.elsewhere, if self.elsewhere == 1 { "" } else { "s" });
            Paragraph::new(Line::from(Span::styled(crate::peek::cut(&note, area.width as usize), faint())).right_aligned()).render(Rect::new(area.x, area.bottom() - 2, area.width, 1), buf);
        }
        let does = if wanted == self.changes.len() { "do it for real".to_string() } else { format!("keep {wanted} of {}", self.changes.len()) };
        stage::foot(area, buf, &[("⏎", &does), ("esc", "throw it away"), ("space", "this one, or not"), ("a", "all, none"), ("← →", "read the changes")]);
    }

    fn key(&mut self, key: KeyEvent) -> Next {
        let last = self.changes.len().saturating_sub(1);
        let before = self.chosen;
        match key.code {
            KeyCode::Enter => return self.keep(),
            _ if stage::leaves(&key) => return Next::Leave(Some(Out::Back(self.of.command.clone(), "thrown away: nothing has changed".into()))),
            KeyCode::Down | KeyCode::Char('j') => self.chosen = (self.chosen + 1).min(last),
            KeyCode::Up | KeyCode::Char('k') => self.chosen = self.chosen.saturating_sub(1),
            KeyCode::PageDown => self.chosen = (self.chosen + self.page).min(last),
            KeyCode::PageUp => self.chosen = self.chosen.saturating_sub(self.page),
            KeyCode::Home => self.chosen = 0,
            KeyCode::End => self.chosen = last,
            KeyCode::Right | KeyCode::Char('l') => self.down += 10,
            KeyCode::Left | KeyCode::Char('h') => self.down = self.down.saturating_sub(10),
            KeyCode::Char(' ') => {
                if let Some(w) = self.wanted.get_mut(self.chosen) {
                    *w = !*w;
                }
                self.chosen = (self.chosen + 1).min(last);
            }
            KeyCode::Char('a') => {
                let on = !self.wanted.iter().all(|w| *w);
                self.wanted.fill(on);
            }
            _ => {}
        }
        if self.chosen != before {
            self.down = 0;
        }
        Next::Stay
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{lab, rehearse};
    use super::*;

    #[test]
    fn some_of_it_is_kept_and_the_rest_thrown_away() {
        let d = lab("view");
        let Some((r, code)) = rehearse(&d, "echo more >> a; rm b; echo x > new") else { return };
        let base = r.base.clone();
        let (changes, elsewhere) = r.changes();
        let mut v = View::new(r, code, changes, elsewhere);
        for w in [70, 140] {
            let text = stage::drawn(&mut v, w, 20);
            assert!(text.contains("+1 ~1 −1") && text.contains("● ~ a") && text.contains("+ more") && text.contains("do it for real"), "{text}");
        }
        // not the second one (`b`, that would be gone)
        stage::press(&mut v, KeyCode::Down);
        stage::press(&mut v, KeyCode::Char(' '));
        assert!(stage::drawn(&mut v, 100, 20).contains("keep 2 of 3"));
        let Next::Leave(Some(Out::Say(said, true))) = stage::press(&mut v, KeyCode::Enter) else { panic!() };
        assert_eq!(said, "done for real: 2 changes");
        assert_eq!(std::fs::read_to_string(d.join("a")).unwrap(), "one\nmore\n");
        assert!(d.join("b").exists() && d.join("new").exists());
        drop(v);
        assert!(!base.exists());
        let _ = std::fs::remove_dir_all(&d);
    }
}

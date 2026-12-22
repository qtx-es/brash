//! `brash-river`: the day as a river. Each hour is a stretch, as wide as what ran in it, with the color of each project; what
//! failed is red. The arrows go from one command to the next.

use crossterm::event::{KeyCode, KeyEvent};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Widget};

use crate::ai::bold;
use crate::recall::Run;
use crate::stage::{self, faint, Next, Out, Scene};

const HOUR: u64 = 3600;
const BARS: [&str; 9] = [" ", "▁", "▂", "▃", "▄", "▅", "▆", "▇", "█"];

pub struct View {
    runs: Vec<Run>,
    /// the project of each: the top of its repository, or its directory
    place: Vec<String>,
    /// how many days back
    back: i64,
    /// those of the day that is seen, as positions in `runs`
    day: Vec<usize>,
    chosen: usize,
    first_hour: u64,
    top: usize,
    /// where each one was drawn: row, columns
    drawn: Vec<(u16, u16, u16, usize)>,
}

/// The beginning of the day `back` days before the one of `now`, and of the next one, as the clock of here says.
fn day_of(now: u64, back: i64) -> (u64, u64) {
    let at = |days: i64| {
        // SAFETY: `tm` is plain data; `localtime_r` fills it in and `mktime` reads it
        unsafe {
            let t = now as libc::time_t;
            let mut tm: libc::tm = std::mem::zeroed();
            libc::localtime_r(&t, &mut tm);
            (tm.tm_hour, tm.tm_min, tm.tm_sec, tm.tm_isdst) = (0, 0, 0, -1);
            tm.tm_mday -= days as i32;
            libc::mktime(&mut tm).max(0) as u64
        }
    };
    (at(back), at(back - 1))
}

fn clock(at: u64, format: &str) -> String {
    let Ok(f) = std::ffi::CString::new(format) else { return String::new() };
    let mut buf = [0u8; 64];
    // SAFETY: as before; `strftime` writes at most what the buffer has
    let n = unsafe {
        let t = at as libc::time_t;
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        libc::strftime(buf.as_mut_ptr().cast(), buf.len(), f.as_ptr(), &tm)
    };
    String::from_utf8_lossy(&buf[..n]).into_owned()
}

fn began(r: &Run) -> u64 {
    r.at.saturating_sub(r.ms / 1000)
}

impl View {
    pub fn new(runs: Vec<Run>) -> View {
        let mut known = std::collections::HashMap::new();
        let place = runs.iter().map(|r| known.entry(r.cwd.clone()).or_insert_with(|| crate::git::repo_top(&r.cwd).map_or(r.cwd.clone(), |t| t.to_string_lossy().into_owned())).clone()).collect();
        let mut v = View { runs, place, back: 0, day: Vec::new(), chosen: 0, first_hour: 0, top: 0, drawn: Vec::new() };
        v.open(0);
        // (nothing today yet: the last day there was something)
        if v.day.is_empty() {
            v.go(1);
        }
        v
    }

    fn open(&mut self, back: i64) {
        let (from, to) = day_of(crate::recall::now(), back);
        self.back = back;
        self.day = (0..self.runs.len()).filter(|&i| (from..to).contains(&self.runs[i].at)).collect();
        self.day.sort_by_key(|&i| began(&self.runs[i]));
        self.chosen = self.day.len().saturating_sub(1);
        // (one that began the day before is at the edge)
        self.first_hour = self.day.first().map_or(from, |&i| began(&self.runs[i]).max(from));
        self.first_hour -= (self.first_hour - from) % HOUR;
        self.top = usize::MAX;
    }

    /// To the next day with something, `step` days back (or forward).
    fn go(&mut self, step: i64) -> bool {
        let oldest = self.runs.iter().map(|r| r.at).min().unwrap_or(0);
        let mut back = self.back + step;
        while back >= 0 && day_of(crate::recall::now(), back).1 > oldest {
            let (from, to) = day_of(crate::recall::now(), back);
            if self.runs.iter().any(|r| (from..to).contains(&r.at)) {
                self.open(back);
                return true;
            }
            back += step;
        }
        false
    }

    fn here(&self) -> Option<&Run> {
        self.day.get(self.chosen).map(|&i| &self.runs[i])
    }

    fn color(&self, i: usize) -> Color {
        if self.runs[i].code != 0 { crate::theme::colors().error } else { stage::hue(&self.place[i]) }
    }

    /// The command nearest to a moment.
    fn nearest(&self, at: u64) -> usize {
        (0..self.day.len()).min_by_key(|&k| began(&self.runs[self.day[k]]).abs_diff(at)).unwrap_or(0)
    }

    pub fn is_empty(&self) -> bool {
        self.day.is_empty()
    }
}

/// A time as it is said: `2h 5m`.
fn long(ms: u64) -> String {
    let m = ms / 60_000;
    match m {
        0 => crate::progress::brief(ms),
        1..=59 => format!("{m}m"),
        _ => format!("{}h {}m", m / 60, m % 60),
    }
}

impl Scene for View {
    fn draw(&mut self, area: Rect, buf: &mut Buffer) {
        let th = crate::theme::colors();
        let (day, _) = day_of(crate::recall::now(), self.back);
        let name = match self.back {
            0 => "today".to_string(),
            1 => "yesterday".to_string(),
            _ => clock(day, "%A %d %B"),
        };
        let total: u64 = self.day.iter().map(|&i| self.runs[i].ms).sum();
        let bad = self.day.iter().filter(|&&i| self.runs[i].code != 0).count();
        let about = format!("{} commands · {} running · {bad} failed", self.day.len(), long(total));
        stage::head(area, buf, vec![Span::styled("river ", bold(th.accent)), Span::raw(name)], &about);

        let foot = 4;
        let body = Rect::new(area.x + 7, area.y + 2, area.width - 8, area.height - 3 - foot);
        let width = u64::from(body.width.max(1));
        let last = self.day.iter().map(|&i| self.runs[i].at).max().unwrap_or(day);
        let hours = ((last.saturating_sub(self.first_hour)) / HOUR + 1) as usize;
        // two rows an hour, if there is room: the river is wider where more ran
        let tall = if hours * 3 <= body.height as usize { 2 } else { 1 };
        let each = if hours * (tall + 1) <= body.height as usize { tall + 1 } else { tall };
        let page = (body.height as usize / each).max(1);
        let hour_here = self.here().map_or(0, |r| (began(r).saturating_sub(self.first_hour) / HOUR) as usize);
        self.top = self.top.min(hours.saturating_sub(page)).clamp((hour_here + 1).saturating_sub(page), hour_here);
        self.drawn.clear();

        // how busy each cell is: how much of it was running, and how many began in it
        let cells = hours * width as usize;
        let cell = |at: u64| ((at.saturating_sub(self.first_hour)) * width / HOUR) as usize;
        let mut busy = vec![0f32; cells];
        let mut whose: Vec<Option<usize>> = vec![None; cells];
        for (k, &i) in self.day.iter().enumerate() {
            let r = &self.runs[i];
            let (a, b) = (cell(began(r)).min(cells - 1), cell(r.at).min(cells - 1));
            for c in a..=b {
                busy[c] += if b > a { 1.6 } else { 1.0 };
                // (what failed is not covered by what came after)
                if whose[c].is_none_or(|w| self.runs[self.day[w]].code == 0) || k == self.chosen {
                    whose[c] = Some(k);
                }
            }
        }
        // and softly down at its sides, as water does
        let flow: Vec<f32> = (0..cells).map(|c| (0..=3usize).map(|d| [1.0, 0.55, 0.28, 0.12][d] * busy.get(c + d).copied().unwrap_or(0.0).max(if c >= d { busy[c - d] } else { 0.0 })).fold(0.0, f32::max)).collect();
        let near = |c: usize| (0..=3usize).flat_map(|d| [c.checked_sub(d), Some(c + d)]).flatten().find_map(|x| whose.get(x).copied().flatten());
        let water = crate::look::mix(crate::look::terminal_background(), crate::look::rgb_of(th.border).unwrap_or(th.border), 0.55);
        for h in (self.top..hours).take(page) {
            let y = body.y + ((h - self.top) * each) as u16;
            let label = clock(self.first_hour + h as u64 * HOUR, "%H:%M");
            Paragraph::new(Span::styled(label, faint())).render(Rect::new(area.x + 1, y + tall as u16 - 1, 5, 1), buf);
            for x in 0..width as usize {
                let c = h * width as usize + x;
                let level = (flow[c] / 3.0).sqrt().min(1.0) * 8.0 * tall as f32;
                let color = near(c).map_or(water, |k| self.color(self.day[k]));
                let color = if whose[c].is_none() { crate::look::mix(water, crate::look::rgb_of(color).unwrap_or(color), (flow[c]).min(1.0)) } else { color };
                for row in 0..tall {
                    // from the lower row up
                    let part = (level - 8.0 * row as f32).clamp(0.0, 8.0);
                    let at = &mut buf[(body.x + x as u16, y + (tall - 1 - row) as u16)];
                    if part >= 0.5 {
                        at.set_symbol(BARS[part.round() as usize]).set_fg(color);
                    } else if row == 0 {
                        at.set_symbol("▁").set_fg(water);
                    }
                }
                if let Some(k) = whose[c] {
                    self.drawn.push((y, body.x + x as u16, tall as u16, k));
                }
            }
        }
        // the one chosen: a mark over its cells
        if let Some(r) = self.here() {
            let (a, b) = (cell(began(r)), cell(r.at));
            for c in a..=b.min(cells.saturating_sub(1)) {
                let (h, x) = (c / width as usize, (c % width as usize) as u16);
                if h >= self.top && h < self.top + page {
                    let y = body.y + ((h - self.top) * each) as u16;
                    for row in 0..tall as u16 {
                        let at = &mut buf[(body.x + x, y + row)];
                        at.set_bg(crate::look::mix(crate::look::terminal_background(), crate::look::rgb_of(th.warn).unwrap_or(th.warn), 0.45));
                    }
                    let at = &mut buf[(body.x + x, y + tall as u16 - 1)];
                    at.modifier.insert(Modifier::BOLD);
                }
            }
        }

        // what it is
        stage::rule(area, area.bottom() - foot, buf, th.border);
        let row = |k: u16| Rect::new(area.x + 1, area.bottom() - foot + k, area.width - 2, 1);
        match self.day.get(self.chosen) {
            Some(&i) => {
                let r = &self.runs[i];
                let ok = r.code == 0;
                let head = Line::from(vec![
                    Span::styled(clock(began(r), "%H:%M  "), bold(th.warn)),
                    Span::styled(if ok { "✓ " } else { "✗ " }, Style::default().fg(if ok { th.success } else { th.error })),
                    Span::raw(crate::peek::cut(&crate::multiline::one_line(&r.command), (area.width as usize).saturating_sub(12))),
                ]);
                Paragraph::new(head).render(row(1), buf);
                let code = if ok { String::new() } else { format!(" · exit {}", r.code) };
                let branch = if r.branch.is_empty() { String::new() } else { format!(" · {}", r.branch) };
                let about = vec![Span::styled("       ■ ", Style::default().fg(stage::hue(&self.place[i]))), Span::styled(format!("{}{branch} · {}{code} · {} of {}", crate::board::short_dir(&r.cwd), crate::progress::brief(r.ms), self.chosen + 1, self.day.len()), faint())];
                Paragraph::new(Line::from(about)).render(row(2), buf);
            }
            None => Paragraph::new(Span::styled("nothing ran that day", faint())).render(row(1), buf),
        }
        stage::foot(area, buf, &[("← →", "one command"), ("↑ ↓", "an hour"), ("p n", "the day before, after"), ("f", "the next that failed"), ("⏎", "to the line"), ("q", "leave")]);
    }

    fn key(&mut self, key: KeyEvent) -> Next {
        let last = self.day.len().saturating_sub(1);
        match key.code {
            _ if stage::leaves(&key) => return Next::Leave(None),
            KeyCode::Right | KeyCode::Char('l') if self.chosen < last => self.chosen += 1,
            // (at the edge, the river goes on in the other day)
            KeyCode::Right | KeyCode::Char('l') if self.back > 0 => {
                if self.go(-1) {
                    self.chosen = 0;
                }
            }
            KeyCode::Left | KeyCode::Char('h') if self.chosen > 0 => self.chosen -= 1,
            KeyCode::Left | KeyCode::Char('h') | KeyCode::Char('p') | KeyCode::PageUp => {
                self.go(1);
            }
            KeyCode::Char('n') | KeyCode::PageDown if self.back > 0 => {
                self.go(-1);
            }
            KeyCode::Up | KeyCode::Char('k') | KeyCode::Down | KeyCode::Char('j') => {
                let up = matches!(key.code, KeyCode::Up | KeyCode::Char('k'));
                if let Some(at) = self.here().map(began) {
                    let to = self.nearest(if up { at.saturating_sub(HOUR) } else { at + HOUR });
                    // (an hour with nothing is jumped over)
                    self.chosen = if to != self.chosen { to } else if up { to.saturating_sub(1) } else { (to + 1).min(last) };
                }
            }
            KeyCode::Home => self.chosen = 0,
            KeyCode::End => self.chosen = last,
            KeyCode::Char('f') => {
                let n = self.day.len();
                if let Some(k) = (1..=n).map(|d| (self.chosen + d) % n).find(|&k| self.runs[self.day[k]].code != 0) {
                    self.chosen = k;
                }
            }
            KeyCode::Enter => return Next::Leave(self.here().map(|r| Out::Line(r.command.clone()))),
            _ => {}
        }
        Next::Stay
    }

    fn click(&mut self, x: u16, y: u16) {
        let near = self.drawn.iter().filter(|d| y >= d.0 && y < d.0 + d.2).min_by_key(|d| d.1.abs_diff(x)).filter(|d| d.1.abs_diff(x) < 6);
        if let Some(k) = near.map(|d| d.3) {
            self.chosen = k;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view() -> View {
        let (today, _) = day_of(crate::recall::now(), 0);
        let (before, _) = day_of(crate::recall::now(), 3);
        let run = |at: u64, code, ms, command: &str| Run { at, code, ms, branch: "main".into(), cwd: "/tmp".into(), command: command.into() };
        View::new(vec![run(before + 9 * HOUR, 0, 10, "of another day"), run(today + 10, 0, 5, "first"), run(today + 20 * 60, 0, 600_000, "cargo build"), run(today + 25 * 60, 2, 100, "bad one"), run(today + 3 * HOUR + 60, 0, 100, "last")])
    }

    #[test]
    fn the_day_goes_from_one_command_to_another() {
        let mut v = view();
        assert_eq!((v.day.len(), v.here().unwrap().command.as_str()), (4, "last"));
        for (w, h) in [(40, 12), (100, 30), (200, 50)] {
            let t = stage::drawn(&mut v, w, h);
            assert!(t.contains("today") && t.contains("✓ last") && t.contains("00:00"), "{t}");
        }
        stage::press(&mut v, KeyCode::Char('f'));
        assert_eq!(v.here().unwrap().command, "bad one");
        assert!(stage::drawn(&mut v, 100, 30).contains("exit 2"));
        stage::press(&mut v, KeyCode::Left);
        assert!(matches!(stage::press(&mut v, KeyCode::Enter), Next::Leave(Some(Out::Line(c))) if c == "cargo build"));
        // back from the first one is the last day with something, and forward comes here again
        stage::press(&mut v, KeyCode::Home);
        stage::press(&mut v, KeyCode::Left);
        assert_eq!((v.back, v.here().unwrap().command.as_str()), (3, "of another day"));
        stage::press(&mut v, KeyCode::Char('p'));
        assert_eq!(v.back, 3);
        stage::press(&mut v, KeyCode::Right);
        assert_eq!((v.back, v.here().unwrap().command.as_str()), (0, "first"));
        stage::press(&mut v, KeyCode::Down);
        assert_ne!(v.here().unwrap().command, "first");
    }

    #[test]
    fn a_click_takes_the_one_that_is_there() {
        let mut v = view();
        stage::drawn(&mut v, 100, 30);
        let &(y, x, _, k) = v.drawn.iter().find(|d| d.3 == 0).unwrap();
        v.click(x, y);
        assert_eq!(v.chosen, k);
        v.click(0, 0);
        assert_eq!(v.chosen, k);
        assert_eq!((long(500), long(90_000).as_str(), long(7_500_000).as_str()), ("500ms".to_string(), "1m", "2h 5m"));
        assert!(View::new(Vec::new()).is_empty());
        stage::drawn(&mut View::new(Vec::new()), 80, 24);
    }
}

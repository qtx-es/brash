//! The frame around the terminal (`frame`): a line above and another below, or all around, that says how things are.
//!
//! brash draws as if the terminal were the inside of the frame (`SafeBackend::inside`, `size`, `at`), so the rest of it knows
//! nothing of it. A program that takes the screen gets all of it: the frame goes (`lift`) and comes back (`put_back`).
//! It needs `fixed_bar`: with the row above still, what scrolls does not go to the terminal's own scrollback.

use std::io::{self, Write};
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU8, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use crossterm::event::{Event, MouseEventKind};
use ratatui::backend::{Backend, CrosstermBackend};
use ratatui::buffer::{Buffer, Cell};
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::Line;
use ratatui::widgets::Widget;

use crate::app::App;
use crate::config::Config;
use crate::extras::Around;

/// What is around now (0: nothing, 1: lines, 2: all of it), and if it is put away while a program has the screen.
static KIND: AtomicU8 = AtomicU8::new(0);
static AWAY: AtomicBool = AtomicBool::new(false);
/// The size of the terminal it was made for.
static WHOLE: (AtomicU16, AtomicU16) = (AtomicU16::new(0), AtomicU16::new(0));

type Placed = (u16, u16, Cell);
/// Its cells as they are on the screen (empty: it has to be painted whole).
static PAINTED: Mutex<Vec<Placed>> = Mutex::new(Vec::new());

/// How long it is red after a failure.
const SORRY: Duration = Duration::from_millis(2500);
/// With fewer rows than these there is none.
const ROWS: u16 = 12;

fn painted() -> std::sync::MutexGuard<'static, Vec<Placed>> {
    PAINTED.lock().unwrap_or_else(|e| e.into_inner())
}

/// The columns and rows it takes at each side.
pub fn inset() -> (u16, u16) {
    match KIND.load(Ordering::Relaxed) {
        _ if AWAY.load(Ordering::Relaxed) => (0, 0),
        0 => (0, 0),
        1 => (0, 1),
        _ => (1, 1),
    }
}

pub fn on() -> bool {
    inset() != (0, 0)
}

fn less((cols, rows): (u16, u16)) -> (u16, u16) {
    let (dx, dy) = inset();
    (cols.saturating_sub(2 * dx), rows.saturating_sub(2 * dy))
}

/// The room inside it (all the terminal, if there is none).
pub fn size() -> io::Result<(u16, u16)> {
    crossterm::terminal::size().map(less)
}

/// Where the cell `x`, `y` of the inside is.
pub fn at(x: u16, y: u16) -> crossterm::cursor::MoveTo {
    let (dx, dy) = inset();
    crossterm::cursor::MoveTo(x + dx, y + dy)
}

/// The kind of frame there is to be in a terminal of this size.
fn wanted(config: &Config, (cols, rows): (u16, u16), tmux: bool) -> u8 {
    let o = &config.extras;
    if !config.fixed_bar || (tmux && !o.frame_tmux) || usize::from(cols) < o.frame_below.max(20) || rows < ROWS {
        return 0;
    }
    match o.frame {
        Around::Off => 0,
        Around::Lines => 1,
        Around::Full => 2,
    }
}

fn in_tmux() -> bool {
    std::env::var_os("TMUX").is_some_and(|v| !v.is_empty())
}

/// Make it for a terminal of this size; the room that is left inside.
pub fn fit(config: &Config, whole: (u16, u16)) -> (u16, u16) {
    KIND.store(wanted(config, whole, in_tmux()), Ordering::Relaxed);
    WHOLE.0.store(whole.0, Ordering::Relaxed);
    WHOLE.1.store(whole.1, Ordering::Relaxed);
    forget();
    less(whole)
}

/// The options changed, and it has to be another (or none).
pub fn is_another(config: &Config) -> bool {
    let whole = (WHOLE.0.load(Ordering::Relaxed), WHOLE.1.load(Ordering::Relaxed));
    KIND.load(Ordering::Relaxed) != wanted(config, whole, in_tmux())
}

/// It is not on the screen any more: the next time it is painted whole.
pub fn forget() {
    painted().clear();
}

/// The sides of these rows of the terminal, as they were painted (what scrolls takes them along).
pub fn sides(rows: std::ops::Range<u16>) -> Vec<Placed> {
    let last = WHOLE.0.load(Ordering::Relaxed).saturating_sub(1);
    painted().iter().filter(|(x, y, _)| rows.contains(y) && (*x == 0 || *x == last)).cloned().collect()
}

/// A mouse event as the inside sees it. A press on the frame itself is on nothing.
pub fn inside(event: Event) -> Event {
    let Event::Mouse(mut m) = event else { return event };
    if on() {
        let ((dx, dy), (cols, rows)) = (inset(), size().unwrap_or((u16::MAX, u16::MAX)));
        let out = m.column < dx || m.row < dy || m.column >= cols.saturating_add(dx) || m.row >= rows.saturating_add(dy);
        if out && matches!(m.kind, MouseEventKind::Down(_)) {
            m.kind = MouseEventKind::Moved;
        }
        m.column = m.column.saturating_sub(dx).min(cols.saturating_sub(1));
        m.row = m.row.saturating_sub(dy).min(rows.saturating_sub(1));
    }
    Event::Mouse(m)
}

// ── a program takes the screen ──────────────────────────────────────────────

/// Take it off the screen, for a program that writes on it from row `top` of the inside: what is above moves to the edges
/// of the terminal. Until `back`, the inside is all the terminal.
pub fn lift(top: u16) -> io::Result<()> {
    let bytes = lifted(top, crossterm::terminal::size()?.0, inset());
    AWAY.store(true, Ordering::Relaxed);
    forget();
    let mut out = io::stdout();
    out.write_all(bytes.as_bytes())?;
    out.flush()
}

fn lifted(top: u16, cols: u16, (dx, _): (u16, u16)) -> String {
    // the bar and the line below, then the line above
    let mut s = format!("\x1b[{};1H\x1b[J\x1b[1;1H\x1b[M", top + 2);
    if dx > 0 {
        for y in 1..=top {
            s.push_str(&format!("\x1b[{y};1H\x1b[P\x1b[{y};{}H\x1b[K", cols.saturating_sub(1).max(1)));
        }
    }
    s + &format!("\x1b[{};1H", top + 1)
}

/// The program ended: there is a frame again, if it fits (the size may be another).
pub fn back(config: &Config) -> io::Result<(u16, u16)> {
    AWAY.store(false, Ordering::Relaxed);
    Ok(fit(config, crossterm::terminal::size()?))
}

/// After `back`: make room for the frame around what the program left on the screen, with the cursor at `x`, `y` of the
/// terminal, and for `bar` rows below. The row of the inside where the bar goes.
pub fn put_back((x, y): (u16, u16), bar: u16) -> io::Result<u16> {
    let (bytes, top) = put((x, y), bar, crossterm::terminal::size()?.1, inset());
    let mut out = io::stdout();
    out.write_all(bytes.as_bytes())?;
    out.flush()?;
    Ok(top)
}

fn put((x, y): (u16, u16), bar: u16, rows: u16, (dx, _): (u16, u16)) -> (String, u16) {
    // the rows that are written (a line that did not end is one more)
    let written = y + u16::from(x > 0);
    // they go between the line above and the bar; what does not fit goes up, to the terminal's scrollback
    let room = rows.saturating_sub(2 + bar);
    let over = written.saturating_sub(room);
    let mut s = String::new();
    if over > 0 {
        s.push_str(&format!("\x1b[{rows};1H{}", "\n".repeat(over as usize)));
    }
    let top = written - over;
    s.push_str("\x1b[1;1H\x1b[L");
    if dx > 0 {
        for y in 2..top + 2 {
            s.push_str(&format!("\x1b[{y};1H\x1b[@"));
        }
    }
    (s + &format!("\x1b[{};1H\x1b[J", top + 2), top)
}

// ── how it looks ────────────────────────────────────────────────────────────

/// What it shows now.
struct Shown {
    kind: u8,
    /// how much of it is full (0 to 100)
    progress: Option<f32>,
    /// the color it leans to, and how much
    lean: Option<(Color, f32)>,
    titles: [Option<crate::prompt::Prompt>; 6],
    /// the rows where a line of the bar reaches the sides, and its sign at each one
    joins: Vec<(u16, [String; 2])>,
}

/// The sign where the line `arm` of the bar meets the side `side`, at the left or at the right. None if what is there is
/// not a line (a title).
fn joint(side: &str, arm: &str, left: bool) -> Option<&'static str> {
    let (l, r) = match (side, arm) {
        (_, a) if !matches!(a, "─" | "╌" | "╸" | "━" | "═") => return None,
        ("┃", "━" | "═") => ("┣", "┫"),
        ("┃", _) => ("┠", "┨"),
        ("║", "━" | "═") => ("╠", "╣"),
        ("║", _) => ("╟", "╢"),
        (_, "━") => ("┝", "┥"),
        (_, "═") => ("╞", "╡"),
        _ => ("├", "┤"),
    };
    Some(if left { l } else { r })
}

/// Its cells, by rows, for a terminal of `cols` by `rows`.
fn cells(shown: &Shown, cols: u16, rows: u16) -> Vec<Placed> {
    if shown.kind == 0 || cols < 4 || rows < 3 {
        return Vec::new();
    }
    let th = crate::theme::colors();
    let set = crate::look::get().border.to_border_set();
    let (right, bottom) = (cols - 1, rows - 1);
    let full = shown.kind == 2;
    // the way the progress goes: with the clock, from the corner above at the left (two lines: first the one above)
    let mut path: Vec<(u16, u16)> = (0..cols).map(|x| (x, 0)).collect();
    if full {
        path.extend((1..bottom).map(|y| (right, y)));
        path.extend((0..cols).rev().map(|x| (x, bottom)));
        path.extend((1..bottom).rev().map(|y| (0, y)));
    } else {
        path.extend((0..cols).map(|x| (x, bottom)));
    }
    let done = shown.progress.map_or(0, |p| (path.len() as f32 * p.clamp(0.0, 100.0) / 100.0).round() as usize);
    let length = path.len();
    let mut all: Vec<Placed> = path
        .into_iter()
        .enumerate()
        .map(|(i, (x, y))| {
            let sign = match (x, y) {
                (0, 0) if full => (set.top_left, "┏"),
                (x, 0) if full && x == right => (set.top_right, "┓"),
                (0, y) if full && y == bottom => (set.bottom_left, "┗"),
                (x, y) if full && x == right && y == bottom => (set.bottom_right, "┛"),
                (_, 0) => (set.horizontal_top, "━"),
                (_, y) if y == bottom => (set.horizontal_bottom, "━"),
                _ => (set.vertical_left, "┃"),
            };
            // (only the sides: the corners and the lines are not of the bar)
            let arms = shown.joins.iter().find(|(row, _)| full && *row == y && y > 0 && y < bottom).map(|(_, arms)| arms);
            let joined = |side: &'static str| arms.and_then(|a| joint(side, &a[usize::from(x > 0)], x == 0)).unwrap_or(side);
            let sign = (joined(sign.0), joined(sign.1));
            let mut color = crate::look::along(usize::from(x), usize::from(cols)).unwrap_or(th.border);
            if let Some((to, much)) = shown.lean {
                color = crate::look::mix(crate::look::rgb_of(color).unwrap_or(color), crate::look::rgb_of(to).unwrap_or(to), much);
            }
            let mut cell = Cell::default();
            if i < done {
                cell.set_symbol(sign.1).set_fg(crate::look::mix(th.accent, th.success, i as f32 / length as f32));
            } else {
                cell.set_symbol(sign.0).set_fg(color);
            }
            (x, y, cell)
        })
        .collect();
    all.sort_by_key(|(x, y, _)| (*y, *x));
    for (i, title) in shown.titles.iter().enumerate() {
        if let Some(title) = title {
            write_title(&mut all, title, i, cols, bottom);
        }
    }
    all
}

/// Title `i` (left, center, right, above and then below) over its line, with a space at each side.
fn write_title(all: &mut Vec<Placed>, title: &crate::prompt::Prompt, i: usize, cols: u16, bottom: u16) {
    let mut spans = crate::ui::prompt_spans(title);
    spans.insert(0, " ".into());
    spans.push(" ".into());
    let line = Line::from(spans);
    // (a third of the line for each at most, so that they do not meet)
    let width = (line.width() as u16).min((cols - 4) / 3);
    if width < 3 {
        return;
    }
    let x = match i % 3 {
        0 => 2,
        1 => (cols - width) / 2,
        _ => cols - 2 - width,
    };
    let area = Rect::new(x, if i < 3 { 0 } else { bottom }, width, 1);
    let mut buf = Buffer::empty(area);
    buf.set_style(area, Style::default());
    line.render(area, &mut buf);
    all.retain(|(cx, cy, _)| *cy != area.y || !(area.left()..area.right()).contains(cx));
    // (what a wide character covers is not written: it would cut it)
    let mut covered = 0;
    for x in area.left()..area.right() {
        let mut cell = buf[(x, area.y)].clone();
        if covered > 0 {
            covered -= 1;
            continue;
        }
        if crate::safe_backend::clean_symbol(cell.symbol()) != cell.symbol() || cell.symbol() == "\u{a0}" {
            cell.set_symbol(" ");
        }
        covered = ratatui::text::Span::raw(cell.symbol()).width().saturating_sub(1);
        all.push((x, area.y, cell));
    }
    all.sort_by_key(|(x, y, _)| (*y, *x));
}

impl App {
    /// To what color the frame leans: a failure for a moment, then where one has to be careful, then the mood of the bar.
    fn frame_lean(&self) -> Option<(Color, f32)> {
        let th = crate::theme::colors();
        if self.config.extras.frame_state {
            if let Some(since) = self.failed_at.map(|t| t.elapsed()).filter(|e| *e < SORRY) {
                let left = 1.0 - since.as_secs_f32() / SORRY.as_secs_f32();
                // (in steps: it is written only when it changes)
                return Some((th.error, if self.config.animations { (left * 12.0).ceil() / 12.0 } else { 1.0 }));
            }
            // SAFETY: it only asks who this is
            if unsafe { libc::geteuid() } == 0 {
                return Some((th.error, 0.7));
            }
            if !crate::sysinfo::ssh().is_empty() {
                return Some((th.warn, 0.7));
            }
        }
        self.mood()
    }

    fn frame_shown(&self) -> Shown {
        let o = &self.config.extras;
        let ctx = self.prompt_ctx();
        let title = |i: usize| crate::prompt::title_prompt(&Some(o.frame_titles[i].clone()).filter(|t| !t.is_empty()), &ctx);
        Shown {
            kind: KIND.load(Ordering::Relaxed),
            progress: if o.frame_progress { self.progress_shown() } else { None },
            lean: self.frame_lean(),
            titles: std::array::from_fn(title),
            joins: self.bar_edges.borrow().iter().map(|(y, arms)| (y + inset().1, arms.clone())).collect(),
        }
    }
}

/// Paint what changed of it. True if something was written (and the cursor is elsewhere).
pub fn paint(app: &App) -> io::Result<bool> {
    if !on() {
        return Ok(false);
    }
    let whole = crossterm::terminal::size()?;
    if whole != (WHOLE.0.load(Ordering::Relaxed), WHOLE.1.load(Ordering::Relaxed)) {
        return Ok(false); // (it is changing size: it is made again after)
    }
    let now = cells(&app.frame_shown(), whole.0, whole.1);
    let mut before = painted();
    let same = before.len() == now.len();
    let changed: Vec<&Placed> = now.iter().enumerate().filter(|(i, c)| !same || before[*i] != **c).map(|(_, c)| c).collect();
    if changed.is_empty() {
        return Ok(false);
    }
    let mut out = CrosstermBackend::new(io::stdout());
    out.draw(changed.into_iter().map(|(x, y, c)| (*x, *y, c)))?;
    Backend::flush(&mut out)?;
    *before = now;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(kind: u8, progress: Option<f32>) -> Shown {
        Shown { kind, progress, lean: None, titles: Default::default(), joins: Vec::new() }
    }

    fn drawn(s: &Shown, cols: u16, rows: u16) -> Vec<String> {
        let mut buf = Buffer::empty(Rect::new(0, 0, cols, rows));
        for (x, y, c) in cells(s, cols, rows) {
            buf[(x, y)] = c;
        }
        (0..rows).map(|y| (0..cols).map(|x| buf[(x, y)].symbol().to_string()).collect()).collect()
    }

    #[test]
    fn it_goes_all_around_or_is_two_lines() {
        assert_eq!(drawn(&shown(2, None), 6, 4), ["┌────┐", "│    │", "│    │", "└────┘"]);
        assert_eq!(drawn(&shown(1, None), 6, 4), ["──────", "      ", "      ", "──────"]);
        assert!(cells(&shown(0, None), 6, 4).is_empty());
        assert!(cells(&shown(2, None), 2, 2).is_empty());
    }

    #[test]
    fn the_lines_of_the_bar_join_the_sides() {
        let row = |y, l: &str, r: &str| (y, [l.to_string(), r.to_string()]);
        let mut s = shown(2, None);
        s.joins = vec![row(1, "─", "─"), row(2, "━", "x")];
        assert_eq!(drawn(&s, 6, 4), ["┌────┐", "├    ┤", "┝    │", "└────┘"]);
        // where the progress has passed the side is another
        s.progress = Some(50.0);
        assert_eq!(drawn(&s, 6, 4), ["┏━━━━┓", "├    ┨", "┝    ┃", "└────┘"]);
        // two lines have no sides, and those above and below are left as they are
        s = shown(1, None);
        s.joins = vec![row(1, "─", "─")];
        assert_eq!(drawn(&s, 6, 4), ["──────", "      ", "      ", "──────"]);
        assert_eq!((joint("║", "═", true), joint("║", "─", false), joint("┃", "━", true)), (Some("╠"), Some("╢"), Some("┣")));
    }

    #[test]
    fn the_progress_goes_with_the_clock() {
        // 16 cells around: half of them are the line above and the side at the right
        assert_eq!(drawn(&shown(2, Some(50.0)), 6, 4), ["┏━━━━┓", "│    ┃", "│    ┃", "└────┘"]);
        assert_eq!(drawn(&shown(2, Some(100.0)), 6, 4), ["┏━━━━┓", "┃    ┃", "┃    ┃", "┗━━━━┛"]);
        assert_eq!(drawn(&shown(1, Some(75.0)), 6, 4), ["━━━━━━", "      ", "      ", "━━━───"]);
    }

    #[test]
    fn the_titles_have_their_place_and_never_meet() {
        let mut s = shown(2, None);
        let text = |t: &str| Some(vec![crate::prompt::Seg { text: t.to_string(), role: crate::prompt::Role::Plain }]);
        s.titles = [text("left"), text("mid"), text("right"), None, None, text("日本")];
        let rows = drawn(&s, 40, 3);
        assert_eq!(rows[0], "┌─ left ───────── mid ───────── right ─┐");
        // (the cell that a wide character covers is not written)
        let below = cells(&s, 40, 3);
        assert!(below.iter().any(|(_, y, c)| *y == 2 && c.symbol() == "日") && below.iter().filter(|(_, y, _)| *y == 2).count() == 38);
        s.titles = [text(&"a".repeat(90)), text(&"b".repeat(90)), text(&"c".repeat(90)), None, None, None];
        let long = &drawn(&s, 40, 3)[0];
        assert_eq!(long.chars().count(), 40);
        assert!(["a", "b", "c"].iter().all(|l| long.contains(l)), "{long}");
    }

    #[test]
    fn it_needs_the_fixed_bar_and_room() {
        let config = |text: &str| crate::config::parse(text);
        let c = config("[style]\nframe = full\n");
        assert_eq!(wanted(&c, (100, 30), false), 2);
        assert_eq!((wanted(&c, (79, 30), false), wanted(&c, (100, 11), false), wanted(&c, (100, 30), true)), (0, 0, 2));
        assert_eq!(wanted(&config("[style]\nframe = lines\nframe_below = 0\n"), (30, 30), true), 1);
        assert_eq!(wanted(&config("[style]\nframe = lines\nframe_below = 0\nframe_tmux = 0\n"), (30, 30), true), 0);
        assert_eq!(wanted(&config("[system]\nfixed_bar = 0\n[style]\nframe = full\n"), (100, 30), false), 0);
        assert_eq!(wanted(&config(""), (100, 30), false), 0);
    }

    #[test]
    fn what_a_program_leaves_gets_its_frame_again() {
        // three rows written, room for all: nothing goes to the scrollback
        let (bytes, top) = put((0, 3), 4, 20, (1, 1));
        assert_eq!(top, 3);
        assert!(!bytes.contains('\n') && bytes.matches("\x1b[@").count() == 3 && bytes.ends_with("\x1b[5;1H\x1b[J"), "{bytes:?}");
        // a full screen: what the bar and the two lines need goes up
        let (bytes, top) = put((5, 19), 4, 20, (0, 1));
        assert_eq!((bytes.matches('\n').count(), top), (6, 14));
        assert!(!bytes.contains("\x1b[@"));
        // and off: the rows above the bar go back to the edge
        let bytes = lifted(3, 80, (1, 1));
        assert!(bytes.starts_with("\x1b[5;1H\x1b[J\x1b[1;1H\x1b[M") && bytes.matches("\x1b[P").count() == 3 && bytes.ends_with("\x1b[4;1H"), "{bytes:?}");
        assert!(!lifted(3, 80, (0, 1)).contains("\x1b[P"));
    }
}

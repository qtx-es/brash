//! Selecting text with the mouse when brash has the mouse (`fixed_bar`): drag, double click (a
//! word), triple click (a row), and the copy to the clipboard through the terminal (OSC 52).
//!
//! A position is kept in rows counted from the end of the output, not from the top of the
//! screen, so that scrolling with the wheel while the button is down does not move the selection.

use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::Modifier,
    text::Line,
    widgets::{Paragraph, Widget, Wrap},
};
use std::time::{Duration, Instant};

/// A place in the output: `row` counts up from the last row of the output (0), `col` from the left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pos {
    pub row: i64,
    pub col: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    pub anchor: Pos,
    pub head: Pos,
}

impl Selection {
    /// The two ends in reading order: the one higher up (or more to the left) first.
    pub fn ordered(&self) -> (Pos, Pos) {
        let (a, b) = (self.anchor, self.head);
        if a.row > b.row || (a.row == b.row && a.col <= b.col) {
            (a, b)
        } else {
            (b, a)
        }
    }

    /// Mark what is selected on screen row `y` of `buf`, which shows output row `row`.
    pub fn highlight(&self, buf: &mut Buffer, y: u16, row: i64) {
        let (first, last) = self.ordered();
        if row > first.row || row < last.row {
            return;
        }
        let width = buf.area.width;
        // a row in the middle is selected as far as its text goes
        let text_end = (0..width).rev().find(|&x| buf[(x, y)].symbol() != " ");
        let from = if row == first.row { first.col } else { 0 };
        let to = if row == last.row {
            Some(last.col.min(width.saturating_sub(1)))
        } else {
            text_end
        };
        let Some(to) = to else { return };
        for x in from..=to {
            if x < width {
                let c = &mut buf[(x, y)];
                c.modifier.insert(Modifier::REVERSED);
            }
        }
    }
}

/// The text of one row of `buf`, a cell each (the cell a wide character covers is empty).
pub fn buffer_row(buf: &Buffer, y: u16) -> Vec<String> {
    let mut cells = Vec::with_capacity(buf.area.width as usize);
    let mut skip = 0;
    for x in 0..buf.area.width {
        if skip > 0 {
            skip -= 1;
            cells.push(String::new());
            continue;
        }
        let sym = buf[(x, y)].symbol().to_string();
        skip = Line::from(sym.clone()).width().saturating_sub(1);
        cells.push(sym);
    }
    cells
}

/// How a history line looks at `cols`: the cells of each of its rows, top to bottom.
fn line_rows(line: &Line<'static>, cols: u16) -> Vec<Vec<String>> {
    let para = Paragraph::new(line.clone()).wrap(Wrap { trim: false });
    let h = para.line_count(cols).max(1) as u16;
    let area = Rect::new(0, 0, cols, h);
    let mut buf = Buffer::empty(area);
    para.render(area, &mut buf);
    (0..h).map(|y| buffer_row(&buf, y)).collect()
}

/// The text a selection covers. A line that was wrapped on screen is one line again.
pub fn extract(history: &[Line<'static>], cols: u16, sel: &Selection) -> String {
    let (first, last) = sel.ordered();
    let mut lines: Vec<String> = Vec::new(); // from the bottom up
    let mut bottom: i64 = 0; // output row of the last row of the line being looked at
    for line in history.iter().rev() {
        if bottom > first.row {
            break;
        }
        let h = if line.width() <= cols as usize { 1 } else { Paragraph::new(line.clone()).wrap(Wrap { trim: false }).line_count(cols).max(1) } as i64;
        let top = bottom + h - 1;
        if top >= last.row {
            let rows = line_rows(line, cols);
            let mut text = String::new();
            let mut prev_full = false;
            let mut any = false;
            for (i, cells) in rows.iter().enumerate() {
                let r = top - i as i64;
                if r > first.row || r < last.row {
                    continue;
                }
                let from = if r == first.row { first.col as usize } else { 0 };
                let to = if r == last.row { last.col as usize + 1 } else { cells.len() };
                let piece: String = cells[from.min(cells.len())..to.min(cells.len())].concat();
                if any {
                    // continuing a wrapped line: a space if the row ended in one, else nothing
                    if !prev_full {
                        text.push(' ');
                    }
                }
                text.push_str(piece.trim_end());
                prev_full = cells.last().is_some_and(|c| c != " " && !c.is_empty()) && to >= cells.len();
                any = true;
            }
            lines.push(text);
        }
        bottom += h;
    }
    lines.reverse();
    lines.join("\n")
}

/// The first and last column of the word (what is not a space) that holds `col`; the cell alone
/// if it is a space.
pub fn word_at(cells: &[String], col: usize) -> (usize, usize) {
    let blank = |i: usize| cells.get(i).is_none_or(|c| c == " ");
    if col >= cells.len() || blank(col) {
        return (col, col);
    }
    let (mut a, mut b) = (col, col);
    while a > 0 && !blank(a - 1) {
        a -= 1;
    }
    while b + 1 < cells.len() && !blank(b + 1) {
        b += 1;
    }
    (a, b)
}

/// The columns where the text of a row begins and ends (None if it is empty).
pub fn text_span(cells: &[String]) -> Option<(usize, usize)> {
    let a = cells.iter().position(|c| c != " " && !c.is_empty())?;
    let b = cells.iter().rposition(|c| c != " " && !c.is_empty())?;
    Some((a, b))
}

/// Counts presses of the button on the same cell in quick succession (1, 2, 3, then 1 again).
#[derive(Default)]
pub struct Clicks {
    last: Option<(Instant, u16, u16)>,
    count: u8,
}

impl Clicks {
    pub const GAP: Duration = Duration::from_millis(450);

    pub fn press(&mut self, now: Instant, x: u16, y: u16) -> u8 {
        let again = self.last.is_some_and(|(t, lx, ly)| (lx, ly) == (x, y) && now.duration_since(t) <= Self::GAP);
        self.count = if again { self.count % 3 + 1 } else { 1 };
        self.last = Some((now, x, y));
        self.count
    }
}

/// The most text sent in one copy: terminals refuse more.
pub const MAX_COPY: usize = 500_000;

pub fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let n = (chunk[0] as u32) << 16 | (*chunk.get(1).unwrap_or(&0) as u32) << 8 | *chunk.get(2).unwrap_or(&0) as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

/// What to write to the terminal for it to put `text` in the clipboard (Ctrl+V) and in the primary
/// selection (middle click) too (OSC 52, `cp`); `None` if it is too
/// long to be sent.
pub fn copy_sequence(text: &str, in_tmux: bool) -> Option<Vec<u8>> {
    if text.len() > MAX_COPY {
        return None;
    }
    let b64 = base64(text.as_bytes());
    let mut out = format!("\x1b]52;cp;{b64}\x07").into_bytes();
    if in_tmux {
        // tmux keeps the copy for itself and, when it passes it on, may drop which selections it
        // was for (the middle button reads the primary one). The same copy for the primary
        // selection, wrapped so that tmux hands it to the terminal as it is (`allow-passthrough
        // on`; if that is off, tmux throws it away).
        out.extend(format!("\x1bPtmux;\x1b\x1b]52;p;{b64}\x07\x1b\\").into_bytes());
    }
    Some(out)
}

/// Does this terminal take a copy through OSC 52 without being asked to? Only the ones known to
/// by default are named: others either ignore it (so the user would think the text was copied) or
/// need a setting (iTerm2's "applications may access the clipboard"). Inside tmux it depends on
/// its `set-clipboard` option (asked as "@tmux set-clipboard"): `on` passes the copy on.
/// `selection = 1` in the configuration says they do.
pub fn osc52_supported(env: &dyn Fn(&str) -> Option<String>) -> bool {
    let has = |k: &str| env(k).is_some_and(|v| !v.is_empty());
    let term = env("TERM").unwrap_or_default();
    let program = env("TERM_PROGRAM").unwrap_or_default();
    // tmux takes the copy and passes it on to the terminal around it only when told to
    // (`set -g set-clipboard on`; its default, `external`, ignores what programs ask for)
    if has("TMUX") {
        return env("@tmux set-clipboard").is_some_and(|v| v.trim() == "on");
    }
    // other multiplexers in between decide for themselves
    if has("STY") || term.starts_with("screen") || term.starts_with("tmux") {
        return false;
    }
    term.contains("kitty")
        || term.contains("ghostty")
        || term.starts_with("foot")
        || term.starts_with("alacritty")
        || term.starts_with("wezterm")
        || matches!(program.as_str(), "WezTerm" | "ghostty")
        || has("KITTY_WINDOW_ID")
        || has("WEZTERM_PANE")
        || has("ALACRITTY_WINDOW_ID")
        || has("ALACRITTY_SOCKET")
        || has("GHOSTTY_RESOURCES_DIR")
        || has("WT_SESSION")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(texts: &[&str]) -> Vec<Line<'static>> {
        texts.iter().map(|t| Line::from(t.to_string())).collect()
    }
    fn p(row: i64, col: u16) -> Pos {
        Pos { row, col }
    }
    fn sel(a: Pos, b: Pos) -> Selection {
        Selection { anchor: a, head: b }
    }

    #[test]
    fn base64_is_the_standard_one() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
        assert_eq!(base64("año 日本".as_bytes()), "YcOxbyDml6XmnKw=");
    }

    #[test]
    fn the_copy_is_one_osc_52() {
        assert_eq!(copy_sequence("hi", false).unwrap(), b"\x1b]52;cp;aGk=\x07");
        assert_eq!(copy_sequence("hi", true).unwrap(), b"\x1b]52;cp;aGk=\x07\x1bPtmux;\x1b\x1b]52;p;aGk=\x07\x1b\\");
        assert!(copy_sequence(&"x".repeat(MAX_COPY + 1), false).is_none());
        assert!(copy_sequence(&"x".repeat(MAX_COPY), false).is_some());
    }

    #[test]
    fn the_ends_are_put_in_reading_order() {
        let s = sel(p(2, 5), p(7, 1)); // dragged upwards
        assert_eq!(s.ordered(), (p(7, 1), p(2, 5)));
        assert_eq!(sel(p(3, 9), p(3, 2)).ordered(), (p(3, 2), p(3, 9)));
        assert_eq!(sel(p(3, 2), p(3, 9)).ordered(), (p(3, 2), p(3, 9)));
    }

    #[test]
    fn what_is_selected_is_the_text_between_the_ends() {
        let h = lines(&["first line", "second line", "third line", "fourth line"]);
        // one row: from column 3 to 7 of "third line" (row 1 from the end)
        assert_eq!(extract(&h, 80, &sel(p(1, 3), p(1, 7))), "rd li");
        // several rows: the end of one, whole ones, the start of another
        assert_eq!(extract(&h, 80, &sel(p(2, 7), p(0, 2))), "line\nthird line\nfou");
        // dragged the other way gives the same
        assert_eq!(extract(&h, 80, &sel(p(0, 2), p(2, 7))), "line\nthird line\nfou");
        // past the end of the text: no trailing spaces
        assert_eq!(extract(&h, 80, &sel(p(3, 0), p(3, 40))), "first line");
        // a blank line in the middle stays
        let b = lines(&["a", "", "b"]);
        assert_eq!(extract(&b, 80, &sel(p(2, 0), p(0, 5))), "a\n\nb");
    }

    #[test]
    fn a_line_wrapped_on_screen_is_one_line_when_copied() {
        // 10 columns: "hello brave new world" wraps in 3 rows
        let h = lines(&["before", "hello brave new world", "after"]);
        assert_eq!(extract(&h, 10, &sel(p(3, 0), p(1, 9))), "hello brave new world");
        // a long word cut by the width has no space put in
        let long = lines(&["abcdefghijklmnopqrstuvwxyz"]);
        assert_eq!(extract(&long, 10, &sel(p(2, 0), p(0, 9))), "abcdefghijklmnopqrstuvwxyz");
    }

    #[test]
    fn wide_characters_are_copied_once() {
        let h = lines(&["日本語 text"]);
        assert_eq!(extract(&h, 80, &sel(p(0, 0), p(0, 20))), "日本語 text");
    }

    #[test]
    fn words_are_what_is_between_spaces() {
        let row = |s: &str| {
            let mut buf = Buffer::empty(Rect::new(0, 0, 20, 1));
            buf.set_string(0, 0, s, ratatui::style::Style::default());
            buffer_row(&buf, 0)
        };
        let r = row("cat /usr/bin/ls -l");
        assert_eq!(word_at(&r, 6), (4, 14)); // inside /usr/bin/ls
        assert_eq!(word_at(&r, 4), (4, 14));
        assert_eq!(word_at(&r, 0), (0, 2));
        assert_eq!(word_at(&r, 3), (3, 3)); // a space: itself
        assert_eq!(word_at(&r, 19), (19, 19)); // beyond the text
        assert_eq!(text_span(&r), Some((0, 17)));
        assert_eq!(text_span(&row("")), None);
        assert_eq!(text_span(&row("  x ")), Some((2, 2)));
    }

    #[test]
    fn highlighting_marks_only_what_is_inside() {
        let mut buf = Buffer::empty(Rect::new(0, 0, 10, 3));
        buf.set_string(0, 0, "abcdef", ratatui::style::Style::default());
        buf.set_string(0, 1, "ghijkl", ratatui::style::Style::default());
        buf.set_string(0, 2, "mnopqr", ratatui::style::Style::default());
        // rows 5 (y=0), 4 (y=1), 3 (y=2): from the second row's col 2 to the third row's col 1
        let s = sel(p(4, 2), p(3, 1));
        let marked = |buf: &Buffer, y: u16| (0..10).filter(|&x| buf[(x, y)].modifier.contains(Modifier::REVERSED)).collect::<Vec<_>>();
        for (y, row) in [(0u16, 5i64), (1, 4), (2, 3)] {
            s.highlight(&mut buf, y, row);
        }
        assert_eq!(marked(&buf, 0), Vec::<u16>::new());
        assert_eq!(marked(&buf, 1), vec![2, 3, 4, 5]); // up to where its text ends
        assert_eq!(marked(&buf, 2), vec![0, 1]);
    }

    #[test]
    fn clicks_count_up_to_three_on_the_same_cell() {
        let mut c = Clicks::default();
        let t = Instant::now();
        assert_eq!(c.press(t, 5, 5), 1);
        assert_eq!(c.press(t + Duration::from_millis(200), 5, 5), 2);
        assert_eq!(c.press(t + Duration::from_millis(400), 5, 5), 3);
        assert_eq!(c.press(t + Duration::from_millis(600), 5, 5), 1, "after three, it starts again");
        // too slow, or somewhere else: a first click
        assert_eq!(c.press(t + Duration::from_millis(2000), 5, 5), 1);
        assert_eq!(c.press(t + Duration::from_millis(2100), 6, 5), 1);
    }

    #[test]
    fn only_known_terminals_take_the_copy() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |k: &str| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| v.to_string())
        };
        assert!(osc52_supported(&env(&[("TERM", "xterm-kitty")])));
        assert!(osc52_supported(&env(&[("TERM", "alacritty")])));
        assert!(osc52_supported(&env(&[("TERM", "foot")])));
        assert!(osc52_supported(&env(&[("TERM", "xterm-256color"), ("TERM_PROGRAM", "WezTerm")])));
        assert!(osc52_supported(&env(&[("TERM", "xterm-256color"), ("WT_SESSION", "x")])));
        assert!(osc52_supported(&env(&[("TERM", "xterm-ghostty")])));
        // not known, or in between
        assert!(!osc52_supported(&env(&[("TERM", "xterm-256color")])));
        assert!(!osc52_supported(&env(&[("TERM", "xterm-256color"), ("TERM_PROGRAM", "iTerm.app")])));
        assert!(!osc52_supported(&env(&[("TERM", "xterm-256color"), ("VTE_VERSION", "7600")])));
        // inside tmux: when it is told to pass the copy on, else not
        assert!(!osc52_supported(&env(&[("TERM", "xterm-kitty"), ("TMUX", "/tmp/tmux-1000/default,1,0")])));
        assert!(!osc52_supported(&env(&[("TERM", "tmux-256color"), ("TMUX", "/tmp/tmux-1000/default,1,0"), ("@tmux set-clipboard", "external")])));
        assert!(osc52_supported(&env(&[("TERM", "tmux-256color"), ("TMUX", "/tmp/tmux-1000/default,1,0"), ("@tmux set-clipboard", "on")])));
        assert!(!osc52_supported(&env(&[("TERM", "tmux-256color")])));
        assert!(!osc52_supported(&env(&[])));
    }
}

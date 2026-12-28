//! What a program that had the terminal left written on it, as lines of output: a session of `ssh`, of `python3`,
//! of `mysql`... It writes on the terminal by itself, so brash has only its bytes; without these lines, what it
//! said would be gone the next time the screen is painted. A line that was edited (letters rubbed out, an entry of
//! the history brought back) is as it ended. Of a program that paints the screen (`top`), nothing can be kept.

/// Colors and attributes, as the numbers of their escape sequences.
#[derive(Clone, Default, PartialEq)]
struct Look {
    fg: String,
    bg: String,
    /// bit n: attribute n (1 bold ... 9 crossed out)
    on: u16,
}

impl Look {
    fn set(&mut self, params: &str) {
        let mut codes = params.split(';');
        while let Some(code) = codes.next() {
            match code.split(':').next().unwrap_or("").parse::<u16>().unwrap_or(0) {
                0 => *self = Look::default(),
                n @ 1..=9 => self.on |= 1 << n,
                21 | 22 => self.on &= !0b110,
                n @ 23..=29 => self.on &= !(1 << (n - 20)),
                30..=37 | 90..=97 => self.fg = code.to_string(),
                40..=47 | 100..=107 => self.bg = code.to_string(),
                39 => self.fg.clear(),
                49 => self.bg.clear(),
                n @ (38 | 48) => {
                    let mut whole = code.to_string();
                    if !code.contains(':') {
                        let kind = codes.next().unwrap_or("");
                        whole = format!("{whole};{kind}");
                        for _ in 0..if kind == "2" { 3 } else { 1 } {
                            whole = format!("{whole};{}", codes.next().unwrap_or("0"));
                        }
                    }
                    *(if n == 38 { &mut self.fg } else { &mut self.bg }) = whole;
                }
                _ => {}
            }
        }
    }

    fn sequence(&self) -> String {
        let mut all = vec!["0".to_string()];
        all.extend((1..=9).filter(|n| self.on & (1 << n) != 0).map(|n| n.to_string()));
        all.extend([&self.fg, &self.bg].into_iter().filter(|c| !c.is_empty()).cloned());
        format!("\x1b[{}m", all.join(";"))
    }
}

/// The second half of a wide letter.
const HALF: char = '\0';

#[derive(Clone, Copy)]
struct Cell {
    ch: char,
    /// an accent written on it
    mark: Option<char>,
    look: usize,
}

#[derive(Default)]
struct Row {
    cells: Vec<Cell>,
    /// the text goes on in the next row: it did not fit
    goes_on: bool,
}

struct Paper {
    cols: usize,
    rows: Vec<Row>,
    row: usize,
    col: usize,
    saved: (usize, usize),
    looks: Vec<Look>,
    look: Look,
    /// it went to the top corner; if it writes there without erasing first, it paints the screen
    home: bool,
    painted: bool,
    /// it went up to lines it had written
    went_up: bool,
}

impl Paper {
    fn erase_all(&mut self) {
        self.rows.clear();
        self.rows.push(Row::default());
        (self.row, self.col, self.saved) = (0, 0, (0, 0));
        (self.home, self.painted, self.went_up) = (false, false, false);
    }

    fn blank(&self) -> bool {
        self.rows.iter().all(|r| r.cells.iter().all(|c| c.ch == ' '))
    }

    fn down(&mut self, n: usize) {
        self.row += n;
        while self.rows.len() <= self.row {
            self.rows.push(Row::default());
        }
    }

    fn put(&mut self, ch: char) {
        let width = if ch.is_ascii() { 1 } else { ratatui::text::Span::raw(ch.to_string()).width() };
        if width == 0 {
            if let Some(cell) = self.col.checked_sub(1).and_then(|i| self.rows[self.row].cells.get_mut(i)) {
                cell.mark = Some(ch);
            }
            return;
        }
        self.painted |= std::mem::take(&mut self.home);
        if self.col + width > self.cols {
            self.rows[self.row].goes_on = true;
            self.down(1);
            self.col = 0;
        }
        if self.looks.last() != Some(&self.look) {
            self.looks.push(self.look.clone());
        }
        let look = self.looks.len() - 1;
        let col = self.col;
        let cells = &mut self.rows[self.row].cells;
        if cells.len() < col + width {
            cells.resize(col + width, Cell { ch: ' ', mark: None, look: 0 });
        }
        cells[col] = Cell { ch, mark: None, look };
        if width > 1 {
            cells[col + 1] = Cell { ch: HALF, mark: None, look };
        }
        self.col += width;
    }

    fn csi(&mut self, params: &str, end: char) {
        if end == 'm' && !params.starts_with(['?', '>', '=', '<']) {
            return self.look.set(params);
        }
        // (modes of the terminal, and questions to it)
        if params.starts_with(['?', '>', '=', '<']) || params.ends_with([' ', '$', '!', '"', '\'']) {
            return;
        }
        let given = params.split(';').next().unwrap_or("").parse::<usize>().unwrap_or(0);
        let n = given.max(1);
        // (at the edge, the cursor is still on the last letter)
        let col = self.col.min(self.cols - 1);
        let blank = Cell { ch: ' ', mark: None, look: 0 };
        match end {
            'A' | 'F' => {
                self.went_up = true;
                self.row = self.row.saturating_sub(n);
                self.col = if end == 'F' { 0 } else { col };
            }
            'B' | 'E' => {
                self.down(n.min(500));
                self.col = if end == 'E' { 0 } else { col };
            }
            'C' => self.col = (col + n.min(self.cols)).min(self.cols - 1),
            'D' => self.col = col.saturating_sub(n),
            'G' | '`' => self.col = n.min(self.cols) - 1,
            'K' => {
                let row = &mut self.rows[self.row];
                match given {
                    0 => {
                        row.cells.truncate(col);
                        row.goes_on = false;
                    }
                    1 => row.cells.iter_mut().take(col + 1).for_each(|c| *c = blank),
                    _ => *row = Row::default(),
                }
            }
            'J' if given >= 2 || (given == 0 && self.home) => self.erase_all(),
            'J' if given == 0 => {
                self.rows.truncate(self.row + 1);
                let row = &mut self.rows[self.row];
                row.cells.truncate(col);
                row.goes_on = false;
            }
            'P' => {
                let cells = &mut self.rows[self.row].cells;
                let to = (col + n.min(self.cols)).min(cells.len());
                if col < to {
                    cells.drain(col..to);
                }
            }
            '@' => {
                let cols = self.cols;
                let cells = &mut self.rows[self.row].cells;
                if col < cells.len() {
                    cells.splice(col..col, std::iter::repeat_n(blank, n.min(cols)));
                    cells.truncate(cols);
                }
            }
            'X' => self.rows[self.row].cells.iter_mut().skip(col).take(n).for_each(|c| *c = blank),
            'H' | 'f' if matches!(params, "" | "1" | ";" | "1;1") => {
                self.home = !self.blank();
                if !self.home {
                    (self.row, self.col) = (0, 0);
                }
            }
            'H' | 'f' | 'd' | 'J' | 'L' | 'M' | 'S' | 'T' => self.painted = true,
            'r' => self.painted |= !params.is_empty(),
            _ => {}
        }
    }
}

/// The lines (with their colors) that `bytes` leave on a terminal `cols` wide, without the blank ones around them; a
/// line that did not fit in a row is one. `None` if the program paints the screen, or (`strict`) goes back to lines it
/// had written, as what redraws itself does.
pub fn lines(bytes: &[u8], cols: u16, strict: bool) -> Option<Vec<String>> {
    let text = String::from_utf8_lossy(bytes);
    let mut paper = Paper {
        cols: usize::from(cols.max(2)),
        rows: vec![Row::default()],
        row: 0,
        col: 0,
        saved: (0, 0),
        looks: vec![Look::default()],
        look: Look::default(),
        home: false,
        painted: false,
        went_up: false,
    };
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\r' => paper.col = 0,
            '\n' => paper.down(1),
            '\x08' => paper.col = paper.col.min(paper.cols - 1).saturating_sub(1),
            '\t' => paper.col = (paper.col / 8 * 8 + 8).min(paper.cols - 1),
            '\x1b' => match chars.next() {
                Some('[') => {
                    let mut params = String::new();
                    while let Some(c) = chars.next_if(|c| ('\x20'..='\x3f').contains(c)) {
                        params.push(c);
                    }
                    if let Some(end) = chars.next() {
                        paper.csi(&params, end);
                    }
                }
                // a title, a picture...: until its end (BEL, or `ESC \`)
                Some(']' | 'P' | '_' | '^' | 'X') => {
                    while let Some(c) = chars.next() {
                        if c == '\x07' || (c == '\x1b' && chars.next_if_eq(&'\\').is_some()) {
                            break;
                        }
                    }
                }
                Some('(' | ')' | '*' | '+' | '#' | '%' | ' ') => {
                    chars.next();
                }
                Some('7') => paper.saved = (paper.row, paper.col),
                Some('8') => {
                    paper.row = paper.saved.0.min(paper.rows.len() - 1);
                    paper.col = paper.saved.1;
                }
                Some('c') => paper.erase_all(),
                Some('M') => paper.painted = true,
                _ => {}
            },
            c if c.is_control() => {}
            c => paper.put(c),
        }
    }
    if paper.painted || paper.home || (strict && paper.went_up) {
        return None;
    }
    let mut out: Vec<String> = Vec::new();
    let mut whole: Vec<Cell> = Vec::new();
    let last = paper.rows.len() - 1;
    for (i, row) in paper.rows.into_iter().enumerate() {
        whole.extend(row.cells);
        if row.goes_on && i < last {
            continue;
        }
        // (the spaces at the end that show nothing)
        while whole.last().is_some_and(|c| c.ch == ' ' && paper.looks[c.look].bg.is_empty() && paper.looks[c.look].on & (1 << 7) == 0) {
            whole.pop();
        }
        let (mut line, mut look) = (String::new(), 0);
        for cell in whole.drain(..).filter(|c| c.ch != HALF) {
            if paper.looks[cell.look] != paper.looks[look] {
                line.push_str(&paper.looks[cell.look].sequence());
            }
            look = cell.look;
            line.push(cell.ch);
            line.extend(cell.mark);
        }
        if paper.looks[look] != Look::default() {
            line.push_str("\x1b[0m");
        }
        out.push(line);
    }
    let from = out.iter().position(|l| !l.is_empty()).unwrap_or(out.len());
    let to = out.iter().rposition(|l| !l.is_empty()).map_or(from, |i| i + 1);
    Some(out.drain(from..to).collect())
}

#[cfg(test)]
mod tests {
    fn is(bytes: &str, want: &[&str]) {
        assert_eq!(super::lines(bytes.as_bytes(), 10, false).as_deref(), Some(&want.iter().map(|s| s.to_string()).collect::<Vec<_>>()[..]), "{bytes:?}");
    }

    #[test]
    fn a_line_that_was_edited_is_as_it_ended() {
        is(">>> 1+2\x08\x1b[K3\r\n4\r\n", &[">>> 1+3", "4"]);
        is("$ abc\x1b[2D\x1b[1PX\r\n", &["$ aX"]);
        is("$ ac\x08\x1b[1@b\r\n", &["$ abc"]);
        is("$ one\r\x1b[2C\x1b[Ktwo\r\n", &["$ two"]);
        is("10%\r50%\r100%\r\n", &["100%"]);
    }

    #[test]
    fn what_is_for_the_terminal_is_not_text() {
        is("\x1b]0;me@web\x07\x1b[?2004h$ ls\r\n\x1b[?2004l\ra\x1b(B\x1bPxx\x1b\\\x0fb\r\n\r\n", &["$ ls", "ab"]);
    }

    #[test]
    fn a_long_line_is_one_and_the_mark_of_zsh_is_none() {
        is("0123456789abc\r\nx\r\n", &["0123456789abc", "x"]);
        is("a\r\n%         \r \r$ \r\n", &["a", "$"]);
        is("ñandú 漢字漢字\r\n", &["ñandú 漢字漢字"]);
        is("e\u{301}a\r\n", &["e\u{301}a"]);
    }

    #[test]
    fn the_colors_stay() {
        is("\x1b[1;31mred\x1b[0m no\r\n", &["\x1b[0;1;31mred\x1b[0m no"]);
        is("\x1b[38;5;9ma\x1b[39mb\r\n", &["\x1b[0;38;5;9ma\x1b[0mb"]);
    }

    #[test]
    fn after_a_clear_only_what_came_later_and_of_what_paints_nothing() {
        is("a\r\nb\r\n\x1b[H\x1b[2J\x1b[3Jc\r\n", &["c"]);
        is("a\r\n\x1b[H\x1b[Jc\r\n", &["c"]);
        is("\x1b[2J\x1b[Hc\r\n", &["c"]);
        for top in ["\x1b[H\x1b[2Ja\r\nb\x1b[Hc", "\x1b[5;3Hx", "\x1b[1;20rx"] {
            assert_eq!(super::lines(top.as_bytes(), 80, false), None, "{top:?}");
        }
        assert_eq!(super::lines(b"a\r\n\x1b[Ab", 80, true), None);
        assert!(super::lines(b"a\r\n\x1b[Ab", 80, false).is_some());
    }

    #[test]
    fn anything_can_come() {
        let mut n = 7u32;
        for _ in 0..3000 {
            let bytes: Vec<u8> = (0..60)
                .map(|_| {
                    n = n.wrapping_mul(1_103_515_245).wrapping_add(12345);
                    const SOME: &[u8] = b"\x1b\x1b\x1b[[[[09;9?ABCDGKJPX@HmM78\x08\r\n\tab \xc3\xb1\xe6\xbc\xa2";
                    SOME[(n >> 16) as usize % SOME.len()]
                })
                .collect();
            super::lines(&bytes, 5, false);
        }
    }
}

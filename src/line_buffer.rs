//! The output of a running command as lines of text, with as much of a terminal's cursor as
//! progress bars need: `\r` goes back to the start of the line, and a program can go up to the
//! lines it already printed and write them again (pacman's parallel downloads, docker pull).

use std::collections::VecDeque;

/// How far up a program can go back: more than any screen is tall.
const REACH: usize = 500;
/// Longest escape sequence that is waited for.
const MAX_ESCAPE: usize = 4096;
/// The longest line there can be: one that has no end (`tr -d '\n'` of something endless) is cut here.
const LONGEST: usize = 4 * 1024 * 1024;
/// A line longer than this is not kept to be written over.
const KEPT: usize = 64 * 1024;
/// What is shown of the line that is not finished yet: more than any screen is wide.
const SHOWN: usize = 16 * 1024;

#[derive(Debug, PartialEq)]
pub enum Output {
    /// A finished line, after all the ones before.
    Line(String),
    /// A line already given is now this; `back` is 1 for the last one given.
    Rewrite { back: usize, line: String },
}

#[derive(Default)]
pub struct LineBuffer {
    /// the line at the bottom, not finished yet
    partial: String,
    /// the lines given, the last REACH of them
    done: VecDeque<String>,
    /// how many lines above `partial` the cursor is
    up: usize,
    /// the cursor is at the start of the line: what is written next replaces it. Until then it
    /// stays as it is (a progress bar is `text\r`, and has to be seen)
    at_start: bool,
    /// colors set while `at_start`, for the text that is coming
    colors: String,
    /// an escape sequence cut in two by the end of a chunk
    escape: String,
    /// the line the cursor is on (one already given) changed and was not told yet
    dirty: bool,
}

impl LineBuffer {
    pub fn process(&mut self, chunk: &[u8]) -> Vec<Output> {
        let mut out = Vec::new();
        let text = String::from_utf8_lossy(chunk);
        let mut rest = &text[..];
        while let Some(ch) = rest.chars().next() {
            // what has nothing special in it goes in one piece
            if self.escape.is_empty() {
                let plain = rest.bytes().position(|b| matches!(b, b'\x1b' | b'\r' | b'\n')).unwrap_or(rest.len());
                if plain > 0 {
                    if self.up == 0 && !self.at_start && self.partial.len() + plain > LONGEST {
                        self.new_line(&mut out);
                    }
                    self.write(&rest[..plain]);
                    rest = &rest[plain..];
                    continue;
                }
            }
            rest = &rest[ch.len_utf8()..];
            if !self.escape.is_empty() {
                self.escape_char(ch, &mut out);
                continue;
            }
            match ch {
                '\x1b' => self.escape.push(ch),
                '\r' => self.at_start = true,
                '\n' => self.new_line(&mut out),
                _ => {}
            }
        }
        self.tell(&mut out);
        out
    }

    fn current(&mut self) -> &mut String {
        match self.up {
            0 => &mut self.partial,
            up => {
                self.dirty = true;
                let i = self.done.len() - up;
                &mut self.done[i]
            }
        }
    }

    fn write(&mut self, text: &str) {
        if std::mem::take(&mut self.at_start) {
            let colors = std::mem::take(&mut self.colors);
            *self.current() = colors;
        }
        self.current().push_str(text);
    }

    fn new_line(&mut self, out: &mut Vec<Output>) {
        if self.up == 0 {
            let line = std::mem::take(&mut self.partial);
            self.done.push_back(if line.len() > KEPT { String::new() } else { line.clone() });
            out.push(Output::Line(line));
            if self.done.len() > REACH {
                self.done.pop_front();
            }
        } else {
            self.tell(out);
            self.up -= 1;
        }
        self.at_start = true;
    }

    /// Give the line the cursor is on, if it is an old one that changed.
    fn tell(&mut self, out: &mut Vec<Output>) {
        if std::mem::take(&mut self.dirty) {
            out.push(Output::Rewrite { back: self.up, line: self.done[self.done.len() - self.up].clone() });
        }
    }

    fn escape_char(&mut self, ch: char, out: &mut Vec<Output>) {
        self.escape.push(ch);
        let bytes = self.escape.as_bytes();
        let csi = bytes.get(1) == Some(&b'[');
        // `ESC ] ... BEL` (or `ESC \`): the title of the window, the directory, a hyperlink...
        let osc = bytes.get(1) == Some(&b']');
        let ended = if csi {
            bytes.len() > 2 && !('\x20'..='\x3f').contains(&ch)
        } else if osc {
            ch == '\x07' || (ch == '\\' && self.escape.ends_with("\x1b\\"))
        } else {
            // not a CSI: nothing here moves the cursor, so it goes into the text as it comes
            true
        };
        if !ended && bytes.len() < MAX_ESCAPE {
            return;
        }
        let seq = std::mem::take(&mut self.escape);
        if osc {
            // it is for the terminal, not for the text (oh-my-zsh sets the title after every command);
            // only a hyperlink goes on, for whoever shows the line
            if ended && seq.starts_with("\x1b]8;") {
                self.write(&seq);
            }
            return;
        }
        let params = if csi { &seq[2..seq.len() - ch.len_utf8()] } else { "" };
        let n = params.parse::<usize>().unwrap_or(0);
        match ch {
            'A' | 'F' if csi => self.go(self.up.saturating_add(n.max(1)), out),
            'B' | 'E' if csi => self.go(self.up.saturating_sub(n.max(1)), out),
            'G' if csi && n <= 1 => self.at_start = true,
            // erase the line (`2K`), or from the cursor on when the cursor is at its start
            'K' if csi && (n == 2 || (n == 0 && self.at_start)) => self.current().clear(),
            'K' if csi => {}
            'm' if csi && self.at_start => self.colors.push_str(&seq),
            // the rest is for whoever shows the line
            _ => self.current().push_str(&seq),
        }
    }

    fn go(&mut self, up: usize, out: &mut Vec<Output>) {
        let up = up.min(self.done.len());
        if up != self.up {
            self.tell(out);
            self.up = up;
            self.at_start = true;
        }
    }

    pub fn flush(&mut self) -> Vec<String> {
        if self.partial.is_empty() {
            vec![]
        } else {
            vec![std::mem::take(&mut self.partial)]
        }
    }

    /// The unfinished line, as much of it as can be seen: it is looked at many times a second, and it may be endless.
    pub fn partial(&self) -> &str {
        let mut to = self.partial.len().min(SHOWN);
        while !self.partial.is_char_boundary(to) {
            to -= 1;
        }
        &self.partial[..to]
    }

    /// Its end, where the last thing that was written is.
    pub fn partial_end(&self) -> &str {
        let mut from = self.partial.len().saturating_sub(SHOWN);
        while !self.partial.is_char_boundary(from) {
            from += 1;
        }
        &self.partial[from..]
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn what_is_for_the_terminal_is_not_text() {
        let mut b = LineBuffer::default();
        // the title of the window, ended by BEL or by ST, in the middle of the text
        assert_eq!(b.process(b"a\x1b]2;user@host:~/dir\x07b\x1b]0;other\x1b\\c\n"), vec![line("abc")]);
        // in two pieces
        assert!(b.process(b"x\x1b]2;tit").is_empty());
        assert_eq!(b.process(b"le\x07y\n"), vec![line("xy")]);
        // a hyperlink stays, for whoever shows the line
        assert_eq!(b.process(b"\x1b]8;;http://x.org\x1b\\link\x1b]8;;\x1b\\\n"), vec![line("\x1b]8;;http://x.org\x1b\\link\x1b]8;;\x1b\\")]);
    }

    use super::*;
    use Output::{Line, Rewrite};

    fn line(s: &str) -> Output {
        Line(s.into())
    }

    #[test]
    fn a_line_without_an_end_is_cut_and_nothing_is_lost() {
        let mut b = LineBuffer::default();
        let piece = "é".repeat(50_000);
        let mut lines = Vec::new();
        for _ in 0..90 {
            lines.extend(b.process(piece.as_bytes()));
        }
        assert_eq!(lines.len(), 2);
        assert!(b.partial().len() <= SHOWN && b.partial_end().len() <= SHOWN);
        lines.extend(b.flush().into_iter().map(Line));
        let total: usize = lines.iter().map(|l| if let Line(l) = l { l.len() } else { 0 }).sum();
        assert_eq!(total, 90 * piece.len());
    }

    #[test]
    fn a_progress_bar_that_ends_in_cr_is_seen() {
        let mut b = LineBuffer::default();
        assert_eq!(b.process(b"10%\r"), []);
        assert_eq!(b.partial(), "10%");
        assert_eq!(b.process(b"50%\r"), []);
        assert_eq!(b.partial(), "50%");
        assert_eq!(b.process(b"100%\n"), [line("100%")]);
    }

    #[test]
    fn crlf_cut_in_two_keeps_the_line() {
        let mut b = LineBuffer::default();
        assert_eq!(b.process(b"hello\r"), []);
        assert_eq!(b.process(b"\nworld\r\r\n"), [line("hello"), line("world")]);
    }

    #[test]
    fn lines_above_are_written_again() {
        let mut b = LineBuffer::default();
        b.process(b"a 0%\r\nb 0%\r\n");
        // as pacman does: up two lines, write, down to the end
        assert_eq!(b.process(b"\x1b[2Fa 50%\x1b[2E"), [Rewrite { back: 2, line: "a 50%".into() }]);
        // as docker does, with the sequence cut in two
        assert_eq!(b.process(b"\x1b[1"), []);
        assert_eq!(b.process(b"A\x1b[2K\rb 9%\r\x1b[1B"), [Rewrite { back: 1, line: "b 9%".into() }]);
        assert_eq!(b.process(b"end\n"), [line("end")]);
    }

    #[test]
    fn colors_stay_and_erasing_works() {
        let mut b = LineBuffer::default();
        b.process(b"old\r\x1b[32mnew\x1b[0m\x1b[K");
        assert_eq!(b.partial(), "\x1b[32mnew\x1b[0m");
        b.process(b"\r\x1b[K");
        assert_eq!(b.partial(), "");
    }

    #[test]
    fn nobody_goes_above_the_first_line() {
        let mut b = LineBuffer::default();
        assert_eq!(b.process(b"\x1b[9Fx"), []);
        assert_eq!(b.partial(), "x");
    }
}

#[cfg(test)]
mod pieces {
    use super::*;

    /// However it is cut, what is read is the same.
    #[test]
    fn the_same_in_one_piece_or_in_many() {
        let text = "plain text\nwith \x1b[31mcolor\x1b[0m\ta tab\r\n10%\r20%\rdone\nñ ◆ €\n\x1b]0;title\x07x\n\x1b[1Aup\nlast";
        let whole = {
            let mut b = LineBuffer::default();
            let mut screen = Vec::new();
            for o in b.process(text.as_bytes()) {
                apply(&mut screen, o);
            }
            (screen, b.partial().to_string())
        };
        assert!(whole.0.contains(&"done".to_string()) && whole.0.contains(&"ñ ◆ €".to_string()), "{whole:?}");
        let mut b = LineBuffer::default();
        let mut screen = Vec::new();
        for c in text.chars() {
            for o in b.process(c.to_string().as_bytes()) {
                apply(&mut screen, o);
            }
        }
        assert_eq!((screen, b.partial().to_string()), whole);
    }

    fn apply(screen: &mut Vec<String>, o: Output) {
        match o {
            Output::Line(l) => screen.push(l),
            Output::Rewrite { back, line } => {
                let i = screen.len() - back;
                screen[i] = line;
            }
        }
    }
}

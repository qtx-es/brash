//! Command blocks: which lines of the output belong to each command, to move between them, copy
//! them and fold them.
//!
//! A position is a line counted from the start of the session: `base` is that of the first line
//! brash still remembers (`history[0]`), and the lines waiting to be written come after the
//! history. Folding takes the lines out of the history and keeps them in the block, so nothing
//! that paints, scrolls or selects has to know about it.

use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

#[derive(Debug)]
pub struct Block {
    /// the blank line and the header; then the output from `body`, and the result from `tail`
    pub start: usize,
    body: usize,
    tail: usize,
    pub end: usize,
    pub command: String,
    pub ok: bool,
    /// how long it took
    pub ms: u128,
    /// what was written about it (`brash-note`): the last of its lines
    pub note: Option<String>,
    /// chosen to be saved (`brash-save`)
    pub marked: bool,
    /// folded: the lines taken out of the history (the header's last line, output and result)
    hidden: Option<Vec<Line<'static>>>,
}

#[derive(Default)]
pub struct Blocks {
    pub base: usize,
    /// how many were forgotten: with it a block has a number that does not change
    gone: usize,
    list: Vec<Block>,
    /// the command that is running: where it starts, where its output starts, and what it is
    open: Option<(usize, usize, String)>,
    /// the block chosen with the keyboard (block mode)
    pub selected: Option<usize>,
}

fn text(line: &Line) -> String {
    line.spans.iter().map(|s| s.content.as_ref()).collect()
}

/// What says that a block is folded, to be seen at a glance: a label with the theme's warning
/// color behind it.
fn fold_badge(lines: usize) -> Span<'static> {
    let style = Style::default().fg(crate::theme::colors().warn).add_modifier(Modifier::REVERSED | Modifier::BOLD);
    Span::styled(format!(" ▸ {lines} line{} folded ", if lines == 1 { "" } else { "s" }), style)
}

/// A note as it is seen under what it is about.
fn note_line(note: &str) -> Line<'static> {
    let style = Style::default().fg(crate::theme::colors().accent);
    Line::from(vec![Span::styled("  ✎ ", style.add_modifier(Modifier::BOLD)), Span::styled(note.to_string(), style.add_modifier(Modifier::ITALIC))])
}

impl Blocks {
    /// A command starts: its header takes the `header` lines from `at`.
    pub fn begin(&mut self, at: usize, header: usize, command: &str) {
        self.open = Some((at, at + header, command.to_string()));
    }

    /// The last line of the header of the command that is running (the one with the command).
    pub fn open_head(&self) -> Option<usize> {
        self.open.as_ref().and_then(|(_, body, _)| body.checked_sub(1))
    }

    /// The command that was running ended: its result takes the lines from `tail` to `end`.
    pub fn finish(&mut self, tail: usize, end: usize, ok: bool) {
        if let Some((start, body, command)) = self.open.take() {
            let (start, body) = (start.max(self.base), body.max(self.base));
            self.list.push(Block { start, body, tail: tail.max(body), end, command, ok, ms: 0, note: None, marked: false, hidden: None });
        }
    }

    /// The last command to end took `ms`.
    pub fn took(&mut self, ms: u128) {
        if let Some(b) = self.list.last_mut() {
            b.ms = ms;
        }
    }

    /// Mark block `i`, or take the mark away; whether it has it now.
    pub fn toggle_mark(&mut self, i: usize) -> bool {
        self.list.get_mut(i).is_some_and(|b| {
            b.marked = !b.marked;
            b.marked
        })
    }

    pub fn len(&self) -> usize {
        self.list.len()
    }

    pub fn get(&self, i: usize) -> Option<&Block> {
        self.list.get(i)
    }

    /// The number of block `i`, that is still its own when others are forgotten.
    pub fn number(&self, i: usize) -> usize {
        self.gone + i
    }

    /// The block with that number, if it is still remembered.
    pub fn numbered(&self, number: usize) -> Option<usize> {
        number.checked_sub(self.gone).filter(|i| *i < self.list.len())
    }

    /// Write `note` in a line of its own at the end of block `i`, instead of the one it has (empty: only take that one
    /// away). False if the block is not there.
    pub fn set_note(&mut self, i: usize, note: &str, history: &mut Vec<Line<'static>>) -> bool {
        let base = self.base;
        let Some(b) = self.list.get(i) else { return false };
        if b.end - base > history.len() {
            return false;
        }
        let folded = b.hidden.is_some();
        if folded {
            self.toggle_fold(i, history);
        }
        let b = &mut self.list[i];
        let had = b.note.take().is_some();
        if had {
            b.end -= 1;
            history.remove(b.end - base);
        }
        let has = !note.is_empty();
        if has {
            history.insert(b.end - base, note_line(note));
            b.end += 1;
            b.note = Some(note.to_string());
        }
        // what comes after moves by as much
        let shift = |p: &mut usize| *p = *p + usize::from(has) - usize::from(had);
        for later in &mut self.list[i + 1..] {
            [&mut later.start, &mut later.body, &mut later.tail, &mut later.end].into_iter().for_each(shift);
        }
        if let Some((start, body, _)) = &mut self.open {
            shift(start);
            shift(body);
        }
        if folded {
            self.toggle_fold(i, history);
        }
        true
    }

    /// Everything was cleared.
    pub fn clear(&mut self) {
        self.gone += self.list.len();
        self.list.clear();
        self.open = None;
        self.selected = None;
    }

    /// The first `n` lines of the history were forgotten.
    pub fn trimmed(&mut self, n: usize) {
        self.base += n;
        let base = self.base;
        let before = self.list.len();
        self.list.retain(|b| b.end > base);
        let gone = before - self.list.len();
        self.gone += gone;
        self.selected = self.selected.and_then(|s| s.checked_sub(gone));
        for b in &mut self.list {
            b.start = b.start.max(base);
            b.body = b.body.max(base);
            b.tail = b.tail.max(base);
        }
    }

    /// The line at position `at` was taken out.
    pub fn removed(&mut self, at: usize) {
        let down = |p: &mut usize| {
            if *p > at {
                *p -= 1;
            }
        };
        for b in &mut self.list {
            [&mut b.start, &mut b.body, &mut b.tail, &mut b.end].into_iter().for_each(down);
        }
        if let Some((start, body, _)) = &mut self.open {
            down(start);
            down(body);
        }
    }

    /// The lines block `i` printed, as they look.
    pub fn body<'a>(&'a self, i: usize, history: &'a [Line<'static>]) -> Option<&'a [Line<'static>]> {
        let b = self.list.get(i)?;
        match &b.hidden {
            // the header's last line is the first one hidden
            Some(h) => h.get(1..h.len() - (b.end_unfolded() - b.tail)),
            None => history.get(b.body.checked_sub(self.base)?..b.tail.checked_sub(self.base)?),
        }
    }

    /// What block `i` printed, as text. `None` if it printed nothing.
    pub fn output(&self, i: usize, history: &[Line<'static>]) -> Option<String> {
        let lines = self.body(i, history)?;
        let out = lines.iter().map(|l| text(l).trim_end().to_string()).collect::<Vec<_>>().join("\n");
        let out = out.trim_end_matches('\n');
        (!out.is_empty()).then(|| out.to_string())
    }

    /// All the lines of block `i`, as they look: the command, its output and its result.
    pub fn lines(&self, i: usize, history: &[Line<'static>]) -> Option<Vec<Line<'static>>> {
        let b = self.list.get(i)?;
        let end = if b.hidden.is_some() { b.end - 1 } else { b.end };
        let mut lines = history.get(b.start.checked_sub(self.base)?..end.checked_sub(self.base)?)?.to_vec();
        if let Some(hidden) = &b.hidden {
            lines.extend(hidden.iter().cloned());
        }
        // (without the blank lines before the command)
        let blank = lines.iter().take_while(|l| text(l).trim().is_empty()).count();
        lines.drain(..blank);
        Some(lines)
    }

    /// Fold block `i`, or unfold it. False if there is nothing to fold.
    pub fn toggle_fold(&mut self, i: usize, history: &mut Vec<Line<'static>>) -> bool {
        let base = self.base;
        let Some(b) = self.list.get_mut(i) else { return false };
        let (was, now) = match b.hidden.take() {
            Some(lines) => {
                let at = b.end - 1 - base;
                let n = lines.len();
                history.splice(at..=at, lines);
                (1, n)
            }
            None => {
                // (the header has to be there, and some output)
                if b.body == b.start || b.tail == b.body || b.end - base > history.len() {
                    return false;
                }
                let at = b.body - 1 - base;
                let lines: Vec<Line<'static>> = history.drain(at..b.end - base).collect();
                let n = b.tail - b.body;
                let mut spans = lines[0].spans.clone();
                spans.push(Span::raw("  "));
                spans.push(fold_badge(n));
                spans.extend(lines[1 + n..].iter().flat_map(|l| l.spans.clone()));
                history.insert(at, Line::from(spans).style(lines[0].style));
                let was = lines.len();
                b.hidden = Some(lines);
                (was, 1)
            }
        };
        let end = b.end;
        b.end = end + now - was;
        // what comes after moves by as much
        let shift = |p: &mut usize| *p = *p + now - was;
        for later in &mut self.list[i + 1..] {
            [&mut later.start, &mut later.body, &mut later.tail, &mut later.end].into_iter().for_each(shift);
        }
        if let Some((start, body, _)) = &mut self.open {
            shift(start);
            shift(body);
        }
        true
    }
}

impl Block {
    /// Where the block ends when it is not folded (`body` and `tail` are positions of then).
    fn end_unfolded(&self) -> usize {
        match &self.hidden {
            Some(h) => self.body - 1 + h.len(),
            None => self.end,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(of: &[&str]) -> Vec<Line<'static>> {
        of.iter().map(|s| Line::from(s.to_string())).collect()
    }

    fn texts(h: &[Line<'static>]) -> Vec<String> {
        h.iter().map(text).collect()
    }

    /// Two commands: `a` with two lines of output, `b` with one.
    fn two() -> (Blocks, Vec<Line<'static>>) {
        let h = lines(&["", "$ a", "one", "two", " ok", "", "$ b", "three", " ok"]);
        let mut b = Blocks::default();
        b.begin(0, 2, "a");
        b.finish(4, 5, true);
        b.begin(5, 2, "b");
        b.finish(8, 9, false);
        (b, h)
    }

    #[test]
    fn the_output_of_a_block_is_what_it_printed() {
        let (b, h) = two();
        assert_eq!(b.output(0, &h).as_deref(), Some("one\ntwo"));
        assert_eq!(b.output(1, &h).as_deref(), Some("three"));
        assert_eq!(b.output(2, &h), None);
    }

    #[test]
    fn folding_and_unfolding_leave_everything_as_it_was() {
        let (mut b, mut h) = two();
        let before = texts(&h);
        assert!(b.toggle_fold(0, &mut h));
        assert_eq!(texts(&h), ["", "$ a   ▸ 2 lines folded  ok", "", "$ b", "three", " ok"]);
        // folded or not, the output can be copied, also that of the blocks that moved
        assert_eq!(b.output(0, &h).as_deref(), Some("one\ntwo"));
        assert_eq!(b.output(1, &h).as_deref(), Some("three"));
        assert!(b.toggle_fold(1, &mut h));
        assert_eq!(texts(&h), ["", "$ a   ▸ 2 lines folded  ok", "", "$ b   ▸ 1 line folded  ok"]);
        assert!(b.toggle_fold(0, &mut h));
        assert!(b.toggle_fold(1, &mut h));
        assert_eq!(texts(&h), before);
        assert_eq!((b.get(1).unwrap().start, b.get(1).unwrap().end), (5, 9));
    }

    #[test]
    fn a_note_goes_at_the_end_of_its_block_and_moves_the_others() {
        let (mut b, mut h) = two();
        let before = texts(&h);
        assert!(b.set_note(0, "the good one", &mut h));
        assert_eq!(texts(&h), ["", "$ a", "one", "two", " ok", "  ✎ the good one", "", "$ b", "three", " ok"]);
        // it is not of the output, and the block after is where it was moved to
        assert_eq!((b.output(0, &h).as_deref(), b.output(1, &h).as_deref()), (Some("one\ntwo"), Some("three")));
        // folded, it is in its line; another instead of it, and none
        assert!(b.toggle_fold(0, &mut h));
        assert!(b.set_note(0, "no", &mut h));
        assert_eq!(texts(&h)[1], "$ a   ▸ 2 lines folded  ok  ✎ no");
        assert_eq!(b.output(0, &h).as_deref(), Some("one\ntwo"));
        assert!(b.toggle_fold(0, &mut h));
        assert!(b.set_note(1, "last", &mut h) && b.set_note(1, "", &mut h) && b.set_note(0, "", &mut h));
        assert_eq!(texts(&h), before);
        assert!(!b.set_note(2, "x", &mut h));
        // the number of a block is still its own when the first is forgotten
        let number = b.number(1);
        h.drain(..5);
        b.trimmed(5);
        assert_eq!((b.numbered(number), b.numbered(number - 1)), (Some(0), None));
    }

    #[test]
    fn a_command_with_no_output_is_not_folded() {
        let mut h = lines(&["", "$ true", " ok"]);
        let mut b = Blocks::default();
        b.begin(0, 2, "true");
        b.finish(2, 3, true);
        assert!(!b.toggle_fold(0, &mut h));
        assert_eq!(b.output(0, &h), None);
    }

    #[test]
    fn positions_follow_the_lines_that_are_forgotten() {
        let (mut b, mut h) = two();
        // the blank line at the top of the screen is not kept
        h.remove(0);
        b.removed(0);
        assert_eq!(b.output(0, &h).as_deref(), Some("one\ntwo"));
        assert_eq!(b.output(1, &h).as_deref(), Some("three"));
        // the history is full: the oldest lines go, and with them part of a block, then all
        h.drain(..2);
        b.trimmed(2);
        assert_eq!(b.output(0, &h).as_deref(), Some("two"));
        assert!(!b.toggle_fold(0, &mut h));
        b.selected = Some(1);
        h.drain(..2);
        b.trimmed(2);
        assert_eq!((b.len(), b.selected), (1, Some(0)));
        assert_eq!(b.output(0, &h).as_deref(), Some("three"));
    }
}

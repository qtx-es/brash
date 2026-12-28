//! The last stop before the terminal: a backend that never writes a control character.
//!
//! What programs print is text we show, not instructions for the terminal. Escape sequences are
//! dropped where the text is read (`ui::ansi_spans`), but there are other ways in: C1 controls
//! (U+0080..U+009F, which xterm and VTE take as CSI/OSC even in UTF-8), bells, a directory or
//! branch with a control character in its name, a line of the history file. A cell with any of
//! them is drawn as a space, so none of it can set the title, ask the terminal questions, or touch
//! the clipboard.
//!
//! With a frame around the terminal (`frame`) it is also where the inside begins: whoever draws here sees a terminal
//! smaller by the frame, whose first cell is 0,0, and nothing it does (clearing, scrolling) touches the frame.

use ratatui::backend::{Backend, ClearType, WindowSize};
use ratatui::buffer::Cell;
use ratatui::layout::{Position, Size};

pub struct SafeBackend<B: Backend> {
    inner: B,
    /// where the cursor is, if it was put there just now: asked for once, it saves the question to the
    /// terminal. The answer comes with what is typed, so behind a long paste it may come too late, and
    /// over `ssh` it takes a whole round trip.
    cursor: Option<Position>,
    /// the columns and rows that the frame takes at each side
    inset: (u16, u16),
    /// (with a frame) where the cursor was put last, inside it
    last: Position,
}

impl<B: Backend> SafeBackend<B> {
    /// `cursor`: where the cursor is, if it is known.
    pub fn new(inner: B, cursor: Option<Position>) -> Self {
        Self { inner, cursor, inset: (0, 0), last: cursor.unwrap_or_default() }
    }

    /// The same, inside a frame that takes these columns and rows at each side.
    pub fn inside(mut self, inset: (u16, u16)) -> Self {
        self.inset = inset;
        self
    }

    fn framed(&self) -> bool {
        self.inset != (0, 0)
    }

    /// The sides of these rows, that went with what scrolled.
    fn sides(&mut self, rows: std::ops::Range<u16>) -> Result<(), B::Error> {
        if self.inset.0 == 0 {
            return Ok(());
        }
        let dy = self.inset.1;
        let cells = crate::frame::sides(rows.start + dy..rows.end + dy);
        self.inner.draw(cells.iter().map(|(x, y, c)| (*x, *y, c)))
    }

    /// Spaces from `from` to `to` (not included), in reading order.
    fn blank(&mut self, from: Position, to: Position) -> Result<(), B::Error> {
        let width = self.size()?.width;
        let (dx, dy) = self.inset;
        let cell = Cell::default();
        let cells = (from.y..=to.y).flat_map(|y| (0..width).map(move |x| (x, y))).filter(|&(x, y)| (y, x) >= (from.y, from.x) && (y, x) < (to.y, to.x));
        self.inner.draw(cells.map(|(x, y)| (x + dx, y + dy, &cell)))
    }
}

/// The text of a cell, with no control characters (a cell that had one becomes a space).
pub fn clean_symbol(symbol: &str) -> &str {
    if symbol.chars().any(char::is_control) {
        " "
    } else {
        symbol
    }
}

impl<B: Backend> Backend for SafeBackend<B> {
    type Error = B::Error;

    fn draw<'a, I>(&mut self, content: I) -> Result<(), Self::Error>
    where
        I: Iterator<Item = (u16, u16, &'a Cell)>,
    {
        let (dx, dy) = self.inset;
        let content = content.map(|(x, y, cell)| (x + dx, y + dy, cell));
        // clone only what has to change; the rest is passed on as it is
        let mut cleaned: Vec<(u16, u16, Cell)> = Vec::new();
        let mut kept: Vec<(u16, u16, &'a Cell)> = Vec::new();
        for (x, y, cell) in content {
            if clean_symbol(cell.symbol()) != cell.symbol() {
                let mut c = cell.clone();
                c.set_symbol(" ");
                cleaned.push((x, y, c));
            } else {
                kept.push((x, y, cell));
            }
        }
        if cleaned.is_empty() {
            return self.inner.draw(kept.into_iter());
        }
        // the order matters (the backend moves the cursor as little as it can): merge by position
        let mut all: Vec<(u16, u16, &Cell)> = kept;
        all.extend(cleaned.iter().map(|(x, y, c)| (*x, *y, c)));
        all.sort_by_key(|(x, y, _)| (*y, *x));
        self.inner.draw(all.into_iter())
    }

    fn append_lines(&mut self, n: u16) -> Result<(), Self::Error> {
        if !self.framed() {
            return self.inner.append_lines(n);
        }
        // (a line break on the last row would take the frame up with the text)
        let rows = self.size()?.height;
        let over = (self.last.y + n).saturating_sub(rows.saturating_sub(1));
        if over > 0 {
            self.scroll_region_up(0..rows, over)?;
        }
        self.last.y = (self.last.y + n).min(rows.saturating_sub(1));
        Ok(())
    }
    // (the output scrolls only the rows above the bar: the bar is not moved nor drawn again)
    fn scroll_region_up(&mut self, region: std::ops::Range<u16>, amount: u16) -> Result<(), Self::Error> {
        let dy = self.inset.1;
        self.inner.scroll_region_up(region.start + dy..region.end + dy, amount)?;
        self.sides(region)
    }
    fn scroll_region_down(&mut self, region: std::ops::Range<u16>, amount: u16) -> Result<(), Self::Error> {
        let dy = self.inset.1;
        self.inner.scroll_region_down(region.start + dy..region.end + dy, amount)?;
        self.sides(region)
    }
    fn hide_cursor(&mut self) -> Result<(), Self::Error> {
        self.inner.hide_cursor()
    }
    fn show_cursor(&mut self) -> Result<(), Self::Error> {
        self.inner.show_cursor()
    }
    fn get_cursor_position(&mut self) -> Result<Position, Self::Error> {
        let size = self.size()?;
        let at = match self.cursor.take() {
            // (a terminal that has just become smaller keeps it on its last row)
            Some(at) => Position { x: at.x, y: at.y.min(size.height.saturating_sub(1)) },
            None => {
                let at = crate::wake::insisting(|| self.inner.get_cursor_position())?;
                if !self.framed() {
                    return Ok(at);
                }
                let (dx, dy) = self.inset;
                Position { x: at.x.saturating_sub(dx).min(size.width.saturating_sub(1)), y: at.y.saturating_sub(dy).min(size.height.saturating_sub(1)) }
            }
        };
        self.last = at;
        Ok(at)
    }
    fn set_cursor_position<P: Into<Position>>(&mut self, position: P) -> Result<(), Self::Error> {
        let at = position.into();
        self.last = at;
        self.inner.set_cursor_position(Position { x: at.x + self.inset.0, y: at.y + self.inset.1 })
    }
    fn clear(&mut self) -> Result<(), Self::Error> {
        self.clear_region(ClearType::All)
    }
    fn clear_region(&mut self, clear_type: ClearType) -> Result<(), Self::Error> {
        if !self.framed() {
            return match clear_type {
                ClearType::All => self.inner.clear(),
                other => self.inner.clear_region(other),
            };
        }
        // (what clears in a terminal clears to its edges, and there is the frame)
        let rows = self.size()?.height;
        let row = |y| Position { x: 0, y };
        let at = self.last;
        let (from, to) = match clear_type {
            ClearType::All => (row(0), row(rows)),
            ClearType::AfterCursor => (at, row(rows)),
            ClearType::BeforeCursor => (row(0), Position { x: at.x + 1, y: at.y }),
            ClearType::CurrentLine => (row(at.y), row(at.y + 1)),
            ClearType::UntilNewLine => (at, row(at.y + 1)),
        };
        self.blank(from, to)?;
        self.set_cursor_position(at)
    }
    fn size(&self) -> Result<Size, Self::Error> {
        let real = self.inner.size()?;
        Ok(Size { width: real.width.saturating_sub(2 * self.inset.0), height: real.height.saturating_sub(2 * self.inset.1) })
    }
    fn window_size(&mut self) -> Result<WindowSize, Self::Error> {
        self.inner.window_size()
    }
    fn flush(&mut self) -> Result<(), Self::Error> {
        self.inner.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::backend::TestBackend;

    #[test]
    fn a_cell_with_a_control_character_is_drawn_as_a_space() {
        for bad in ["\u{9b}", "\u{9d}", "\x07", "\x1b", "\x08", "\x00", "\u{7f}", "a\x07"] {
            assert_eq!(clean_symbol(bad), " ", "{bad:?}");
        }
        for ok in ["a", "ñ", "✓", "日", "e\u{301}", " ", "\u{1f600}", ""] {
            assert_eq!(clean_symbol(ok), ok);
        }
    }

    #[test]
    fn nothing_but_clean_cells_reaches_the_backend() {
        let mut backend = SafeBackend::new(TestBackend::new(10, 1), None);
        let mut dirty = Cell::default();
        dirty.set_symbol("\u{9b}");
        let mut ok = Cell::default();
        ok.set_symbol("x");
        let mut bell = Cell::default();
        bell.set_symbol("\x07");
        // out of order on purpose: the draw order is kept sorted
        backend.draw([(2u16, 0u16, &bell), (1, 0, &dirty), (0, 0, &ok)].into_iter()).unwrap();
        let buf = backend.inner.buffer();
        let row: Vec<&str> = (0..3).map(|x| buf[(x, 0)].symbol()).collect();
        assert_eq!(row, vec!["x", " ", " "]);
        // and what had nothing wrong is passed on untouched
        backend.draw([(0u16, 0u16, &ok)].into_iter()).unwrap();
        assert_eq!(backend.inner.buffer()[(0, 0)].symbol(), "x");
    }

    #[test]
    fn a_known_cursor_is_not_asked_for_and_only_once() {
        let mut backend = SafeBackend::new(TestBackend::new(10, 5), Some(Position { x: 0, y: 3 }));
        assert_eq!(backend.get_cursor_position().unwrap(), Position { x: 0, y: 3 });
        assert_eq!(backend.get_cursor_position().unwrap(), Position { x: 0, y: 0 }, "the terminal's own");
        let mut backend = SafeBackend::new(TestBackend::new(10, 5), Some(Position { x: 0, y: 30 }));
        assert_eq!(backend.get_cursor_position().unwrap().y, 4);
    }

    fn text(b: &TestBackend) -> Vec<String> {
        let buf = b.buffer();
        (0..buf.area.height).map(|y| (0..buf.area.width).map(|x| buf[(x, y)].symbol().to_string()).collect()).collect()
    }

    #[test]
    fn inside_a_frame_nothing_touches_it() {
        // a frame of # around 3x3, with one row of text in each row
        let mut backend = SafeBackend::new(TestBackend::with_lines(["#####", "#aaa#", "#bbb#", "#ccc#", "#####"]), Some(Position { x: 0, y: 1 })).inside((1, 1));
        assert_eq!(backend.size().unwrap(), Size { width: 3, height: 3 });
        assert_eq!(backend.get_cursor_position().unwrap(), Position { x: 0, y: 1 });
        let mut z = Cell::default();
        z.set_symbol("z");
        backend.draw([(0u16, 0u16, &z)].into_iter()).unwrap();
        assert_eq!(text(&backend.inner), ["#####", "#zaa#", "#bbb#", "#ccc#", "#####"]);
        backend.set_cursor_position(Position { x: 1, y: 1 }).unwrap();
        backend.clear_region(ClearType::AfterCursor).unwrap();
        assert_eq!(text(&backend.inner), ["#####", "#zaa#", "#b  #", "#   #", "#####"]);
        backend.clear().unwrap();
        assert_eq!(text(&backend.inner), ["#####", "#   #", "#   #", "#   #", "#####"]);
    }

    #[test]
    fn room_for_the_bar_is_made_inside_the_frame() {
        let mut backend = SafeBackend::new(TestBackend::with_lines(["-----", "aaaaa", "bbbbb", "ccccc", "-----"]), Some(Position { x: 0, y: 2 })).inside((0, 1));
        backend.get_cursor_position().unwrap();
        backend.append_lines(2).unwrap();
        assert_eq!(text(&backend.inner), ["-----", "ccccc", "     ", "     ", "-----"]);
    }
}

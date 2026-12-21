//! The last stop before the terminal: a backend that never writes a control character.
//!
//! What programs print is text we show, not instructions for the terminal. Escape sequences are
//! dropped where the text is read (`ui::ansi_spans`), but there are other ways in: C1 controls
//! (U+0080..U+009F, which xterm and VTE take as CSI/OSC even in UTF-8), bells, a directory or
//! branch with a control character in its name, a line of the history file. A cell with any of
//! them is drawn as a space, so none of it can set the title, ask the terminal questions, or touch
//! the clipboard.

use ratatui::backend::{Backend, ClearType, WindowSize};
use ratatui::buffer::Cell;
use ratatui::layout::{Position, Size};

pub struct SafeBackend<B: Backend> {
    inner: B,
    /// where the cursor is, if it was put there just now: asked for once, it saves the question to the
    /// terminal. The answer comes with what is typed, so behind a long paste it may come too late, and
    /// over `ssh` it takes a whole round trip.
    cursor: Option<Position>,
}

impl<B: Backend> SafeBackend<B> {
    /// `cursor`: where the cursor is, if it is known.
    pub fn new(inner: B, cursor: Option<Position>) -> Self {
        Self { inner, cursor }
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
        self.inner.append_lines(n)
    }
    // (the output scrolls only the rows above the bar: the bar is not moved nor drawn again)
    fn scroll_region_up(&mut self, region: std::ops::Range<u16>, amount: u16) -> Result<(), Self::Error> {
        self.inner.scroll_region_up(region, amount)
    }
    fn scroll_region_down(&mut self, region: std::ops::Range<u16>, amount: u16) -> Result<(), Self::Error> {
        self.inner.scroll_region_down(region, amount)
    }
    fn hide_cursor(&mut self) -> Result<(), Self::Error> {
        self.inner.hide_cursor()
    }
    fn show_cursor(&mut self) -> Result<(), Self::Error> {
        self.inner.show_cursor()
    }
    fn get_cursor_position(&mut self) -> Result<Position, Self::Error> {
        match self.cursor.take() {
            // (a terminal that has just become smaller keeps it on its last row)
            Some(at) => Ok(Position { x: at.x, y: at.y.min(self.inner.size()?.height.saturating_sub(1)) }),
            None => self.inner.get_cursor_position(),
        }
    }
    fn set_cursor_position<P: Into<Position>>(&mut self, position: P) -> Result<(), Self::Error> {
        self.inner.set_cursor_position(position)
    }
    fn clear(&mut self) -> Result<(), Self::Error> {
        self.inner.clear()
    }
    fn clear_region(&mut self, clear_type: ClearType) -> Result<(), Self::Error> {
        self.inner.clear_region(clear_type)
    }
    fn size(&self) -> Result<Size, Self::Error> {
        self.inner.size()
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
}

mod actions;
mod app;
mod beside;
mod calc;
mod extras;
mod again;
mod heat;
mod impact;
mod knobs;
mod mood;
mod origin;
mod photo;
mod pipes;
mod rehearse;
mod river;
mod script;
mod sky;
mod stage;
mod peek;
mod picture;
mod ports;
mod shapes;
mod fish;
mod grab;
mod ready;
mod timings;
mod autostart;
mod banner;
mod blocks;
mod config;
mod keys;
mod build;
mod builtins;
mod cli;
mod completion;
mod executor;
mod external;
mod find;
mod frame;
mod fx;
mod gallery;
mod diff;
mod editor;
mod errors;
mod json;
mod repeats;
mod save;
mod secrets;
mod chooser;
mod decode;
mod explain;
mod side;
mod highlight;
mod jump;
mod palette;
mod recipes;
mod share;
mod suggest;
mod table;
mod wake;
mod watch;
mod paste;
mod notify;
mod keymap;
mod hosts;
mod aliases;
mod asking;
mod ai;
mod assist;
mod board;
mod repos;
mod ask;
mod sessions;
mod look;
mod magit;

mod project;
mod danger;
mod stats;
mod summary;
mod doctor;
mod git;
mod gitrepo;
mod history;
mod line_buffer;
mod links;
mod live;
mod multiline;
mod net;
mod notes;
mod panel;
mod audit;
mod bang;
mod kinds;
mod lock;
mod progress;
mod rank;
mod prompt;
mod recall;
mod safe_backend;
mod selection;
mod session;
mod segments;
mod spark;
mod sysinfo;
mod theme;
mod there;
mod tmux;
mod settings;
mod tour;
mod tour_pages;
mod transcript;
mod ui;
mod upgrade;

use std::io::{self, Write};
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use crossterm::{
    cursor,
    event::{self, Event},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode},
};
use ratatui::{backend::Backend, buffer::Buffer, layout::Rect, widgets::{Paragraph, Widget, Wrap}, Terminal, TerminalOptions, Viewport, backend::CrosstermBackend};

use app::{App, BrashEvent};
use fx::Fx;
use executor::run_passthrough;

type Term = Terminal<safe_backend::SafeBackend<CrosstermBackend<io::Stdout>>>;

/// Current height of the live area; it grows when the typed command wraps.
static VIEW_H_NOW: AtomicU16 = AtomicU16::new(ui::VIEW_H);

fn make_terminal() -> io::Result<Term> {
    terminal_at(None)
}

/// The live area from `row` down, where the cursor has just been put (`None`: the terminal is asked where it is).
fn terminal_at(row: Option<u16>) -> io::Result<Term> {
    Terminal::with_options(
        safe_backend::SafeBackend::new(CrosstermBackend::new(io::stdout()), row.map(|y| ratatui::layout::Position { x: 0, y })).inside(frame::inset()),
        TerminalOptions { viewport: Viewport::Inline(VIEW_H_NOW.load(Ordering::Relaxed)) },
    )
}

/// The live area below what a program left on the screen. If the terminal does not say where that ends (it is slow, or
/// far), it goes on the last rows: brash is not left for that.
fn terminal_below() -> io::Result<Term> {
    terminal_at(None).or_else(|_| {
        let last = frame::size()?.1.saturating_sub(1);
        execute!(io::stdout(), frame::at(0, last), crossterm::style::Print("\r\n"))?;
        terminal_at(Some(last))
    })
}

/// Clear from `row` down, and leave the cursor there.
fn wipe_from(terminal: &mut Term, row: u16) -> io::Result<()> {
    let backend = terminal.backend_mut();
    backend.set_cursor_position((0, row))?;
    backend.clear_region(ratatui::backend::ClearType::AfterCursor)?;
    Backend::flush(backend)
}

/// Change the height of the live area (the bar grows/shrinks with the input).
/// Growing at the bottom of the screen pushes the bar's top edge up; shrinking keeps the
/// bar's bottom edge where it was.
fn resize_view(terminal: &mut Term, want: u16, fill_row: &mut Option<u16>) -> io::Result<()> {
    let rows = frame::size().map(|(_, r)| r).unwrap_or(24);
    let area = terminal.get_frame().area();
    let (old_top, old_h) = (area.y, area.height);
    if want == old_h {
        return Ok(());
    }
    let anchored = old_top + old_h >= rows; // bar sits on the last row of the screen
    let mut out = io::stdout();
    wipe_from(terminal, old_top)?;
    let mut new_top = old_top;
    if want < old_h && anchored {
        if fill_row.is_some() {
            // empty area above the bar: it just gets bigger
            new_top = rows.saturating_sub(want);
        } else {
            // pull the text above down so no blank gap opens over the bar
            let delta = old_h - want;
            if frame::on() {
                terminal.backend_mut().scroll_region_down(0..rows, delta)?;
            } else {
                write!(out, "\x1b[{}T", delta)?;
            }
            new_top = old_top + delta;
        }
    }
    execute!(out, frame::at(0, new_top))?;
    VIEW_H_NOW.store(want, Ordering::Relaxed);
    *terminal = terminal_at(Some(new_top))?;
    if want > old_h {
        // growing past the last row scrolls the screen up by `overflow` rows
        let overflow = (old_top + want).saturating_sub(rows);
        if let Some(r) = fill_row {
            *fill_row = Some(r.saturating_sub(overflow));
        }
    }
    Ok(())
}

/// Chunks (up to 4 KiB each) that may wait between the thread reading a program's output and
/// the main loop.
const PTY_QUEUE: usize = 16;
/// The most the main loop works on a program's output before looking at the keyboard again, so
/// Ctrl+C is heard however fast the output comes.
const PTY_SLICE: Duration = Duration::from_millis(8);
/// The least time between two paintings of an output that goes on coming.
const FRAME: Duration = Duration::from_millis(8);

/// Write queued lines above the live viewport (they become real scrollback).
///
/// `fill_row` is `Some(row)` while the area above the bar is still empty (after a
/// clear): lines are then written top-down at `row`. Once that area is full (or if
/// it was never empty) lines go through `insert_before`, which scrolls the text up.
fn flush_scrollback(
    terminal: &mut Term,
    app: &mut App,
    fill_row: &mut Option<u16>,
) -> io::Result<()> {
    // the logo to play as an animation once everything queued before it is on screen
    // the logo and the notes below it, to be played together as an animation
    type Logo = (Vec<ratatui::text::Line<'static>>, Vec<ratatui::text::Line<'static>>);
    let mut anim: Option<Logo> = None;
    if app.pending_clear {
        app.pending_clear = false;
        // At startup the queued lines are the banner: keep them. A `clear` drops them.
        let startup = std::mem::take(&mut app.startup_clear);
        let keep = if startup { std::mem::take(&mut app.scrollback) } else { Vec::new() };
        app.scrollback = keep;
        if !startup {
            app.history.clear();
            app.blocks.clear();
            app.rewritten = 0;
        }
        let mut out = io::stdout();
        // clear the screen; only an explicit `clear` also wipes the scrollback
        write!(out, "{}", if startup { "\x1b[2J" } else { "\x1b[2J\x1b[3J" })?;
        // park the cursor so the live bar sits at the bottom of the screen
        let rows = frame::size().map(|(_, r)| r).unwrap_or(24);
        frame::forget();
        frame::paint(app)?;
        let top = rows.saturating_sub(VIEW_H_NOW.load(Ordering::Relaxed));
        execute!(out, frame::at(0, top))?;
        out.flush()?;
        *terminal = terminal_at(Some(top))?;
        *fill_row = Some(0);
        if startup {
            // the logo first, then whatever went wrong while reading the configuration
            let notes = std::mem::take(&mut app.startup_notes);
            match app.banner.take() {
                Some(b) if app.logo_fx == Fx::None && notes.is_empty() => {
                    app.scrollback.extend(b); // as always: part of the text
                    app.scrollback.extend(notes);
                }
                Some(b) => {
                    anim = Some((b, notes));
                }
                None => app.scrollback.extend(notes),
            }
        }
    }
    write_scrollback(terminal, app, fill_row)?;
    if let Some((lines, notes)) = anim {
        play_banner(terminal, app, lines, notes, fill_row)?;
    }
    Ok(())
}

/// Draw `buf` (cells at 0,0) on the screen with its top row at `row0`.
fn draw_rows(terminal: &mut Term, buf: &Buffer, row0: u16) -> io::Result<()> {
    terminal.backend_mut().draw(buf.content().iter().enumerate().map(|(i, c)| {
        let (x, y) = buf.pos_of(i);
        (x, y + row0, c)
    }))?;
    Backend::flush(terminal.backend_mut())
}

/// Print the logo with its entrance effect (`logo_fx`), and below it the `notes` (problems
/// found in the configuration). The notes are written first, right under the room the logo
/// takes, so they are on screen from the start of the animation and not after it.
///
/// The last frame is the logo itself, written where the text would have gone, and it is
/// remembered like any other text. Any key press or resize skips to the end. Without room for
/// it (or without colors), everything is printed at once.
fn play_banner(
    terminal: &mut Term,
    app: &mut App,
    lines: Vec<ratatui::text::Line<'static>>,
    notes: Vec<ratatui::text::Line<'static>>,
    fill_row: &mut Option<u16>,
) -> io::Result<()> {
    let cols = terminal.size()?.width.max(1);
    let region_h = terminal.get_frame().area().y;
    // with errors in the configuration the logo turns red and shakes three times
    let failed = !notes.is_empty();
    let lines = if failed { banner::redden(lines) } else { lines };
    let h = lines.len() as u16;
    let row0 = fill_row.unwrap_or(0);
    // rows the notes take once wrapped to the width
    let note_rows = if notes.is_empty() {
        0
    } else {
        Paragraph::new(notes.clone()).wrap(Wrap { trim: false }).line_count(cols) as u16
    };
    let fits = h > 0
        && fill_row.is_some()
        && row0 + h + note_rows <= region_h
        && lines.iter().all(|l| l.width() <= cols as usize)
        && banner::supports_ansi();
    if !fits {
        app.scrollback = lines;
        app.scrollback.extend(notes);
        return write_scrollback(terminal, app, fill_row);
    }

    app.history.extend(lines.iter().cloned());
    app.history.extend(notes.iter().cloned());
    let area = Rect::new(0, 0, cols, h);
    let mut logo = Buffer::empty(area);
    Paragraph::new(lines).render(area, &mut logo);

    terminal.draw(|f| ui::render(f, app))?; // the bar is there from the start
    if note_rows > 0 {
        // under the logo's place, before anything moves
        let narea = Rect::new(0, 0, cols, note_rows);
        let mut nbuf = Buffer::empty(narea);
        Paragraph::new(notes).wrap(Wrap { trim: false }).render(narea, &mut nbuf);
        draw_rows(terminal, &nbuf, row0 + h)?;
    }
    let (fx_kind, ms) = if failed && app.config.animations {
        (fx::Fx::Shake, 450.0)
    } else {
        (app.logo_fx, app.config.logo_fx_ms.unwrap_or(700).clamp(50, 5000) as f64)
    };
    let start = std::time::Instant::now();
    loop {
        let t = (start.elapsed().as_secs_f64() * 1000.0 / ms).min(1.0);
        draw_rows(terminal, &fx::frame(&logo, fx_kind, t), row0)?;
        if t >= 1.0 || event::poll(Duration::from_millis(16))? {
            break; // done, or a key / resize: leave the key for the main loop
        }
    }
    draw_rows(terminal, &logo, row0)?; // the finished logo
    let next = row0 + h + note_rows;
    *fill_row = if next < region_h { Some(next) } else { None };
    Ok(())
}

/// Give their color to what a click copies, in the rows of `buf` (see `links::mark`).
fn mark_links(app: &App, buf: &mut Buffer) {
    if !app.config.mark_copyable {
        return;
    }
    let color = crate::theme::colors().path;
    for y in buf.area.top()..buf.area.bottom() {
        links::mark(buf, y, &app.cwd, color);
    }
}

/// Paint again the lines already on screen that a program has written over: the last
/// `app.rewritten` of the history, which end where the next line would go.
fn paint_rewritten(terminal: &mut Term, app: &mut App, fill_row: Option<u16>) -> io::Result<()> {
    let n = std::mem::take(&mut app.rewritten).min(app.history.len());
    if n == 0 {
        return Ok(());
    }
    app.painted = None;
    let width = terminal.size()?.width.max(1);
    let end = fill_row.unwrap_or(terminal.get_frame().area().y);
    let tail = &app.history[app.history.len() - n..];
    let total: usize = tail.iter().map(|l| line_rows(l, width)).sum();
    let h = total.min(end as usize) as u16; // what scrolled off the screen stays as it was
    if h == 0 {
        return Ok(());
    }
    let mut buf = Buffer::empty(Rect::new(0, 0, width, h));
    let skip = (total - h as usize) as u16;
    Paragraph::new(tail.to_vec()).wrap(Wrap { trim: false }).scroll((skip, 0)).render(buf.area, &mut buf);
    mark_links(app, &mut buf);
    draw_rows(terminal, &buf, end - h)
}

/// Write the queued lines above the bar (see `flush_scrollback`).
fn write_scrollback(
    terminal: &mut Term,
    app: &mut App,
    fill_row: &mut Option<u16>,
) -> io::Result<()> {
    paint_rewritten(terminal, app, *fill_row)?;
    if app.scrollback.is_empty() {
        return Ok(());
    }
    let lines = std::mem::take(&mut app.scrollback);
    app.painted = None; // the screen is written to here
    // what is painted: the lines, with guides in their indentation if they are on (the history keeps them as they are)
    let shown = if crate::look::get().indent_guides {
        let from = app.history.len().saturating_sub(200);
        let mut context: Vec<_> = app.history[from..].to_vec();
        let at = context.len();
        context.extend(lines.iter().cloned());
        crate::look::guides(&context, at)
    } else {
        lines.clone()
    };
    app.history.extend(lines.iter().cloned());
    if app.history.len() > app.config.scrollback_lines {
        let extra = app.history.len() - app.config.scrollback_lines;
        app.history.drain(..extra);
        app.blocks.trimmed(extra);
    }
    let width = terminal.size()?.width.max(1);
    let region_h = terminal.get_frame().area().y; // rows above the bar
    let mut start = 0;

    // a line of many screens (a file of data in one line): only its end is painted, as below
    let many = (20 * region_h as usize).max(1000);
    if app.config.fixed_bar && app.config.fast_output && lines.iter().any(|l| l.width() / width as usize > many) {
        app.scroll_off = draw_region(terminal, app, 0)?;
        app.painted = None;
        *fill_row = None;
        return Ok(());
    }
    if let Some(mut row) = *fill_row {
        // don't waste the very first row on a blank margin
        if row == 0 && lines.first().is_some_and(|l| l.width() == 0) {
            start = 1;
            // not on screen, so not in the history either: the rows of the one are those of the other
            let at = app.history.len() - lines.len();
            app.history.remove(at);
            app.blocks.removed(app.blocks.base + at);
            // (where the output of the running command begins is a line less)
            if app.running_body > app.blocks.base + at {
                app.running_body -= 1;
            }
        }
        while start < lines.len() && row < region_h {
            let para = Paragraph::new(shown[start].clone()).wrap(Wrap { trim: false });
            let h = para.line_count(width) as u16;
            let direct = h.min(region_h - row);
            let area = Rect::new(0, row, width, direct);
            let mut buf = Buffer::empty(area);
            para.clone().render(area, &mut buf);
            mark_links(app, &mut buf);
            terminal.backend_mut().draw(
                buf.content().iter().enumerate().map(|(i, c)| {
                    let (x, y) = buf.pos_of(i);
                    (x, y, c)
                }),
            )?;
            Backend::flush(terminal.backend_mut())?;
            row += direct;
            start += 1;
            if h > direct {
                // line only partly fits: the rest scrolls in below it
                let rest = para.scroll((direct, 0));
                terminal.insert_before(h - direct, |b| {
                    rest.render(b.area, b);
                    mark_links(app, b);
                })?;
                row = region_h;
            }
        }
        *fill_row = if row < region_h { Some(row) } else { None };
    }

    // a burst of many screens (20 or more, and 1000 lines at least): only the end is painted (the rest is in the history, to scroll to)
    if fill_row.is_none() && app.config.fixed_bar && app.config.fast_output && lines.len() - start > many {
        let keep = region_h.max(8) as usize + 4;
        let held = lines.len() - start - keep;
        start += held;
        app.held_lines += held;
        let total = app.held_lines;
        app.show_toast(format!("fast output: only its end is shown, {total} lines held (scroll up or Alt+/ to read them)"));
    }
    for chunk in shown[start..].chunks(40) {
        let para = Paragraph::new(chunk.to_vec()).wrap(Wrap { trim: false });
        let h = para.line_count(width) as u16;
        terminal.insert_before(h, |buf| {
            para.render(buf.area, buf);
            mark_links(app, buf);
        })?;
    }
    Ok(())
}

/// Hash of everything the live bar displays; a redraw is needed only when it changes.
fn view_signature(app: &App) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    app.input_chars.hash(&mut h);
    app.input_cursor.hash(&mut h);
    if let Some((label, line, off)) = app.search_view() {
        (label, line, off).hash(&mut h);
    }
    app.completions.hash(&mut h);
    app.completion_idx.hash(&mut h);
    app.completion_chosen.hash(&mut h);
    app.progress_shown().map(|p| (p * 4.0) as u32).hash(&mut h);
    app.cursor_level().map(|l| (l * 8.0) as u8).hash(&mut h);
    (app.glitch_state().map(|g| g.1), app.sweep_state().map(|t| (t * 15.0) as u8)).hash(&mut h);
    app.toast_age().map(|ms| ms / 90).hash(&mut h);
    app.bar_prompt().hash(&mut h); // changes when \t etc. tick over
    app.bar_titles().hash(&mut h);
    app.bar_around().hash(&mut h);
    app.bar_command_right().hash(&mut h);
    app.preview_text().hash(&mut h);
    app.toast_text().hash(&mut h);
    (app.toast_level().map(|l| (l * 24.0) as u8), app.flash_active(), app.breath().map(|b| (b * 8.0) as u8), app.run_timer_text(), app.toasts_waiting()).hash(&mut h);
    // the list that is open, the one chosen in it, and what is shown of it
    app.palette.as_ref().map(|p| (p.selected, &p.query, p.preview_lines())).hash(&mut h);
    app.block_hint().hash(&mut h);
    app.mood().map(|(c, much)| (c, (much * 40.0) as u8)).hash(&mut h);
    (app.sum_text(), app.impact_hint(), app.assist_hint()).hash(&mut h);
    app.watch_hint().hash(&mut h);
    app.eta_text().hash(&mut h);
    (&app.typing_next, &app.queue).hash(&mut h);
    app.pin.as_ref().map(|p| (&p.command, p.lines.iter().map(ratatui::text::Line::to_string).collect::<Vec<_>>())).hash(&mut h);
    crate::upgrade::notice().hash(&mut h);
    crate::upgrade::available().hash(&mut h);
    there::late().hash(&mut h);
    app.term_cols.hash(&mut h);
    app.term_rows.hash(&mut h);
    app.is_running().hash(&mut h);
    if app.is_running() {
        app.spinner_char().hash(&mut h);
        app.running_command.hash(&mut h);
        app.running_line_buffer.partial().hash(&mut h);
        (app.waiting.is_some(), app.ask_keys).hash(&mut h);
    }
    h.finish()
}

/// How many rows a line takes at `cols` columns (most take one, and that is known without
/// wrapping it: the history can be 20000 lines or more, and this runs for each of them).
fn line_rows(l: &ratatui::text::Line<'static>, cols: u16) -> usize {
    if l.width() <= cols as usize {
        return 1;
    }
    Paragraph::new(l.clone()).wrap(Wrap { trim: false }).line_count(cols).max(1)
}

/// The rows, counted up from the last of the output, of the block chosen with the keyboard
/// (without the blank line before it), and whether its command worked.
fn selected_rows(app: &App, cols: u16) -> Option<(std::ops::Range<usize>, bool)> {
    let block = app.blocks.get(app.blocks.selected?)?;
    let (mut start, end) = (block.start - app.blocks.base, block.end - app.blocks.base);
    let lines = app.history.get(start..end)?;
    if lines.len() > 1 && lines[0].width() == 0 {
        start += 1;
    }
    let rows = |l: &[ratatui::text::Line<'static>]| l.iter().map(|l| line_rows(l, cols)).sum::<usize>();
    let below = rows(&app.history[end..]);
    Some((below..below + rows(&app.history[start..end]), block.ok))
}

/// A bar at the left of row `y`: what is there moves one column to the right.
fn mark_row(buf: &mut Buffer, y: u16, color: Option<ratatui::style::Color>) {
    let (left, width) = (buf.area.x, buf.area.width);
    for x in (left + 1..left + width).rev() {
        buf[(x, y)] = buf[(x - 1, y)].clone();
    }
    // (a wide character pushed to the last column would not fit there)
    let last = &mut buf[(left + width - 1, y)];
    if ratatui::text::Span::raw(last.symbol()).width() > 1 {
        last.set_symbol(" ");
    }
    let first = &mut buf[(left, y)];
    first.reset();
    first.set_symbol("▎");
    if let Some(color) = color {
        first.set_fg(color);
    }
}

/// What `region` paints, and what is needed to know what is where.
struct Region {
    buf: Buffer,
    /// the offset actually shown (the first line of the history is as far as it goes)
    offset: usize,
    /// how many rows the lines used amount to
    total: usize,
    /// the output row (counted up from the last) that the top row of the screen shows
    top_end: i64,
    /// the first row under the floating panel, if one is open
    covered: Option<u16>,
}

/// The rows above the bar (`avail` of them, `cols` wide) as the history shows them when the output
/// is scrolled `offset` rows up from the end, with what is selected marked.
/// Where the errors (`true`) and warnings (`false`) of the history are, by line: for the marks at the side
/// (`minimap`). Looked for again only when the history changed.
fn trouble_lines(app: &App) -> Vec<(usize, bool)> {
    type Kept = ((usize, usize, usize), Vec<(usize, bool)>);
    thread_local! {
        static KEPT: std::cell::RefCell<Kept> = const { std::cell::RefCell::new(((usize::MAX, 0, 0), Vec::new())) };
    }
    // (the last line counts too: a line that grew is another one)
    let key = (app.history.len(), app.blocks.base, app.history.last().map_or(0, |l| l.width()));
    KEPT.with(|k| {
        let mut k = k.borrow_mut();
        if k.0 != key {
            let found = app.history.iter().enumerate().filter_map(|(i, l)| {
                let text: String = l.spans.iter().map(|s| s.content.as_ref()).collect();
                look::trouble(&text).map(|e| (i, e))
            });
            *k = (key, found.collect());
        }
        k.1.clone()
    })
}

/// The first line with an error or a warning that the mark at screen row `row` stands for.
fn minimap_hit(app: &App, avail: u16, row: u16) -> Option<usize> {
    let n = app.history.len();
    trouble_lines(app).into_iter().map(|(i, _)| i).find(|&i| mark_row_of(i, n, avail) == row)
}

/// The row of `avail` that line `i` of `n` is at in the marks.
fn mark_row_of(i: usize, n: usize, avail: u16) -> u16 {
    (i * avail as usize / n.max(1)).min(avail.saturating_sub(1) as usize) as u16
}

fn region(app: &App, cols: u16, avail: u16, offset: usize) -> Region {
    // in block mode the output makes room for the box of its keys
    let full = avail;
    let avail = avail - panel::block_help_rows(app, cols, avail);
    let height = |l: &ratatui::text::Line<'static>| line_rows(l, cols);
    // Only the lines that touch the window are laid out (the history is 20000 lines or more, and
    // this runs for every turn of the wheel): `below` rows of lines wholly under it are counted,
    // not drawn.
    let pass = |offset: usize| {
        let want = offset + avail as usize;
        let (mut below, mut end) = (0usize, app.history.len());
        while end > 0 {
            let h = height(&app.history[end - 1]);
            if below + h > offset {
                break;
            }
            below += h;
            end -= 1;
        }
        let (mut rows, mut start) = (0usize, end);
        while start > 0 && below + rows < want {
            start -= 1;
            rows += height(&app.history[start]);
        }
        (start, end, below, rows)
    };
    let (mut start, mut end, mut below, mut rows) = pass(offset);
    let mut offset = offset;
    // the history ran out before the window was full: it cannot be scrolled that far
    if below + rows < offset + avail as usize {
        offset = (below + rows).saturating_sub(avail as usize).min(offset);
        (start, end, below, rows) = pass(offset);
    }
    let total = below + rows;
    // rows of the first line to cut: the slice holds `offset - below` rows under the window
    let skip = rows.saturating_sub(avail as usize + (offset - below.min(offset))) as u16;
    // a short history is painted from the top: the first row shows the oldest output row
    let top_end = if total < avail as usize { total as i64 - 1 } else { (offset + avail as usize) as i64 - 1 };
    let area = Rect::new(0, 0, cols, avail);
    let mut buf = Buffer::empty(Rect::new(0, 0, cols, full));
    let mut covered = None;
    if avail > 0 {
        let shown = if crate::look::get().indent_guides {
            // (the lines before the window say what the indentation is)
            let from = start.saturating_sub(200);
            crate::look::guides(&app.history[from..end], start - from)
        } else {
            app.history[start..end].to_vec()
        };
        Paragraph::new(shown).wrap(Wrap { trim: false }).scroll((skip, 0)).render(area, &mut buf);
        mark_links(app, &mut buf);
        if let Some(sel) = &app.selection {
            for y in 0..avail {
                sel.highlight(&mut buf, y, top_end - y as i64);
            }
        }
        if let Some((rows, ok)) = selected_rows(app, cols) {
            let theme = crate::theme::colors();
            let color = theme.by_key(if ok { "success" } else { "error" });
            for y in (0..avail).filter(|&y| usize::try_from(top_end - y as i64).is_ok_and(|r| rows.contains(&r))) {
                mark_row(&mut buf, y, color);
            }
        }
        if let Some(find) = &app.find {
            let current = find_rows(app, cols);
            let color = crate::theme::colors().warn;
            for y in 0..avail {
                let here = current.as_ref().is_some_and(|r| usize::try_from(top_end - y as i64).is_ok_and(|row| r.contains(&row)));
                find.mark(&mut buf, y, here.then_some(color));
            }
        }
        // when the output is scrolled back and long: where its errors and warnings are, at the right edge
        if offset > 0 && app.config.minimap && cols > 40 && app.history.len() > 2 * avail as usize {
            let th = crate::theme::colors();
            let n = app.history.len();
            let mut at: std::collections::HashMap<u16, bool> = std::collections::HashMap::new();
            for (i, error) in trouble_lines(app) {
                let e = at.entry(mark_row_of(i, n, avail)).or_insert(false);
                *e |= error;
            }
            for (y, error) in at {
                let cell = &mut buf[(cols - 1, y)];
                if cell.symbol() == " " {
                    cell.set_symbol("▐");
                    cell.set_fg(if error { th.error } else { th.warn });
                }
            }
        }
        covered = panel::draw(app, &mut buf);
        if full > avail {
            panel::block_help(app, &mut buf);
        }
        if offset > 0 {
            // where we are, in the corner where it gets in the way least
            let label = format!(" ↓ {offset} ");
            let w = label.chars().count() as u16;
            if w < cols {
                let style = ratatui::style::Style::default().add_modifier(ratatui::style::Modifier::REVERSED | ratatui::style::Modifier::DIM);
                buf.set_string(cols - w, avail - 1, label, style);
            }
        }
    }
    Region { buf, offset, total, top_end, covered }
}

/// Put a region on the screen: the rows above the bar, and only the cells that differ from what
/// was painted last (a drag or the wheel changes a few of them; sending all is what made it slow).
fn paint(terminal: &mut Term, app: &mut App, reg: Region) -> io::Result<usize> {
    let Region { buf, offset, top_end, covered, .. } = reg;
    app.panel_top = covered;
    {
        let changed: Vec<(u16, u16, &ratatui::buffer::Cell)> = match app.painted.as_ref() {
            // (a row that differs is sent whole: a few rows, and the terminal gets the text as text)
            Some(prev) if prev.area == buf.area => {
                let rows: std::collections::HashSet<u16> = prev.diff(&buf).into_iter().map(|(_, y, _)| y).collect();
                buf.content().iter().enumerate().filter_map(|(i, c)| {
                    let (x, y) = buf.pos_of(i);
                    rows.contains(&y).then_some((x, y, c))
                }).collect()
            }
            _ => buf.content().iter().enumerate().map(|(i, c)| {
                let (x, y) = buf.pos_of(i);
                (x, y, c)
            }).collect(),
        };
        if !changed.is_empty() {
            execute!(io::stdout(), crossterm::terminal::BeginSynchronizedUpdate)?;
            terminal.backend_mut().draw(changed.into_iter())?;
            Backend::flush(terminal.backend_mut())?;
            execute!(io::stdout(), crossterm::terminal::EndSynchronizedUpdate)?;
        }
    }
    app.top_end = top_end;
    app.painted = Some(buf);
    Ok(offset)
}

/// Show the output `offset` rows up (`fixed_bar`): only the rows above the bar are painted, the
/// bar and the rows around it stay as they are. Returns the offset that could be shown.
fn draw_region(terminal: &mut Term, app: &mut App, offset: usize) -> io::Result<usize> {
    let cols = terminal.size()?.width.max(1);
    let avail = terminal.get_frame().area().y;
    let reg = region(app, cols, avail, offset);
    paint(terminal, app, reg)
}

/// Scroll the output by `delta` rows (positive: towards older lines).
fn scroll_output(terminal: &mut Term, app: &mut App, delta: i64) -> io::Result<()> {
    let want = (app.scroll_off as i64 + delta).max(0) as usize;
    if want == app.scroll_off {
        return Ok(());
    }
    app.scroll_off = draw_region(terminal, app, want)?;
    Ok(())
}

/// Back to the end of the output, nothing selected (what a key press, a new command or a
/// full-screen program needs).
fn snap_to_live(terminal: &mut Term, app: &mut App) -> io::Result<()> {
    // (what was selected goes with it: typing, or a new command, is the end of that)
    let had_selection = app.selection.take().is_some() | app.blocks.selected.take().is_some() | app.find.take().is_some();
    app.selecting = false;
    app.drag_at = None;
    app.side_from = None;
    if app.scroll_off > 0 || had_selection {
        app.scroll_off = 0;
        app.painted = None; // (what is on screen may be the live output, not a painted region)
        draw_region(terminal, app, 0)?;
    }
    Ok(())
}

/// Give the whole terminal to `command` until it ends; its exit status.
fn in_the_terminal(terminal: &mut Term, app: &mut App, fill_row: &mut Option<u16>, command: &str, cwd: &str) -> io::Result<i32> {
    let top = terminal.get_frame().area().y;
    // Wipe the live bar so the program starts on a clean line
    snap_to_live(terminal, app)?;
    terminal.clear()?;
    mouse_reporting(false);
    let framed = frame::on();
    if framed {
        frame::lift(top)?;
    }
    let exit_code = run_passthrough(command, cwd);
    if app.config.fixed_bar {
        mouse_reporting(true);
    }
    // A full-screen program (vim, less...) prints nothing on the main screen: the cursor
    // is where it started (`top`), plus the line break before it and the one after.
    // The text above is untouched, so keep the layout: bar back in place, and the check
    // mark goes right under the command instead of leaving a gap.
    let (cx, cy) = wake::cursor_position().unwrap_or((0, 0));
    if framed {
        (app.term_cols, app.term_rows) = frame::back(&app.config)?;
        if cy == top + 2 {
            repaint(terminal, app, fill_row)?;
        } else {
            frame_again(terminal, fill_row, (cx, cy))?;
        }
        return Ok(exit_code);
    }
    if fill_row.is_some() && cy == top + 2 {
        execute!(
            io::stdout(),
            cursor::MoveTo(0, top),
            crossterm::terminal::Clear(crossterm::terminal::ClearType::FromCursorDown)
        )?;
    } else {
        // it wrote on the screen: re-anchor the bar below whatever it left
        *fill_row = None;
    }
    *terminal = terminal_below()?;
    Ok(exit_code)
}

/// The frame around what a program left on the screen, which ends at `cursor`, and the bar below.
fn frame_again(terminal: &mut Term, fill_row: &mut Option<u16>, cursor: (u16, u16)) -> io::Result<()> {
    *fill_row = None;
    // (it may not fit any more)
    let row = if frame::on() { Some(frame::put_back(cursor, VIEW_H_NOW.load(Ordering::Relaxed))?) } else { None };
    *terminal = terminal_at(row)?;
    Ok(())
}

/// Open the line, or a text, in the editor.
fn edit(terminal: &mut Term, app: &mut App, fill_row: &mut Option<u16>, what: editor::Edit) -> io::Result<()> {
    let (text, kind) = match &what {
        editor::Edit::Line => (app.input_chars.iter().collect::<String>(), "sh"),
        editor::Edit::Text(text) => (text.clone(), "txt"),
        editor::Edit::File(command, said) => {
            let cwd = app.cwd.clone();
            let code = in_the_terminal(terminal, app, fill_row, command, &cwd)?;
            app.show_toast(if code == 0 { said.clone() } else { "the editor failed".to_string() });
            app.painted = None;
            return Ok(());
        }
    };
    let path = match editor::scratch(&text, kind) {
        Ok(path) => path,
        Err(e) => {
            app.show_toast(format!("cannot write a file to edit: {e}"));
            return Ok(());
        }
    };
    let command = format!("{} {}", editor::command(), executor::shell_quote(&path.to_string_lossy()));
    let cwd = app.cwd.clone();
    let code = in_the_terminal(terminal, app, fill_row, &command, &cwd)?;
    if matches!(what, editor::Edit::Line) {
        match std::fs::read_to_string(&path) {
            // (an editor that was left with an error changes nothing)
            Ok(saved) if code == 0 => {
                app.input_chars = editor::as_line(&saved);
                app.input_cursor = app.input_chars.len();
            }
            _ => app.show_toast("the editor failed: the line is as it was"),
        }
    }
    let _ = std::fs::remove_file(&path);
    app.painted = None;
    Ok(())
}

/// Give the whole screen to a view of brash's own (the tour, a table, JSON), and come back.
fn on_own_screen<T>(terminal: &mut Term, app: &mut App, view: impl FnOnce() -> io::Result<T>) -> io::Result<T> {
    let top = terminal.get_frame().area().y;
    snap_to_live(terminal, app)?;
    close_panel(terminal, app)?;
    mouse_reporting(false);
    let taken = view();
    if app.config.fixed_bar {
        mouse_reporting(true);
    }
    // the main screen is as it was: only the bar is drawn again
    wipe_from(terminal, top)?;
    *terminal = terminal_at(Some(top))?;
    app.painted = None;
    taken
}

fn magit_options(app: &App) -> magit::Options {
    let o = &app.config.extras;
    magit::Options { recent: o.git_recent, refresh: o.git_refresh, message_box: o.git_message_box, confirm: o.git_confirm, words: o.git_words, ai: ai::who(o), ai_confirm: o.ai_confirm }
}

/// `brash-touched`: what an agent changed, to take back what is not wanted.
fn show_changes(terminal: &mut Term, app: &mut App, whose: &str, changes: ai::touched::Changes) -> io::Result<Option<ai::touched::Changes>> {
    let options = magit_options(app);
    let (copied_text, left) = on_own_screen(terminal, app, || magit::View::new(changes.top.clone(), options).show_changes(whose, changes))?;
    if let Some(text) = copied_text {
        app.keep_clip(&text);
        app.last_copied = Some(text);
    }
    app.refresh_git_state();
    Ok(left)
}

/// A list of brash's own, and what is chosen in it. After looking at one of them, the list is there again.
fn show_board(terminal: &mut Term, app: &mut App, mut board: board::Board) -> io::Result<()> {
    loop {
        let name = format!("brash-{}", match board.title.as_str() {
            "agents" => "agents",
            "repositories" => "repos",
            "tries" => "try",
            _ => "",
        });
        match on_own_screen(terminal, app, || board.show())? {
            None => return Ok(()),
            Some(board::Outcome::Run(line)) => {
                app.run_command(line);
                return Ok(());
            }
            Some(board::Outcome::Pane(pane)) => {
                if !tmux::go(&pane) {
                    app.show_toast("that pane is not there any more");
                }
                return Ok(());
            }
            Some(board::Outcome::Git(top)) => show_magit(terminal, app, &top, "")?,
            Some(board::Outcome::Changes(whose, changes)) => {
                show_changes(terminal, app, &whose, changes)?;
            }
        }
        match app.board_of(&name) {
            Some(b) => board = b,
            None => return Ok(()),
        }
    }
}

/// `brash-git`: the repository on a screen of its own.
fn show_magit(terminal: &mut Term, app: &mut App, top: &std::path::Path, ask: &str) -> io::Result<()> {
    let options = magit_options(app);
    let copied_text = on_own_screen(terminal, app, || magit::View::new(top.to_path_buf(), options).show(ask))?;
    if let Some(text) = copied_text {
        // (it was sent to the terminal as it was copied: here it is only kept)
        app.keep_clip(&text);
        app.last_copied = Some(text);
    }
    app.git_branch = git::get_git_branch(&app.cwd);
    app.refresh_git_state();
    Ok(())
}

/// The pixels of a cell, or what is usual if the terminal does not say.
fn cell_size() -> (u16, u16) {
    match crossterm::terminal::window_size() {
        Ok(w) if w.columns > 0 && w.rows > 0 && w.width / w.columns >= 3 && w.height / w.rows >= 6 => (w.width / w.columns, w.height / w.rows),
        _ => (10, 20),
    }
}

/// `brash-config`: settings with examples; what is chosen is written in `brash.conf` all at once.
fn show_settings(terminal: &mut Term, app: &mut App, ask: &str) -> io::Result<()> {
    let screen = settings::Screen::new(&app.config, ask);
    let outcome = on_own_screen(terminal, app, || screen.show())?;
    let (changes, edit) = match outcome {
        settings::Outcome::Cancel => {
            app.show_toast("brash-config: nothing was changed");
            return Ok(());
        }
        settings::Outcome::Saved(c) => (c, false),
        settings::Outcome::Editor(c) => (c, true),
    };
    if !changes.is_empty() {
        match settings::save(&changes) {
            Ok(_) => {
                // what can be seen at once is given to the running brash; the rest is read by the next one
                settings::apply_to(&mut app.config, &changes);
                tmux::use_options(&app.config.tmux, &app.config.tmux_mark);
                app.show_toast(format!("saved {} in brash.conf: in use now", if changes.len() == 1 { "1 setting".to_string() } else { format!("{} settings", changes.len()) }));
            }
            Err(e) => app.show_toast(e),
        }
    }
    if edit {
        if let Some(path) = config::config_path() {
            let command = links::editor_command(&editor::command(), &path, None, None);
            app.edit = Some(editor::Edit::File(command, "brash.conf: the next brash reads what you saved".to_string()));
        }
    }
    Ok(())
}

fn show_tour(terminal: &mut Term, app: &mut App) -> io::Result<()> {
    let (logo, _) = banner::startup_lines(&app.config, &app.cwd, None);
    let ask = std::mem::take(&mut app.tour_ask);
    if let Some(example) = on_own_screen(terminal, app, || tour::Tour::new(logo, &ask).show())? {
        app.take_command(example);
    }
    Ok(())
}

/// The table on a screen of its own; a cell taken goes on the line.
fn show_table(terminal: &mut Term, app: &mut App, found: table::Table) -> io::Result<()> {
    if let Some(cell) = on_own_screen(terminal, app, || table::View::new(found).show())?.filter(|c| !c.is_empty()) {
        app.insert_thing(&cell);
    }
    Ok(())
}

/// The JSON tree on a screen of its own; a path goes on the line, or something is copied.
fn show_json(terminal: &mut Term, app: &mut App, view: json::View) -> io::Result<()> {
    match on_own_screen(terminal, app, || view.show())? {
        // (as `jq` takes it: whole, in quotes if the shell would read something in it)
        Some(json::Taken::Line(path)) => {
            let plain = path.chars().all(|c| c.is_ascii_alphanumeric() || "._".contains(c));
            app.insert_word(if plain { path } else { executor::shell_quote(&path) });
        }
        Some(json::Taken::Copy(what, text)) => {
            let done = copied(app, what);
            copy_text(app, text, &done);
        }
        None => {}
    }
    Ok(())
}

/// What the floating panel shows now: when it changes, the screen is painted again.
fn panel_signature(app: &App) -> Option<u64> {
    use std::hash::{Hash, Hasher};
    if app.is_running() {
        return None;
    }
    if app.recall.is_none() && app.completions.is_empty() && app.palette.is_none() && app.explain.is_none() && app.knob.is_none() && !panel::shows_impact(app) && !panel::shows_flow(app) {
        // nothing open: the rain, if it is falling
        return app.idle_view().map(|v| {
            let mut h = std::collections::hash_map::DefaultHasher::new();
            (v.frame, (v.level * 16.0) as u8, v.kind as u8, v.locked, &v.prompt).hash(&mut h);
            h.finish()
        });
    }
    let mut h = std::collections::hash_map::DefaultHasher::new();
    app.panel_level().map(|l| (l * 12.0) as u8).hash(&mut h);
    (&app.completions, app.completion_idx, app.completion_chosen, &app.input_chars, app.term_cols).hash(&mut h);
    app.explain.as_ref().map(|e| (&e.of, app.input_cursor)).hash(&mut h);
    if let Some(p) = app.picture(app.panel_room) {
        (p.id, p.ready).hash(&mut h);
    }
    if let Some(seen) = app.impact().filter(|_| panel::shows_impact(app)) {
        (seen.summary(), seen.items.len(), seen.items.first().map(|i| &i.name), seen.items.last().map(|i| &i.name)).hash(&mut h);
    }
    if let Some(flow) = app.flow().filter(|_| panel::shows_flow(app)) {
        flow.steps.iter().for_each(|s| (&s.text, s.lines, s.more, s.not_run, s.failed).hash(&mut h));
        flow.sample.hash(&mut h);
    }
    if let Some(k) = &app.knob {
        (k.from, k.text(), k.high as u64).hash(&mut h);
    }
    if let Some(p) = &app.recall {
        (&p.query, p.selected, p.matches.len(), p.scope.name()).hash(&mut h);
    }
    if let Some(p) = &app.palette {
        (&p.query, p.selected, p.shown.len(), p.preview_lines()).hash(&mut h);
    }
    Some(h.finish())
}

/// Paint the floating panel, or take it away, if it changed. Only the rows it covers (or covered)
/// are written, so whatever else is on the screen stays.
fn sync_panel(terminal: &mut Term, app: &mut App) -> io::Result<()> {
    use std::io::Write;
    app.panel_room = terminal.get_frame().area().y;
    let sig = panel_signature(app);
    if sig == app.panel_sig {
        return Ok(());
    }
    if app.panel_sig.is_none() && sig.is_some() {
        app.panel_since = Some(std::time::Instant::now());
    }
    app.panel_sig = sig;
    let (cols, avail) = (terminal.size()?.width.max(1), terminal.get_frame().area().y);
    let reg = region(app, cols, avail, app.scroll_off);
    if let Some(from) = reg.covered.into_iter().chain(app.panel_top).min() {
        let rows = (from.min(avail) as usize * cols as usize)..reg.buf.content().len();
        let seen = panel::picture_at(app, cols, avail);
        let before = app.picture_sent;
        let sends = seen.as_ref().and_then(|(p, _)| Some((p.id, p.to_send()?)));
        execute!(io::stdout(), crossterm::terminal::BeginSynchronizedUpdate)?;
        // (the terminal has it before the cells that show it are written)
        if let Some((id, (data, tmux))) = &sends {
            if before != Some((*id, *tmux)) {
                io::stdout().write_all(data)?;
            }
        }
        app.picture_sent = sends.map(|(id, (_, tmux))| (id, tmux));
        terminal.backend_mut().draw(rows.map(|i| {
            let (x, y) = reg.buf.pos_of(i);
            (x, y, &reg.buf.content()[i])
        }))?;
        Backend::flush(terminal.backend_mut())?;
        let (dx, dy) = frame::inset();
        if let Some(data) = seen.and_then(|(p, at)| p.to_write(Rect { x: at.x + dx, y: at.y + dy, ..at })) {
            io::stdout().write_all(&data)?;
        }
        // the one of before is not on the screen any more
        if let Some((id, tmux)) = before.filter(|b| app.picture_sent != Some(*b)) {
            io::stdout().write_all(&picture::forget(id, tmux))?;
        }
        execute!(io::stdout(), crossterm::terminal::EndSynchronizedUpdate)?;
    }
    app.panel_top = reg.covered;
    app.painted = None;
    Ok(())
}

/// Close what floats, and take it off the screen.
fn close_panel(terminal: &mut Term, app: &mut App) -> io::Result<()> {
    app.dismiss_completions();
    app.close_recall(None);
    sync_panel(terminal, app)
}

/// Block mode: the screen is painted with the chosen block in sight and marked.
fn show_block(terminal: &mut Term, app: &mut App, fill_row: &mut Option<u16>) -> io::Result<()> {
    let (cols, avail) = (terminal.size()?.width.max(1), terminal.get_frame().area().y);
    let seen = avail - panel::block_help_rows(app, cols, avail);
    let mut want = app.scroll_off;
    if let Some((rows, _)) = selected_rows(app, cols) {
        // all of it in sight, moving as little as possible; if it does not fit, its beginning
        let lowest = rows.end.saturating_sub(seen as usize);
        want = if lowest <= rows.start { want.clamp(lowest, rows.start) } else { lowest };
    }
    let reg = region(app, cols, avail, want);
    // (folding can leave less than a screenful: the next line goes right after it. What the box
    // of keys leaves in sight says nothing of that: the whole screen is what counts)
    let mut rows = 0;
    for line in app.history.iter().rev() {
        rows += line_rows(line, cols);
        if rows >= avail as usize {
            break;
        }
    }
    *fill_row = (rows < avail as usize).then_some(rows as u16);
    app.scroll_off = paint(terminal, app, reg)?;
    Ok(())
}

/// `Ctrl+Up` and, once in block mode, its keys. False if the key is not for blocks (and then
/// block mode is over).
fn block_key(terminal: &mut Term, app: &mut App, k: crossterm::event::KeyEvent, fill_row: &mut Option<u16>) -> io::Result<bool> {
    use crossterm::event::{KeyCode, KeyModifiers};
    if !app.config.fixed_bar || app.is_running() {
        return Ok(false);
    }
    let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
    let Some(i) = app.blocks.selected else {
        if !(ctrl && k.code == KeyCode::Up) || app.search_view().is_some() {
            return Ok(false);
        }
        snap_to_live(terminal, app)?;
        close_panel(terminal, app)?;
        flush_scrollback(terminal, app, fill_row)?;
        match app.blocks.len().checked_sub(1) {
            Some(last) => {
                app.blocks.selected = Some(last);
                app.painted = None;
                show_block(terminal, app, fill_row)?;
            }
            None => app.show_toast("No command blocks yet"),
        }
        return Ok(true);
    };
    match k.code {
        KeyCode::Up => app.blocks.selected = Some(i.saturating_sub(1)),
        KeyCode::Down => app.blocks.selected = Some((i + 1).min(app.blocks.len().saturating_sub(1))),
        KeyCode::Char('c') if !ctrl => match app.blocks.output(i, &app.history) {
            Some(out) => {
                let n = out.lines().count();
                let done = copied(app, &format!("{n} line{}", if n == 1 { "" } else { "s" }));
                copy_text(app, out, &done);
            }
            None => app.show_toast("This command left no output"),
        },
        KeyCode::Char('e') if !ctrl => match app.blocks.output(i, &app.history) {
            Some(out) => {
                snap_to_live(terminal, app)?;
                app.edit = Some(editor::Edit::Text(out + "\n"));
                return Ok(true);
            }
            None => app.show_toast("This command left no output"),
        },
        KeyCode::Char('t') if !ctrl => match app.table_of_block(i) {
            Ok(found) => {
                snap_to_live(terminal, app)?;
                app.table = Some(found);
                return Ok(true);
            }
            Err(e) => app.show_toast(e),
        },
        KeyCode::Char('m') if !ctrl => {
            if let Some((text, hidden)) = app.markdown_of_block(i) {
                let done = format!("{}{}", copied(app, "the block as Markdown"), actions::hidden_note(hidden));
                copy_text(app, text, &done);
            }
        }
        KeyCode::Char('j') if !ctrl => match app.json_of_block(i) {
            Ok(view) => {
                snap_to_live(terminal, app)?;
                app.json = Some(view);
                return Ok(true);
            }
            Err(e) => app.show_toast(e),
        },
        KeyCode::Char('p') if !ctrl => {
            snap_to_live(terminal, app)?;
            match app.pin_block(i) {
                Ok(true) => app.show_toast("pinned · brash-unpin lets it go"),
                Ok(false) => app.show_toast("no longer pinned"),
                Err(e) => app.show_toast(e),
            }
            return Ok(true);
        }
        KeyCode::Char('n') if !ctrl => {
            snap_to_live(terminal, app)?;
            app.begin_note(i);
            return Ok(true);
        }
        KeyCode::Char('x') if !ctrl => {
            let marked = app.blocks.toggle_mark(i);
            app.show_toast(if marked { "marked: brash-save FILE.sh, .md or .cast" } else { "no longer marked" });
        }
        KeyCode::Char('v') if !ctrl => match app.side_from.take() {
            None => {
                app.side_from = Some(i);
                app.show_toast("now choose the other, and v again");
            }
            Some(other) if other == i => app.show_toast("side by side: never mind"),
            Some(other) => {
                let view = app.side_view(other.min(i), other.max(i));
                snap_to_live(terminal, app)?;
                app.side = view;
                return Ok(true);
            }
        },
        KeyCode::Char('?') if !ctrl => {
            snap_to_live(terminal, app)?;
            if let Err(e) = app.ask_why(Some(i), "") {
                app.show_toast(e);
            }
            return Ok(true);
        }
        KeyCode::Char('a') if !ctrl => {
            snap_to_live(terminal, app)?;
            if let Err(e) = app.tell_agent(Some(i), "") {
                app.show_toast(e);
            }
            return Ok(true);
        }
        KeyCode::Char('|') if !ctrl => {
            snap_to_live(terminal, app)?;
            app.take_command("| ");
            app.pipe_from = Some(i);
            return Ok(true);
        }
        KeyCode::Char('s') if !ctrl => match app.picture_of_block(i) {
            Ok((path, hidden)) => {
                // copied here, to say both things at once
                let name = std::path::Path::new(&path).file_name().map_or(path.clone(), |n| n.to_string_lossy().into_owned());
                if let Some((_, picture)) = app.clipboard.take() {
                    let done = format!("{} · written: {name}{}", copied(app, "the SVG"), actions::hidden_note(hidden));
                    copy_text(app, picture, &done);
                }
            }
            Err(e) => app.show_toast(e),
        },
        KeyCode::Char('d') if !ctrl => match app.diff_block(i) {
            Ok(lines) => {
                let command = app.blocks.get(i).map(|b| b.command.clone()).unwrap_or_default();
                snap_to_live(terminal, app)?;
                app.say(&format!("brash-diff {command}"), lines, 0);
                return Ok(true);
            }
            Err(e) => app.show_toast(e),
        },
        KeyCode::Char('w') if !ctrl => {
            let command = app.blocks.get(i).map(|b| b.command.clone());
            snap_to_live(terminal, app)?;
            if let Some(command) = command {
                app.run_command(format!("brash-watch {command}"));
            }
            return Ok(true);
        }
        KeyCode::Char('y') if !ctrl => {
            if let Some(command) = app.blocks.get(i).map(|b| b.command.clone()) {
                let done = copied(app, "the command");
                copy_text(app, command, &done);
            }
        }
        KeyCode::Char(' ') | KeyCode::Tab => {
            if !app.blocks.toggle_fold(i, &mut app.history) {
                app.show_toast("Nothing to fold");
            }
        }
        KeyCode::Enter => {
            let command = app.blocks.get(i).map(|b| b.command.clone());
            snap_to_live(terminal, app)?;
            if let Some(command) = command {
                app.take_command(&command);
            }
            return Ok(true);
        }
        KeyCode::Esc | KeyCode::Char('q') => {
            snap_to_live(terminal, app)?;
            return Ok(true);
        }
        KeyCode::Char('c' | 'g') if ctrl => {
            snap_to_live(terminal, app)?;
            return Ok(true);
        }
        // anything else is typing again
        _ => return Ok(false),
    }
    app.painted = None;
    show_block(terminal, app, fill_row)?;
    Ok(true)
}

/// The rows, counted up from the last of the output, of the line the search is at.
fn find_rows(app: &App, cols: u16) -> Option<std::ops::Range<usize>> {
    let i = app.find.as_ref()?.line()?;
    let line = app.history.get(i)?;
    let below: usize = app.history[i + 1..].iter().map(|l| line_rows(l, cols)).sum();
    Some(below..below + line_rows(line, cols))
}

/// The screen with the line the search is at in sight.
fn show_find(terminal: &mut Term, app: &mut App) -> io::Result<()> {
    let (cols, avail) = (terminal.size()?.width.max(1), terminal.get_frame().area().y);
    let want = match find_rows(app, cols) {
        // already in sight: the screen stays still
        Some(rows) if rows.start >= app.scroll_off && rows.end <= app.scroll_off + avail as usize => app.scroll_off,
        Some(rows) => rows.start.saturating_sub(avail as usize / 2),
        None => 0,
    };
    app.painted = None;
    app.scroll_off = draw_region(terminal, app, want)?;
    Ok(())
}

/// Look for what is written now.
fn find_again(terminal: &mut Term, app: &mut App, change: impl FnOnce(&mut String)) -> io::Result<()> {
    if let Some(find) = app.find.as_mut() {
        change(&mut find.query);
        find.search(&app.history);
        find.index(&app.blocks);
    }
    show_find(terminal, app)
}

/// `Alt+/` (or `/` in block mode) and, once searching, its keys. False if the key is not for the
/// search (and then it is over).
fn find_key(terminal: &mut Term, app: &mut App, k: crossterm::event::KeyEvent, fill_row: &mut Option<u16>) -> io::Result<bool> {
    use crossterm::event::{KeyCode, KeyModifiers};
    if app.is_running() {
        return Ok(false);
    }
    let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
    let alt = k.modifiers.contains(KeyModifiers::ALT);
    let opens = k.code == KeyCode::Char('/') && !ctrl && (alt || app.blocks.selected.is_some());
    if app.find.is_none() {
        if !opens || (app.blocks.selected.is_none() && app.search_view().is_some()) {
            return Ok(false);
        }
        if !app.config.fixed_bar {
            app.show_toast("Searching the output needs fixed_bar = 1");
            return Ok(true);
        }
        snap_to_live(terminal, app)?;
        close_panel(terminal, app)?;
        flush_scrollback(terminal, app, fill_row)?;
        app.find = Some(find::Find::default());
        return Ok(true);
    }
    match k.code {
        KeyCode::Esc => snap_to_live(terminal, app)?,
        KeyCode::Char('c' | 'g') if ctrl => snap_to_live(terminal, app)?,
        // only the lines that match, of the whole session: `brash-grep` is written, to be run
        KeyCode::Char('o') if ctrl => {
            let query = app.find.as_ref().map(|f| f.query.clone()).unwrap_or_default();
            snap_to_live(terminal, app)?;
            if !query.is_empty() {
                app.take_command(&format!("brash-grep {query}"));
            }
        }
        KeyCode::Up | KeyCode::Enter | KeyCode::Down => {
            if let Some(find) = app.find.as_mut() {
                find.step(k.code != KeyCode::Down);
            }
            show_find(terminal, app)?;
        }
        KeyCode::Char('/') if alt => {
            if let Some(find) = app.find.as_mut() {
                find.step(true);
            }
            show_find(terminal, app)?;
        }
        // from command to command
        KeyCode::Tab | KeyCode::BackTab => {
            if let Some(find) = app.find.as_mut() {
                find.step_command(k.code == KeyCode::BackTab);
            }
            show_find(terminal, app)?;
        }
        KeyCode::Char(c) if !ctrl && !alt => find_again(terminal, app, |q| q.push(c))?,
        KeyCode::Backspace => find_again(terminal, app, |q| {
            q.pop();
        })?,
        _ => return Ok(false),
    }
    Ok(true)
}

/// A click on a web address, a path, an e-mail, an IP address, a UUID or a hash of the output copies it.
fn copy_link_at(terminal: &mut Term, app: &mut App, col: u16, row: u16) -> io::Result<()> {
    let (cols, avail) = (terminal.size()?.width.max(1), terminal.get_frame().area().y);
    if row >= avail {
        return Ok(());
    }
    let reg = region(app, cols, avail, app.scroll_off);
    let rows: Vec<_> = (0..avail).map(|y| selection::buffer_row(&reg.buf, y)).collect();
    let found = links::word_at(&rows, row as usize, col as usize).and_then(|w| links::copyable(&w, &app.cwd));
    if let Some(text) = found {
        let shown: String = text.chars().take(60).collect();
        let more = if text.chars().count() > 60 { "…" } else { "" };
        copy_text(app, text, &format!("Copied {shown}{more}"));
    }
    Ok(())
}

/// `Ctrl`+click on the output: a file is opened in the editor, a web address in the browser (or
/// copied, where there is none), and a timestamp or base64 is decoded.
fn open_link(terminal: &mut Term, app: &mut App, col: u16, row: u16) -> io::Result<()> {
    let (cols, avail) = (terminal.size()?.width.max(1), terminal.get_frame().area().y);
    let reg = region(app, cols, avail, app.scroll_off);
    let rows: Vec<_> = (0..avail).map(|y| selection::buffer_row(&reg.buf, y)).collect();
    let word = links::word_at(&rows, row as usize, col as usize);
    match word.as_deref().and_then(|w| links::read(w, &app.cwd)) {
        Some(links::Link::Url(url)) => {
            if links::can_open() && links::open(&url) {
                app.show_toast(format!("Opening {url}"));
            } else {
                let done = copied(app, "the address");
                copy_text(app, url, &done);
            }
        }
        Some(links::Link::File { .. }) if app.is_running() => app.show_toast("A command is running: open it when it ends"),
        Some(links::Link::File { path, line, column }) => {
            let command = links::editor_command(&editor::command(), &path, line, column);
            snap_to_live(terminal, app)?;
            close_panel(terminal, app)?;
            // (what is written on the line stays there)
            app.run_command(command);
        }
        None => {
            // a timestamp, base64...: what it says goes with the output
            let readable = word.filter(|w| !app.is_running() && decode::decode(w, recall::now()).is_some());
            match readable {
                Some(word) => {
                    snap_to_live(terminal, app)?;
                    close_panel(terminal, app)?;
                    app.decode_word(&word);
                }
                None => app.show_toast("No file, address or anything to decode there"),
            }
        }
    }
    Ok(())
}

/// What to say after copying `what` (a terminal that does not take copies cannot be told apart).
fn copied(app: &App, what: &str) -> String {
    if app.own_selection {
        format!("Copied {what}")
    } else {
        format!("Sent {what} to the clipboard, if your terminal allows it")
    }
}

/// How far the wheel scrolls (rows; positive towards older lines), if the event is the wheel.
fn wheel_delta(m: &crossterm::event::MouseEvent) -> Option<i64> {
    use crossterm::event::MouseEventKind;
    match m.kind {
        MouseEventKind::ScrollUp => Some(3),
        MouseEventKind::ScrollDown => Some(-3),
        _ => None,
    }
}

/// What the mouse does when brash has it: the wheel scrolls; a drag, a double click or a triple click
/// select (if brash does that) and copy; otherwise they get a hint about `Shift`.
fn handle_mouse(terminal: &mut Term, app: &mut App, m: crossterm::event::MouseEvent) -> io::Result<()> {
    use crossterm::event::{MouseButton, MouseEventKind};
    use selection::{Pos, Selection};
    let area = terminal.get_frame().area();
    let (cols, avail) = (terminal.size()?.width.max(1), area.y);
    let hint = "Hold Shift to select text";
    match m.kind {
        MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => scroll_output(terminal, app, wheel_delta(&m).unwrap_or(0))?,
        MouseEventKind::Down(MouseButton::Middle) if app.own_selection && app.last_copied.is_some() && !app.is_running() => {
            // what brash copied last (the terminal's primary selection is not readable from here)
            snap_to_live(terminal, app)?;
            if let Some(text) = app.last_copied.clone() {
                app.handle_paste(&text);
            }
        }
        // a click on a mark at the right edge of scrolled output: to that error
        MouseEventKind::Down(MouseButton::Left) if app.config.minimap && app.scroll_off > 0 && m.column + 1 == cols && m.row < avail && app.history.len() > 2 * avail as usize && minimap_hit(app, avail, m.row).is_some() => {
            if let Some(i) = minimap_hit(app, avail, m.row) {
                // the line in the middle of the window
                let target = app.history.len().saturating_sub(i + 1 + avail as usize / 2);
                scroll_output(terminal, app, target as i64 - app.scroll_off as i64)?;
            }
        }
        // a right click on a path, an address, an IP or a commit: what can be done with it
        MouseEventKind::Down(MouseButton::Right) if app.own_selection && app.config.link_menu && m.row < avail && app.palette.is_none() && !app.is_running() => {
            let reg = region(app, cols, avail, app.scroll_off);
            let rows: Vec<_> = (0..avail).map(|y| selection::buffer_row(&reg.buf, y)).collect();
            let menu = links::word_at(&rows, m.row as usize, m.column as usize).and_then(|w| palette::Palette::for_word(&w, &app.cwd));
            match menu {
                Some(p) => app.palette = Some(p),
                None => app.show_select_hint("Hold Shift for the terminal's mouse"),
            }
        }
        MouseEventKind::Down(MouseButton::Middle | MouseButton::Right) => {
            app.show_select_hint("Hold Shift for the terminal's mouse");
        }
        // a command of the history panel: its row copies it
        MouseEventKind::Down(MouseButton::Left) if m.row < avail && panel::history_entry_at(app, avail, m.row).is_some() => {
            if let Some(i) = panel::history_entry_at(app, avail, m.row) {
                let command = app.recall.as_mut().and_then(|p| {
                    p.selected = i;
                    p.matches.get(i).map(|m| m.command.clone())
                });
                if let Some(command) = command {
                    let shown: String = crate::multiline::one_line(&command).chars().take(60).collect();
                    copy_text(app, command, &format!("Copied {shown}"));
                }
            }
        }
        // a window of tmux on the bar
        MouseEventKind::Down(MouseButton::Left) if m.row >= avail && app.window_at(m.column, m.row).is_some() => {
            if let Some(id) = app.window_at(m.column, m.row) {
                tmux::go(&format!("@{id}"));
            }
        }
        MouseEventKind::Down(MouseButton::Left) if m.row >= avail && app.own_selection => {
            let hit = app.copyable.borrow().iter().find(|(r, _)| m.column >= r.x && m.column < r.x + r.width && m.row == r.y).map(|(_, t)| t.clone());
            if let Some(text) = hit {
                let what = text.clone();
                copy_text(app, text, &format!("Copied {what}"));
            }
        }
        MouseEventKind::Down(MouseButton::Left) if m.row < avail && m.modifiers.contains(crossterm::event::KeyModifiers::CONTROL) => {
            open_link(terminal, app, m.column, m.row)?;
        }
        MouseEventKind::Down(MouseButton::Left) if m.row < avail => {
            // the mouse takes over: block mode ends where it is
            if app.blocks.selected.take().is_some() {
                let off = app.scroll_off;
                app.painted = None;
                draw_region(terminal, app, off)?;
            }
            let count = app.clicks.press(std::time::Instant::now(), m.column, m.row);
            if !app.own_selection {
                if count >= 2 {
                    app.show_select_hint(hint);
                }
                return Ok(());
            }
            let reg = region(app, cols, avail, app.scroll_off);
            app.top_end = reg.top_end;
            let row = reg.top_end - m.row as i64;
            if row < 0 {
                // below the last line of a short output: nothing there
                snap_selection(terminal, app)?;
                return Ok(());
            }
            let cells = selection::buffer_row(&reg.buf, m.row);
            let col = (m.column as usize).min(cells.len().saturating_sub(1));
            match count {
                1 => {
                    let had = app.selection.take().is_some();
                    app.selecting = true;
                    app.selection = Some(Selection { anchor: Pos { row, col: col as u16 }, head: Pos { row, col: col as u16 } });
                    if had {
                        { let off = app.scroll_off; draw_region(terminal, app, off)?; };
                    }
                }
                _ => {
                    // a word, then the row: copied at once
                    let (a, b) = if count == 2 {
                        selection::word_at(&cells, col)
                    } else {
                        selection::text_span(&cells).unwrap_or((col, col))
                    };
                    app.selecting = false;
                    app.selection = Some(Selection { anchor: Pos { row, col: a as u16 }, head: Pos { row, col: b as u16 } });
                    { let off = app.scroll_off; draw_region(terminal, app, off)?; };
                    copy_selection(app, cols);
                }
            }
        }
        MouseEventKind::Drag(MouseButton::Left) => {
            if !app.own_selection {
                app.show_select_hint(hint);
                return Ok(());
            }
            if !app.selecting || avail == 0 {
                return Ok(());
            }
            app.drag_at = Some((m.column, m.row));
            if edge_distance(m.row, avail) == 0 {
                app.edge_since = None;
            }
            move_head(terminal, app, m.column, m.row)?;
        }
        MouseEventKind::Up(MouseButton::Left) if app.selecting => {
            app.selecting = false;
            app.drag_at = None;
            app.edge_since = None;
            match app.selection {
                Some(sel) if sel.anchor != sel.head => copy_selection(app, cols),
                // a click that went nowhere: nothing is selected (and if it was on an address, a path...
                // that is copied)
                _ => {
                    snap_selection(terminal, app)?;
                    copy_link_at(terminal, app, m.column, m.row)?;
                }
            }
        }
        _ => {}
    }
    Ok(())
}

/// How far past the edge of the output the mouse is while dragging: positive above it (row 0, the
/// way up), negative under it (in the bar or below: the way down), 0 inside.
fn edge_distance(row: u16, avail: u16) -> i64 {
    if avail == 0 {
        0
    } else if row == 0 {
        1
    } else if row >= avail {
        -((row - avail) as i64 + 1)
    } else {
        0
    }
}

/// The selection's moving end goes to where the mouse is (the nearest cell of the output) and the
/// change is painted.
fn move_head(terminal: &mut Term, app: &mut App, col: u16, row: u16) -> io::Result<()> {
    let (cols, avail) = (terminal.size()?.width.max(1), terminal.get_frame().area().y);
    if avail == 0 {
        return Ok(());
    }
    let y = row.min(avail - 1);
    let head = selection::Pos {
        row: (app.top_end - y as i64).max(0),
        col: if row >= avail { cols - 1 } else { col.min(cols - 1) },
    };
    let Some(sel) = app.selection.as_mut() else { return Ok(()) };
    if sel.head != head {
        sel.head = head;
        let reg = region(app, cols, avail, app.scroll_off);
        paint(terminal, app, reg)?;
    }
    Ok(())
}

/// While the button is down with the mouse at the edge of the output, the output scrolls by itself
/// (faster the longer it stays, and the farther down it is), the selection following. The terminal
/// reports nothing while the mouse is still, so this runs from the main loop. True while it applies.
fn autoscroll(terminal: &mut Term, app: &mut App) -> io::Result<bool> {
    const EVERY: Duration = Duration::from_millis(35);
    let Some((col, row)) = app.drag_at.filter(|_| app.selecting) else { return Ok(false) };
    let (cols, avail) = (terminal.size()?.width.max(1), terminal.get_frame().area().y);
    let dist = edge_distance(row, avail);
    if dist == 0 {
        app.edge_since = None;
        return Ok(false);
    }
    let now = std::time::Instant::now();
    let since = *app.edge_since.get_or_insert(now);
    if now.duration_since(app.edge_last) < EVERY {
        return Ok(true);
    }
    app.edge_last = now;
    let ramp = (now.duration_since(since).as_millis() / 300).min(5) as i64;
    let step = if dist > 0 { 1 + ramp } else { dist.abs().min(6) + ramp };
    let want = (app.scroll_off as i64 + if dist > 0 { step } else { -step }).max(0) as usize;
    if want == app.scroll_off {
        return Ok(true);
    }
    let next = region(app, cols, avail, want);
    if next.offset == app.scroll_off {
        return Ok(true); // as far as the output goes
    }
    app.scroll_off = next.offset;
    let y = row.min(avail - 1);
    let head = selection::Pos { row: (next.top_end - y as i64).max(0), col: if row >= avail { cols - 1 } else { col.min(cols - 1) } };
    if let Some(sel) = app.selection.as_mut() {
        sel.head = head;
    }
    let reg = region(app, cols, avail, app.scroll_off);
    paint(terminal, app, reg)?;
    Ok(true)
}

/// Forget the selection (and repaint without it).
fn snap_selection(terminal: &mut Term, app: &mut App) -> io::Result<()> {
    app.selecting = false;
    app.drag_at = None;
    if app.selection.take().is_some() {
        { let off = app.scroll_off; draw_region(terminal, app, off)?; };
    }
    Ok(())
}

/// Put what is selected in the clipboard (through the terminal), and say so.
fn copy_selection(app: &mut App, cols: u16) {
    let Some(sel) = app.selection else { return };
    let text = selection::extract(&app.history, cols, &sel);
    if text.trim().is_empty() {
        return;
    }
    let n = text.chars().count();
    copy_text(app, text, &format!("Copied {n} character{}", if n == 1 { "" } else { "s" }));
}

/// Send `text` to the clipboard (and the primary selection) through the terminal, keep it for the
/// middle button inside brash, and say `done`.
fn copy_text(app: &mut App, text: String, done: &str) {
    use std::io::Write;
    match selection::copy_sequence(&text, std::env::var_os("TMUX").is_some_and(|v| !v.is_empty())) {
        Some(seq) => {
            let mut out = io::stdout();
            let _ = out.write_all(&seq);
            let _ = out.flush();
            app.keep_clip(&text);
            app.last_copied = Some(text);
            app.show_toast(done.to_string());
        }
        None => app.show_toast(format!("Too much to copy ({} KB)", text.len() / 1000)),
    }
}

/// The terminal sends the wheel (and clicks) to brash, or leaves them to itself.
fn mouse_reporting(on: bool) {
    use std::io::Write;
    let mut out = io::stdout();
    let _ = out.write_all(if on {
        // presses, and movement while a button is down (to see a drag), in the SGR form
        b"\x1b[?1000h\x1b[?1002h\x1b[?1006h"
    } else {
        b"\x1b[?1000l\x1b[?1002l\x1b[?1006l"
    });
    let _ = out.flush();
}

/// Repaint the whole visible screen after a resize (or a change of bar), from `app.history`.
///
/// The terminal may re-wrap or shift what was on screen in ways we cannot know (the
/// bar's full-width lines wrap when the window narrows...), so instead of guessing where
/// the old bar was, every visible row is overwritten in place (no `2J`: that can push the
/// old screen into the scrollback) with the last lines of history re-wrapped to the new
/// width, and the bar is anchored again on the last rows.
fn repaint(terminal: &mut Term, app: &App, fill_row: &mut Option<u16>) -> io::Result<()> {
    let (cols, rows) = frame::size()?;
    let cols = cols.max(1);
    let want = ui::view_height(app, cols, rows);
    let avail = rows.saturating_sub(want); // rows above the bar

    let total = region(app, cols, avail, 0).total;
    let buf = region(app, cols, avail, 0).buf;

    VIEW_H_NOW.store(want, Ordering::Relaxed);
    if frame::on() {
        // (the frame may be another than the one this terminal was made for, or have been written over)
        frame::forget();
        *terminal = terminal_at(Some(avail))?;
        frame::paint(app)?;
    } else if terminal.size()?.width != cols {
        execute!(io::stdout(), cursor::MoveTo(0, avail))?;
        *terminal = terminal_at(Some(avail))?;
    }
    if avail > 0 {
        terminal.backend_mut().draw(
            buf.content().iter().enumerate().map(|(i, c)| {
                let (x, y) = buf.pos_of(i);
                (x, y, c)
            }),
        )?;
        Backend::flush(terminal.backend_mut())?;
    }
    // wipe the old bar area and put a fresh one on the last rows
    wipe_from(terminal, avail)?;
    *terminal = terminal_at(Some(avail))?;
    *fill_row = if total < avail as usize { Some(total as u16) } else { None };
    Ok(())
}

const HELP: &str = "brash: a shell wrapper with an inline command bar

Usage: brash [OPTION]

Without options it starts the shell. Settings live in ~/.config/brash/brash.conf:
[style] (looks), [system] (the shell) and [segments] (your own commands for prompts).

It can stand where a shell is expected: `brash -c COMMAND [NAME [ARG...]]`, `brash SCRIPT`,
`brash -s`, and commands on standard input (`echo ls | brash`) are run by the shell it wraps
([system] shell, else $SHELL, else /bin/sh), which gets the same arguments and keeps the exit
status. With -l or --login, or started as a login shell (chsh, ssh), it takes the environment
of a login session of that shell first.

Options:
  -i                     interactive (the default on a terminal; accepted for compatibility)
  -l, --login            a login shell: take the environment of a login session first
  --list-themes          the color themes (built-in and your .theme files)
  --preview-theme NAME   what theme NAME looks like, in its colors (\"all\": every theme)
  --dump-theme NAME      a complete .theme file with the colors of theme NAME
  --themes               choose a theme, seeing each one on your bar
  --import-base16 FILE [NAME]
                         make a theme of a base16 scheme (a .yaml file)
  --list-prompt-tokens   the tokens for prompts, and the key of each one's color
  --list-history-tokens  the tokens for command_history and command_result (the lines printed when a
                         command runs and when it ends; --list-result-tokens is the same)
  --list-logo-fx         the entrance effects for the logo (logo_fx)
  --autostart [SHELL..]  start brash from your shells' startup files: asks for each shell found,
                         or adds it to the ones you name (bash zsh fish tcsh csh nu xonsh elvish pwsh)
  --no-autostart         take those lines out again
  --update               look for a new version, say what is new and offer to install it
                         (the same as typing brash-update in brash)
  --dump-config          the default brash.conf, all commented, to start your own from
  -V, --version          the version
  -h, --help             this text
";

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // A shell is expected to take `-c command`, a script, or commands on stdin: then brash is
    // out of the way and the shell it wraps runs them. Only a terminal gets the bar.
    let os_args: Vec<std::ffi::OsString> = std::env::args_os().collect();
    let argv0 = os_args.first().cloned().unwrap_or_default();
    let login = match cli::decide(
        &argv0,
        os_args.get(1..).unwrap_or(&[]),
        cli::is_tty(0),
        cli::is_tty(1),
    ) {
        cli::Invocation::Forward { args } => cli::forward(args),
        cli::Invocation::Ui { login } => login,
        cli::Invocation::Own => false,
    };
    if os_args.get(1).is_some_and(|a| a == "--beside") {
        std::process::exit(beside::main(&os_args.get(2).map(|f| f.to_string_lossy().into_owned()).unwrap_or_default()));
    }
    if os_args.get(1).is_some_and(|a| a == "--rehearse") {
        std::process::exit(rehearse::main(&os_args[2..]));
    }
    if std::env::args().any(|a| a == "--help" || a == "-h") {
        print!("{}", HELP);
        return Ok(());
    }
    if std::env::args().any(|a| a == "--version" || a == "-V") {
        println!("brash {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    {
        let args: Vec<String> = std::env::args().collect();
        if args.iter().any(|a| a == "--no-autostart") {
            std::process::exit(autostart::disable());
        }
        if let Some(i) = args.iter().position(|a| a == "--autostart") {
            std::process::exit(autostart::enable(&args[i + 1..]));
        }
    }
    if std::env::args().any(|a| a == "--update") {
        std::process::exit(upgrade::interactive());
    }
    if std::env::args().any(|a| a == "--dump-config") {
        print!("{}", include_str!("../brash.conf"));
        return Ok(());
    }
    if std::env::args().any(|a| a == "--list-logo-fx") {
        print!("{}", fx::help());
        return Ok(());
    }
    if std::env::args().any(|a| a == "--list-history-tokens" || a == "--list-result-tokens") {
        print!("{}", prompt::history_tokens_help());
        return Ok(());
    }
    if std::env::args().any(|a| a == "--list-prompt-tokens") {
        print!("{}", prompt::prompt_tokens_help());
        return Ok(());
    }
    if std::env::args().any(|a| a == "--list-themes") {
        for n in theme::list() {
            println!("{}", n);
        }
        return Ok(());
    }
    {
        let args: Vec<String> = std::env::args().collect();
        if let Some(i) = args.iter().position(|a| a == "--import-base16") {
            let Some(file) = args.get(i + 1) else {
                eprintln!("brash: --import-base16 needs the file of a scheme");
                std::process::exit(2);
            };
            match gallery::import(file, args.get(i + 2).map(String::as_str)) {
                Ok(said) => println!("{said}"),
                Err(why) => {
                    eprintln!("brash: {why}");
                    std::process::exit(1);
                }
            }
            return Ok(());
        }
        if args.iter().any(|a| a == "--themes") {
            if !cli::is_tty(0) || !cli::is_tty(1) {
                eprintln!("brash: --themes needs a terminal (see: brash --list-themes)");
                std::process::exit(2);
            }
            std::env::set_var("BRASH_NO_UPGRADE", "1"); // only looking
            let (cols, rows) = crossterm::terminal::size()?;
            let (tx, _rx) = mpsc::sync_channel::<BrashEvent>(PTY_QUEUE);
            let mut app = App::new(cols, rows, tx);
            println!("{}", gallery::run(&mut app)?);
            return Ok(());
        }
    }
    // --preview-theme NAME|all: what a theme looks like, painted with its colors
    {
        let args: Vec<String> = std::env::args().collect();
        if let Some(i) = args.iter().position(|a| a == "--preview-theme") {
            let color = banner::supports_ansi();
            return match args.get(i + 1).map(String::as_str) {
                None => {
                    eprintln!("brash: --preview-theme needs a theme name, or \"all\" (see: brash --list-themes)");
                    std::process::exit(2);
                }
                Some("all") => {
                    print!("{}", theme::preview_all(color));
                    Ok(())
                }
                Some(name) => match theme::preview(name, color) {
                    Some(text) => {
                        print!("{}", text);
                        Ok(())
                    }
                    None => {
                        eprintln!("brash: unknown theme \"{}\" (see: brash --list-themes)", name);
                        std::process::exit(1);
                    }
                },
            };
        }
    }
    // --dump-theme NAME: a complete .theme file to start your own from
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--dump-theme") {
        let name = args.get(i + 1).map(String::as_str).unwrap_or("default");
        return match theme::dump(name) {
            Some(text) => {
                print!("{}", text);
                Ok(())
            }
            None => {
                eprintln!("brash: unknown theme \"{}\" (see: brash --list-themes)", name);
                std::process::exit(1);
            }
        };
    }
    // as a login shell nothing has read /etc/profile or ~/.profile: take the environment of a
    // login session of the shell brash wraps (before any thread exists)
    if login {
        cli::import_login_environment();
    }
    // everything brash starts (the shell, the programs, other shells) can tell it is inside brash
    // (and a shell it hands over to will not start brash again from its startup file)
    std::env::set_var("BRASH", "1");
    install_panic_hook();
    if let Err(e) = enable_raw_mode() {
        fallback_to_shell(&format!("this terminal cannot be used: {e}"));
    }
    // pasted text arrives as one event (`Event::Paste`), never as keys: a pasted newline must not
    // run what came before it
    execute!(io::stdout(), event::EnableBracketedPaste).ok();
    // (to know if the terminal is in front: a long command that ends elsewhere is told)
    execute!(io::stdout(), event::EnableFocusChange).ok();

    let (cols, rows) = crossterm::terminal::size().unwrap_or_else(|e| fallback_to_shell(&format!("the size of the terminal is unknown: {e}")));

    // Bounded: when the screen cannot keep up with a program (`yes`, `cat big.log`) the reader
    // thread waits, the pseudo-terminal fills and the program is slowed down. An unbounded
    // queue grew by gigabytes in seconds.
    let (pty_tx, pty_rx) = mpsc::sync_channel::<BrashEvent>(PTY_QUEUE);
    let mut app = App::new(cols, rows, pty_tx);
    (app.term_cols, app.term_rows) = frame::fit(&app.config, (cols, rows));
    app.cell = cell_size();
    // `fixed_bar`: the wheel is brash's, to scroll the output while the bar stays
    if app.config.fixed_bar {
        mouse_reporting(true);
    }
    // asks the terminal where the cursor is: one that does not answer (some multiplexers and
    // consoles) makes this fail after a couple of seconds
    let mut terminal = make_terminal().unwrap_or_else(|e| fallback_to_shell(&format!("the terminal does not answer where the cursor is: {e}")));

    app.start_session();
    let result = run_loop(&mut terminal, &mut app, &pty_rx);
    fish::let_go(true);
    ready::let_go();
    app.end_session();
    session::forget_private_dir();

    // Cleanup
    mouse_reporting(false);
    execute!(io::stdout(), event::DisableBracketedPaste, event::DisableFocusChange).ok();
    disable_raw_mode().ok();
    execute!(io::stdout(), cursor::Show).ok();
    match result {
        // normal exit: `leave` already put the cursor below the bar
        Ok(code) => {
            if code != 0 {
                std::process::exit(code);
            }
            Ok(())
        }
        Err(e) => fallback_to_shell(&format!("{e}")),
    }
}

/// Exit status when brash itself could not go on (and could not hand over to a shell either).
const EXIT_INTERNAL: i32 = 70;

/// Give the terminal back as it was before brash: out of raw mode, modes switched off, cursor shown.
fn restore_terminal() {
    use std::io::Write;
    let mut out = io::stdout();
    let _ = out.write_all(b"\x1b[0m\x1b[?1000l\x1b[?1002l\x1b[?1003l\x1b[?1006l\x1b[?2004l\x1b[?1l\x1b>\x1b[?25h");
    let _ = out.flush();
    disable_raw_mode().ok();
}

/// brash cannot go on (the terminal does not work with it, or it hit an internal error): put
/// the terminal back and become the user's shell, so a session started by brash, as by the line
/// the installer adds to a startup file, is not lost. Does not return.
fn fallback_to_shell(why: &str) -> ! {
    use std::os::unix::process::CommandExt;
    restore_terminal();
    let shell = executor::shell();
    eprintln!("\nbrash: {why}\nbrash: starting {shell} instead");
    let err = std::process::Command::new(&shell).exec();
    eprintln!("brash: cannot run {shell}: {err}");
    std::process::exit(EXIT_INTERNAL);
}

/// A panic in brash's own thread hands over to the shell (see `fallback_to_shell`). One in a helper
/// thread (git, the preview, a segment) only loses what that thread was doing: it must not paint
/// over the screen, so it is silent unless `BRASH_DEBUG` is set.
fn install_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        if std::thread::current().name() == Some("main") {
            fallback_to_shell(&format!("internal error: {info}"));
        }
        if std::env::var_os("BRASH_DEBUG").is_some() {
            eprintln!("brash: a helper thread failed: {info}");
        }
    }));
}

/// Leave the bar on screen as it is and put the cursor on the row right below it (under
/// the `bar_under_*` row, if there is one), so the shell brash was started from prints its
/// prompt there instead of over the bar.
fn leave(terminal: &mut Term, app: &mut App, fill_row: &mut Option<u16>) -> io::Result<()> {
    close_panel(terminal, app)?;
    app.exiting = true;
    snap_to_live(terminal, app)?;
    flush_scrollback(terminal, app, fill_row)?;
    // what is left on the screen is the output and the bar
    if app.pin.take().is_some() {
        repaint(terminal, app, fill_row)?;
    }
    terminal.draw(|f| ui::render(f, app))?;
    if frame::on() {
        // the frame stays too, whole, and the shell goes on below it
        frame::paint(app)?;
        let last = crossterm::terminal::size()?.1.saturating_sub(1);
        execute!(io::stdout(), cursor::MoveTo(0, last), cursor::Show)?;
        return write!(io::stdout(), "\r\n");
    }
    let area = terminal.get_frame().area();
    // the last row of the live area is an empty one when there is a bottom margin; without it the
    // last row is the bar's own, and the line break gives the shell a row of its own below
    execute!(io::stdout(), cursor::MoveTo(0, area.y + area.height - 1), cursor::Show)?;
    if ui::bottom_rows(app) == 0 {
        write!(io::stdout(), "\r\n")?;
    }
    Ok(())
}

/// Hand the queued events to `f`, for at most `budget`. True if some were left (then the caller
/// should look at the keyboard and come back, not wait).
fn drain_events<T>(rx: &mpsc::Receiver<T>, budget: Duration, mut f: impl FnMut(T)) -> bool {
    let start = std::time::Instant::now();
    loop {
        match rx.try_recv() {
            Ok(ev) => f(ev),
            Err(_) => return false,
        }
        if start.elapsed() >= budget {
            return true;
        }
    }
}

/// How long to wait for the keyboard when there is output taken and not shown yet (`taken`: how many
/// events of it; `frames`: how many paintings of output came one after another). Nothing after a quiet
/// moment, so it is seen at once; while it goes on coming, up to the next frame, so the screen is not
/// painted for every line. Never when a full queue would hold the program back.
fn wait_for_frame(taken: usize, frames: u32, since_frame: Duration) -> u64 {
    // (the first ones do not wait: the command that was just printed and what it says are not a flood)
    if taken >= PTY_QUEUE / 2 || frames < 3 {
        return 0;
    }
    FRAME.saturating_sub(since_frame).as_millis() as u64
}

fn run_loop(
    terminal: &mut Term,
    app: &mut App,
    pty_rx: &mpsc::Receiver<BrashEvent>,
) -> Result<i32, Box<dyn std::error::Error>> {
    let mut fill_row: Option<u16> = None;
    let mut shown_bar = app.config.bar_name().to_string();
    let mut last_sig: Option<u64> = None;
    let mut last_frame = std::time::Instant::now();
    let mut frames = 0; // of output, one right after another
    let mut news = std::time::Instant::now(); // the output was painted again with what came late
    let mut typing = false; // the last event was a letter
    let mut pending_resize: Option<std::time::Instant> = None;
    let mut held = false; // the terminal was told to wait for the end of what is painted
    let mut relay_top: u16 = 0; // where the bar was when a full-screen program took over
    let mut relay_resized = false;
    let mut relay_size = (0, 0);
    let mut relay_frame = false; // there was a frame when it did
    let mut relay_begun = false; // (with a frame) it has written something
    let mut title = tmux::Title::new(app.config.tmux_title, app.config.tmux.state, &app.config.tmux_mark);
    let shows_progress = progress::terminal_shows_it(&|k| std::env::var(k).ok());
    let mut sent_progress: Option<u8> = None;
    // (debug builds only) lets the tests see what happens when brash fails
    if cfg!(debug_assertions) && std::env::var_os("BRASH_TEST_PANIC").is_some() {
        panic!("BRASH_TEST_PANIC");
    }
    loop {
        if let Some(ask) = app.settings.take() {
            show_settings(terminal, app, &ask)?;
            last_sig = None;
        }
        if let Some(what) = app.edit.take() {
            edit(terminal, app, &mut fill_row, what)?;
            last_sig = None;
        }
        if std::mem::take(&mut app.tour) {
            show_tour(terminal, app)?;
            last_sig = None;
        }
        if let Some(found) = app.table.take() {
            show_table(terminal, app, found)?;
            last_sig = None;
        }
        if let Some(view) = app.side.take() {
            on_own_screen(terminal, app, || view.show())?;
            last_sig = None;
        }
        if let Some(path) = app.peek.take() {
            let view = peek::view::View::new(path, &app.config.extras);
            let editor = editor::command();
            let cwd = app.cwd.clone();
            on_own_screen(terminal, app, || view.show(&editor, &cwd))?;
            last_sig = None;
        }
        if let Some(ask) = app.magit.take() {
            if let Some(top) = git::repo_top(&app.cwd) {
                show_magit(terminal, app, &top, &ask)?;
            }
            last_sig = None;
        }
        app.tick_rehearsal();
        if let Some(mut scene) = app.scene.take() {
            match on_own_screen(terminal, app, || stage::show(&mut *scene))? {
                Some(stage::Out::Line(line)) => app.take_command(&line),
                Some(stage::Out::Copy(text)) => {
                    let done = copied(app, "it");
                    copy_text(app, text, &done);
                }
                Some(stage::Out::Say(text, ok)) => {
                    app.git_branch = git::get_git_branch(&app.cwd);
                    app.refresh_git_state();
                    if ok {
                        app.show_toast(text);
                    } else {
                        // (what went wrong does not go away in a few seconds)
                        app.scrollback.push(ui::ansi_line(&format!("\x1b[31m{text}\x1b[0m")));
                    }
                }
                Some(stage::Out::Back(line, text)) => {
                    if app.input_chars.is_empty() {
                        app.take_command(&line);
                    }
                    app.show_toast(text);
                }
                Some(stage::Out::Commit(hash)) => {
                    if let Some(top) = git::repo_top(&app.cwd) {
                        show_magit(terminal, app, &top, &format!("show {hash}"))?;
                    }
                    // (and back to where it was)
                    app.scene = Some(scene);
                }
                None => {}
            }
            last_sig = None;
        }
        if let Some(b) = app.assist.board.take() {
            show_board(terminal, app, b)?;
            last_sig = None;
        }
        if let Some((whose, changes)) = app.assist.changes.take() {
            // (what was undone is not there to be undone again)
            if let Some(left) = show_changes(terminal, app, &whose, changes)? {
                app.assist.last = (left.files > 0).then_some((whose, left));
            }
            last_sig = None;
        }
        if let Some(view) = app.assist.view.take() {
            match on_own_screen(terminal, app, || view.show())? {
                Some(ai::view::Taken::Line(line)) => app.take_command(&line),
                Some(ai::view::Taken::Copy(text)) => copy_text(app, text, "Copied the answer"),
                None => {}
            }
            last_sig = None;
        }
        if let Some(view) = app.json.take() {
            show_json(terminal, app, view)?;
            last_sig = None;
        }
        // Handle pending passthrough before drawing
        if let Some(p) = app.pending_passthrough.take() {
            title.show(Some(&p.exec));
            title.state(Some(&app.told_command(&p.command)), None, &app.cwd);
            let start = std::time::Instant::now();
            let exit_code = in_the_terminal(terminal, app, &mut fill_row, &p.exec, &p.run_cwd)?;
            let duration_ms = start.elapsed().as_millis();
            last_sig = None;
            app.on_passthrough_done(p, exit_code, duration_ms);
        }

        title.show(app.is_running().then_some(app.running_command.as_str()));
        app.tell_state(&mut title);
        app.tick_tmux();
        if let Some((ok, command)) = app.ended_mark.take() {
            title.ended(ok, &command);
        }
        // the terminals that can, show the progress on their tab or icon too
        let progress = app.progress.filter(|_| shows_progress && app.is_running() && !app.relay.active);
        if progress != sent_progress {
            sent_progress = progress;
            let mut out = io::stdout();
            out.write_all(progress::sequence(progress).as_bytes())?;
            out.flush()?;
        }

        // the options of the frame changed: another one, or none
        if !app.relay.active && !app.relay.starting && !app.relay.finish && pending_resize.is_none() && frame::is_another(&app.config) {
            (app.term_cols, app.term_rows) = frame::fit(&app.config, crossterm::terminal::size()?);
            if let Some(ref h) = app.pty_handle {
                h.resize(app.term_cols, app.term_rows);
            }
            app.repaint = true;
        }

        // While a full-screen program owns the terminal we draw nothing ourselves.
        // repaint once the window stopped changing size (dragging sends a burst of events)
        if let Some(t) = pending_resize {
            if t.elapsed() >= Duration::from_millis(120) {
                pending_resize = None;
                if !app.relay.active && !app.relay.starting {
                    // (the output and the bar are two steps: the terminal shows them at once)
                    held = true;
                    execute!(io::stdout(), crossterm::terminal::BeginSynchronizedUpdate)?;
                    repaint(terminal, app, &mut fill_row)?;
                    last_sig = None;
                }
            }
        }

        // many letters at once (a paste without marks, a slow line): the bar is painted for some of them, not for each
        let burst = std::mem::take(&mut typing) && last_frame.elapsed() < 2 * FRAME && wake::poll_event(0)?;
        if burst {
            // (what they wrote is painted with the ones that follow)
        } else if !app.relay.active && !app.relay.starting && pending_resize.is_none() {
            app.tick_idle();
            // the floating panel first: what scrolls or moves below must not take it along
            sync_panel(terminal, app)?;

            // another bar (Shift+Tab), or something pinned above it: the screen is painted again
            // from what brash remembers; moving the text up and down would leave empty rows in
            // the terminal's scrollback
            app.refresh_pin();
            if std::mem::take(&mut app.repaint) || app.noting.is_some() || app.config.bar_name() != shown_bar {
                shown_bar = app.config.bar_name().to_string();
                snap_to_live(terminal, app)?;
                flush_scrollback(terminal, app, &mut fill_row)?;
                if let Some((number, note)) = app.noting.take() {
                    if let Some(i) = app.blocks.numbered(number) {
                        app.blocks.set_note(i, &note, &mut app.history);
                    }
                }
                repaint(terminal, app, &mut fill_row)?;
                last_sig = None;
            }

            // the bar grows (upwards, at the bottom of the screen) when the command wraps
            let want = ui::view_height(app, app.term_cols, app.term_rows);
            if want != terminal.get_frame().area().height {
                snap_to_live(terminal, app)?;
                // (the panel goes before the screen moves, and is painted again after)
                if app.panel_top.is_some() {
                    let kept = (std::mem::take(&mut app.completions), app.recall.take());
                    sync_panel(terminal, app)?;
                    (app.completions, app.recall) = kept;
                }
                resize_view(terminal, want, &mut fill_row)?;
                sync_panel(terminal, app)?;
                last_sig = None;
            }

            // `clear` empties the screen: there is nothing to be scrolled back to
            if app.pending_clear {
                app.scroll_off = 0;
            }
            // new lines move the screen: what was selected is no longer where it was
            if app.selection.is_some() && app.scroll_off == 0 && (!app.scrollback.is_empty() || app.rewritten > 0 || app.pending_clear) {
                snap_to_live(terminal, app)?;
            }
            // while the output is scrolled back, what is new waits (the screen would jump)
            let scrolled = app.scroll_off > 0 || app.blocks.selected.is_some() || app.find.is_some();
            let had_output = !scrolled && (!app.scrollback.is_empty() || app.rewritten > 0 || app.pending_clear);
            // the new lines and the bar reach the screen as one: the terminal shows both together
            // (not when the logo plays, which takes its time)
            let together = had_output && !app.pending_clear && !app.startup_clear;
            if together {
                execute!(io::stdout(), crossterm::terminal::BeginSynchronizedUpdate)?;
            }
            let flushed = if scrolled { Ok(()) } else { flush_scrollback(terminal, app, &mut fill_row) };
            // files of the output that a slow disk had not told of when it was painted
            if app.config.fixed_bar && app.config.mark_copyable && app.selection.is_none() && there::news(news.elapsed() > Duration::from_millis(300)) {
                news = std::time::Instant::now();
                app.scroll_off = draw_region(terminal, app, app.scroll_off)?;
            }
            // `[system] cmd`: once, right after the logo has been printed
            if let Some(cmd) = app.startup_cmd.take() {
                app.run_startup_command(cmd);
            }

            // Only touch the terminal when something visible changed. Constant output
            // (even just cursor moves) makes many terminals jump back to the bottom,
            // which breaks scrolling the scrollback with the mouse wheel.
            app.update_preview();
            app.tick_impact();
            app.tick_pipes();
            let sig = view_signature(app);
            // (the bar is drawn again with new output too: it shows things the signature does not,
            // like the jobs; the terminal is only sent what changed)
            if had_output || last_sig != Some(sig) {
                // one synchronized update: the terminal shows the whole frame at once
                // (terminals that do not know the sequences ignore it)
                if !together {
                    execute!(io::stdout(), crossterm::terminal::BeginSynchronizedUpdate)?;
                }
                let drawn = terminal.draw(|f| ui::render(f, app)).map(|_| ());
                // Park the (hidden) real cursor on the input row so a resize can find the viewport.
                let area = terminal.get_frame().area();
                let parked = execute!(io::stdout(), frame::at(0, area.y + ui::CURSOR_ROW));
                execute!(io::stdout(), crossterm::terminal::EndSynchronizedUpdate)?;
                drawn?;
                parked?;
                last_sig = Some(sig);
                frames = if had_output && last_frame.elapsed() < 3 * FRAME { frames + 1 } else { 0 };
                last_frame = std::time::Instant::now();
            }
            if frame::paint(app)? {
                let area = terminal.get_frame().area();
                execute!(io::stdout(), frame::at(0, area.y + ui::CURSOR_ROW))?;
            }
            flushed?;
        } else {
            last_sig = None; // force a redraw once the program is done
        }

        // Drain PTY events (non-blocking, and for a limited time: see PTY_SLICE)
        let mut taken = 0;
        let backlog = drain_events(pty_rx, PTY_SLICE, |ev| {
            taken += 1;
            match ev {
                BrashEvent::PtyOutput(data) => app.on_pty_output(data),
                BrashEvent::PtyExit(code) => app.on_pty_exit(code),
                BrashEvent::ShellOutput(data) => app.on_shell_output(data),
                BrashEvent::ShellExit(code) => app.on_shell_exit(code),
            }
        });

        app.tick_queue();
        // (what these change is shown in the next turn, which must not wait then)
        let waited = app.waits_for();
        if app.tick_asking() || app.tick_held() {
            app.leave(0);
        }
        let shows_now = waited != app.waits_for();

        // Full-screen program detected: hand the terminal over, relay its raw output
        if app.relay.starting {
            app.relay.starting = false;
            snap_to_live(terminal, app)?;
            mouse_reporting(false);
            flush_scrollback(terminal, app, &mut fill_row)?;
            let top = terminal.get_frame().area().y;
            relay_top = top;
            relay_resized = false;
            relay_size = crossterm::terminal::size()?;
            (relay_frame, relay_begun) = (frame::on(), false);
            if let Some(h) = app.pty_handle.as_ref().filter(|_| relay_frame) {
                h.resize(relay_size.0, relay_size.1);
            }
            wipe_from(terminal, top)?;
            execute!(
                io::stdout(),
                cursor::Show,
                // pastes and focus reports are the program's to ask for (it turns them on itself if it wants
                // them); otherwise `\e[I` / `\e[O` reach it as text (`ssh` shows them as `^[[I^[[O`)
                event::DisableBracketedPaste,
                event::DisableFocusChange
            )?;
        }
        // one that uses the alternate screen leaves the frame where it is, under it; any other needs this screen whole
        if relay_frame && !relay_begun && !(app.relay.header.is_empty() && app.relay.out.is_empty()) {
            relay_begun = true;
            if !app.relay.header.is_empty() || !app.relay.used_alt {
                frame::lift(relay_top)?;
            }
        }
        if !app.relay.header.is_empty() {
            let mut out = io::stdout();
            out.write_all(&std::mem::take(&mut app.relay.header))?;
            out.flush()?;
        }
        if !app.relay.out.is_empty() {
            let mut out = io::stdout();
            out.write_all(&app.relay.out)?;
            out.flush()?;
            app.relay.out.clear();
        }
        if app.relay.finish {
            app.relay.finish = false;
            let mut out = io::stdout();
            if app.relay.in_alt {
                out.write_all(b"\x1b[?1049l")?; // program died without leaving
            }
            // reset modes a full-screen program may have left on
            out.write_all(b"\x1b[0m\x1b[?1000l\x1b[?1002l\x1b[?1003l\x1b[?1006l\x1b[?2004h\x1b[?1004h\x1b[?1l\x1b>\x1b[?25h")?;
            out.flush()?;
            if app.config.fixed_bar {
                mouse_reporting(true);
            }
            app.relay.in_alt = false;
            app.relay.app_cursor = false;
            if std::mem::take(&mut relay_frame) {
                let cursor = wake::cursor_position().unwrap_or((0, 0));
                (app.term_cols, app.term_rows) = frame::back(&app.config)?;
                if app.relay.used_alt || !relay_begun {
                    repaint(terminal, app, &mut fill_row)?;
                } else {
                    frame_again(terminal, &mut fill_row, cursor)?;
                }
            } else if app.relay.used_alt {
                // The program lived on the alternate screen, so the main screen is as we left it:
                // put the bar back where it was and keep the layout (no gap before the check mark).
                wipe_from(terminal, relay_top)?;
                *terminal = terminal_at(Some(relay_top))?;
            } else {
                // it wrote on the main screen (a program run by the persistent shell): the bar
                // goes below what it left
                fill_row = None;
                *terminal = terminal_below()?;
            }
            if relay_resized {
                // the window changed size meanwhile: what we remember is no longer valid
                fill_row = None;
                pending_resize = Some(std::time::Instant::now());
            }
        }

        if std::mem::take(&mut held) {
            execute!(io::stdout(), crossterm::terminal::EndSynchronizedUpdate)?;
        }

        // Poll for crossterm events (timeout drives spinner refresh; short while relaying)
        // no waiting when there is more output to show: that is what slows a fast program down
        // (what comes from other threads ends the wait: see `wake`)
        let mut poll_ms = if backlog {
            0
        } else if taken > 0 && !app.relay.active {
            wait_for_frame(taken, frames, last_frame.elapsed())
        } else {
            50
        };
        if app.panel_level().is_some() || app.progress_moving() || app.glitch_state().is_some() || app.sweep_state().is_some() {
            poll_ms = poll_ms.min(16);
        }
        if shows_now {
            poll_ms = 0;
        } else if app.holds_keys() {
            poll_ms = poll_ms.min(10);
        }
        if !app.relay.active && app.config.fixed_bar && autoscroll(terminal, app)? {
            poll_ms = poll_ms.min(10);
        }
        if app.relay.active && app.pty_handle.is_some() {
            // A full-screen program talks to the terminal itself: it asks questions (what are
            // you, what color is the background, which keyboard protocol) and the terminal
            // answers on the input. Parsed as keys and typed again, those answers would end up
            // as text in its buffer; so what arrives is passed on as it is.
            let mut buf = [0u8; 4096];
            if let Some(n) = read_stdin(&mut buf, poll_ms) {
                if let Some(h) = app.pty_handle.as_mut() {
                    h.write_input(&buf[..n]);
                }
            }
            // (nobody reads the resize events now: look at the size)
            if let Ok((new_cols, new_rows)) = crossterm::terminal::size() {
                if (new_cols, new_rows) != relay_size {
                    relay_size = (new_cols, new_rows);
                    if !relay_frame {
                        (app.term_cols, app.term_rows) = frame::fit(&app.config, relay_size);
                    }
                    app.cell = cell_size();
                    if let Some(ref h) = app.pty_handle {
                        h.resize(new_cols, new_rows);
                    }
                    relay_resized = true;
                }
            }
        } else if wake::poll_event(poll_ms)? {
            // (a burst of wheel events is one scroll: the screen is painted once, not once each)
            let mut next = Some(read_event()?);
            app.last_activity = std::time::Instant::now();
            while let Some(event) = next.take() {
            let is_mouse = matches!(event, Event::Mouse(_));
            // a locked screen takes nothing but Enter
            if app.idle_locked && !matches!(event, Event::Resize(..) | Event::FocusGained | Event::FocusLost) {
                app.lock_input(&event);
                continue;
            }
            match event {
                Event::Mouse(m) if app.config.fixed_bar && !app.relay.active && app.selecting && matches!(m.kind, crossterm::event::MouseEventKind::Drag(crossterm::event::MouseButton::Left)) => {
                    // (a drag reports every cell the mouse crosses: only where it got to counts)
                    let mut last = m;
                    while event::poll(Duration::ZERO)? {
                        match read_event()? {
                            Event::Mouse(m2) if matches!(m2.kind, crossterm::event::MouseEventKind::Drag(crossterm::event::MouseButton::Left)) => last = m2,
                            other => {
                                next = Some(other);
                                break;
                            }
                        }
                    }
                    handle_mouse(terminal, app, last)?;
                }
                Event::Mouse(m) if app.config.fixed_bar && !app.relay.active && wheel_delta(&m).is_some() => {
                    let mut delta = wheel_delta(&m).unwrap_or(0);
                    while event::poll(Duration::ZERO)? {
                        match read_event()? {
                            Event::Mouse(m2) if wheel_delta(&m2).is_some() => delta += wheel_delta(&m2).unwrap_or(0),
                            other => {
                                next = Some(other);
                                break;
                            }
                        }
                    }
                    match app.recall.as_mut() {
                        Some(panel) => (0..delta.unsigned_abs() / 3).for_each(|_| panel.step(delta > 0)),
                        None => scroll_output(terminal, app, delta)?,
                    }
                }
                Event::Key(mut k) => {
                    title.seen();
                    use crossterm::event::{KeyCode, KeyModifiers};
                    if app.palette.is_some() {
                        let chosen = app.palette_key(k);
                        sync_panel(terminal, app)?;
                        match chosen {
                            Some(key) => k = key,
                            None => {
                                app.painted = None;
                                continue;
                            }
                        }
                    }
                    let page = (terminal.get_frame().area().y as i64 - 1).max(1);
                    if app.config.fixed_bar && k.modifiers.contains(KeyModifiers::SHIFT) && matches!(k.code, KeyCode::PageUp | KeyCode::PageDown) {
                        // the keyboard's way to the same scrolling
                        scroll_output(terminal, app, if k.code == KeyCode::PageUp { page } else { -page })?;
                        continue;
                    }
                    if find_key(terminal, app, k, &mut fill_row)? || block_key(terminal, app, k, &mut fill_row)? {
                        continue;
                    }
                    snap_to_live(terminal, app)?;
                    typing = matches!(k.code, KeyCode::Char(_)) && (k.modifiers - KeyModifiers::SHIFT).is_empty() && !app.is_running();
                    if app.handle_key(k) {
                        app.leave(0); // Ctrl+D on an empty line
                    }
                }
                Event::Paste(text) if app.find.is_some() => {
                    find_again(terminal, app, |q| q.extend(text.chars().filter(|c| !c.is_control())))?;
                }
                Event::Paste(text) => {
                    snap_to_live(terminal, app)?;
                    app.handle_paste(&text)
                }
                Event::FocusGained => {
                    app.focused = true;
                    title.seen();
                }
                Event::FocusLost => app.focused = false,
                // (with a panel open there is nothing under it to select)
                // (with a panel open the mouse leaves the output alone; a command of the history panel is the exception)
                Event::Mouse(m) if app.panel_top.is_some() => {
                    let avail = terminal.get_frame().area().y;
                    if app.config.fixed_bar && matches!(m.kind, crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Left)) && panel::history_entry_at(app, avail, m.row).is_some() {
                        handle_mouse(terminal, app, m)?;
                    }
                }
                Event::Mouse(m) if app.config.fixed_bar && !app.relay.active => handle_mouse(terminal, app, m)?,
                Event::Resize(new_cols, new_rows) => {
                    app.scroll_off = 0; // the repaint below shows the end
                    app.blocks.selected = None;
                    app.find = None;
                    app.dismiss_completions();
                    app.close_recall(None);
                    app.palette = None;
                    (app.panel_sig, app.panel_top) = (None, None);
                    app.cell = cell_size();
                    if app.relay.active {
                        relay_resized = true;
                        relay_size = (new_cols, new_rows);
                        if let Some(ref h) = app.pty_handle {
                            h.resize(new_cols, new_rows);
                        }
                        continue; // the program redraws itself; nothing of ours is on screen
                    }
                    (app.term_cols, app.term_rows) = frame::fit(&app.config, (new_cols, new_rows));
                    if let Some(ref h) = app.pty_handle {
                        h.resize(app.term_cols, app.term_rows);
                    }
                    pending_resize = Some(std::time::Instant::now());
                }
                _ => {}
            }
            if !is_mouse {
                app.painted = None; // something else may have drawn on the screen
            }
            }
        }

        app.tick_spinner();
        app.poll_history();
        app.poll_timers();
        let cwd = app.cwd.clone();
        if let Some(p) = app.palette.as_mut() {
            p.update_preview(&cwd);
        }
        app.tick_watch();
        app.tick_ask();
        app.tick_assist();
        if !app.notice.is_empty() {
            use std::io::Write;
            let mut out = io::stdout();
            let _ = out.write_all(&std::mem::take(&mut app.notice));
            let _ = out.flush();
        }
        if tmux::renamed() {
            // (a byte that shows nothing: tmux looks at the name of the window when its pane prints)
            use std::io::Write;
            let mut out = io::stdout();
            let _ = out.write_all(b"\0").and_then(|()| out.flush());
        }
        if let Some((what, text)) = app.clipboard.take() {
            let done = copied(app, what);
            copy_text(app, text, &done);
        }
        if app.quit.is_some() {
            break;
        }
    }

    leave(terminal, app, &mut fill_row)?;
    Ok(app.quit.unwrap_or(0))
}

/// What the keyboard, the mouse or the window did, with the mouse where the inside of the frame sees it.
fn read_event() -> io::Result<Event> {
    event::read().map(frame::inside)
}

/// Wait up to `ms` for the keyboard (the terminal) to have something, and read it as it comes. The
/// output of the program ends the wait too.
fn read_stdin(buf: &mut [u8], ms: u64) -> Option<usize> {
    if !wake::wait(ms) {
        return None;
    }
    let n = unsafe { libc::read(0, buf.as_mut_ptr() as *mut libc::c_void, buf.len()) };
    (n > 0).then_some(n as usize)
}

#[cfg(test)]
mod drain_tests {
    use super::*;

    #[test]
    fn a_flood_is_taken_in_slices() {
        let (tx, rx) = mpsc::channel();
        for i in 0..100_000 {
            tx.send(i).unwrap();
        }
        let mut seen = 0usize;
        // each event takes a little time, so the budget runs out long before the queue does
        let more = drain_events(&rx, Duration::from_millis(5), |_| {
            seen += 1;
            std::thread::sleep(Duration::from_micros(50));
        });
        assert!(more, "the queue was not empty");
        assert!(seen > 0 && seen < 100_000, "{seen}");
        // and the rest is still there for the next turn
        let mut rest = 0usize;
        while drain_events(&rx, Duration::from_secs(5), |_| rest += 1) {}
        assert_eq!(seen + rest, 100_000);
    }

    #[test]
    fn an_idle_queue_says_so() {
        let (_tx, rx) = mpsc::channel::<u8>();
        assert!(!drain_events(&rx, Duration::from_millis(5), |_| panic!("nothing was sent")));
    }
}

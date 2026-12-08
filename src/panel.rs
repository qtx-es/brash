//! The panel that floats over the output, just above the bar: the completions of `Tab` and the
//! history of `Ctrl+R`. It takes no room, so the bar does not move; what it covers is painted
//! again when it goes.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph, Widget};

use crate::app::App;

/// The most entries shown at once.
const COMPLETIONS: usize = 10;
const HISTORY: usize = 12;
/// The most of what a completion is.
const NOTE: usize = 48;

/// The first entry to show of `n`, with room for `room` and the `selected` one in sight.
fn first(selected: usize, n: usize, room: usize) -> usize {
    (selected + 1).saturating_sub(room).min(n.saturating_sub(room))
}

fn width(s: &str) -> usize {
    Span::raw(s).width()
}

/// `s` in at most `room` columns, with `…` where it was cut.
fn cut(s: &str, room: usize) -> String {
    if width(s) <= room {
        return s.to_string();
    }
    let mut out = String::new();
    for c in s.chars() {
        if width(&out) + width(c.encode_utf8(&mut [0; 4])) + 1 > room {
            break;
        }
        out.push(c);
    }
    out.push('…');
    out
}

/// `5s`, `3m`, `2h`, `4d`.
fn age(seconds: u64) -> String {
    match seconds {
        0..=59 => format!("{seconds}s"),
        60..=3599 => format!("{}m", seconds / 60),
        3600..=86_399 => format!("{}h", seconds / 3600),
        _ => format!("{}d", seconds / 86_400),
    }
}

fn duration(ms: u64) -> String {
    match ms {
        0..=999 => format!("{ms}ms"),
        1000..=59_999 => format!("{:.1}s", ms as f64 / 1000.0),
        _ => format!("{}m{}s", ms / 60_000, ms / 1000 % 60),
    }
}

/// The last two directories of `path`, with `~` for the home.
fn short_dir(path: &str, home: &str) -> String {
    let path = match path.strip_prefix(home) {
        Some(rest) if !home.is_empty() && (rest.is_empty() || rest.starts_with('/')) => format!("~{rest}"),
        _ => path.to_string(),
    };
    let parts: Vec<&str> = path.split('/').collect();
    if parts.len() > 3 {
        format!("…/{}", parts[parts.len() - 2..].join("/"))
    } else {
        path
    }
}

/// A box at the bottom of `buf` with `rows` in it; `footer` is written on its lower edge.
/// Returns the row where it starts.
fn boxed(buf: &mut Buffer, x: u16, w: u16, rows: Vec<Line<'static>>, footer: String) -> u16 {
    let height = rows.len() as u16 + 2;
    let area = Rect::new(x, buf.area.bottom().saturating_sub(height), w, height);
    let theme = crate::theme::colors();
    Clear.render(area, buf);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme.border))
        .title_bottom(Line::from(Span::styled(cut(&footer, w.saturating_sub(2) as usize), Style::default().dim())).right_aligned());
    Paragraph::new(rows).block(block).render(area, buf);
    area.y
}

fn completions(app: &App, buf: &mut Buffer) -> Option<u16> {
    let (cols, avail) = (buf.area.width, buf.area.height);
    if !app.list_shown() || avail < 3 || cols < 8 {
        return None;
    }
    let n = app.completions.len();
    let room = COMPLETIONS.min(avail as usize - 2).min(n);
    let from = first(app.completion_idx, n, room);
    let longest = app.completions.iter().map(|c| width(c)).max().unwrap_or(0);
    // (none is marked while the list only follows what is written)
    let footer = match app.completion_chosen {
        true => format!(" {}/{n} ", app.completion_idx + 1),
        false => format!(" {n} "),
    };
    // what each one is goes in a column of its own, when somebody says
    let about = app.completions.iter().filter_map(|c| app.completion_notes.get(c)).map(|n| width(n)).max().map_or(0, |n| n.min(NOTE) + 2);
    // borders and a space at each side
    let w = (longest + about + 4).max(width(&footer) + 2).min(cols as usize) as u16;
    // under the word being completed, as far as it fits
    let word: String = app.input_chars.iter().take(app.completion_base).collect();
    let column = (crate::ui::prompt_width(app) + width(&word)) % cols as usize;
    let x = (column.saturating_sub(2) as u16).min(cols - w);
    let accent = Style::default().fg(crate::theme::colors().accent).add_modifier(Modifier::REVERSED | Modifier::BOLD);
    let inner = (w as usize).saturating_sub(4);
    // (the names first: the notes get what is left)
    let names = longest.min(inner);
    let rows = (from..from + room)
        .map(|i| {
            let name = cut(&app.completions[i], inner);
            let note = app.completion_notes.get(&app.completions[i]).filter(|_| inner > names + 4).map(|n| cut(n, inner - names - 2));
            let chosen = i == app.completion_idx && app.completion_chosen;
            let style = if chosen { accent } else { Style::default() };
            let mut text = format!(" {name}");
            let mut spans = Vec::new();
            if let Some(note) = note {
                text.push_str(&" ".repeat(names.saturating_sub(width(&name)) + 2));
                spans.push(Span::styled(text, style));
                text = String::new();
                spans.push(Span::styled(note, if chosen { style } else { style.dim() }));
            }
            let used = spans.iter().map(Span::width).sum::<usize>() + width(&text);
            text.push_str(&" ".repeat((w as usize).saturating_sub(used + 2)));
            spans.push(Span::styled(text, style));
            Line::from(spans)
        })
        .collect();
    Some(boxed(buf, x, w, rows, footer))
}

fn history(app: &App, buf: &mut Buffer) -> Option<u16> {
    let panel = app.recall.as_ref()?;
    let (cols, avail) = (buf.area.width, buf.area.height);
    if avail < 3 || cols < 20 {
        return None;
    }
    let theme = crate::theme::colors();
    let n = panel.matches.len();
    let room = HISTORY.min(avail as usize - 2).min(n.max(1));
    let from = first(panel.selected, n, room);
    let inner = cols as usize - 2;
    let home = dirs::home_dir().map(|h| h.to_string_lossy().to_string()).unwrap_or_default();
    let now = crate::recall::now();
    let faint = Style::default().dim();
    let mut rows: Vec<Line<'static>> = Vec::new();
    // the best at the bottom, next to where you type
    for i in (from..from + room).rev() {
        let Some(m) = panel.matches.get(i) else {
            rows.push(Line::from(Span::styled(" nothing matches", faint)));
            continue;
        };
        let chosen = i == panel.selected;
        // what is known of the last run, in the columns there is room for
        let about = match &m.run {
            Some(r) if inner >= 90 => format!("{:>22} {:>12} {:>7} {:>4} ", cut(&short_dir(&r.cwd, &home), 22), cut(&r.branch, 12), duration(r.ms), age(now.saturating_sub(r.at))),
            Some(r) if inner >= 60 => format!("{:>18} {:>4} ", cut(&short_dir(&r.cwd, &home), 18), age(now.saturating_sub(r.at))),
            _ => String::new(),
        };
        let columns = if inner >= 90 { 50 } else if inner >= 60 { 25 } else { 0 };
        let command_room = inner.saturating_sub(columns + 4);
        let mark = match &m.run {
            Some(r) if r.code == 0 => Span::styled("✓ ", Style::default().fg(theme.success)),
            Some(_) => Span::styled("✗ ", Style::default().fg(theme.error)),
            None => Span::raw("  "),
        };
        let pointer = Span::styled(if chosen { "▸ " } else { "  " }, Style::default().fg(theme.accent).bold());
        let mut spans = vec![pointer, mark];
        let text = cut(&m.command, command_room);
        let plain = if chosen { Style::default().add_modifier(Modifier::BOLD) } else { Style::default() };
        let hit = plain.fg(theme.accent).add_modifier(Modifier::BOLD | Modifier::UNDERLINED);
        for (k, c) in text.chars().enumerate() {
            spans.push(Span::styled(c.to_string(), if m.hits.contains(&k) && c != '…' { hit } else { plain }));
        }
        spans.push(Span::raw(" ".repeat(command_room.saturating_sub(width(&text)))));
        spans.push(Span::styled(format!("{about:>columns$}"), faint));
        rows.push(Line::from(spans));
    }
    let at = if n == 0 { 0 } else { panel.selected + 1 };
    let footer = format!(" {at}/{n} · {} · tab: scope · ⏎ edit · esc ", panel.scope.name());
    Some(boxed(buf, 0, cols, rows, footer))
}

fn palette(app: &App, buf: &mut Buffer) -> Option<u16> {
    let p = app.palette.as_ref()?;
    let (cols, avail) = (buf.area.width, buf.area.height);
    if avail < 3 || cols < 20 {
        return None;
    }
    let n = p.shown.len();
    let room = HISTORY.min(avail as usize - 2).min(n.max(1));
    let from = first(p.selected, n, room);
    let w = cols.min(76);
    let inner = w as usize - 2;
    let theme = crate::theme::colors();
    let rows = (from..from + room)
        .map(|i| {
            let Some(e) = p.entry(i) else { return Line::from(Span::styled(" nothing matches", Style::default().dim())) };
            let chosen = i == p.selected;
            let how = cut(&e.how, 18);
            let title = cut(&e.title, inner.saturating_sub(width(&how) + 5));
            let pad = inner.saturating_sub(width(&title) + width(&how) + 3);
            let style = if chosen { Style::default().add_modifier(Modifier::BOLD) } else { Style::default() };
            Line::from(vec![
                Span::styled(if chosen { "▸ " } else { "  " }, Style::default().fg(theme.accent).bold()),
                Span::styled(title, style),
                Span::raw(" ".repeat(pad)),
                Span::styled(how, if chosen { style.fg(theme.accent) } else { style.dim() }),
            ])
        })
        .collect();
    let footer = format!(" {} · ⏎ do it · esc ", if p.query.is_empty() { "type to find".to_string() } else { p.query.clone() });
    Some(boxed(buf, 0, w, rows, footer))
}

/// Draw what is open over `buf` (the rows above the bar). Returns the first row it covers.
pub fn draw(app: &App, buf: &mut Buffer) -> Option<u16> {
    if app.is_running() {
        return None;
    }
    palette(app, buf).or_else(|| history(app, buf)).or_else(|| completions(app, buf))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_selected_entry_is_always_in_sight() {
        assert_eq!(first(0, 30, 10), 0);
        assert_eq!(first(9, 30, 10), 0);
        assert_eq!(first(10, 30, 10), 1);
        assert_eq!(first(29, 30, 10), 20);
        assert_eq!(first(2, 3, 10), 0);
    }

    #[test]
    fn what_is_shown_is_short() {
        assert_eq!(cut("abcdef", 4), "abc…");
        assert_eq!(cut("abc", 4), "abc");
        assert_eq!(age(59), "59s");
        assert_eq!(age(7200), "2h");
        assert_eq!(duration(1500), "1.5s");
        assert_eq!(short_dir("/home/u/repos/brash/src", "/home/u"), "…/brash/src");
        assert_eq!(short_dir("/home/u/x", "/home/u"), "~/x");
        assert_eq!(short_dir("/home/user2", "/home/u"), "/home/user2");
    }
}

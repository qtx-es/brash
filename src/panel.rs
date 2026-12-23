//! The panel that floats over the output, just above the bar: the completions of `Tab` and the
//! history of `Ctrl+R`. It takes no room, so the bar does not move; what it covers is painted
//! again when it goes.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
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

/// `text` as spans, with the places where the words of `query` are (as they are written, small
/// letters matching capitals too) in `hit` and the rest in `plain`.
fn lit(text: &str, query: &str, plain: Style, hit: Style) -> Vec<Span<'static>> {
    let chars: Vec<char> = text.chars().collect();
    let low: Vec<char> = chars.iter().map(|c| c.to_lowercase().next().unwrap_or(*c)).collect();
    let mut marked = vec![false; chars.len()];
    for word in query.split_whitespace() {
        let w: Vec<char> = word.chars().map(|c| c.to_lowercase().next().unwrap_or(c)).collect();
        if w.is_empty() || w.len() > low.len() {
            continue;
        }
        if let Some(i) = (0..=low.len() - w.len()).find(|&i| low[i..i + w.len()] == w[..]) {
            marked[i..i + w.len()].iter_mut().for_each(|m| *m = true);
        }
    }
    let mut spans: Vec<Span<'static>> = Vec::new();
    let mut run = String::new();
    for (i, c) in chars.iter().enumerate() {
        if i > 0 && marked[i] != marked[i - 1] {
            spans.push(Span::styled(std::mem::take(&mut run), if marked[i - 1] { hit } else { plain }));
        }
        run.push(*c);
    }
    if !run.is_empty() {
        spans.push(Span::styled(run, if marked.last().copied().unwrap_or(false) { hit } else { plain }));
    }
    spans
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
pub(crate) fn age(seconds: u64) -> String {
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
        .border_type(crate::look::get().border)
        .border_style(Style::default().fg(theme.border))
        .title_bottom(Line::from(Span::styled(cut(&footer, w.saturating_sub(2) as usize), Style::default().dim())).right_aligned());
    Paragraph::new(rows).block(block).render(area, buf);
    area.y
}

fn completions(app: &App, buf: &mut Buffer) -> Option<Rect> {
    let (cols, avail) = (buf.area.width, buf.area.height);
    if !app.list_shown() || avail < 3 || cols < 8 {
        return None;
    }
    let n = app.completions.len();
    let room = COMPLETIONS.min(avail as usize - 2).min(n);
    let from = first(app.completion_idx, n, room);
    // a file or a directory has its icon, if there are icons (`icons` in `[style]`)
    let icon = |c: &str| if c.ends_with('/') || c.rsplit_once('.').is_some_and(|(a, e)| !a.is_empty() && !e.is_empty()) { crate::look::icon(c.trim_end_matches('/'), c.ends_with('/')) } else { "" };
    let longest = app.completions.iter().map(|c| width(c) + width(icon(c))).max().unwrap_or(0);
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
    let before = &app.input_chars[..app.completion_base.min(app.input_chars.len())];
    let (word, lead) = match before.iter().rposition(|&c| c == '\n') {
        Some(i) => (before[i + 1..].iter().collect::<String>(), width(crate::ui::MORE)),
        None => (before.iter().collect(), crate::ui::prompt_width(app)),
    };
    let column = (lead + width(&word)) % cols as usize;
    let x = (column.saturating_sub(2) as u16).min(cols - w);
    let accent = Style::default().fg(crate::theme::colors().accent).add_modifier(Modifier::REVERSED | Modifier::BOLD);
    let inner = (w as usize).saturating_sub(4);
    // (the names first: the notes get what is left)
    let names = longest.min(inner);
    let rows = (from..from + room)
        .map(|i| {
            let name = cut(&format!("{}{}", icon(&app.completions[i]), app.completions[i]), inner);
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
    let y = boxed(buf, x, w, rows, footer);
    Some(Rect::new(x, y, w, buf.area.bottom() - y))
}

/// The least and the most columns of a picture.
const PICTURE_COLS: (u16, u16) = (20, 80);
/// The most columns of what is written of a file.
const TEXT_COLS: u16 = 100;

/// An area, and the columns and rows in it for a picture and for a text.
type Room = (Rect, (u16, u16), (u16, u16));

/// Where the picture of the file that is chosen goes: next to the list, on the side with more room, or above it. The
/// area for its box, the most columns and rows of the picture itself, and those of a text.
pub fn picture_room(app: &App, cols: u16, avail: u16) -> Option<Room> {
    if avail < 6 || cols < PICTURE_COLS.0 + 2 {
        return None;
    }
    let list = completions(app, &mut Buffer::empty(Rect::new(0, 0, cols, avail))).unwrap_or_default();
    let most = (app.config.extras.image_rows as u16).min(crate::picture::MOST);
    let (left, right) = (list.x, cols - (list.x + list.width));
    let needs = PICTURE_COLS.0 + 3;
    let area = if list.width == 0 {
        Rect::new(0, 0, cols, avail)
    } else if right >= needs && (right >= left || right >= 60) {
        Rect::new(list.right() + 1, 0, right - 1, avail)
    } else if left >= needs {
        Rect::new(0, 0, left - 1, avail)
    } else if list.y >= 6 {
        Rect::new(0, 0, cols, list.y)
    } else {
        return None;
    };
    let tall = (area.height - 2).min(app.config.extras.preview_rows as u16);
    Some((area, ((area.width - 2).min(PICTURE_COLS.1), (area.height - 2).min(most)), ((area.width - 4).min(TEXT_COLS), tall)))
}

/// The box of the picture and the cells of the picture in it.
fn picture_box(app: &App, cols: u16, avail: u16) -> Option<(std::sync::Arc<crate::picture::Picture>, Rect, Rect)> {
    let p = app.picture(avail)?;
    let (area, ..) = picture_room(app, cols, avail)?;
    // what is known of it is on the lower edge: it has to fit
    let text = if p.lines.is_empty() { 0 } else { p.text_cols() + 2 };
    let name = p.want.path.file_name().map_or(0, |n| width(&n.to_string_lossy()) as u16).min(40);
    let w = (p.cols.max(text).max(name + 3).max(width(&p.about) as u16 + 2) + 2).min(area.width);
    let h = ((p.rows + p.lines.len() as u16).max(1) + 2).min(area.height);
    // next to the list, on its side; above it, where it begins
    let x = if area.x > 0 || area.width == cols { area.x } else { area.right() - w };
    let frame = Rect::new(x, area.bottom().saturating_sub(h), w, h);
    let inside = Rect::new(frame.x + 1 + (w - 2).saturating_sub(p.cols) / 2, frame.y + 1, p.cols, p.rows);
    Some((p, frame, inside))
}

/// The picture on the screen, and where.
pub fn picture_at(app: &App, cols: u16, avail: u16) -> Option<(std::sync::Arc<crate::picture::Picture>, Rect)> {
    let list_open = app.palette.is_none() && app.recall.is_none();
    picture_box(app, cols, avail).filter(|_| list_open).map(|(p, _, at)| (p, at))
}

fn picture_frame(app: &App, buf: &mut Buffer) -> Option<u16> {
    let (p, frame, _) = picture_box(app, buf.area.width, buf.area.height)?;
    let theme = crate::theme::colors();
    let name = p.want.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let room = frame.width.saturating_sub(4) as usize;
    let mut block = Block::default().borders(Borders::ALL).border_type(crate::look::get().border).border_style(Style::default().fg(theme.border)).title_top(Line::from(Span::styled(format!(" {} ", cut(&name, room)), Style::default().fg(theme.accent).bold())));
    let mut inside = Vec::new();
    if p.cols > 0 || !p.lines.is_empty() {
        block = block.title_bottom(Line::from(Span::styled(cut(&format!(" {} ", p.about), room + 2), Style::default().dim())).right_aligned());
    } else {
        inside.push(Line::from(Span::styled(cut(&p.about, room + 2), Style::default().dim())).centered());
    }
    Clear.render(frame, buf);
    Paragraph::new(inside).block(block).render(frame, buf);
    let text = Rect::new(frame.x + 2, frame.y + 1 + p.rows, frame.width.saturating_sub(4), frame.height.saturating_sub(2 + p.rows));
    Paragraph::new(p.lines.clone()).render(text, buf);
    Some(frame.y)
}

/// Is what the line would touch shown in a box? (Only if nothing else is.)
pub fn shows_impact(app: &App) -> bool {
    app.config.extras.impact == crate::extras::Impact::Panel
        && app.palette.is_none()
        && app.recall.is_none()
        && app.explain.is_none()
        && !app.list_shown()
        && app.blocks.selected.is_none()
        && app.impact().is_some()
}

/// The files the line would touch: how many, how big, and which.
fn impact(app: &App, buf: &mut Buffer) -> Option<u16> {
    if !shows_impact(app) {
        return None;
    }
    let seen = app.impact()?;
    let (cols, avail) = (buf.area.width as usize, buf.area.height as usize);
    if avail < 4 || cols < 24 {
        return None;
    }
    let theme = crate::theme::colors();
    let color = if seen.loses() && !seen.items.is_empty() { theme.error } else { theme.warn };
    let faint = Style::default().dim();
    let room = app.config.extras.impact_rows.min(avail - 3);
    // what is overwritten first, and then the biggest: what one would regret
    let mut items: Vec<&crate::impact::Item> = seen.items.iter().collect();
    items.sort_by_key(|i| (!i.over, std::cmp::Reverse(i.dir), std::cmp::Reverse(i.bytes)));
    let total = items.len() + seen.missing.len();
    let fits = if total > room { room - 1 } else { room };
    let home = dirs::home_dir().map(|h| h.to_string_lossy().to_string()).unwrap_or_default();
    let mut rows: Vec<(String, Style, String)> = items
        .iter()
        .take(fits)
        .map(|i| {
            let name = match i.name.strip_prefix(&home).filter(|r| !home.is_empty() && r.starts_with('/')) {
                Some(rest) => format!("~{rest}"),
                None => i.name.clone(),
            };
            let name = if i.dir { format!("{}/", name.trim_end_matches('/')) } else { name };
            let mut about = crate::impact::bytes(i.bytes);
            if i.dir {
                about = format!("{} file{} · {about}", i.files, if i.files == 1 { "" } else { "s" });
            }
            if i.over {
                about = format!("overwritten · {about}");
            }
            let icon = crate::look::icon(name.trim_end_matches('/'), i.dir);
            (format!("{icon}{name}"), if i.over { Style::default().fg(theme.error) } else if i.dir { Style::default().fg(theme.path) } else { Style::default() }, about)
        })
        .collect();
    let left = fits.saturating_sub(rows.len());
    rows.extend(seen.missing.iter().take(left).map(|m| (m.clone(), faint, "not found".to_string())));
    if total > rows.len() {
        rows.push((format!("… {} more", total - rows.len()), faint, String::new()));
    }
    let title = format!(" {} · {} ", seen.program, seen.summary());
    let most = cols.min(76) - 4;
    let names = rows.iter().map(|r| width(&r.0)).max().unwrap_or(0);
    let abouts = rows.iter().map(|r| width(&r.2)).max().unwrap_or(0);
    let inner = (names + if abouts > 0 { abouts + 3 } else { 0 }).max(width(&title) + 1).min(most);
    let lines: Vec<Line<'static>> = rows
        .into_iter()
        .map(|(name, style, about)| {
            let name = cut(&name, inner.saturating_sub(if about.is_empty() { 0 } else { width(&about) + 2 }));
            let pad = inner.saturating_sub(width(&name) + width(&about));
            Line::from(vec![Span::styled(format!(" {name}"), style), Span::raw(" ".repeat(pad)), Span::styled(about, faint)])
        })
        .collect();
    let (w, h) = (inner as u16 + 4, lines.len() as u16 + 2);
    let area = Rect::new(0, buf.area.bottom() - h, w, h);
    Clear.render(area, buf);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(crate::look::get().border)
        .border_style(Style::default().fg(color))
        .title_top(Line::from(Span::styled(cut(&title, w as usize - 2), Style::default().fg(color).bold())));
    Paragraph::new(lines).block(block).render(area, buf);
    Some(area.y)
}

/// The match of the history panel that is on screen row `row`, if it is on one (`avail`: the rows above the bar).
pub fn history_entry_at(app: &App, avail: u16, row: u16) -> Option<usize> {
    let panel = app.recall.as_ref()?;
    let top = app.panel_top?;
    if avail < 3 {
        return None;
    }
    let n = panel.matches.len();
    let room = HISTORY.min(avail as usize - 2).min(n.max(1));
    let from = first(panel.selected, n, room);
    // (the best is at the bottom; the first row is the edge of the box)
    let k = (row as usize).checked_sub(top as usize + 1)?;
    let i = (from + room).checked_sub(k + 1)?;
    (k < room && i >= from && i < n).then_some(i)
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
        // (an icon for the kind of command, if icons are on)
        let kind = crate::look::command_icon(&m.command);
        let command_room = inner.saturating_sub(columns + 4 + width(kind));
        let mark = match &m.run {
            Some(r) if r.code == 0 => Span::styled("✓ ", Style::default().fg(theme.success)),
            Some(_) => Span::styled("✗ ", Style::default().fg(theme.error)),
            None => Span::raw("  "),
        };
        let pointer = Span::styled(if chosen { "▸ " } else { "  " }, Style::default().fg(theme.accent).bold());
        let mut spans = vec![pointer, mark];
        if !kind.is_empty() {
            spans.push(Span::styled(kind, faint));
        }
        // (its note goes after it, and has half of the room at most)
        let note = m.note.as_ref().map(|n| cut(&format!("  ✎ {n}"), command_room / 2)).unwrap_or_default();
        let text = cut(&crate::multiline::one_line(&m.command), command_room - width(&note));
        let plain = if chosen { Style::default().add_modifier(Modifier::BOLD) } else { Style::default() };
        let hit = plain.fg(theme.accent).add_modifier(Modifier::BOLD | Modifier::UNDERLINED);
        for (k, c) in text.chars().enumerate() {
            spans.push(Span::styled(c.to_string(), if m.hits.contains(&k) && c != '…' { hit } else { plain }));
        }
        let used = width(&text) + width(&note);
        spans.push(Span::styled(note, Style::default().fg(theme.accent).add_modifier(Modifier::ITALIC)));
        spans.push(Span::raw(" ".repeat(command_room.saturating_sub(used))));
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
    // what the one chosen looks like: a few lines under the list
    let seen = p.preview_lines();
    let seen: Vec<String> = if avail as usize >= seen.len() + 7 { seen } else { Vec::new() };
    let room = HISTORY.min(avail as usize - 2 - seen.len() - usize::from(!seen.is_empty())).min(n.max(1));
    let from = first(p.selected, n, room);
    let w = cols.min(76);
    let inner = w as usize - 2;
    let theme = crate::theme::colors();
    let mut rows: Vec<Line<'static>> = (from..from + room)
        .map(|i| {
            let Some(e) = p.entry(i) else { return Line::from(Span::styled(" nothing matches", Style::default().dim())) };
            let chosen = i == p.selected;
            let how = cut(&e.how, 18);
            let title = cut(&e.title, inner.saturating_sub(width(&how) + 5));
            let pad = inner.saturating_sub(width(&title) + width(&how) + 3);
            // (a file git does not know yet is there at the end, with less color)
            let style = if chosen { Style::default().add_modifier(Modifier::BOLD) } else if e.how == "untracked" { Style::default().dim() } else { Style::default() };
            let hit = style.fg(theme.accent).add_modifier(Modifier::BOLD | Modifier::UNDERLINED);
            let how_style = if chosen { style.fg(theme.accent) } else { style.dim() };
            let mut spans = vec![Span::styled(if chosen { "▸ " } else { "  " }, Style::default().fg(theme.accent).bold())];
            // the letters of what was typed that are in the title (and in the key or command) stand out
            spans.extend(lit(&title, &p.query, style, hit));
            spans.push(Span::raw(" ".repeat(pad)));
            spans.extend(lit(&how, &p.query, how_style, hit));
            Line::from(spans)
        })
        .collect();
    if !seen.is_empty() {
        rows.push(Line::from(Span::styled("─".repeat(inner), Style::default().dim())));
        rows.extend(seen.iter().map(|l| Line::from(Span::styled(format!(" {}", cut(l, inner.saturating_sub(2))), Style::default().dim()))));
    }
    let footer = format!(" {} · ⏎ {} · esc ", if p.query.is_empty() { "type to find".to_string() } else { p.query.clone() }, p.verb);
    Some(boxed(buf, 0, w, rows, footer))
}

fn explain(app: &App, buf: &mut Buffer) -> Option<u16> {
    let e = app.explain.as_ref()?;
    let (cols, avail) = (buf.area.width, buf.area.height);
    let line: String = app.input_chars[..app.input_cursor.min(app.input_chars.len())].iter().collect();
    // (the line became another command: this is not about it)
    let same = crate::explain::subject(&line).is_some_and(|(p, _)| e.of.split(' ').next() == Some(p.as_str()));
    if !same || avail < 3 || cols < 20 {
        return None;
    }
    let rows = e.rows(&line);
    let inner = cols as usize - 2;
    let names = rows.iter().map(|r| width(&r.0)).max().unwrap_or(0).min(inner / 3);
    let room = HISTORY.min(avail as usize - 2);
    let key = Style::default().fg(crate::theme::colors().accent).add_modifier(Modifier::BOLD);
    let more = rows.len().saturating_sub(room);
    let shown = rows
        .iter()
        .take(room)
        .map(|(name, does)| {
            let name = cut(name, names);
            let pad = names.saturating_sub(width(&name)) + 2;
            Line::from(vec![Span::styled(format!(" {name}"), key), Span::raw(" ".repeat(pad)), Span::raw(cut(does, inner.saturating_sub(names + 4)))])
        })
        .collect();
    let more = if more > 0 { format!("{more} more · ") } else { String::new() };
    Some(boxed(buf, 0, cols, shown, format!(" {} · {more}esc ", e.of)))
}

/// Is nothing else open over the bar?
fn free(app: &App) -> bool {
    app.palette.is_none() && app.recall.is_none() && app.explain.is_none() && !app.list_shown() && app.blocks.selected.is_none()
}

/// Is what goes through the pipes of the line shown?
pub fn shows_flow(app: &App) -> bool {
    app.knob.is_none() && free(app) && app.flow().is_some()
}

/// `1234567` as `1 234 567`.
fn grouped(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

/// How many lines go through each pipe of the line, and the first ones that come out.
fn flow(app: &App, buf: &mut Buffer) -> Option<u16> {
    if !shows_flow(app) {
        return None;
    }
    let flow = app.flow()?;
    let (cols, avail) = (buf.area.width as usize, buf.area.height as usize);
    if avail < flow.steps.len() + 3 || cols < 40 {
        return None;
    }
    let th = crate::theme::colors();
    let faint = Style::default().dim();
    let inner = cols.min(88) - 4;
    let counts: Vec<String> = flow
        .steps
        .iter()
        .map(|s| match (s.not_run, s.failed) {
            (true, _) => "only with ⏎".into(),
            (_, true) => "✗ failed".into(),
            _ => format!("{}{}", grouped(s.lines), if s.more { "+" } else { "" }),
        })
        .collect();
    let numbers = counts.iter().map(|c| width(c)).max().unwrap_or(0);
    let bar = if inner >= 60 { 24 } else { 12 };
    let texts = flow.steps.iter().map(|s| width(&s.text)).max().unwrap_or(0).min(inner.saturating_sub(numbers + bar + 5));
    let most = flow.steps.iter().filter(|s| !s.not_run).map(|s| s.lines).max().unwrap_or(1).max(1) as f32;
    let n = flow.steps.len();
    let mut rows: Vec<Line<'static>> = Vec::new();
    for (i, (s, count)) in flow.steps.iter().zip(&counts).enumerate() {
        let text = cut(&s.text, texts);
        // (by its logarithm: 3 lines of a million are seen too)
        let share = if s.lines == 0 { 0.0 } else { ((s.lines as f32 + 1.0).ln() / (most + 1.0).ln()).clamp(0.05, 1.0) };
        let halves = (share * bar as f32 * 2.0).round() as usize;
        let color = crate::look::mix(th.accent, th.success, if n > 1 { i as f32 / (n - 1) as f32 } else { 0.0 });
        let drawn = format!("{}{}", "━".repeat(halves / 2), if halves % 2 == 1 { "╸" } else { "" });
        let style = if s.failed { Style::default().fg(th.error) } else if s.not_run { faint } else { Style::default().fg(color).bold() };
        rows.push(Line::from(vec![
            Span::styled(if i == 0 { "  " } else { "│ " }, Style::default().fg(th.border)),
            Span::styled(text.clone(), if s.not_run { faint } else { Style::default() }),
            Span::raw(" ".repeat(texts.saturating_sub(width(&text)) + 2)),
            Span::styled(format!("{count:>numbers$} "), style),
            Span::styled(drawn, Style::default().fg(color)),
        ]));
    }
    let room = app.config.extras.pipe_rows.min(avail.saturating_sub(n + 4));
    if room > 0 && !flow.sample.is_empty() {
        rows.push(Line::from(Span::styled("─".repeat(inner), Style::default().fg(th.border))));
        rows.extend(flow.sample.iter().take(room).map(|l| Line::from(Span::styled(cut(l, inner), faint))));
    }
    let last = flow.steps.iter().rev().find(|s| !s.not_run)?;
    let wide = rows.iter().map(Line::width).max().unwrap_or(0).min(inner) as u16 + 4;
    let area = Rect::new(0, buf.area.bottom() - rows.len() as u16 - 2, wide.max(30), rows.len() as u16 + 2);
    Clear.render(area, buf);
    let title = if last.more { " pipe · there is more ".to_string() } else { format!(" pipe · {} line{} ", grouped(last.lines), if last.lines == 1 { "" } else { "s" }) };
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(crate::look::get().border)
        .border_style(Style::default().fg(th.border))
        .padding(ratatui::widgets::Padding::horizontal(1))
        .title_top(Line::from(Span::styled(title, Style::default().fg(th.accent).bold())));
    Paragraph::new(rows).block(block).render(area, buf);
    Some(area.y)
}

/// The number that the arrows move: its name, where it is between its limits, and the keys.
fn knob(app: &App, buf: &mut Buffer) -> Option<u16> {
    let k = app.knob.as_ref().filter(|_| free(app))?;
    let (cols, avail) = (buf.area.width as usize, buf.area.height as usize);
    if avail < 4 || cols < 30 {
        return None;
    }
    let th = crate::theme::colors();
    let faint = Style::default().dim();
    let end = |v: f64| if v.fract() == 0.0 { format!("{v:.0}") } else { format!("{v}") };
    // (its far end moves when it is only a guess)
    let (low, high) = (end(k.low), if k.known { end(k.high) } else { "…".into() });
    let inner = cols.min(58) - 4;
    let track = inner.saturating_sub(width(&low) + width(&high) + 2);
    let at = (k.place() * (track - 1) as f32).round() as usize;
    let color = |i: usize| crate::look::mix(th.accent, th.warn, i as f32 / track.max(1) as f32);
    let mut spans = vec![Span::styled(format!("{low} "), faint)];
    spans.extend((0..track).map(|i| match i.cmp(&at) {
        std::cmp::Ordering::Less => Span::styled("━", Style::default().fg(color(i))),
        std::cmp::Ordering::Equal => Span::styled("●", Style::default().fg(color(i)).bold()),
        std::cmp::Ordering::Greater => Span::styled("─", Style::default().fg(th.border)),
    }));
    spans.push(Span::styled(format!(" {high}"), faint));
    let keys = if inner >= 50 { "← → one   ↑ ↓ ten   tab the next number   ⏎ done" } else { "← → one  ↑ ↓ ten  ⏎ done" };
    let rows = vec![Line::from(spans), Line::from(Span::styled(cut(keys, inner), faint))];
    let area = Rect::new(0, buf.area.bottom() - 4, inner as u16 + 4, 4);
    Clear.render(area, buf);
    let name = if k.name.is_empty() { String::new() } else { format!("{} ", k.name) };
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(crate::look::get().border)
        .border_style(Style::default().fg(th.accent))
        .padding(ratatui::widgets::Padding::horizontal(1))
        .title_top(Line::from(vec![Span::styled(format!(" {}", cut(&name, inner / 2)), faint), Span::styled(format!("{} ", k.text()), Style::default().fg(th.accent).bold())]));
    Paragraph::new(rows).block(block).render(area, buf);
    Some(area.y)
}

/// What can be done with a block: the key and what it does, row by row.
const BLOCK_KEYS: &[(&str, &str)] = &[
    ("↑ ↓", "other block"), ("⏎", "edit command"), ("space", "fold"),
    ("c", "copy output"), ("y", "copy command"), ("m", "copy Markdown"),
    ("e", "open in editor"), ("t", "see as table"), ("d", "compare"),
    ("s", "save as SVG"), ("w", "watch files"), ("/", "search"),
    ("j", "see as JSON"), ("p", "pin it"), ("x", "mark to save"),
    ("|", "use the output"), ("v", "side by side"), ("n", "write a note"),
];
/// A key and what it does.
const CELL: usize = 22;

/// The columns of keys that fit, and the rows the box takes.
fn block_help_shape(cols: u16) -> (usize, u16) {
    let columns = ((cols.saturating_sub(2)) as usize / CELL).clamp(1, 3);
    (columns, BLOCK_KEYS.len().div_ceil(columns) as u16 + 2)
}

/// How many rows the box of block mode takes, of the `avail` above the bar. 0: it is not shown.
pub fn block_help_rows(app: &App, cols: u16, avail: u16) -> u16 {
    let height = block_help_shape(cols).1;
    // some of the block has to be in sight
    if app.blocks.selected.is_some() && cols >= 24 && avail >= height + 4 { height } else { 0 }
}

/// The box with the keys of block mode, at the bottom of `buf`.
pub fn block_help(app: &App, buf: &mut Buffer) {
    let Some((i, block)) = app.blocks.selected.and_then(|i| Some((i, app.blocks.get(i)?))) else { return };
    let cols = buf.area.width;
    let (columns, height) = block_help_shape(cols);
    let area = Rect::new(0, buf.area.bottom().saturating_sub(height), cols, height);
    let theme = crate::theme::colors();
    let inner = cols as usize - 2;
    let cell = (inner / columns).max(CELL);
    let key = Style::default().fg(theme.accent).add_modifier(Modifier::BOLD);
    let rows: Vec<Line<'static>> = BLOCK_KEYS
        .chunks(columns)
        .map(|row| {
            Line::from(
                row.iter()
                    .flat_map(|(k, what)| {
                        let text = cut(what, cell.saturating_sub(7));
                        let pad = cell.saturating_sub(7 + width(&text));
                        [Span::styled(format!(" {k:<5} "), key), Span::raw(text + &" ".repeat(pad))]
                    })
                    .collect::<Vec<_>>(),
            )
        })
        .collect();
    let mark = if block.ok { Span::styled("✓", Style::default().fg(theme.success)) } else { Span::styled("✗", Style::default().fg(theme.error)) };
    let command = cut(&crate::multiline::one_line(&block.command), inner.saturating_sub(24));
    let title = Line::from(vec![Span::styled(format!(" block {}/{} ", i + 1, app.blocks.len()), Style::default().add_modifier(Modifier::BOLD)), mark, Span::raw(format!(" {command} ")), Span::styled(if block.marked { "● marked " } else { "" }, key)]);
    Clear.render(area, buf);
    let frame = Block::default()
        .borders(Borders::ALL)
        .border_type(crate::look::get().border)
        .border_style(Style::default().fg(theme.border))
        .title_top(title)
        .title_bottom(Line::from(Span::styled(" esc: back to the line ", Style::default().dim())).right_aligned());
    Paragraph::new(rows).block(frame).render(area, buf);
}

/// Draw what is open over `buf` (the rows above the bar). Returns the first row it covers.
pub fn draw(app: &App, buf: &mut Buffer) -> Option<u16> {
    if app.is_running() {
        return None;
    }
    let covered = palette(app, buf).or_else(|| history(app, buf)).or_else(|| {
        // (the picture has its box also when there is one completion, and so no list)
        let (list, frame) = (completions(app, buf).map(|r| r.y), picture_frame(app, buf));
        list.into_iter().chain(frame).min()
    });
    let covered = covered.or_else(|| explain(app, buf)).or_else(|| knob(app, buf)).or_else(|| impact(app, buf)).or_else(|| flow(app, buf));
    // nothing open and nothing touched for a while: the rain falls over the blank cells
    if covered.is_none() {
        let rows = buf.area.height.saturating_sub(block_help_rows(app, buf.area.width, buf.area.height));
        return app.idle_view().map(|view| {
            crate::fx::idle(buf, rows, &view);
            0
        });
    }
    // it comes in: its colors rise from the background
    if let (Some(from), Some(level)) = (covered, app.panel_level()) {
        let area = buf.area;
        crate::look::fade_cells(buf, Rect::new(area.x, from, area.width, area.bottom().saturating_sub(from)), level);
    }
    // (after that: the color of its cells is not a color)
    if let Some((p, at)) = picture_at(app, buf.area.width, buf.area.height) {
        p.draw(at, buf);
    }
    covered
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

    #[test]
    fn what_was_typed_stands_out_in_the_title() {
        let (plain, hit) = (Style::default(), Style::default().bold());
        let spans = lit("Search the output", "OUT sea", plain, hit);
        let text: String = spans.iter().map(|s| s.content.as_ref()).collect();
        assert_eq!(text, "Search the output");
        let marked: String = spans.iter().filter(|s| s.style == hit).map(|s| s.content.as_ref()).collect();
        assert_eq!(marked, "Seaout");
        // nothing typed: one span, as it was
        assert_eq!(lit("abc", "", plain, hit).len(), 1);
        assert!(lit("", "x", plain, hit).is_empty());
    }
}

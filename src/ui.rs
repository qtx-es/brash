use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style, Stylize},
    text::{Line, Span},
    widgets::{Block as UiBlock, BorderType, Borders, Paragraph, Wrap},
};

use crate::app::{App, Block};

// ── ANSI helpers ────────────────────────────────────────────────────────────

pub fn strip_ansi(s: &str) -> String {
    let mut result = String::new();
    let mut chars = s.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\x1b' {
            match chars.peek() {
                Some(&'[') => {
                    chars.next();
                    for c in chars.by_ref() {
                        if c.is_ascii_alphabetic() { break; }
                    }
                }
                Some(&']') => {
                    chars.next();
                    loop {
                        match chars.next() {
                            Some('\x07') | None => break,
                            Some('\x1b') => { chars.next(); break; }
                            _ => {}
                        }
                    }
                }
                _ => { chars.next(); }
            }
        } else {
            result.push(ch);
        }
    }
    result
}

fn ansi_to_line(s: &str) -> Line<'static> {
    let mut style = Style::default();
    Line::from(ansi_spans(s, &mut style))
}

/// Spans of `s` with its ANSI colors applied, starting from `style` and leaving in it the
/// style in force at the end (so a colored run can continue in the next piece of text).
pub fn ansi_spans(s: &str, style: &mut Style) -> Vec<Span<'static>> {
    let mut spans: Vec<Span<'static>> = Vec::new();
    let mut text = String::new();
    let mut chars = s.chars().peekable();
    let mut col = 0usize; // display column, for the tab stops

    while let Some(ch) = chars.next() {
        if ch == '\x1b' && chars.peek() == Some(&'[') {
            chars.next();
            let mut num_str = String::new();
            let mut params: Vec<u16> = Vec::new();
            loop {
                match chars.next() {
                    Some(c) if c.is_ascii_digit() => num_str.push(c),
                    Some(';') => {
                        params.push(num_str.parse().unwrap_or(0));
                        num_str.clear();
                    }
                    Some('m') => {
                        if !num_str.is_empty() || params.is_empty() {
                            params.push(num_str.parse().unwrap_or(0));
                        }
                        if !text.is_empty() {
                            spans.push(Span::styled(std::mem::take(&mut text), *style));
                        }
                        *style = apply_sgr(*style, &params);
                        params.clear();
                        break;
                    }
                    _ => break,
                }
            }
        } else if ch == '\x1b' {
            chars.next();
        } else if ch == '\t' {
            // to the next tab stop (every 8 columns), as a terminal would
            let n = 8 - col % 8;
            text.push_str(&" ".repeat(n));
            col += n;
        } else if ch == '\x08' {
            // backspace erases what is before it in this text (`\b \b` is how programs rub out)
            if let Some(gone) = text.pop() {
                col = col.saturating_sub(char_width(gone));
            }
        } else if ch.is_control() {
            // the bell, NUL, C1 controls...: nothing to show, and nothing the terminal may get
        } else {
            col += char_width(ch);
            text.push(ch);
        }
    }

    if !text.is_empty() {
        spans.push(Span::styled(text, *style));
    }

    spans
}

fn char_width(c: char) -> usize {
    if c.is_ascii() {
        1
    } else {
        Line::from(c.to_string()).width()
    }
}

fn apply_sgr(mut style: Style, params: &[u16]) -> Style {
    let mut i = 0;
    while i < params.len() {
        match params[i] {
            0 => style = Style::reset(),
            1 => style = style.add_modifier(Modifier::BOLD),
            2 => style = style.add_modifier(Modifier::DIM),
            3 => style = style.add_modifier(Modifier::ITALIC),
            4 => style = style.add_modifier(Modifier::UNDERLINED),
            7 => style = style.add_modifier(Modifier::REVERSED),
            22 => style = style.remove_modifier(Modifier::BOLD | Modifier::DIM),
            23 => style = style.remove_modifier(Modifier::ITALIC),
            24 => style = style.remove_modifier(Modifier::UNDERLINED),
            27 => style = style.remove_modifier(Modifier::REVERSED),
            30 => style = style.fg(Color::Black),
            31 => style = style.fg(Color::Red),
            32 => style = style.fg(Color::Green),
            33 => style = style.fg(Color::Yellow),
            34 => style = style.fg(Color::Blue),
            35 => style = style.fg(Color::Magenta),
            36 => style = style.fg(Color::Cyan),
            37 => style = style.fg(Color::White),
            38 if i + 2 < params.len() && params[i + 1] == 5 => {
                style = style.fg(Color::Indexed(params[i + 2] as u8));
                i += 2;
            }
            38 if i + 4 < params.len() && params[i + 1] == 2 => {
                style = style.fg(Color::Rgb(params[i+2] as u8, params[i+3] as u8, params[i+4] as u8));
                i += 4;
            }
            39 => style = style.fg(Color::Reset),
            40 => style = style.bg(Color::Black),
            41 => style = style.bg(Color::Red),
            42 => style = style.bg(Color::Green),
            43 => style = style.bg(Color::Yellow),
            44 => style = style.bg(Color::Blue),
            45 => style = style.bg(Color::Magenta),
            46 => style = style.bg(Color::Cyan),
            47 => style = style.bg(Color::White),
            48 if i + 2 < params.len() && params[i + 1] == 5 => {
                style = style.bg(Color::Indexed(params[i + 2] as u8));
                i += 2;
            }
            48 if i + 4 < params.len() && params[i + 1] == 2 => {
                style = style.bg(Color::Rgb(params[i+2] as u8, params[i+3] as u8, params[i+4] as u8));
                i += 4;
            }
            49 => style = style.bg(Color::Reset),
            90 => style = style.fg(Color::DarkGray),
            91 => style = style.fg(Color::LightRed),
            92 => style = style.fg(Color::LightGreen),
            93 => style = style.fg(Color::LightYellow),
            94 => style = style.fg(Color::LightBlue),
            95 => style = style.fg(Color::LightMagenta),
            96 => style = style.fg(Color::LightCyan),
            97 => style = style.fg(Color::Gray),
            100 => style = style.bg(Color::DarkGray),
            101 => style = style.bg(Color::LightRed),
            102 => style = style.bg(Color::LightGreen),
            103 => style = style.bg(Color::LightYellow),
            104 => style = style.bg(Color::LightBlue),
            105 => style = style.bg(Color::LightMagenta),
            106 => style = style.bg(Color::LightCyan),
            107 => style = style.bg(Color::Gray),
            _ => {}
        }
        i += 1;
    }
    style
}

// ── Scrollback lines ────────────────────────────────────────────────────────

/// Height of the live inline viewport: partial line + 3-row bar + completions row.
pub const VIEW_H: u16 = 5;
/// Rows of the live area that are not the bar's content, besides its lines: the top slot
/// (the head of a two-line prompt) and the completions.
pub const CHROME: u16 = 2;
/// Row (inside the viewport) holding the input text.
pub const CURSOR_ROW: u16 = 2;

pub fn ansi_line(s: &str) -> Line<'static> {
    ansi_to_line(s)
}

/// Blank margin + "cwd (branch) ❯ command"
/// The first line printed when a command runs (`command_history`), after a blank margin line.
pub fn header_lines(fmt: &Option<String>, ctx: &crate::prompt::PromptCtx) -> Vec<Line<'static>> {
    let mut out = vec![Line::from("")];
    for line in crate::prompt::history_line(fmt, ctx) {
        out.push(Line::from(prompt_spans(&line)));
    }
    out
}

/// Style of a prompt token: its color from the theme (plain text keeps the terminal's).
pub fn role_style(role: crate::prompt::Role) -> Style {
    match crate::theme::colors().role(role) {
        Some(c) => Style::default().fg(c),
        // the command in the history line is dim unless the theme colors it
        None if matches!(role, crate::prompt::Role::Command | crate::prompt::Role::ResultTime) => {
            Style::default().dim()
        }
        None => Style::default(),
    }
}

fn prompt_spans(p: &[crate::prompt::Seg]) -> Vec<Span<'static>> {
    p.iter().map(|s| Span::styled(s.text.clone(), role_style(s.role))).collect()
}

/// The line printed when a command ends (`command_result`). `ctx.last` is that command's result.
pub fn result_lines(fmt: &Option<String>, ctx: &crate::prompt::PromptCtx) -> Vec<Line<'static>> {
    crate::prompt::result_line(fmt, ctx)
        .iter()
        .map(|l| Line::from(prompt_spans(l)))
        .collect()
}

/// Full block (used for builtins / passthrough, which have no streaming phase).
pub fn block_lines(block: &Block, fmt: &Option<String>, result_fmt: &Option<String>, history_len: usize) -> Vec<Line<'static>> {
    let ctx = crate::prompt::PromptCtx {
        cwd: &block.cwd,
        history_len,
        git_branch: block.git_branch.as_deref(),
        git_state: block.git.state,
        git: block.git.clone(),
        last: block.last,
        command: Some(&block.command),
        in_result: false,
    };
    let mut lines = header_lines(fmt, &ctx);
    if block.passthrough {
        lines.push(Line::from(Span::styled("  [interactive]", Style::default().italic().dim())));
    } else {
        lines.extend(block.lines.iter().map(|l| ansi_to_line(l)));
    }
    // the line at the end: here `last` is the result of this very command
    let done = crate::prompt::PromptCtx {
        last: Some(crate::prompt::LastRun { code: block.exit_code, ms: block.duration_ms }),
        ..ctx
    };
    lines.extend(result_lines(result_fmt, &done));
    lines
}

// ── Render (live inline viewport) ───────────────────────────────────────────

/// The input row: prompt (last line of it) followed by the text being typed with its
/// cursor cell, or the Ctrl+R search label and the matched line while searching.
pub fn input_line(app: &App, with_preview: bool) -> Line<'static> {
    let (mut spans, chars, cursor): (Vec<Span<'static>>, Vec<char>, usize) =
        if let Some((label, line, off)) = app.search_view() {
            (vec![Span::styled(label, Style::default().dim())], line, off)
        } else {
            let bp = app.bar_prompt();
            (
                prompt_spans(&crate::prompt::split_last_line(&bp).1),
                app.input_chars.clone(),
                app.input_cursor,
            )
        };

    let cursor = cursor.min(chars.len());
    let before: String = chars[..cursor].iter().collect();
    let at_cursor = chars.get(cursor).copied().unwrap_or(' ');
    let after: String = if cursor < chars.len() {
        chars[cursor + 1..].iter().collect()
    } else {
        String::new()
    };

    // what you type has the theme's `input` color
    let typed = match crate::theme::colors().by_key("input") {
        Some(c) => Style::default().fg(c),
        None => Style::default(),
    };
    spans.push(Span::styled(before, typed));
    // the faint rest of the command: it starts under the cursor, which sits on its first letter
    let rest: Vec<char> = if with_preview && !app.exiting && cursor == chars.len() {
        app.preview_text().chars().collect()
    } else {
        Vec::new()
    };
    if let Some(first) = rest.first() {
        // the theme's color, and dimmed on top of it: it must stay in the background
        let faint = match crate::theme::colors().by_key("preview") {
            Some(c) => Style::default().fg(c),
            None => Style::default(),
        }
        .add_modifier(Modifier::DIM);
        spans.push(Span::styled(first.to_string(), faint.add_modifier(Modifier::REVERSED)));
        spans.push(Span::styled(rest[1..].iter().collect::<String>(), faint));
        return Line::from(spans);
    }
    spans.push(if app.exiting {
        Span::styled(at_cursor.to_string(), typed) // the bar stays on screen: no cursor block
    } else {
        Span::styled(at_cursor.to_string(), typed.add_modifier(Modifier::REVERSED))
    });
    spans.push(Span::styled(after, typed));
    Line::from(spans)
}

/// Rows the bar's content needs at this width (the input wraps instead of scrolling).
pub fn bar_rows(app: &App, cols: u16) -> u16 {
    if app.is_running() {
        return 1;
    }
    let n = Paragraph::new(input_line(app, false)).wrap(Wrap { trim: false }).line_count(cols.max(1));
    (n as u16).max(1)
}

/// Total height of the live area for the current input.
pub fn view_height(app: &App, cols: u16, rows: u16) -> u16 {
    let max = rows.saturating_sub(1).max(VIEW_H);
    let (top, bottom) = app.config.mode.lines();
    let extra = app.has_above_row() as u16 + app.has_under_row() as u16 + top as u16 + bottom as u16;
    (bar_rows(app, cols) + CHROME + extra).clamp(CHROME + 1, max)
}

pub fn render(frame: &mut Frame, app: &App) {
    let area = frame.area();
    // rows, top to bottom: output/prompt head, [above], the bar, [under], completions
    let (has_above, has_under) = (app.has_above_row(), app.has_under_row());
    let mut rows = vec![Constraint::Length(1)];
    if has_above {
        rows.push(Constraint::Length(1));
    }
    let (line_top, line_bottom) = app.config.mode.lines();
    rows.push(Constraint::Min(1 + line_top as u16 + line_bottom as u16));
    if has_under {
        rows.push(Constraint::Length(1));
    }
    rows.push(Constraint::Length(1));
    let r = Layout::vertical(rows).split(area);
    let mut i = 0;
    let mut next = || {
        i += 1;
        r[i - 1]
    };
    let top = next();
    let above = has_above.then(&mut next);
    let bar = next();
    let under = has_under.then(&mut next);
    let comp = next();

    let [al, ac, ar, ul, uc, ur] = app.bar_around();
    if let Some(row) = above {
        draw_prompts(frame, row, &[(al, 0, row.y), (ac, 1, row.y), (ar, 2, row.y)]);
    }
    if let Some(row) = under {
        draw_prompts(frame, row, &[(ul, 0, row.y), (uc, 1, row.y), (ur, 2, row.y)]);
    }

    if app.is_running() {
        let partial = app.running_line_buffer.partial();
        if !partial.is_empty() {
            frame.render_widget(Paragraph::new(ansi_to_line(partial)), top);
        }
    } else {
        // first line of a two-line prompt sits above the bar
        if let (Some(head), _) = crate::prompt::split_last_line(&app.bar_prompt()) {
            frame.render_widget(Paragraph::new(Line::from(prompt_spans(&head))), top);
        }
    }

    render_bar(frame, app, bar, comp);
}

/// bar_top_* / bar_bottom_*: draw the prompts over the bar's border lines. Plain spaces
/// are transparent (the border line stays visible); U+00A0 (`\\_`) is a real space.
fn draw_titles(frame: &mut Frame, app: &App, area: Rect) {
    let (line_top, line_bottom) = app.config.mode.lines();
    if area.height < 2 || area.width == 0 || !line_top {
        return;
    }
    let [tl, tc, tr, bl, bc, br] = app.bar_titles();
    let (top, bottom) = (area.y, area.y + area.height - 1);
    let mut items = vec![(tl, 0, top), (tc, 1, top), (tr, 2, top)];
    if line_bottom {
        items.extend([(bl, 0, bottom), (bc, 1, bottom), (br, 2, bottom)]);
    }
    draw_prompts(frame, area, &items);
}

/// Draw prompts aligned (0 left, 1 center, 2 right) inside `area`, each on its row `y`.
/// Plain spaces are transparent (what is already there shows through); U+00A0 is a real space.
fn draw_prompts(frame: &mut Frame, area: Rect, items: &[(Option<crate::prompt::Prompt>, u8, u16)]) {
    use ratatui::widgets::Widget;
    if area.width == 0 {
        return;
    }
    for (text, align, y) in items {
        let (align, y) = (*align, *y);
        let Some(text) = text else { continue };
        let line = Line::from(prompt_spans(text));
        let w = (line.width() as u16).min(area.width);
        if w == 0 {
            continue;
        }
        let x = match align {
            0 => area.x,
            1 => area.x + (area.width - w) / 2,
            _ => area.x + area.width - w,
        };
        let tmp = Rect::new(x, y, w, 1);
        let mut buf = ratatui::buffer::Buffer::empty(tmp);
        line.render(tmp, &mut buf);
        for dx in 0..w {
            let src = buf[(x + dx, y)].clone();
            match src.symbol() {
                " " => {} // transparent: keep the border cell
                "\u{a0}" => {
                    let dst = &mut frame.buffer_mut()[(x + dx, y)];
                    dst.set_symbol(" ");
                    dst.set_style(src.style());
                }
                _ => frame.buffer_mut()[(x + dx, y)] = src,
            }
        }
    }
}

fn render_bar(frame: &mut Frame, app: &App, area: Rect, comp_area: Rect) {
    render_bar_body(frame, app, area, comp_area);
    draw_titles(frame, app, area);
}

/// `bar_command_right`: at the right end of the last row of the typed command, in the room
/// the text leaves (it is cut, never drawn over what you type).
fn draw_command_right(frame: &mut Frame, app: &App, area: Rect, line_top: bool, line_bottom: bool) {
    let Some(p) = app.bar_command_right() else { return };
    let inner = area.height.saturating_sub(line_top as u16 + line_bottom as u16);
    if inner == 0 || area.width < 3 {
        return;
    }
    let y = area.y + line_top as u16 + inner - 1;
    // where the typed text ends on that row (the cursor cell counts)
    let used = (area.x..area.x + area.width)
        .rev()
        .find(|&x| {
            let c = &frame.buffer_mut()[(x, y)];
            c.symbol() != " " || c.modifier.contains(Modifier::REVERSED)
        })
        .map_or(area.x, |x| x + 2);
    if used >= area.x + area.width {
        return;
    }
    let room = Rect::new(used, y, area.x + area.width - used, 1);
    draw_prompts(frame, room, &[(Some(p), 2, y)]);
}

fn render_bar_body(frame: &mut Frame, app: &App, area: Rect, comp_area: Rect) {
    let th = crate::theme::colors();
    let (line_top, line_bottom) = app.config.mode.lines();
    let mut borders = Borders::NONE;
    if line_top {
        borders |= Borders::TOP;
    }
    if line_bottom {
        borders |= Borders::BOTTOM;
    }
    let border = UiBlock::default()
        .borders(borders)
        .border_type(BorderType::Plain)
        .border_style(Style::default().fg(th.border));

    if app.is_running() {
        // the same prompt as always, then the spinner, then the command that runs (dim)
        let mut spans = prompt_spans(&crate::prompt::split_last_line(&app.bar_prompt()).1);
        spans.push(Span::styled(app.spinner_char().to_string(), Style::default().fg(th.warn)));
        spans.push(Span::raw(" "));
        spans.push(Span::styled(app.running_command.clone(), Style::default().dim()));
        frame.render_widget(
            Paragraph::new(Line::from(spans)).block(border),
            area,
        );
        draw_command_right(frame, app, area, line_top, line_bottom);
    } else {
        frame.render_widget(
            Paragraph::new(input_line(app, true)).wrap(Wrap { trim: false }).block(border),
            area,
        );
        draw_command_right(frame, app, area, line_top, line_bottom);

        // Completions (rendered below bar if space)
        if app.completions.len() > 1 {
            let comp_spans: Vec<Span> = app
                .completions
                .iter()
                .enumerate()
                .flat_map(|(i, c)| {
                    let style = if i == app.completion_idx {
                        Style::default().fg(th.accent).bold()
                    } else {
                        Style::default()
                    };
                    [Span::styled(c.clone(), style), Span::raw("  ")]
                })
                .collect();

            frame.render_widget(Paragraph::new(Line::from(comp_spans)), comp_area);
        }
    }
}

#[cfg(test)]
mod ansi_tests {
    use super::*;

    fn plain(s: &str) -> String {
        ansi_line(s).spans.iter().map(|s| s.content.to_string()).collect()
    }

    #[test]
    fn tabs_become_spaces_up_to_the_next_stop() {
        assert_eq!(plain("a\tb"), "a       b"); // `a` and seven spaces: b is in column 8
        assert_eq!(plain("\tx"), "        x");
        assert_eq!(plain("12345678\tx"), "12345678        x");
        assert_eq!(plain("日\tx"), "日      x"); // a wide character takes two columns
        // colors do not move the stops
        assert_eq!(plain("\x1b[31mab\x1b[0m\tc"), "ab      c");
        // what git prints
        assert_eq!(plain("\tmodified:   src/main.rs"), "        modified:   src/main.rs");
    }

    #[test]
    fn a_backspace_rubs_out_the_character_before_it() {
        assert_eq!(plain("ab\x08c"), "ac");
        assert_eq!(plain("abc\x08 \x08"), "ab");
        assert_eq!(plain("\x08x"), "x"); // nothing to rub out
        assert_eq!(plain("a\x08\x08\x08b"), "b");
    }

    #[test]
    fn controls_that_mean_nothing_here_are_dropped() {
        assert_eq!(plain("a\x07b\x00c\u{9b}d\u{9d}e\u{7f}f"), "abcdef");
        assert_eq!(plain("tab\tand\u{85}next"), "tab     andnext");
    }
}

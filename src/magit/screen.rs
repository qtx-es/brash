//! How `brash-git` looks, and its turn: draw, wait for a key, do it.

use super::*;

/// The keys, by what they are for.
const HELP: &[(&str, &[(&str, &str)])] = &[
    ("Move", &[("↑ ↓", "line by line"), ("n p", "next, previous heading"), ("⇥ → ←", "unfold, fold"), ("⇧⇥", "fold all sections"), ("space", "a page down"), ("/", "search"), ("⏎", "open: file, commit, stash"), ("q", "back, leave")]),
    ("Change", &[("s", "stage"), ("u", "unstage"), ("x", "discard, drop"), ("Z", "undo the last discard"), ("v", "choose lines, to s u x"), ("S U", "stage, unstage all"), ("e", "edit the file there"), ("i", "ignore")]),
    ("Commit", &[("c", "commit, amend, fixup"), ("b", "branches"), ("m", "merge"), ("r", "rebase, reword, drop"), ("A V", "cherry-pick, revert"), ("X", "reset"), ("t", "tags"), ("z", "stash")]),
    ("Remotes", &[("P", "push"), ("F", "pull"), ("f", "fetch"), ("M", "remotes"), ("H", "pull requests, issues")]),
    ("See", &[("l", "log"), ("L", "history of a file, blame"), ("d", "differences"), ("y", "copy"), ("$", "what git was told"), ("g", "read again"), ("!", "any git command")]),
    ("Your AI", &[("a", "review, message, explain"), ("^R", "write the message")]),
    ("Stopped", &[("C", "continue, skip, abort"), ("o", "ours or theirs"), ("B", "bisect")]),
];

fn cut(s: &str, room: usize) -> String {
    if width(s) <= room {
        return s.to_string();
    }
    let mut out = String::new();
    let mut used = 0;
    for c in s.chars() {
        let w = width(c.encode_utf8(&mut [0; 4]));
        if used + w + 1 > room {
            break;
        }
        used += w;
        out.push(c);
    }
    if room > 0 {
        out.push('…');
    }
    out
}

fn put(buf: &mut Buffer, x: u16, y: u16, w: u16, line: Line<'_>) {
    if y < buf.area.bottom() && w > 0 {
        Paragraph::new(line).render(Rect::new(x, y, w, 1), buf);
    }
}

fn bold(c: Color) -> Style {
    Style::default().fg(c).add_modifier(Modifier::BOLD)
}

/// A box with `lines`, from the bottom of `area`.
fn panel(area: Rect, buf: &mut Buffer, title: &str, foot: &str, lines: Vec<Line<'static>>, w: u16, color: Color) -> Rect {
    let h = (lines.len() as u16 + 2).min(area.height);
    let w = w.min(area.width);
    let at = Rect::new(area.x, area.bottom() - h, w, h);
    Clear.render(at, buf);
    let room = w.saturating_sub(2) as usize;
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(crate::look::get().border)
        .border_style(Style::default().fg(color))
        .title_top(Line::from(Span::styled(cut(&format!(" {title} "), room), bold(color))))
        .title_bottom(Line::from(Span::styled(cut(foot, room), Style::default().dim())).right_aligned());
    Paragraph::new(lines).block(block).render(at, buf);
    at
}

impl View {
    pub(super) fn draw(&mut self, area: Rect, buf: &mut Buffer) {
        if area.height < 5 || area.width < 20 {
            return put(buf, area.x, area.y, area.width, Line::from("too small"));
        }
        if self.message.is_some() {
            return self.draw_message(area, buf);
        }
        self.draw_title(Rect::new(area.x, area.y, area.width, 1), buf);
        let th = crate::theme::colors();
        for y in [area.y + 1, area.bottom() - 2] {
            put(buf, area.x, y, area.width, Line::from(Span::styled("─".repeat(area.width as usize), Style::default().fg(th.border))));
        }
        let body = Rect::new(area.x, area.y + 2, area.width, area.height - 4);
        self.draw_rows(body, buf);
        self.draw_foot(Rect::new(area.x, area.bottom() - 1, area.width, 1), buf);
        let floor = Rect::new(area.x, area.y, area.width, area.height - 1);
        if let Some(top) = self.help {
            self.draw_help(top, floor, buf);
        } else if let Some(m) = &self.menu {
            draw_menu(m, floor, buf);
        } else if let Some(a) = &self.ask {
            draw_ask(a, floor, buf);
        }
        if let Some((q, _)) = &self.confirm {
            let w = (width(q) as u16 + 6).max(34).min(area.width);
            let room = w.saturating_sub(4).max(1) as usize;
            // (a long question takes the rows it needs)
            let mut lines = vec![String::new()];
            for word in q.split(' ') {
                let last = lines.len() - 1;
                if width(&lines[last]) + width(word) + 1 > room && !lines[last].is_empty() {
                    lines.push(String::new());
                }
                let last = lines.len() - 1;
                if !lines[last].is_empty() {
                    lines[last].push(' ');
                }
                lines[last].push_str(word);
            }
            let mut rows: Vec<Line<'static>> = lines.into_iter().map(|l| Line::from(format!(" {l}"))).collect();
            rows.push(Line::default());
            rows.push(Line::from(vec![Span::styled(" y ", bold(th.warn).add_modifier(Modifier::REVERSED)), Span::raw(" yes    "), Span::styled(" n ", bold(th.border).add_modifier(Modifier::REVERSED)), Span::raw(" no")]));
            panel(floor, buf, "Sure?", "", rows, w, th.warn);
        }
    }

    fn draw_title(&self, at: Rect, buf: &mut Buffer) {
        let th = crate::theme::colors();
        let faint = Style::default().dim();
        let name = self.top_dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let r = &self.repo;
        let mut spans = vec![Span::styled(format!(" {} ", visible(&name)), bold(th.accent)), Span::styled("on ", faint)];
        spans.push(match &r.branch {
            Some(b) => Span::styled(visible(b), bold(th.branch)),
            None => Span::styled(format!("no branch, at {}", r.unpushed.first().or(r.recent.first()).map_or("", |c| &c.hash)), bold(th.warn)),
        });
        if let Some(u) = &r.upstream {
            spans.push(Span::styled(format!(" → {}", visible(u)), faint));
            if r.ahead > 0 {
                spans.push(Span::styled(format!("  ↑{}", r.ahead), bold(th.success)));
            }
            if r.behind > 0 {
                spans.push(Span::styled(format!("  ↓{}", r.behind), bold(th.warn)));
            }
            if r.ahead + r.behind == 0 {
                spans.push(Span::styled("  ✓", Style::default().fg(th.success)));
            }
        }
        if let Some(o) = &r.operation {
            spans.push(Span::raw("  "));
            spans.push(Span::styled(format!(" {o} "), bold(th.warn).add_modifier(Modifier::REVERSED)));
        }
        if let Some(p) = self.pages.last() {
            spans.push(Span::styled(format!("  ›  {}", visible(&p.title)), Style::default().bold()));
        }
        let line = Line::from(spans);
        let used = line.width() as u16;
        put(buf, at.x, at.y, at.width, line);
        if let Some(t) = &r.tag {
            let t = format!("◆ {} ", visible(t));
            let w = width(&t) as u16;
            if used + w + 2 < at.width {
                put(buf, at.right() - w, at.y, w, Line::from(Span::styled(t, faint)));
            }
        }
    }

    fn draw_rows(&mut self, at: Rect, buf: &mut Buffer) {
        let room = at.height as usize;
        self.page = room.saturating_sub(1).max(1);
        self.wide = at.width as usize;
        let n = self.rows().len();
        let place = self.place_mut();
        place.cur = place.cur.min(n.saturating_sub(1));
        // two rows more are in sight beyond the cursor
        let margin = 2.min(room.saturating_sub(1) / 2);
        if place.cur < place.top + margin {
            place.top = place.cur.saturating_sub(margin);
        }
        if place.cur + margin + 1 > place.top + room {
            place.top = place.cur + margin + 1 - room;
        }
        place.top = place.top.min(n.saturating_sub(room));
        let (cur, top) = (place.cur, place.top);
        let th = crate::theme::colors();
        let marked = self.mark.map(|m| m.min(cur)..=m.max(cur));
        let chosen = shade(th.accent, 0.22);
        for (k, row) in self.rows().iter().enumerate().skip(top).take(room) {
            let y = at.y + (k - top) as u16;
            let whole = Rect::new(at.x, y, at.width, 1);
            if let Some(b) = row.back {
                buf.set_style(whole, Style::default().bg(b));
            }
            put(buf, at.x + 1, y, at.width - 1, row.line.clone());
            // who and when, if the text leaves room for it
            let w = width(&row.right) as u16;
            if w > 0 && at.width > w + 40 {
                let used = row.line.width() as u16 + 1;
                let x = at.right() - w - 1;
                if used + 2 > x {
                    put(buf, x - 2, y, w + 3, Line::from(Span::raw(" ".repeat(w as usize + 3))));
                    buf[(x - 2, y)].set_symbol("…");
                }
                put(buf, x, y, w, Line::from(Span::styled(row.right.clone(), Style::default().dim())));
            }
            let in_mark = marked.as_ref().is_some_and(|m| m.contains(&k));
            if k == cur || in_mark {
                match chosen {
                    // (the changed part of a line keeps its own color)
                    Some(c) => {
                        let back = row.back;
                        for x in at.x..at.right() {
                            let cell = &mut buf[(x, y)];
                            if cell.bg == Color::Reset || Some(cell.bg) == back {
                                cell.set_bg(c);
                            }
                        }
                    }
                    None => buf.set_style(whole, Style::default().add_modifier(Modifier::REVERSED)),
                }
                buf[(at.x, y)].set_symbol(if in_mark { "┃" } else { "▌" }).set_fg(th.accent);
            }
        }
        // how far one is, at the right edge
        if n > room {
            let h = (room * room / n).max(1);
            let from = top * (room - h) / (n - room);
            for y in from..from + h {
                let cell = &mut buf[(at.right() - 1, at.y + y as u16)];
                cell.set_symbol("▐").set_fg(th.border);
            }
        }
    }

    /// What can be done with what the cursor is on.
    fn hints(&self) -> Vec<(&'static str, &'static str)> {
        if self.mark.is_some() {
            return vec![("↑↓", "more lines"), ("s", "stage them"), ("u", "unstage them"), ("x", "discard them"), ("y", "copy"), ("esc", "none")];
        }
        let mut h = match self.here().map(|r| &r.kind) {
            Some(Kind::File(Area::Conflict, _)) => vec![("e", "edit"), ("o", "ours or theirs"), ("s", "resolved"), ("⇥", "see")],
            Some(Kind::File(Area::Untracked, _)) => vec![("s", "stage"), ("x", "delete"), ("i", "ignore"), ("⇥", "see")],
            Some(Kind::File(Area::Unstaged, _)) => vec![("s", "stage"), ("x", "discard"), ("⇥", "see"), ("⏎", "edit")],
            Some(Kind::File(Area::Staged, _)) => vec![("u", "unstage"), ("x", "discard"), ("⇥", "see")],
            Some(Kind::Hunk(Area::Staged, ..) | Kind::Line(Area::Staged, ..)) => vec![("u", "unstage this piece"), ("v", "choose lines"), ("⏎", "edit there")],
            Some(Kind::Hunk(..) | Kind::Line(..)) => vec![("s", "stage this piece"), ("x", "discard it"), ("v", "choose lines"), ("⏎", "edit there")],
            Some(Kind::Commit(_)) => vec![("⏎", "see"), ("⇥", "about"), ("r", "rebase, reword"), ("A", "pick"), ("V", "revert")],
            Some(Kind::Stash(_)) => vec![("⏎", "see"), ("z", "pop, apply"), ("x", "drop")],
            Some(Kind::Note(_)) => vec![("⏎", "go to it"), ("e", "edit there"), ("x", "forget it")],
            Some(Kind::Pull(_)) => vec![("⏎", "see"), ("H", "approve, merge, checkout...")],
            Some(Kind::Issue(_)) => vec![("⏎", "see"), ("H", "comment, close, branch...")],
            Some(Kind::Blame(_)) => vec![("⏎", "see the commit"), (",", "as it was before it"), ("e", "edit there")],
            Some(Kind::Touched(..)) => vec![("x", "undo this"), ("X", "undo all"), ("e", "edit there")],
            Some(Kind::Section("Review")) => vec![("x", "forget all"), ("⇥", "fold")],
            Some(Kind::Section("Untracked" | "Changes")) => vec![("s", "stage all of it"), ("⇥", "fold")],
            Some(Kind::Section("Staged")) => vec![("u", "unstage all of it"), ("⇥", "fold")],
            Some(Kind::Section("To push")) => vec![("P", "push"), ("⇥", "fold")],
            Some(Kind::Section("To pull")) => vec![("F", "pull"), ("⇥", "fold")],
            Some(Kind::Section(_)) => vec![("⇥", "fold")],
            _ => vec![("n p", "next, previous")],
        };
        match self.pages.last().map(|p| &p.of) {
            Some(Of::Pull(_)) => h.insert(0, ("H", "approve, merge, checkout...")),
            Some(Of::Issue(_)) => h.insert(0, ("H", "comment, close, branch...")),
            _ => {}
        }
        if self.pages.is_empty() {
            h.push(("c", "commit"));
            if self.repo.ahead > 0 {
                h.push(("P", "push"));
            }
        } else {
            h.push(("q", "back"));
        }
        h.push(("?", "all the keys"));
        h
    }

    fn draw_foot(&self, at: Rect, buf: &mut Buffer) {
        let th = crate::theme::colors();
        let faint = Style::default().dim();
        if let Some(r) = &self.running {
            let turn = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"][(r.since.elapsed().as_millis() / 90) as usize % 10];
            let line = Line::from(vec![Span::styled(format!(" {turn} "), bold(th.warn)), Span::raw(cut(&r.what, at.width.saturating_sub(12) as usize)), Span::styled(format!("  {}s", r.since.elapsed().as_secs()), faint)]);
            return put(buf, at.x, at.y, at.width, line);
        }
        if let Some(w) = &self.waiting {
            let line = Line::from(vec![Span::styled(format!(" {} ", crate::ai::spinner(w.since)), bold(th.warn)), Span::raw(cut(&w.what, at.width.saturating_sub(24) as usize)), Span::styled(format!("  {}s · esc stops it", w.since.elapsed().as_secs()), faint)]);
            return put(buf, at.x, at.y, at.width, line);
        }
        if let Some((text, good, _)) = &self.said {
            let (mark, color) = if *good { ("✓", th.success) } else { ("✗", th.error) };
            return put(buf, at.x, at.y, at.width, Line::from(vec![Span::styled(format!(" {mark} "), bold(color)), Span::styled(cut(text, at.width.saturating_sub(4) as usize), if *good { Style::default() } else { Style::default().fg(color) })]));
        }
        let mut spans = vec![Span::raw(" ")];
        let mut used = 1;
        let all = self.hints();
        let n = all.len();
        // (the last one, that of all the keys, is always there)
        let last = width(all[n - 1].0) + width(all[n - 1].1) + 3;
        for (i, (k, what)) in all.into_iter().enumerate() {
            let w = width(k) + width(what) + 3;
            if i + 1 < n && used + w + last > at.width as usize {
                continue;
            }
            used += w;
            spans.extend([Span::styled(k, bold(th.accent)), Span::styled(format!(" {what}  "), faint)]);
        }
        put(buf, at.x, at.y, at.width, Line::from(spans));
    }

    fn draw_help(&mut self, top: usize, at: Rect, buf: &mut Buffer) {
        let th = crate::theme::colors();
        const CELL: usize = 34;
        let columns = ((at.width as usize).saturating_sub(2) / CELL).clamp(1, 3);
        // the groups go to the shortest column
        let mut cols: Vec<Vec<Line<'static>>> = vec![Vec::new(); columns];
        for (name, keys) in HELP {
            let Some(c) = cols.iter_mut().min_by_key(|c| c.len()) else { return };
            if !c.is_empty() {
                c.push(Line::default());
            }
            c.push(Line::from(Span::styled(format!(" {name}"), bold(th.accent))));
            c.extend(keys.iter().map(|(k, what)| Line::from(vec![Span::styled(format!("  {k}{}", " ".repeat(7usize.saturating_sub(width(k)))), bold(th.warn)), Span::raw(*what)])));
        }
        let tall = cols.iter().map(Vec::len).max().unwrap_or(0);
        let w = (columns * CELL + 2) as u16;
        self.help_rows = ((at.height as usize).saturating_sub(2).min(tall), tall);
        let fits = self.help_rows.0 == tall;
        let foot = if fits { " any key closes this ".to_string() } else { format!(" ↑↓ more · {}/{tall} · esc ", (top + self.help_rows.0).min(tall)) };
        let frame = panel(at, buf, "Keys", &foot, vec![Line::default(); tall], w, th.accent);
        for (i, c) in cols.into_iter().enumerate() {
            let x = frame.x + 1 + (i * CELL) as u16;
            let rows = frame.height.saturating_sub(2);
            if x < frame.right() {
                Paragraph::new(c.into_iter().skip(top).collect::<Vec<_>>()).render(Rect::new(x, frame.y + 1, (CELL as u16).min(frame.right() - 1 - x), rows), buf);
            }
        }
    }

    fn draw_message(&mut self, area: Rect, buf: &mut Buffer) {
        let th = crate::theme::colors();
        let faint = Style::default().dim();
        let waits = self.waiting.as_ref().map(|w| format!("{} {}  {}s · esc stops it", crate::ai::spinner(w.since), w.what, w.since.elapsed().as_secs()));
        let failed = self.said.as_ref().filter(|s| !s.1).map(|s| s.0.clone());
        let who = self.options.ai.as_ref().ok().map(|w| w.name.clone());
        let Some(m) = self.message.as_mut() else { return };
        let lines: Vec<String> = m.text.iter().collect::<String>().split('\n').map(|l| l.replace('\t', "  ")).collect();
        let (row, col) = m.place();
        // the box grows with the message, up to half of the screen
        let most = (area.height / 2).max(4);
        let h = (lines.len() as u16 + 1).clamp(4, most) + 2;
        let w = area.width;
        let room = w.saturating_sub(4) as usize;
        let subject = lines[0].chars().count();
        let color = if subject > 72 { th.error } else if subject > 50 { th.warn } else { th.success };
        let block = Block::default()
            .borders(Borders::ALL)
            .border_type(crate::look::get().border)
            .border_style(Style::default().fg(th.accent))
            .title_top(Line::from(Span::styled(cut(&format!(" {} ", m.title), room), bold(th.accent))))
            .title_top(Line::from(Span::styled(format!(" {subject}/50 "), Style::default().fg(if subject == 0 { th.border } else { color }))).right_aligned())
            .title_bottom({
                let mut keys = vec![(" ^S ", m.verb.to_string())];
                if let Some(w) = who.filter(|_| area.width > 60) {
                    keys.push(("^R ", format!("{w} writes it")));
                }
                keys.extend([("esc ", "leave it".to_string()), ("PgDn ", "the changes".to_string())]);
                Line::from(keys.into_iter().flat_map(|(k, t)| [Span::styled(k, bold(th.accent)), Span::styled(format!("{t}  "), faint)]).collect::<Vec<_>>()).right_aligned()
            });
        let at = Rect::new(area.x, area.y, w, h.min(area.height));
        block.render(at, buf);
        let rows = at.height.saturating_sub(2) as usize;
        let first = (row + 1).saturating_sub(rows);
        for (k, l) in lines.iter().enumerate().skip(first).take(rows) {
            // the line of the cursor moves so that it is in sight
            let before: String = l.chars().take(col).collect();
            let shift = if k == row { (width(&before) + 1).saturating_sub(room) } else { 0 };
            let text: String = l.chars().skip(shift).collect();
            let style = if k == 0 { Style::default().bold() } else { Style::default() };
            let y = at.y + 1 + (k - first) as u16;
            put(buf, at.x + 2, y, room as u16, Line::from(Span::styled(text, style)));
            if k == row {
                let x = at.x + 2 + (width(&before) - shift.min(width(&before))) as u16;
                if x < at.right() {
                    buf[(x, y)].set_style(Style::default().fg(th.accent).add_modifier(Modifier::REVERSED));
                }
            }
        }
        if let Some(w) = waits.as_ref().or(failed.as_ref()).filter(|_| rows > 0) {
            // (over the last row, that is empty but in a long message)
            put(buf, at.x + 2, at.bottom() - 2, room as u16, Line::from(Span::styled(cut(w, room), Style::default().fg(if waits.is_some() { th.warn } else { th.error }))));
        }
        if m.text.is_empty() && rows > 0 {
            put(buf, at.x + 3, at.y + 1, room as u16 - 1, Line::from(Span::styled("what this does, in a line; after a blank one, why", faint)));
        }
        let left = Rect::new(area.x, at.bottom(), w, area.bottom().saturating_sub(at.bottom()));
        m.top = m.top.min(m.changes.len().saturating_sub(left.height as usize));
        for (k, l) in m.changes.iter().skip(m.top).take(left.height as usize).enumerate() {
            put(buf, left.x + 1, left.y + k as u16, w - 1, l.clone());
        }
    }

    // ── its turn ────────────────────────────────────────────────────────────

    /// Show it on the alternate screen until it is left. The last thing that was copied.
    pub fn show(mut self, ask: &str) -> io::Result<Option<String>> {
        let rest = ask.trim().split_once(char::is_whitespace).map_or("", |r| r.1.trim());
        match ask.split_whitespace().next() {
            Some(w @ ("prs" | "issues" | "review" | "blame" | "history")) => {
                let step = match w {
                    "prs" => self.list_pulls("open", ""),
                    "issues" => self.list_issues(""),
                    "review" => self.review(),
                    _ => self.of_file(rest, w == "blame"),
                };
                self.act(step);
            }
            Some("show") if !rest.is_empty() => {
                let step = self.show_commit(rest);
                self.act(step);
            }
            // `brash-git log`, `brash-git commit`...
            Some("log") => {
                let step = Step::Page(Page { title: "log".into(), log: Some((words(&["--"]), 300)), rows: Vec::new(), about: String::new(), of: Of::Nothing });
                self.act(step);
            }
            Some(w) => {
                let key = [("commit", 'c'), ("branch", 'b'), ("stash", 'z'), ("push", 'P'), ("pull", 'F'), ("fetch", 'f'), ("merge", 'm'), ("rebase", 'r'), ("tag", 't'), ("diff", 'd'), ("reset", 'X')].iter().find(|k| k.0 == w).map(|k| k.1);
                match key {
                    Some(k) => {
                        let step = self.command(k);
                        self.act(step);
                    }
                    None => self.say(format!("brash-git {w}? It knows log, commit, branch, stash, push, pull, fetch, merge, rebase, tag, diff, reset, prs, issues, review, blame and history"), false),
                }
            }
            None => {}
        }
        self.on_screen()
    }

    /// The same, at what an agent changed.
    pub fn show_changes(mut self, whose: &str, changes: crate::ai::touched::Changes) -> io::Result<(Option<String>, Option<crate::ai::touched::Changes>)> {
        let step = self.touched_page(whose, changes);
        self.act(step);
        let copied = self.on_screen()?;
        Ok((copied, self.left))
    }

    fn on_screen(&mut self) -> io::Result<Option<String>> {
        use crossterm::terminal::{EnterAlternateScreen, LeaveAlternateScreen};
        crossterm::execute!(io::stdout(), EnterAlternateScreen)?;
        let result = self.run();
        crossterm::execute!(io::stdout(), LeaveAlternateScreen)?;
        result
    }

    fn run(&mut self) -> io::Result<Option<String>> {
        use crossterm::terminal::{EnterAlternateScreen, LeaveAlternateScreen};
        let mut terminal = ratatui::Terminal::new(ratatui::backend::CrosstermBackend::new(io::stdout()))?;
        terminal.clear()?;
        let mut last = None;
        let mut dirty = true;
        loop {
            dirty |= self.tick();
            let busy = self.running.is_some() || self.waiting.is_some();
            if dirty || busy {
                terminal.draw(|f| {
                    let area = f.area();
                    self.draw(area, f.buffer_mut());
                })?;
                dirty = false;
            }
            // (what ends in the background wakes this up)
            let wait = if busy { 90 } else { 250 };
            if !crate::wake::poll_event(wait)? {
                continue;
            }
            let step = match crossterm::event::read()? {
                Event::Key(k) if k.kind != crossterm::event::KeyEventKind::Release => {
                    dirty = true;
                    // (what was said before is not about this key)
                    if self.running.is_none() {
                        self.said = None;
                    }
                    self.key(k.code, k.modifiers)
                }
                Event::Paste(t) => {
                    dirty = true;
                    self.paste(&t);
                    Step::Nothing
                }
                Event::Resize(..) => {
                    dirty = true;
                    Step::Nothing
                }
                // (back from another window: what was done there)
                Event::FocusGained => {
                    self.reload(Duration::ZERO);
                    Step::Nothing
                }
                _ => Step::Nothing,
            };
            let command = match step {
                Step::Terminal(command) => command,
                Step::Interactive(args) => waits(&shown_command(&args)),
                other => {
                    if !self.act(other) {
                        return Ok(last);
                    }
                    if let Some(text) = self.copied.take() {
                        if let Some(seq) = crate::selection::copy_sequence(&text, std::env::var_os("TMUX").is_some_and(|v| !v.is_empty())) {
                            use std::io::Write;
                            let mut out = io::stdout();
                            out.write_all(&seq)?;
                            out.flush()?;
                        }
                        last = Some(text);
                    }
                    continue;
                }
            };
            if self.running.is_some() {
                self.say("wait for what is running to end first", false);
                continue;
            }
            crossterm::execute!(io::stdout(), LeaveAlternateScreen)?;
            let code = crate::run_passthrough(&command, &self.top_dir.to_string_lossy());
            crossterm::execute!(io::stdout(), EnterAlternateScreen)?;
            terminal = ratatui::Terminal::new(ratatui::backend::CrosstermBackend::new(io::stdout()))?;
            terminal.clear()?;
            if code != 0 {
                self.say(format!("it ended with {code}"), false);
            }
            self.diffs.clear();
            self.bodies.clear();
            self.reload(Duration::from_secs(2));
            dirty = true;
        }
    }
}

fn draw_menu(m: &Menu, at: Rect, buf: &mut Buffer) {
    let th = crate::theme::colors();
    let faint = Style::default().dim();
    let mut lines: Vec<Line<'static>> = Vec::new();
    for f in &m.flags {
        let style = if f.on { bold(th.success) } else { faint };
        lines.push(Line::from(vec![Span::styled(format!("  -{} ", f.key), if m.dash { bold(th.warn) } else { style }), Span::styled(if f.on { "● " } else { "○ " }, style), Span::styled(f.about, style), Span::styled(format!("  {}", f.flag), faint)]));
    }
    if !m.flags.is_empty() {
        lines.push(Line::default());
    }
    lines.extend(m.items.iter().map(|i| Line::from(vec![Span::styled(format!("   {}  ", i.key), bold(th.accent)), Span::raw(i.about.clone())])));
    let w = lines.iter().map(Line::width).max().unwrap_or(0).max(width(&m.title) + 2) as u16 + 4;
    let foot = if m.dash { " which one? " } else if m.flags.is_empty() { " esc " } else { " - turns one on · esc " };
    panel(at, buf, &m.title, foot, lines, w.max(30), th.accent);
}

fn draw_ask(a: &Ask, at: Rect, buf: &mut Buffer) {
    let th = crate::theme::colors();
    let shown = a.shown();
    let room = (at.height as usize).saturating_sub(5).min(12);
    let from = (a.selected + 1).saturating_sub(room);
    let w = at.width.min(76);
    let inner = w.saturating_sub(5) as usize;
    let mut lines: Vec<Line<'static>> = shown
        .iter()
        .enumerate()
        .skip(from)
        .take(room)
        .filter(|(_, c)| !c.is_empty())
        .map(|(i, c)| {
            let on = i == a.selected;
            Line::from(vec![Span::styled(if on { " ▸ " } else { "   " }, bold(th.accent)), Span::styled(cut(&visible(c), inner), if on { Style::default().bold() } else { Style::default() })])
        })
        .collect();
    if !a.choices.is_empty() && shown.is_empty() {
        lines.push(Line::from(Span::styled(if a.free { "   ⏎ takes what is written" } else { "   nothing matches" }, Style::default().dim())));
    }
    if !lines.is_empty() {
        lines.push(Line::from(Span::styled("─".repeat(w as usize - 2), Style::default().fg(th.border))));
    }
    // (the end of a long text, where one writes)
    let n = a.text.chars().count();
    let text: String = a.text.chars().skip(n.saturating_sub(inner.saturating_sub(2))).collect();
    lines.push(Line::from(vec![Span::styled(" ❯ ", bold(th.accent)), Span::raw(text), Span::styled(" ", Style::default().fg(th.accent).add_modifier(Modifier::REVERSED))]));
    let foot = if a.choices.len() > 1 { format!(" {}/{} · ⇥ completes · esc ", shown.len(), a.choices.len()) } else { " esc ".to_string() };
    panel(at, buf, &a.title, &foot, lines, w, th.accent);
}

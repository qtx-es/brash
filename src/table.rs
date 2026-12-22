//! The output of a command, or a file, as a table to walk, sort and filter: CSV, TSV, `a | b`, or
//! the columns of `ps`, `docker ps`, `df`, `ls -l`, `kubectl`... in a screen of its own.

use std::io;

use crossterm::event::{self, Event, KeyCode, KeyModifiers};
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

/// The widest a column is shown.
const WIDEST: usize = 60;

#[derive(Debug, PartialEq)]
pub struct Table {
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

// ── reading ─────────────────────────────────────────────────────────────────

/// The fields of a line separated by `d`; a field in double quotes may have it inside.
fn delimited(line: &str, d: char) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        let field = out.len() - 1;
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                out[field].push('"');
            }
            '"' if quoted => quoted = false,
            '"' if out[field].trim().is_empty() => quoted = true,
            c if c == d && !quoted => out.push(String::new()),
            c => out[field].push(c),
        }
    }
    out.iter().map(|f| f.trim().to_string()).collect()
}

/// Is it written with a separator? Almost every line has to have as many fields as the first.
pub fn separated(lines: &[&str]) -> Option<Vec<Vec<String>>> {
    for d in ['\t', ',', ';', '|'] {
        // (the rule under the header of psql, mysql or Markdown is not a row)
        let rows: Vec<Vec<String>> = lines
            .iter()
            .filter(|l| !(d == '|' && l.chars().all(|c| "-+|: ".contains(c))))
            .map(|l| {
                let l = if d == '|' { l.trim().trim_start_matches('|').trim_end_matches('|') } else { l };
                delimited(l, d)
            })
            .collect();
        let Some(n) = rows.first().map(Vec::len).filter(|&n| n >= 2) else { continue };
        if rows.len() >= 2 && rows.iter().filter(|r| r.len() == n).count() * 10 >= rows.len() * 9 {
            return Some(rows.into_iter().map(|mut r| {
                r.resize(n, String::new());
                r
            }).collect());
        }
    }
    None
}

/// Columns that start where those of the header do (`docker ps`, `kubectl`: names of two words,
/// empty cells). `None` if the rows are not laid out so.
fn aligned(lines: &[&str]) -> Option<Vec<Vec<String>>> {
    let header: Vec<char> = lines[0].chars().collect();
    let starts: Vec<usize> = (0..header.len())
        .filter(|&i| header[i] != ' ' && (i == 0 || (i >= 2 && header[i - 1] == ' ' && header[i - 2] == ' ')))
        .collect();
    if starts.len() < 2 {
        return None;
    }
    let cut = |line: &str| -> Option<Vec<String>> {
        let c: Vec<char> = line.chars().collect();
        // nothing may cross the start of a column
        if starts.iter().skip(1).any(|&s| s < c.len() && c[s - 1] != ' ') {
            return None;
        }
        Some((0..starts.len())
            .map(|k| {
                let from = starts[k].min(c.len());
                let to = starts.get(k + 1).copied().unwrap_or(c.len()).min(c.len());
                c[from..to].iter().collect::<String>().trim().to_string()
            })
            .collect())
    };
    let rows: Vec<Vec<String>> = lines.iter().map(|l| cut(l)).collect::<Option<_>>()?;
    // a name of several words (`%CPU %MEM VSZ`) means the header was not laid out that way
    rows[0].iter().all(|h| h.matches(' ').count() <= 1).then_some(rows)
}

/// `n` fields separated by blanks; the last takes the rest of the line.
fn fields(line: &str, n: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = line.trim();
    while out.len() + 1 < n {
        let Some(i) = rest.find(char::is_whitespace) else { break };
        out.push(rest[..i].to_string());
        rest = rest[i..].trim_start();
    }
    out.push(rest.to_string());
    out.resize(n, String::new());
    out
}

/// The table in `text`, if there seems to be one.
pub fn parse(text: &str) -> Option<Table> {
    let mut lines: Vec<&str> = text.lines().map(str::trim_end).filter(|l| !l.is_empty()).collect();
    // `ls -l` starts with the total, and has no header
    let headless = lines.first().is_some_and(|l| l.starts_with("total "));
    if headless {
        lines.remove(0);
    }
    if lines.len() < 2 {
        return None;
    }
    let mut rows = match (!headless).then(|| separated(&lines).or_else(|| aligned(&lines))).flatten() {
        Some(rows) => rows,
        None => {
            let count = |l: &str| l.split_whitespace().count();
            // as many columns as most rows have, if the header has more words (`Mounted on`)
            let mut seen = std::collections::HashMap::new();
            for l in &lines[1..] {
                *seen.entry(count(l)).or_insert(0usize) += 1;
            }
            let usual = seen.into_iter().max_by_key(|&(fields, times)| (times, std::cmp::Reverse(fields))).map_or(0, |s| s.0);
            let n = if headless { usual } else { count(lines[0]).min(usual.max(1)) };
            if n < 2 {
                return None;
            }
            lines.iter().map(|l| fields(l, n)).collect()
        }
    };
    let headers = if headless { (1..=rows[0].len()).map(|i| i.to_string()).collect() } else { rows.remove(0) };
    Some(Table { headers, rows })
}

/// A number, also as sizes and percentages are written (`1.5G`, `300Mi`, `12%`).
fn number(s: &str) -> Option<f64> {
    let s = s.trim().replace(',', ".");
    let end = s.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-')).unwrap_or(s.len());
    let n: f64 = s[..end].parse().ok()?;
    let unit = s[end..].trim();
    let rest = unit.trim_end_matches('B').trim_end_matches('i');
    let times = match rest {
        "" | "%" => 0,
        "K" | "k" => 1,
        "M" => 2,
        "G" => 3,
        "T" => 4,
        "P" => 5,
        _ => return None,
    };
    Some(n * 1024f64.powi(times))
}

// ── looking at it ───────────────────────────────────────────────────────────

pub struct View {
    table: Table,
    /// the rows shown, in order, as positions in `table.rows`
    shown: Vec<usize>,
    row: usize,
    col: usize,
    /// the column sorted by, and whether from the biggest
    sorted: Option<(usize, bool)>,
    filter: String,
    /// writing the filter
    filtering: bool,
    /// `g`: the chosen column as bars
    chart: bool,
}

impl View {
    pub fn new(table: Table) -> View {
        let shown = (0..table.rows.len()).collect();
        View { table, shown, row: 0, col: 0, sorted: None, filter: String::new(), filtering: false, chart: false }
    }

    /// Choose the rows (those that have every word of the filter) and put them in order.
    fn arrange(&mut self) {
        let words: Vec<String> = self.filter.split_whitespace().map(str::to_lowercase).collect();
        let rows = &self.table.rows;
        self.shown = (0..rows.len())
            .filter(|&i| {
                let text = rows[i].join(" ").to_lowercase();
                words.iter().all(|w| text.contains(w.as_str()))
            })
            .collect();
        if let Some((col, down)) = self.sorted {
            let empty = |s: &str| s.is_empty() || s == "-";
            let numbers = rows.iter().all(|r| empty(&r[col]) || number(&r[col]).is_some());
            self.shown.sort_by(|&a, &b| {
                let (a, b) = (&rows[a][col], &rows[b][col]);
                let order = if numbers {
                    number(a).unwrap_or(f64::MIN).total_cmp(&number(b).unwrap_or(f64::MIN))
                } else {
                    a.to_lowercase().cmp(&b.to_lowercase())
                };
                if down { order.reverse() } else { order }
            });
        }
        self.row = self.row.min(self.shown.len().saturating_sub(1));
    }

    fn cell(&self) -> Option<&str> {
        Some(self.table.rows.get(*self.shown.get(self.row)?)?.get(self.col)?)
    }

    /// A key. `Some`: it is over, with the cell that was taken, if any.
    fn key(&mut self, code: KeyCode, ctrl: bool, page: usize) -> Option<Option<String>> {
        let last = self.shown.len().saturating_sub(1);
        if ctrl && matches!(code, KeyCode::Char('c' | 'g')) {
            return Some(None);
        }
        if self.filtering {
            match code {
                KeyCode::Char(c) if !ctrl => self.filter.push(c),
                KeyCode::Backspace => {
                    self.filter.pop();
                }
                KeyCode::Enter => self.filtering = false,
                KeyCode::Esc => {
                    self.filtering = false;
                    self.filter.clear();
                }
                _ => {}
            }
            self.arrange();
            return None;
        }
        match code {
            KeyCode::Up | KeyCode::Char('k') => self.row = self.row.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => self.row = (self.row + 1).min(last),
            KeyCode::Left | KeyCode::Char('h') => self.col = self.col.saturating_sub(1),
            KeyCode::Right | KeyCode::Char('l') => self.col = (self.col + 1).min(self.table.headers.len() - 1),
            KeyCode::PageUp => self.row = self.row.saturating_sub(page),
            KeyCode::PageDown => self.row = (self.row + page).min(last),
            KeyCode::Home => self.row = 0,
            KeyCode::End => self.row = last,
            KeyCode::Char('s') => {
                let down = self.sorted == Some((self.col, false));
                self.sorted = Some((self.col, down));
                self.arrange();
                self.row = 0;
            }
            KeyCode::Char('/') => self.filtering = true,
            KeyCode::Char('g') => self.chart = !self.chart && self.numeric(self.col),
            KeyCode::Esc | KeyCode::Char('q') if self.chart => self.chart = false,
            KeyCode::Enter => return Some(self.cell().map(String::from)),
            KeyCode::Esc if !self.filter.is_empty() => {
                self.filter.clear();
                self.arrange();
            }
            KeyCode::Esc | KeyCode::Char('q') => return Some(None),
            _ => {}
        }
        None
    }

    /// Is it a column of numbers (some may be missing)?
    fn numeric(&self, col: usize) -> bool {
        let cells = || self.table.rows.iter().map(|r| r[col].as_str()).filter(|s| !s.is_empty() && *s != "-");
        cells().next().is_some() && cells().all(|s| number(s).is_some())
    }

    /// The chosen column as bars, each named by the first column that is not of numbers.
    fn bars(&self, width: u16, height: u16) -> Vec<Line<'static>> {
        let measure = |s: &str| Span::raw(s).width();
        let columns = self.table.headers.len();
        let by = (0..columns).find(|&c| c != self.col && !self.numeric(c)).unwrap_or(usize::from(self.col == 0).min(columns - 1));
        let value = |r: usize| number(&self.table.rows[r][self.col]).unwrap_or(0.0);
        let biggest = self.shown.iter().map(|&r| value(r).abs()).fold(0.0, f64::max);
        let names = self.shown.iter().map(|&r| measure(&self.table.rows[r][by])).max().unwrap_or(0).min((width as usize / 3).max(8));
        let values = self.shown.iter().map(|&r| measure(&self.table.rows[r][self.col])).max().unwrap_or(0).min(20);
        let room = (width as usize).saturating_sub(names + values + 4).max(1);
        let accent = Style::default().fg(crate::theme::colors().accent);
        let fit = |s: &str, w: usize| {
            let mut out: String = s.chars().take(w).collect();
            while measure(&out) > w {
                out.pop();
            }
            let fill = w - measure(&out);
            (out, " ".repeat(fill))
        };
        let mut out = vec![Line::from(Span::styled(format!("{} by {}", self.table.headers[self.col], self.table.headers[by]), accent.add_modifier(Modifier::BOLD)))];
        let seen = height.saturating_sub(2) as usize;
        let top = (self.row + 1).saturating_sub(seen);
        for (i, &r) in self.shown.iter().enumerate().skip(top).take(seen) {
            // in eighths of a column
            let eighths = if biggest > 0.0 { (value(r).abs() / biggest * (room * 8) as f64).round() as usize } else { 0 };
            let mut bar = "█".repeat(eighths / 8);
            if eighths % 8 > 0 {
                bar.push(['▏', '▎', '▍', '▌', '▋', '▊', '▉'][eighths % 8 - 1]);
            }
            let (name, pad) = fit(&self.table.rows[r][by], names);
            let (said, space) = fit(&self.table.rows[r][self.col], values);
            let style = if i == self.row { Style::default().add_modifier(Modifier::BOLD | Modifier::REVERSED) } else { Style::default() };
            out.push(Line::from(vec![Span::styled(name + &pad, style), Span::raw(format!("  {space}{said}  ")), Span::styled(bar, accent)]));
        }
        out
    }

    fn lines(&self, width: u16, height: u16) -> Vec<Line<'static>> {
        if self.chart {
            return self.bars(width, height);
        }
        let measure = |s: &str| Span::raw(s).width();
        let widths: Vec<usize> = (0..self.table.headers.len())
            .map(|c| {
                let cells = self.table.rows.iter().map(|r| measure(&r[c]));
                // (room for the arrow of the order)
                cells.chain([measure(&self.table.headers[c]) + 2]).max().unwrap_or(1).min(WIDEST)
            })
            .collect();
        // the first column shown: as far left as leaves the chosen one in sight
        let mut from = 0;
        while from < self.col && widths[from..=self.col].iter().map(|w| w + 2).sum::<usize>() > width as usize {
            from += 1;
        }
        let pad = |s: &str, w: usize| {
            let mut out = String::new();
            for c in s.chars() {
                if measure(&out) + measure(c.encode_utf8(&mut [0; 4])) > w {
                    out.pop();
                    out.push('…');
                    break;
                }
                out.push(c);
            }
            let fill = w.saturating_sub(measure(&out));
            out + &" ".repeat(fill + 2)
        };
        let accent = Style::default().fg(crate::theme::colors().accent);
        let row_line = |cells: &[String], style: &dyn Fn(usize) -> Style| Line::from((from..cells.len()).map(|c| Span::styled(pad(&cells[c], widths[c]), style(c))).collect::<Vec<_>>());
        let headers: Vec<String> = self.table.headers.iter().enumerate()
            .map(|(c, h)| match self.sorted {
                Some((s, down)) if s == c => format!("{h} {}", if down { "▼" } else { "▲" }),
                _ => h.clone(),
            })
            .collect();
        let mut out = vec![row_line(&headers, &|c| {
            let style = accent.add_modifier(Modifier::BOLD | Modifier::UNDERLINED);
            if c == self.col { style.add_modifier(Modifier::REVERSED) } else { style }
        })];
        let room = height.saturating_sub(2) as usize;
        let top = (self.row + 1).saturating_sub(room);
        for (i, &r) in self.shown.iter().enumerate().skip(top).take(room) {
            out.push(row_line(&self.table.rows[r], &|c| match (i == self.row, c == self.col) {
                (true, true) => accent.add_modifier(Modifier::REVERSED | Modifier::BOLD),
                (true, false) => Style::default().add_modifier(Modifier::BOLD | Modifier::REVERSED),
                _ => Style::default(),
            }));
        }
        out
    }

    fn footer(&self) -> String {
        if self.filtering {
            return format!("filter: {}█  ⏎ keep · esc clear", self.filter);
        }
        let at = if self.shown.is_empty() { 0 } else { self.row + 1 };
        let filtered = if self.filter.is_empty() { String::new() } else { format!(" · filter: {}", self.filter) };
        if self.chart {
            return format!("{at}/{}{filtered} · ↑↓ move · s sort · / filter · g back to the table", self.shown.len());
        }
        format!("{at}/{}{filtered} · arrows move · s sort · / filter · g chart · ⏎ take the cell · q leave", self.shown.len())
    }

    /// Show it on the alternate screen until it is left; the cell that was taken.
    pub fn show(mut self) -> io::Result<Option<String>> {
        use crossterm::terminal::{EnterAlternateScreen, LeaveAlternateScreen};
        crossterm::execute!(io::stdout(), EnterAlternateScreen)?;
        let result = self.run();
        crossterm::execute!(io::stdout(), LeaveAlternateScreen)?;
        result
    }

    fn run(&mut self) -> io::Result<Option<String>> {
        let mut terminal = ratatui::Terminal::new(ratatui::backend::CrosstermBackend::new(io::stdout()))?;
        terminal.clear()?;
        loop {
            let mut page = 1;
            terminal.draw(|f| {
                let area = f.area();
                page = (area.height.saturating_sub(2) as usize).max(1);
                f.render_widget(Paragraph::new(self.lines(area.width, area.height)), Rect::new(0, 0, area.width, area.height.saturating_sub(1)));
                f.render_widget(Paragraph::new(self.footer().dim()), Rect::new(0, area.height.saturating_sub(1), area.width, 1));
            })?;
            if let Event::Key(k) = event::read()? {
                if let Some(done) = self.key(k.code, k.modifiers.contains(KeyModifiers::CONTROL), page) {
                    return Ok(done);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> (Vec<String>, Vec<Vec<String>>) {
        let t = parse(text).expect("a table");
        (t.headers, t.rows)
    }

    #[test]
    fn with_separators() {
        let (h, r) = read("name,size\n\"a, b\",\"say \"\"hi\"\"\"\nc,2\n");
        assert_eq!(h, ["name", "size"]);
        assert_eq!(r, [vec!["a, b", "say \"hi\""], vec!["c", "2"]]);
        let (h, r) = read(" id | name \n----+------\n  1 | ana\n");
        assert_eq!((h, r), (vec!["id".to_string(), "name".into()], vec![vec!["1".into(), "ana".into()]]));
    }

    #[test]
    fn columns_as_programs_print_them() {
        let (h, r) = read("CONTAINER ID   IMAGE     COMMAND         PORTS     NAMES\nabc123         nginx     \"nginx -g x\"              web\n");
        assert_eq!(h, ["CONTAINER ID", "IMAGE", "COMMAND", "PORTS", "NAMES"]);
        assert_eq!(r[0], ["abc123", "nginx", "\"nginx -g x\"", "", "web"]);
        let (h, r) = read("USER         PID %CPU COMMAND\nroot           1  0.0 /sbin/init splash\nana         1234 12.5 vim a b\n");
        assert_eq!(h, ["USER", "PID", "%CPU", "COMMAND"]);
        assert_eq!(r[1], ["ana", "1234", "12.5", "vim a b"]);
        let (h, r) = read("Filesystem      Size  Used Avail Use% Mounted on\n/dev/sda1        10G  2.0G  8.0G  20% /\ntmpfs           1.0M     0  1.0M   0% /run/my dir\n");
        assert_eq!(h.len(), 6);
        assert_eq!(r[1][5], "/run/my dir");
        let (h, r) = read("total 8\n-rw-r--r-- 1 me me  5 Dec  8 18:00 a file\ndrwxr-xr-x 2 me me 40 Dec  8 18:01 dir\n-rw-r--r-- 1 me me  5 Dec  8 18:00 b\n");
        // (the date is three words: with no header the name is what is after the eighth)
        assert_eq!((h.len(), r[0][8].as_str(), r[1][8].as_str()), (9, "a file", "dir"));
        assert!(parse("just a line").is_none() && parse("one\ntwo\n").is_none());
    }

    #[test]
    fn sorted_by_what_the_values_are_and_filtered() {
        let mut v = View::new(parse("name,size\nb,2G\na,900M\nc,1.5G\n").unwrap());
        v.col = 1;
        v.key(KeyCode::Char('s'), false, 1);
        assert_eq!(v.cell(), Some("900M"));
        v.key(KeyCode::Char('s'), false, 1);
        assert_eq!(v.cell(), Some("2G"));
        v.key(KeyCode::Char('/'), false, 1);
        v.key(KeyCode::Char('c'), false, 1);
        assert_eq!(v.shown.len(), 1);
        v.key(KeyCode::Enter, false, 1);
        assert_eq!(v.key(KeyCode::Enter, false, 1), Some(Some("1.5G".to_string())));
        assert_eq!(number("12%"), Some(12.0));
        assert_eq!(number("web-1"), None);
    }

    #[test]
    fn a_column_of_numbers_as_bars() {
        let mut v = View::new(parse("name,size\nb,2G\na,1G\n").unwrap());
        v.key(KeyCode::Char('g'), false, 1);
        assert!(!v.chart, "names are not numbers");
        v.col = 1;
        v.key(KeyCode::Char('g'), false, 1);
        let text: Vec<String> = v.lines(30, 10).iter().map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect()).collect();
        assert_eq!(text[0], "size by name");
        let blocks = |s: &str| s.chars().filter(|&c| c == '█').count();
        assert_eq!(blocks(&text[1]), 2 * blocks(&text[2]) + usize::from(blocks(&text[1]) % 2 == 1), "{text:?}");
        assert_eq!(v.key(KeyCode::Char('q'), false, 1), None);
        assert!(!v.chart);
    }
}

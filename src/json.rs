//! JSON, printed by a command or in a file, as a tree to open and close, search and take things
//! from (`brash-json`, `j` on a block), in a screen of its own.

use std::io;

use crossterm::event::{self, Event, KeyCode, KeyModifiers};
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

/// How deep a value may be inside others.
const DEEPEST: usize = 128;

#[derive(Debug)]
pub struct Node {
    /// the name in its object, or `None` in an array
    key: Option<String>,
    value: Value,
    open: bool,
}

#[derive(Debug)]
enum Value {
    /// as it is written (`"a"`, `3`, `true`, `null`)
    Leaf(String),
    Array(Vec<Node>),
    Object(Vec<Node>),
}

// ── reading ─────────────────────────────────────────────────────────────────

struct Reader<'a> {
    text: &'a str,
    at: usize,
}

impl Reader<'_> {
    fn blank(&mut self) {
        self.at = self.text.len() - self.text[self.at..].trim_start().len();
    }

    fn eat(&mut self, c: char) -> bool {
        self.blank();
        let is = self.text[self.at..].starts_with(c);
        if is {
            self.at += c.len_utf8();
        }
        is
    }

    /// A string, with its quotes.
    fn string(&mut self) -> Option<&str> {
        self.blank();
        let from = self.at;
        if !self.eat('"') {
            return None;
        }
        let mut escaped = false;
        for (i, c) in self.text[self.at..].char_indices() {
            match c {
                '"' if !escaped => {
                    self.at += i + 1;
                    return Some(&self.text[from..self.at]);
                }
                '\n' => return None,
                _ => escaped = c == '\\' && !escaped,
            }
        }
        None
    }

    fn value(&mut self, depth: usize) -> Option<Value> {
        if depth > DEEPEST {
            return None;
        }
        self.blank();
        match self.text[self.at..].chars().next()? {
            '"' => Some(Value::Leaf(self.string()?.to_string())),
            c @ ('{' | '[') => {
                let object = c == '{';
                let close = if object { '}' } else { ']' };
                self.at += 1;
                let mut inside = Vec::new();
                while !self.eat(close) {
                    if !inside.is_empty() && !self.eat(',') {
                        return None;
                    }
                    let key = if object {
                        let key = unquoted(self.string()?);
                        self.eat(':').then_some(())?;
                        Some(key)
                    } else {
                        None
                    };
                    let value = self.value(depth + 1)?;
                    inside.push(Node { key, value, open: depth < 1 });
                }
                Some(if object { Value::Object(inside) } else { Value::Array(inside) })
            }
            _ => {
                let rest = &self.text[self.at..];
                let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || "+-.".contains(c))).unwrap_or(rest.len());
                let word = &rest[..end];
                let known = matches!(word, "true" | "false" | "null") || (word.starts_with(|c: char| c == '-' || c.is_ascii_digit()) && word.parse::<f64>().is_ok());
                self.at += end;
                known.then(|| Value::Leaf(word.to_string()))
            }
        }
    }
}

/// What a string says (`"a\nb"` as it reads).
fn unquoted(s: &str) -> String {
    let Some(inside) = s.strip_prefix('"').and_then(|s| s.strip_suffix('"')) else { return s.to_string() };
    let mut out = String::new();
    let mut chars = inside.chars();
    let hex = |chars: &mut std::str::Chars| u32::from_str_radix(&chars.by_ref().take(4).collect::<String>(), 16).ok();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('b') => out.push('\u{8}'),
            Some('f') => out.push('\u{c}'),
            Some('u') => {
                let mut n = hex(&mut chars).unwrap_or(0xfffd);
                // two of them for what does not fit in one
                if (0xd800..0xdc00).contains(&n) && chars.as_str().starts_with("\\u") {
                    chars.nth(1);
                    let low = hex(&mut chars).unwrap_or(0xdc00);
                    n = 0x10000 + ((n - 0xd800) << 10) + (low.wrapping_sub(0xdc00) & 0x3ff);
                }
                out.push(char::from_u32(n).unwrap_or('\u{fffd}'));
            }
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

/// The JSON in `text`: it may come after other lines (`curl` and its progress). Several values
/// one after another (JSON lines) are read as a list.
pub fn parse(text: &str) -> Option<Node> {
    let mut start = 0;
    for line in text.split_inclusive('\n') {
        if line.trim_start().starts_with(['{', '[']) {
            let mut reader = Reader { text, at: start };
            let mut all = Vec::new();
            while let Some(value) = reader.value(0) {
                all.push(value);
                reader.blank();
                if !text[reader.at..].starts_with(['{', '[']) {
                    break;
                }
            }
            match all.len() {
                0 => {} // `[INFO] ...` is not JSON: further on, maybe
                1 => return Some(Node { key: None, value: all.pop()?, open: true }),
                _ => {
                    let inside = all.into_iter().map(|value| Node { key: None, value, open: false }).collect();
                    return Some(Node { key: None, value: Value::Array(inside), open: true });
                }
            }
        }
        start += line.len();
    }
    None
}

impl Node {
    /// What has this name in it.
    pub fn get(&self, key: &str) -> Option<&Node> {
        match &self.value {
            Value::Object(all) => all.iter().find(|n| n.key.as_deref() == Some(key)),
            _ => None,
        }
    }

    pub fn items(&self) -> &[Node] {
        match &self.value {
            Value::Array(all) | Value::Object(all) => all,
            Value::Leaf(_) => &[],
        }
    }

    /// A string as it reads, or a number, `true`... as they are written. Nothing for `null`.
    pub fn text(&self) -> String {
        match &self.value {
            Value::Leaf(s) if s == "null" => String::new(),
            Value::Leaf(s) => unquoted(s),
            _ => String::new(),
        }
    }

    /// The text of what has this name in it (`author.login`: inside of that).
    pub fn say(&self, path: &str) -> String {
        path.split('.').try_fold(self, |n, k| n.get(k)).map(Node::text).unwrap_or_default()
    }

    pub fn number(&self, path: &str) -> f64 {
        self.say(path).parse().unwrap_or(0.0)
    }
}

// ── looking at it ───────────────────────────────────────────────────────────

/// A row of a tree that is drawn elsewhere.
pub struct Row {
    pub depth: usize,
    pub key: Option<String>,
    pub value: String,
    /// it has others in it
    pub holds: bool,
}

impl Node {
    /// What is in it, in at most `room` rows: the outer names, and inside of those there is room for (`scripts` first:
    /// it is what is looked for in a `package.json`). `all`: every one, open.
    pub fn outline(&self, room: usize, all: bool) -> Vec<Row> {
        let row = |n: &Node, depth: usize| Row {
            depth,
            key: n.key.clone(),
            value: match &n.value {
                Value::Leaf(s) => s.clone(),
                Value::Array(v) => format!("[{}]", v.len()),
                Value::Object(v) => format!("{{{}}}", v.len()),
            },
            holds: n.inside().is_some(),
        };
        fn open(n: &Node, depth: usize, room: usize, row: &dyn Fn(&Node, usize) -> Row, out: &mut Vec<Row>) {
            for c in n.inside().unwrap_or(&[]) {
                if out.len() >= room {
                    return;
                }
                out.push(row(c, depth));
                open(c, depth + 1, room, row, out);
            }
        }
        let mut out = Vec::new();
        let Some(top) = self.inside() else { return vec![row(self, 0)] };
        if all {
            open(self, 0, room, &row, &mut out);
            return out;
        }
        let mut left = room.saturating_sub(top.len());
        let mut order: Vec<usize> = (0..top.len()).filter(|&i| top[i].inside().is_some_and(|v| !v.is_empty())).collect();
        order.sort_by_key(|&i| top[i].key.as_deref() != Some("scripts"));
        let mut opened = std::collections::HashSet::new();
        for i in order {
            let n = top[i].inside().map_or(0, <[Node]>::len);
            if n <= left {
                left -= n;
                opened.insert(i);
            }
        }
        for (i, n) in top.iter().enumerate() {
            out.push(row(n, 0));
            if opened.contains(&i) {
                out.extend(n.inside().unwrap_or(&[]).iter().map(|c| row(c, 1)));
            }
        }
        if out.len() > room && room > 1 {
            let more = out.len() + 1 - room;
            out.truncate(room - 1);
            out.push(Row { depth: 0, key: None, value: format!("… {more} more"), holds: true });
        }
        out
    }

    /// `12 keys`, `340 values`.
    pub fn how_many(&self) -> String {
        match &self.value {
            Value::Leaf(_) => "a value".into(),
            Value::Array(v) => format!("{} value{}", v.len(), if v.len() == 1 { "" } else { "s" }),
            Value::Object(v) => format!("{} key{}", v.len(), if v.len() == 1 { "" } else { "s" }),
        }
    }

    fn inside(&self) -> Option<&[Node]> {
        match &self.value {
            Value::Leaf(_) => None,
            Value::Array(n) | Value::Object(n) => Some(n),
        }
    }

    fn inside_mut(&mut self) -> Option<&mut Vec<Node>> {
        match &mut self.value {
            Value::Leaf(_) => None,
            Value::Array(n) | Value::Object(n) => Some(n),
        }
    }

    fn open_all(&mut self, open: bool) {
        self.open = open;
        for n in self.inside_mut().into_iter().flatten() {
            n.open_all(open);
        }
    }

    /// As it is written, in one line.
    fn written(&self) -> String {
        match &self.value {
            Value::Leaf(s) => s.clone(),
            Value::Array(n) => format!("[{}]", n.iter().map(Node::written).collect::<Vec<_>>().join(",")),
            Value::Object(n) => {
                let all: Vec<String> = n.iter().map(|n| format!("{}:{}", quoted(n.key.as_deref().unwrap_or("")), n.written())).collect();
                format!("{{{}}}", all.join(","))
            }
        }
    }
}

fn quoted(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Where a node is: the positions from the root.
type At = Vec<usize>;

/// What was chosen when it was left.
#[derive(Debug, PartialEq)]
pub enum Taken {
    /// to put on the line
    Line(String),
    /// to copy: what it is, and the text
    Copy(&'static str, String),
}

pub struct View {
    root: Node,
    /// the row where the cursor is, of those that show
    row: usize,
    query: String,
    searching: bool,
}

impl View {
    pub fn new(root: Node) -> View {
        View { root, row: 0, query: String::new(), searching: false }
    }

    fn node(&self, at: &[usize]) -> Option<&Node> {
        at.iter().try_fold(&self.root, |n, &i| n.inside()?.get(i))
    }

    fn node_mut(&mut self, at: &[usize]) -> Option<&mut Node> {
        at.iter().try_fold(&mut self.root, |n, &i| n.inside_mut()?.get_mut(i))
    }

    /// The nodes in sight, top to bottom (with `all`, also those inside closed ones).
    fn rows(&self, all: bool) -> Vec<At> {
        fn walk(node: &Node, at: &mut At, all: bool, out: &mut Vec<At>) {
            out.push(at.clone());
            for (i, n) in node.inside().into_iter().flatten().enumerate().filter(|_| all || node.open) {
                at.push(i);
                walk(n, at, all, out);
                at.pop();
            }
        }
        let mut out = Vec::new();
        walk(&self.root, &mut Vec::new(), all, &mut out);
        out
    }

    /// The path of a node as `jq` writes it.
    fn path(&self, at: &[usize]) -> String {
        let mut out = String::new();
        let mut node = &self.root;
        for &i in at {
            let Some(next) = node.inside().and_then(|n| n.get(i)) else { break };
            match &next.key {
                Some(k) if !k.is_empty() && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && !k.starts_with(|c: char| c.is_ascii_digit()) => {
                    out.push('.');
                    out.push_str(k);
                }
                Some(k) => out.push_str(&format!("{}[{}]", if out.is_empty() { "." } else { "" }, quoted(k))),
                None => out.push_str(&format!("{}[{i}]", if out.is_empty() { "." } else { "" })),
            }
            node = next;
        }
        if out.is_empty() { ".".to_string() } else { out }
    }

    /// Go to the next node (after this one, going round) that has what is looked for, opening
    /// what it is inside.
    fn find_next(&mut self) {
        let wanted = self.query.to_lowercase();
        if wanted.is_empty() {
            return;
        }
        let Some(here) = self.rows(false).get(self.row).cloned() else { return };
        let all = self.rows(true);
        let from = all.iter().position(|a| *a == here).unwrap_or(0);
        let found = (1..=all.len()).map(|k| &all[(from + k) % all.len()]).find(|at| {
            self.node(at).is_some_and(|n| {
                let value = match &n.value {
                    Value::Leaf(s) => s.as_str(),
                    _ => "",
                };
                format!("{} {value}", n.key.as_deref().unwrap_or("")).to_lowercase().contains(&wanted)
            })
        });
        let Some(found) = found.cloned() else { return };
        for k in 0..found.len() {
            if let Some(n) = self.node_mut(&found[..k]) {
                n.open = true;
            }
        }
        self.row = self.rows(false).iter().position(|a| *a == found).unwrap_or(0);
    }

    /// A key. `Some`: it is over, with what was taken, if anything.
    fn key(&mut self, code: KeyCode, ctrl: bool, page: usize) -> Option<Option<Taken>> {
        if ctrl && matches!(code, KeyCode::Char('c' | 'g')) {
            return Some(None);
        }
        if self.searching {
            match code {
                KeyCode::Char(c) if !ctrl => self.query.push(c),
                KeyCode::Backspace => {
                    self.query.pop();
                }
                KeyCode::Enter => {
                    self.searching = false;
                    self.find_next();
                }
                KeyCode::Esc => {
                    self.searching = false;
                    self.query.clear();
                }
                _ => {}
            }
            return None;
        }
        let rows = self.rows(false);
        let last = rows.len() - 1;
        let at = rows[self.row.min(last)].clone();
        match code {
            KeyCode::Up | KeyCode::Char('k') => self.row = self.row.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => self.row = (self.row + 1).min(last),
            KeyCode::PageUp => self.row = self.row.saturating_sub(page),
            KeyCode::PageDown => self.row = (self.row + page).min(last),
            KeyCode::Home => self.row = 0,
            KeyCode::End => self.row = last,
            KeyCode::Right | KeyCode::Char('l') => match self.node_mut(&at) {
                Some(n) if n.inside().is_some() && !n.open => n.open = true,
                Some(n) if n.inside().is_some_and(|i| !i.is_empty()) => self.row += 1,
                _ => {}
            },
            KeyCode::Left | KeyCode::Char('h') => match self.node_mut(&at) {
                Some(n) if n.inside().is_some() && n.open => n.open = false,
                // to what it is inside
                _ => {
                    if let Some((_, parent)) = at.split_last() {
                        self.row = rows.iter().position(|a| a == parent).unwrap_or(0);
                    }
                }
            },
            KeyCode::Char(' ') => {
                if let Some(n) = self.node_mut(&at) {
                    n.open = !n.open && n.inside().is_some();
                }
            }
            KeyCode::Char(c @ ('*' | '-')) => {
                self.root.open_all(c == '*');
                self.root.open = true;
                self.row = 0;
            }
            KeyCode::Char('/') => {
                self.searching = true;
                self.query.clear();
            }
            KeyCode::Char('n') => self.find_next(),
            KeyCode::Enter => return Some(Some(Taken::Line(self.path(&at)))),
            KeyCode::Char('p') => return Some(Some(Taken::Copy("the path", self.path(&at)))),
            KeyCode::Char('y') => {
                let node = self.node(&at)?;
                let value = match &node.value {
                    Value::Leaf(s) => unquoted(s),
                    _ => node.written(),
                };
                return Some(Some(Taken::Copy("the value", value)));
            }
            KeyCode::Esc | KeyCode::Char('q') => return Some(None),
            _ => {}
        }
        None
    }

    fn lines(&self, height: u16) -> Vec<Line<'static>> {
        let theme = crate::theme::colors();
        let room = height.saturating_sub(1) as usize;
        let rows = self.rows(false);
        let top = (self.row + 1).saturating_sub(room.max(1));
        rows.iter()
            .enumerate()
            .skip(top)
            .take(room)
            .filter_map(|(i, at)| {
                let n = self.node(at)?;
                let mark = match n.inside() {
                    Some(_) if n.open => "▾ ",
                    Some(_) => "▸ ",
                    None => "  ",
                };
                let name = match (&n.key, at.last()) {
                    (Some(k), _) => format!("{k}: "),
                    (None, Some(i)) => format!("{i}: "),
                    (None, None) => String::new(),
                };
                let (value, style) = match &n.value {
                    Value::Leaf(s) if s.starts_with('"') => (s.clone(), Style::default().fg(theme.success)),
                    Value::Leaf(s) => (s.clone(), Style::default().fg(theme.warn)),
                    Value::Array(inside) => (format!("[{}]", inside.len()), Style::default().dim()),
                    Value::Object(inside) => (format!("{{{}}}", inside.len()), Style::default().dim()),
                };
                let line = Line::from(vec![
                    Span::raw(format!("{}{mark}", "  ".repeat(at.len()))),
                    Span::styled(name, Style::default().fg(theme.accent)),
                    Span::styled(value, style),
                ]);
                Some(if i == self.row { line.add_modifier(Modifier::REVERSED) } else { line })
            })
            .collect()
    }

    fn footer(&self) -> String {
        if self.searching {
            return format!("search: {}█  ⏎ find · esc", self.query);
        }
        let path = self.rows(false).get(self.row).map(|at| self.path(at)).unwrap_or_default();
        format!("{path}  · ←→ fold · / search · ⏎ take path · p y copy path/value · q")
    }

    /// Show it on the alternate screen until it is left; what was taken.
    pub fn show(mut self) -> io::Result<Option<Taken>> {
        use crossterm::terminal::{EnterAlternateScreen, LeaveAlternateScreen};
        crossterm::execute!(io::stdout(), EnterAlternateScreen)?;
        let result = self.run();
        crossterm::execute!(io::stdout(), LeaveAlternateScreen)?;
        result
    }

    fn run(&mut self) -> io::Result<Option<Taken>> {
        let mut terminal = ratatui::Terminal::new(ratatui::backend::CrosstermBackend::new(io::stdout()))?;
        terminal.clear()?;
        loop {
            let mut page = 1;
            terminal.draw(|f| {
                let area = f.area();
                page = (area.height.saturating_sub(2) as usize).max(1);
                f.render_widget(Paragraph::new(self.lines(area.height)), Rect::new(0, 0, area.width, area.height.saturating_sub(1)));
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

    fn press(v: &mut View, keys: &str) -> Option<Option<Taken>> {
        keys.chars().fold(None, |_, c| v.key(if c == '⏎' { KeyCode::Enter } else { KeyCode::Char(c) }, false, 5))
    }

    #[test]
    fn read_as_it_comes() {
        assert!(parse("  % Total\n[INFO] started\n{\"a\": [1, true, null, \"x\\u00f1\"]}\n").is_some());
        assert!(parse("{\"a\":1}\n{\"a\":2}\n").is_some_and(|n| n.inside().map(<[Node]>::len) == Some(2)));
        assert!(parse("no json here\n{ nor: this }\n").is_none());
        assert_eq!(parse("[1, {\"b c\": \"d\"}]").map(|n| n.written()).as_deref(), Some("[1,{\"b c\":\"d\"}]"));
        assert_eq!(unquoted(r#""a\n😀""#), "a\n😀");
        assert!(parse(&format!("{}1{}", "[".repeat(1000), "]".repeat(1000))).is_none());
    }

    #[test]
    fn walked_searched_and_taken_from() {
        let mut v = View::new(parse(r#"{"items": [{"name": "web", "ports": {"in use": 80}}]}"#).unwrap());
        // the first level is open
        assert_eq!(v.rows(false).len(), 3);
        press(&mut v, "/80⏎");
        assert_eq!(press(&mut v, "⏎"), Some(Some(Taken::Line(r#".items[0].ports["in use"]"#.to_string()))));
        assert_eq!(press(&mut v, "y"), Some(Some(Taken::Copy("the value", "80".to_string()))));
        press(&mut v, "-");
        assert_eq!(v.rows(false).len(), 2);
        press(&mut v, "*");
        assert_eq!(v.rows(false).len(), 6);
    }
}

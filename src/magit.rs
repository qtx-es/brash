//! `brash-git` (`Alt+G`): the repository on a screen of its own, in the way of magit. What has changed, by sections that
//! unfold down to each line, to stage, unstage or discard any part of it; and commits, branches, stashes, rebases and
//! remotes, in menus of one key.

use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crossterm::event::{Event, KeyCode, KeyModifiers};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph, Widget};

use crate::gitrepo::{self, words, Area, Commit, Diff, File, Out, Repo};

mod ai;
mod blame;
mod hub;
mod menus;
mod touched;
pub(crate) use touched::name_of;

/// What `brash-git NAME` opens.
pub const PLACES: &[(&str, &str)] = &[
    ("log", "the commits"),
    ("commit", "commit, amend, fixup"),
    ("branch", "switch, create, rename, delete"),
    ("stash", "put changes away, bring them back"),
    ("push", "to the remote"),
    ("pull", "from the remote"),
    ("fetch", "see what is new in the remote"),
    ("merge", "another branch into this one"),
    ("rebase", "move, reword, squash, drop commits"),
    ("tag", "create, delete, push"),
    ("diff", "between commits, staged, a file"),
    ("reset", "go back to a commit"),
    ("prs", "pull requests"),
    ("issues", "issues"),
    ("review", "the changes, looked at by your AI"),
    ("blame", "who wrote each line of a file"),
    ("history", "the commits of a file"),
];

/// How long a command is waited for before the screen goes on without it.
const SOON: Duration = Duration::from_millis(400);
/// The most lines of one file that are shown.
const MOST_LINES: usize = 20_000;

/// Something for git to do.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Op {
    /// `gh`, `glab`; `None`: git
    tool: Option<&'static str>,
    args: Vec<String>,
    input: Option<Vec<u8>>,
}

fn op(args: &[&str]) -> Op {
    Op { tool: None, args: words(args), input: None }
}

/// What a key asks for.
enum Step {
    Nothing,
    Say(String),
    Fail(String),
    /// one after the other while they go well, and what to say then
    Git(Vec<Op>, String),
    /// the same, and what would bring back what it throws away
    Discard(Vec<Op>, String, Option<Vec<u8>>),
    Confirm(String, Box<Step>),
    Ask(Ask),
    Menu(Menu),
    Write(Message),
    Page(Page),
    /// a command for the whole terminal
    Terminal(String),
    /// a git that opens an editor, or that has to ask
    Interactive(Vec<String>),
    Search(String),
    /// differences to read: the title, and what to ask git for
    Diff(String, Vec<String>),
    /// add this to `.gitignore`
    Ignore(String),
    Refresh,
    Quit,
    /// something that takes time, done apart: what is said meanwhile, and it
    Wait(String, Job),
    /// one and then the other
    Both(Box<Step>, Box<Step>),
    /// what goes in the box of the message
    Fill(String),
    /// what was said of the lines of these changes
    Notes(Area, Vec<crate::ai::Note>),
}

/// What is done apart (it stops if the flag is on), and what comes after in the screen.
type Job = Box<dyn FnOnce(&Path, &AtomicBool) -> After + Send>;
type After = Box<dyn FnOnce(&mut View) -> Step + Send>;

/// What is waited for. Dropping it stops it.
struct Waiting {
    what: String,
    since: Instant,
    rx: Receiver<After>,
    stop: Arc<AtomicBool>,
}

impl Drop for Waiting {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

type Then = Box<dyn Fn(&str) -> Step>;

/// A line to write, or one to choose.
struct Ask {
    title: String,
    text: String,
    choices: Vec<String>,
    /// what is not in the list is good too
    free: bool,
    selected: usize,
    then: Then,
}

impl Ask {
    fn text(title: &str, then: impl Fn(&str) -> Step + 'static) -> Step {
        Step::Ask(Ask { title: title.into(), text: String::new(), choices: Vec::new(), free: true, selected: 0, then: Box::new(then) })
    }

    fn one_of(title: &str, choices: Vec<String>, free: bool, then: impl Fn(&str) -> Step + 'static) -> Step {
        if choices.is_empty() && !free {
            return Step::Fail(format!("{title}: there is nothing to choose"));
        }
        Step::Ask(Ask { title: title.into(), text: String::new(), choices, free, selected: 0, then: Box::new(then) })
    }

    fn shown(&self) -> Vec<&String> {
        let words: Vec<String> = self.text.split_whitespace().map(str::to_lowercase).collect();
        self.choices.iter().filter(|c| words.iter().all(|w| c.to_lowercase().contains(w))).collect()
    }

    fn answer(&self) -> Option<String> {
        let chosen = self.shown().get(self.selected).map(|s| s.to_string());
        let text = self.text.trim().to_string();
        // (written whole, it is that one and not one that contains it)
        if self.choices.contains(&text) { Some(text) } else { chosen.or((self.free && !text.is_empty()).then_some(text)) }
    }
}

struct Flag {
    key: char,
    flag: &'static str,
    about: &'static str,
    on: bool,
}

/// What a key of a menu does, given the flags that are on.
type Does = Box<dyn Fn(&[String]) -> Step>;

struct Item {
    key: char,
    about: String,
    step: Does,
}

struct Menu {
    title: String,
    flags: Vec<Flag>,
    items: Vec<Item>,
    /// `-` was pressed: the next key is of a flag
    dash: bool,
}

impl Menu {
    fn new(title: impl Into<String>) -> Menu {
        Menu { title: title.into(), flags: Vec::new(), items: Vec::new(), dash: false }
    }

    fn flag(mut self, key: char, flag: &'static str, about: &'static str) -> Menu {
        self.flags.push(Flag { key, flag, about, on: false });
        self
    }

    fn item(mut self, key: char, about: impl Into<String>, step: impl Fn(&[String]) -> Step + 'static) -> Menu {
        self.items.push(Item { key, about: about.into(), step: Box::new(step) });
        self
    }

    /// Only if there is what it needs.
    fn item_if(self, is: bool, key: char, about: impl Into<String>, step: impl Fn(&[String]) -> Step + 'static) -> Menu {
        if is { self.item(key, about, step) } else { self }
    }

    fn done(self) -> Step {
        Step::Menu(self)
    }
}

/// The message of a commit being written.
struct Message {
    title: String,
    text: Vec<char>,
    cursor: usize,
    /// the commit, that reads the message from its input
    args: Vec<String>,
    then: Vec<Op>,
    done: String,
    /// what goes before the message, without being seen
    about: Option<String>,
    /// what goes in it
    changes: Vec<Line<'static>>,
    top: usize,
    /// what `Ctrl+S` does, in a word
    verb: &'static str,
    /// what is done with the text, if it is not the input of `args`
    makes: Option<Makes>,
}

type Makes = Box<dyn Fn(&str) -> Vec<Op>>;

impl Message {
    fn place(&self) -> (usize, usize) {
        let before = &self.text[..self.cursor];
        let row = before.iter().filter(|c| **c == '\n').count();
        (row, before.iter().rev().take_while(|c| **c != '\n').count())
    }

    fn go(&mut self, row: usize, col: usize) {
        let mut at = 0;
        for _ in 0..row {
            match self.text[at..].iter().position(|c| *c == '\n') {
                Some(n) => at += n + 1,
                None => return,
            }
        }
        let len = self.text[at..].iter().position(|c| *c == '\n').unwrap_or(self.text.len() - at);
        self.cursor = at + col.min(len);
    }

    fn insert(&mut self, text: &str) {
        let new: Vec<char> = text.replace("\r\n", "\n").replace('\r', "\n").chars().filter(|c| !c.is_control() || *c == '\n' || *c == '\t').collect();
        let n = new.len();
        self.text.splice(self.cursor..self.cursor, new);
        self.cursor += n;
    }

    fn key(&mut self, code: KeyCode, ctrl: bool, alt: bool) {
        let (row, col) = self.place();
        match code {
            KeyCode::Char('a') if ctrl => self.go(row, 0),
            KeyCode::Char('e') if ctrl => self.go(row, usize::MAX),
            KeyCode::Char('u') if ctrl => {
                self.text.drain(self.cursor - col..self.cursor);
                self.cursor -= col;
            }
            KeyCode::Char('k') if ctrl => {
                let end = self.text[self.cursor..].iter().position(|c| *c == '\n').map_or(self.text.len(), |n| self.cursor + n);
                self.text.drain(self.cursor..end.max((self.cursor + 1).min(self.text.len())));
            }
            KeyCode::Char('w') if ctrl => self.rub_word(),
            KeyCode::Backspace if ctrl || alt => self.rub_word(),
            KeyCode::Char(c) if !ctrl && !alt => self.insert(c.encode_utf8(&mut [0; 4])),
            KeyCode::Enter => self.insert("\n"),
            KeyCode::Tab => self.insert("  "),
            KeyCode::Backspace if self.cursor > 0 => {
                self.cursor -= 1;
                self.text.remove(self.cursor);
            }
            KeyCode::Delete if self.cursor < self.text.len() => {
                self.text.remove(self.cursor);
            }
            KeyCode::Left => self.cursor = self.cursor.saturating_sub(1),
            KeyCode::Right => self.cursor = (self.cursor + 1).min(self.text.len()),
            KeyCode::Up if row > 0 => self.go(row - 1, col),
            KeyCode::Down => self.go(row + 1, col),
            KeyCode::Home => self.go(row, 0),
            KeyCode::End => self.go(row, usize::MAX),
            KeyCode::PageDown => self.top = (self.top + 10).min(self.changes.len().saturating_sub(1)),
            KeyCode::PageUp => self.top = self.top.saturating_sub(10),
            _ => {}
        }
    }

    fn rub_word(&mut self) {
        let from = self.cursor;
        while self.cursor > 0 && self.text[self.cursor - 1].is_whitespace() {
            self.cursor -= 1;
        }
        while self.cursor > 0 && !self.text[self.cursor - 1].is_whitespace() {
            self.cursor -= 1;
        }
        self.text.drain(self.cursor..from);
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Kind {
    Plain,
    Section(&'static str),
    File(Area, usize),
    Hunk(Area, usize, usize),
    /// a line of a piece
    Line(Area, usize, usize, usize),
    Commit(String),
    Stash(usize),
    /// what was said of a line by the review
    Note(usize),
    Pull(u64),
    Issue(u64),
    /// a line of a file, as `blame` numbers them
    Blame(usize),
    /// a file of some changes, and which piece of it
    Touched(usize, Option<usize>),
}

/// What a page is of, for the keys that are its own.
#[derive(Default)]
enum Of {
    #[default]
    Nothing,
    Pull(u64),
    Issue(u64),
    Blame(blame::File),
    Touched(crate::ai::touched::Changes),
}

#[derive(Debug, Clone)]
struct Row {
    /// the same after the screen is read again
    id: String,
    kind: Kind,
    line: Line<'static>,
    /// faint, at the right edge
    right: String,
    /// the color behind the whole row
    back: Option<Color>,
    /// where `n` and `p` stop
    head: bool,
}

/// A list of commits or a text over the first screen.
struct Page {
    title: String,
    /// of a list of commits: what it is asked with, and how many
    log: Option<(Vec<String>, usize)>,
    rows: Vec<Row>,
    /// what `y` copies
    about: String,
    of: Of,
}

#[derive(Default)]
struct Place {
    cur: usize,
    top: usize,
}

/// What git was told to do, and what it said.
struct Told {
    command: String,
    out: Out,
    ms: u128,
}

struct Running {
    what: String,
    done: String,
    since: Instant,
    rx: Receiver<Vec<Told>>,
    undo: Option<Vec<u8>>,
}

type Diffs = HashMap<(Area, String), Diff>;

pub struct Options {
    pub recent: usize,
    pub refresh: f32,
    pub message_box: bool,
    pub confirm: bool,
    pub words: bool,
    /// who is asked, or why nobody
    pub ai: Result<crate::ai::Who, String>,
    /// say what is going to be sent, and to whom
    pub ai_confirm: bool,
}

pub struct View {
    top_dir: PathBuf,
    options: Options,
    repo: Repo,
    diffs: Diffs,
    /// the files, commits and stashes that are unfolded, and the sections and pieces that are folded
    open: HashSet<String>,
    closed: HashSet<String>,
    rows: Vec<Row>,
    /// what is known of the commits that were unfolded
    bodies: HashMap<String, Vec<Line<'static>>>,
    pages: Vec<Page>,
    /// where one is in the first screen and in each page over it
    places: Vec<Place>,
    /// `v`: from this row to the one of the cursor
    mark: Option<usize>,
    menu: Option<Menu>,
    ask: Option<Ask>,
    confirm: Option<(String, Step)>,
    message: Option<Message>,
    /// a message that was left without committing
    draft: Vec<char>,
    /// the keys are shown, from this row
    help: Option<usize>,
    /// the rows of it that fit, and all
    help_rows: (usize, usize),
    said: Option<(String, bool, Instant)>,
    running: Option<Running>,
    told: Vec<Told>,
    /// the repository being read again in the background
    loading: Option<Receiver<(Repo, Diffs)>>,
    loaded: Instant,
    /// what the last discard threw away
    undo: Option<Vec<u8>>,
    searched: String,
    copied: Option<String>,
    /// the rows of the list, the last time it was drawn
    page: usize,
    /// and its columns
    wide: usize,
    waiting: Option<Waiting>,
    /// what is left of the changes of an agent, once something was undone
    left: Option<crate::ai::touched::Changes>,
    /// what the review said, and of which changes
    notes: Vec<(Area, crate::ai::Note)>,
}

fn visible(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\t' => out.push_str(&" ".repeat(4 - out.chars().count() % 4)),
            // (what a file has inside is not for the terminal to obey)
            c if c.is_control() => out.push('·'),
            c => out.push(c),
        }
    }
    out
}

fn ago(at: u64) -> String {
    let s = crate::recall::now().saturating_sub(at);
    match s {
        0..=59 => "now".into(),
        60..=3599 => format!("{} min", s / 60),
        3600..=86_399 => format!("{} h", s / 3600),
        86_400..=2_591_999 => format!("{} d", s / 86_400),
        2_592_000..=31_535_999 => format!("{} mo", s / 2_592_000),
        _ => format!("{} y", s / 31_536_000),
    }
}

fn width(s: &str) -> usize {
    Span::raw(s).width()
}

/// A shade of `c` over the background of the terminal.
fn shade(c: Color, level: f32) -> Option<Color> {
    let c = crate::look::rgb_of(c)?;
    Some(crate::look::mix(crate::look::terminal_background(), c, level))
}

/// The lines of a piece in color, with what changed inside each line marked.
fn paint_hunk(lines: &[Vec<u8>], words_too: bool) -> Vec<(Line<'static>, Option<Color>)> {
    let th = crate::theme::colors();
    let text: Vec<String> = lines.iter().map(|l| String::from_utf8_lossy(l).into_owned()).collect();
    let mut parts: Vec<Option<std::ops::Range<usize>>> = vec![None; text.len()];
    if words_too {
        let mut i = 0;
        while i < text.len() {
            let run = |from: usize, sign: char| text[from..].iter().take_while(|l| l.starts_with(sign)).count();
            let gone = run(i, '-');
            let new = run(i + gone, '+');
            // (as many out as in: each is the other changed)
            if gone > 0 && gone == new {
                for k in 0..gone {
                    if let Some((a, b)) = gitrepo::changed_part(&text[i + k][1..], &text[i + gone + k][1..]) {
                        (parts[i + k], parts[i + gone + k]) = (Some(a.start + 1..a.end + 1), Some(b.start + 1..b.end + 1));
                    }
                }
            }
            i += (gone + new).max(1);
        }
    }
    text.iter()
        .zip(parts)
        .map(|(l, part)| {
            let color = match l.chars().next() {
                Some('+') => th.success,
                Some('-') => th.error,
                Some('\\') => return (Line::from(Span::styled(format!("      {}", visible(l)), Style::default().dim())), None),
                _ => return (Line::from(format!("     {}", visible(l))), None),
            };
            let base = Style::default().fg(color);
            let mut spans = vec![Span::styled("     ", base)];
            match part {
                Some(r) => {
                    let strong = shade(color, 0.34).map_or(base.add_modifier(Modifier::UNDERLINED), |c| base.bg(c)).add_modifier(Modifier::BOLD);
                    spans.extend([Span::styled(visible(&l[..r.start]), base), Span::styled(visible(&l[r.clone()]), strong), Span::styled(visible(&l[r.end..]), base)]);
                }
                None => spans.push(Span::styled(visible(l), base)),
            }
            (Line::from(spans), shade(color, 0.10))
        })
        .collect()
}

fn hunk_title(h: &gitrepo::Hunk, folded: bool) -> Line<'static> {
    let th = crate::theme::colors();
    let (new, gone) = h.counts();
    Line::from(vec![
        Span::styled(format!("   {} line {} ", if folded { "▸" } else { "▾" }, h.new.max(1)), Style::default().fg(th.path)),
        Span::styled(visible(&h.about), Style::default().dim()),
        Span::styled(if new > 0 { format!("  +{new}") } else { String::new() }, Style::default().fg(th.success)),
        Span::styled(if gone > 0 { format!("  −{gone}") } else { String::new() }, Style::default().fg(th.error)),
    ])
}

fn plain_row(line: Line<'static>) -> Row {
    Row { id: String::new(), kind: Kind::Plain, line, right: String::new(), back: None, head: false }
}

/// Differences of any commits, to read them.
fn patch_rows(diffs: &[Diff], words_too: bool) -> Vec<Row> {
    let th = crate::theme::colors();
    let mut rows = Vec::new();
    for d in diffs {
        let text = |l: &Vec<u8>| String::from_utf8_lossy(l).into_owned();
        let find = |p: &str| d.head.iter().map(text).find_map(|l| l.strip_prefix(p).map(|s| s.trim_end_matches('\t').to_string()));
        let name = find("+++ b/").or_else(|| find("--- a/")).or_else(|| find("rename to ")).or_else(|| find("diff --git a/").map(|l| l.split(" b/").next().unwrap_or("").to_string())).or_else(|| find("diff --cc ")).unwrap_or_default();
        let (new, gone) = d.hunks.iter().map(gitrepo::Hunk::counts).fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
        let what = d.head.iter().map(text).find_map(|l| if l.starts_with("new file") { Some("new file") } else if l.starts_with("deleted file") { Some("deleted") } else if l.starts_with("rename from") { Some("renamed") } else if l.starts_with("Binary") { Some("binary") } else { None });
        rows.push(plain_row(Line::default()));
        rows.push(Row {
            head: true,
            line: Line::from(vec![
                Span::styled(format!(" {}{}", crate::look::icon(&name, false), visible(&name)), Style::default().fg(th.accent).bold()),
                Span::styled(what.map_or(String::new(), |w| format!("  {w}")), Style::default().dim()),
                Span::styled(format!("  +{new}"), Style::default().fg(th.success)),
                Span::styled(if gone > 0 { format!("  −{gone}") } else { String::new() }, Style::default().fg(th.error)),
            ]),
            ..plain_row(Line::default())
        });
        for h in &d.hunks {
            rows.push(Row { head: true, line: hunk_title(h, false), back: shade(th.path, 0.10), ..plain_row(Line::default()) });
            rows.extend(paint_hunk(&h.lines, words_too).into_iter().map(|(line, back)| Row { line, back, ..plain_row(Line::default()) }));
            if rows.len() > MOST_LINES * 5 {
                rows.push(plain_row(Line::from(Span::styled("  … there is more: it is too long to show here", Style::default().dim()))));
                return rows;
            }
        }
    }
    rows
}

impl View {
    pub fn new(top: PathBuf, options: Options) -> View {
        let repo = gitrepo::load(&top, options.recent);
        let mut v = View {
            top_dir: top,
            options,
            repo,
            diffs: HashMap::new(),
            open: HashSet::new(),
            closed: HashSet::new(),
            rows: Vec::new(),
            bodies: HashMap::new(),
            pages: Vec::new(),
            places: vec![Place::default()],
            mark: None,
            menu: None,
            ask: None,
            confirm: None,
            message: None,
            draft: Vec::new(),
            help: None,
            help_rows: (0, 0),
            said: None,
            running: None,
            told: Vec::new(),
            loading: None,
            loaded: Instant::now(),
            undo: None,
            searched: String::new(),
            copied: None,
            page: 20,
            wide: 100,
            waiting: None,
            left: None,
            notes: Vec::new(),
        };
        v.build();
        v.places[0].cur = v.rows.iter().position(|r| matches!(r.kind, Kind::File(..))).or_else(|| v.rows.iter().position(|r| r.head)).unwrap_or(0);
        v
    }

    // ── what is on the screen ───────────────────────────────────────────────

    fn rows(&self) -> &[Row] {
        self.pages.last().map_or(&self.rows, |p| &p.rows)
    }

    fn place(&self) -> &Place {
        &self.places[self.places.len() - 1]
    }

    fn place_mut(&mut self) -> &mut Place {
        let last = self.places.len() - 1;
        &mut self.places[last]
    }

    fn here(&self) -> Option<&Row> {
        self.rows().get(self.place().cur)
    }

    fn file_id(area: Area, path: &str) -> String {
        format!("{area:?}\0{path}")
    }

    fn commit_row(&self, c: &Commit, of: &str) -> Row {
        let th = crate::theme::colors();
        let id = format!("{of}\0{}", c.hash);
        let mark = if c.hash.is_empty() { " " } else if self.open.contains(&id) { "▾" } else { "▸" };
        let mut spans = vec![Span::raw(format!(" {mark} "))];
        if !c.graph.is_empty() {
            spans.push(Span::styled(format!("{} ", c.graph), Style::default().fg(th.border)));
        }
        spans.push(Span::styled(format!("{} ", c.hash), Style::default().fg(th.warn)));
        for r in c.refs.split(", ").filter(|r| !r.is_empty()) {
            let (text, color) = match (r.strip_prefix("HEAD -> "), r.strip_prefix("tag: ")) {
                (Some(b), _) => (format!("● {b}"), th.success),
                (_, Some(t)) => (format!("◆ {t}"), th.warn),
                _ if r.contains('/') => (r.to_string(), th.path),
                _ => (r.to_string(), th.branch),
            };
            let style = Style::default().fg(color).bold();
            spans.extend([Span::styled(format!(" {} ", visible(&text)), shade(color, 0.18).map_or(style, |b| style.bg(b))), Span::raw(" ")]);
        }
        spans.push(Span::raw(visible(&c.subject)));
        let right = if c.hash.is_empty() { String::new() } else { format!("{} · {}", visible(&c.author), ago(c.at)) };
        let kind = if c.hash.is_empty() { Kind::Plain } else { Kind::Commit(c.hash.clone()) };
        Row { id, kind, line: Line::from(spans), right, back: None, head: false }
    }

    /// The commit and, if it is unfolded, what is known of it.
    fn commit_rows(&mut self, c: &Commit, of: &str, out: &mut Vec<Row>) {
        let row = self.commit_row(c, of);
        let open = self.open.contains(&row.id);
        out.push(row);
        if open && !c.hash.is_empty() {
            if !self.bodies.contains_key(&c.hash) {
                let text = gitrepo::run(&self.top_dir, &words(&["show", "--stat=100", "--first-parent", "-m", "--format=%an <%ae>  %ad%n%n%B", "--date=format:%Y-%m-%d %H:%M", &c.hash, "--"]), None, true).text();
                let faint = Style::default().dim();
                self.bodies.insert(c.hash.clone(), text.trim_end().lines().map(|l| Line::from(Span::styled(format!("      {}", visible(l)), faint))).collect());
            }
            out.extend(self.bodies[&c.hash].iter().map(|l| Row { kind: Kind::Commit(c.hash.clone()), ..plain_row(l.clone()) }));
        }
    }

    /// The rows of the first screen.
    fn build(&mut self) {
        let th = crate::theme::colors();
        let repo = std::mem::take(&mut self.repo);
        let mut rows: Vec<Row> = Vec::new();
        let faint = Style::default().dim();
        if let Some(o) = &repo.operation {
            rows.push(plain_row(Line::from(vec![Span::styled(format!(" {o} in progress"), Style::default().fg(th.warn).bold()), Span::styled("   C: continue, skip or abort", faint)])));
            for l in repo.todo.iter().take(12) {
                rows.push(plain_row(Line::from(Span::styled(format!("   {}", visible(l)), faint))));
            }
            rows.push(plain_row(Line::default()));
        }
        let begin = rows.len();
        let section = |rows: &mut Vec<Row>, closed: &HashSet<String>, name: &'static str, n: usize| -> bool {
            if rows.len() > begin {
                rows.push(plain_row(Line::default()));
            }
            let folded = closed.contains(name);
            let line = Line::from(vec![Span::styled(format!("{} {name} ", if folded { "▸" } else { "▾" }), Style::default().fg(th.accent).bold()), Span::styled(n.to_string(), faint)]);
            rows.push(Row { id: name.into(), kind: Kind::Section(name), line, right: String::new(), back: None, head: true });
            !folded
        };
        if !self.notes.is_empty() && section(&mut rows, &self.closed, "Review", self.notes.len()) {
            for (i, (_, n)) in self.notes.iter().enumerate() {
                rows.extend(self.note_rows(i, n, true));
            }
        }
        for (area, name) in [(Area::Conflict, "Conflicts"), (Area::Untracked, "Untracked"), (Area::Unstaged, "Changes"), (Area::Staged, "Staged")] {
            let files: Vec<(usize, &File)> = repo.files.iter().enumerate().filter(|(_, f)| f.0 == area).map(|(i, f)| (i, &f.1)).collect();
            if files.is_empty() || !section(&mut rows, &self.closed, name, files.len()) {
                continue;
            }
            for (i, f) in files {
                let id = View::file_id(area, &f.path);
                let open = self.open.contains(&id);
                let color = match (area, f.state.as_str()) {
                    (Area::Conflict, _) | (_, "D") => th.error,
                    (Area::Staged, _) => th.success,
                    (Area::Untracked, _) => th.path,
                    _ => th.warn,
                };
                let name = match &f.from {
                    Some(from) => format!("{} → {}", visible(from), visible(&f.path)),
                    None => visible(&f.path),
                };
                let what = if area == Area::Untracked { String::new() } else { format!("{:<13} ", f.what()) };
                let mut spans = vec![Span::raw(format!(" {} ", if open { "▾" } else { "▸" })), Span::styled(what, Style::default().fg(color)), Span::raw(format!("{}{name}", crate::look::icon(f.path.trim_end_matches('/'), f.is_dir())))];
                if let Some((new, gone)) = repo.counts.get(&(area, f.path.clone())) {
                    spans.extend([Span::styled(if *new > 0 { format!("  +{new}") } else { String::new() }, Style::default().fg(th.success)), Span::styled(if *gone > 0 { format!("  −{gone}") } else { String::new() }, Style::default().fg(th.error))]);
                }
                rows.push(Row { id: id.clone(), kind: Kind::File(area, i), line: Line::from(spans), right: String::new(), back: None, head: true });
                if !open {
                    continue;
                }
                let key = (area, f.path.clone());
                if !self.diffs.contains_key(&key) {
                    self.diffs.insert(key.clone(), gitrepo::file_diff(&self.top_dir, area, f));
                }
                let d = &self.diffs[&key];
                if d.hunks.is_empty() {
                    let said: Vec<String> = d.head.iter().map(|l| String::from_utf8_lossy(l).into_owned()).filter(|l| l.starts_with(' ') || l.starts_with("Binary") || l.starts_with("old mode") || l.starts_with("new mode") || l.starts_with("similarity")).collect();
                    let said = if said.is_empty() { vec!["(empty)".to_string()] } else { said };
                    rows.extend(said.iter().take(500).map(|l| Row { kind: Kind::File(area, i), ..plain_row(Line::from(Span::styled(format!("     {}", visible(l.trim_start())), faint))) }));
                }
                let mut shown = 0;
                for (h, hunk) in d.hunks.iter().enumerate() {
                    let id = format!("{id}\0{}", hunk.old);
                    let folded = self.closed.contains(&id);
                    rows.push(Row { id: id.clone(), kind: Kind::Hunk(area, i, h), line: hunk_title(hunk, folded), right: String::new(), back: shade(th.path, 0.10), head: true });
                    if folded {
                        continue;
                    }
                    for (l, (line, back)) in paint_hunk(&hunk.lines, self.options.words).into_iter().enumerate() {
                        rows.push(Row { id: format!("{id}\0{l}"), kind: Kind::Line(area, i, h, l), line, right: String::new(), back, head: false });
                        if !self.notes.is_empty() && hunk.lines[l].first() != Some(&b'-') {
                            let at = hunk.line_number(l);
                            for (k, (_, n)) in self.notes.iter().enumerate().filter(|(_, (a, n))| *a == area && n.line == at && n.path == f.path) {
                                rows.extend(self.note_rows(k, n, false));
                            }
                        }
                    }
                    shown += hunk.lines.len();
                    if shown > MOST_LINES {
                        rows.push(plain_row(Line::from(Span::styled("     … there is more: it is too long to show here", faint))));
                        break;
                    }
                }
            }
        }
        if !repo.files.iter().any(|f| f.0 != Area::Conflict) && repo.operation.is_none() {
            rows.push(plain_row(Line::from(vec![Span::styled(" ✓ ", Style::default().fg(th.success)), Span::styled(if repo.empty { "nothing here yet: a new repository" } else { "nothing to commit: all is as in the last commit" }, faint)])));
        }
        if !repo.stashes.is_empty() && section(&mut rows, &self.closed, "Stashes", repo.stashes.len()) {
            for (i, s) in repo.stashes.iter().enumerate() {
                let line = Line::from(vec![Span::raw("   "), Span::styled(format!("{} ", s.name), Style::default().fg(th.warn)), Span::raw(visible(&s.about))]);
                rows.push(Row { id: format!("stash\0{}\0{}", s.at, s.about), kind: Kind::Stash(i), line, right: ago(s.at), back: None, head: false });
            }
        }
        for (name, list) in [("To pull", &repo.unpulled), ("To push", &repo.unpushed), ("Recent commits", &repo.recent)] {
            let list: &[Commit] = if name == "Recent commits" && self.options.recent == 0 { &[] } else { list };
            if !list.is_empty() && section(&mut rows, &self.closed, name, list.len()) {
                for c in list {
                    self.commit_rows(c, name, &mut rows);
                }
            }
        }
        self.repo = repo;
        self.rows = rows;
        let last = self.rows.len().saturating_sub(1);
        self.places[0].cur = self.places[0].cur.min(last);
    }

    /// Build again, with the cursor on what it was on, or on what took its place.
    fn rebuild(&mut self) {
        let cur = self.places[0].cur;
        let ids: Vec<String> = self.rows.iter().map(|r| r.id.clone()).collect();
        let was_file = self.rows.get(cur).is_some_and(|r| !matches!(r.kind, Kind::Plain));
        self.build();
        if self.pages.last().is_some_and(|p| p.log.is_some()) {
            self.fill_log();
        }
        self.mark = None;
        let at = |id: &String| if id.is_empty() { None } else { self.rows.iter().position(|r| r.id == *id) };
        // (the next that is still there; if none is, the one before)
        let next = ids.iter().skip(cur).find_map(at);
        let same = ids.get(cur).and_then(at);
        let before = ids[..cur.min(ids.len())].iter().rev().find_map(at);
        // the next section is far away when what was last of its own has gone: better what was above
        let section = |i: usize| self.rows[..=i].iter().rev().find_map(|r| if let Kind::Section(s) = r.kind { Some(s) } else { None });
        let own = ids[..(cur + 1).min(ids.len())].iter().rev().find(|i| !i.contains('\0') && !i.is_empty()).cloned();
        let near = next.filter(|&i| section(i).map(str::to_string) == own && !matches!(self.rows[i].kind, Kind::Section(_)));
        self.places[0].cur = same.or(near).or(before.filter(|_| was_file)).or(next).unwrap_or(cur).min(self.rows.len().saturating_sub(1));
    }

    // ── reading it again ────────────────────────────────────────────────────

    fn reload(&mut self, wait: Duration) {
        let (tx, rx) = channel();
        let (top, recent) = (self.top_dir.clone(), self.options.recent);
        let open: Vec<String> = self.open.iter().cloned().collect();
        std::thread::spawn(move || {
            let repo = gitrepo::load(&top, recent);
            let diffs = repo.files.iter().filter(|(a, f)| open.contains(&View::file_id(*a, &f.path))).map(|(a, f)| ((*a, f.path.clone()), gitrepo::file_diff(&top, *a, f))).collect();
            let _ = tx.send((repo, diffs));
            crate::wake::wake();
        });
        self.loaded = Instant::now();
        if let Ok(found) = rx.recv_timeout(wait) {
            self.loading = None;
            self.take(found);
        } else {
            self.loading = Some(rx);
        }
    }

    fn take(&mut self, (repo, diffs): (Repo, Diffs)) {
        let same = repo == self.repo && self.diffs.iter().all(|(k, d)| diffs.get(k).is_none_or(|n| n == d));
        self.loaded = Instant::now();
        if !same {
            self.repo = repo;
            self.diffs = diffs;
            self.rebuild();
        }
    }

    /// What happened since the last key. True if there is something new to show.
    fn tick(&mut self) -> bool {
        let mut new = false;
        if let Some(found) = self.loading.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.loading = None;
            self.take(found);
            new = true;
        }
        if let Some(told) = self.running.as_ref().and_then(|r| r.rx.try_recv().ok()) {
            self.finished(told);
            new = true;
        }
        if let Some(after) = self.waiting.as_ref().and_then(|w| w.rx.try_recv().ok()) {
            self.waiting = None;
            let step = after(self);
            self.act(step);
            new = true;
        }
        if self.said.as_ref().is_some_and(|s| s.2.elapsed() > Duration::from_secs(if s.1 { 4 } else { 12 })) {
            self.said = None;
            new = true;
        }
        let every = self.options.refresh;
        if every > 0.0 && self.waiting.is_none() && self.loading.is_none() && self.running.is_none() && self.mark.is_none() && self.message.is_none() && self.loaded.elapsed().as_secs_f32() > every {
            self.reload(Duration::ZERO);
        }
        new
    }

    // ── doing things ────────────────────────────────────────────────────────

    fn say(&mut self, text: impl Into<String>, good: bool) {
        self.said = Some((text.into(), good, Instant::now()));
    }

    fn start(&mut self, ops: Vec<Op>, done: String, undo: Option<Vec<u8>>) {
        if let Some(r) = &self.running {
            let what = format!("wait for this to end first: {}", r.what);
            return self.say(what, false);
        }
        let what = ops.first().map(shown_op).unwrap_or_default();
        let (tx, rx) = channel();
        let top = self.top_dir.clone();
        std::thread::spawn(move || {
            let mut told = Vec::new();
            for o in ops {
                let since = Instant::now();
                let out = gitrepo::run_tool(o.tool, &top, &o.args, o.input.as_deref(), false);
                let ok = out.ok;
                told.push(Told { command: shown_op(&o), out, ms: since.elapsed().as_millis() });
                if !ok {
                    break;
                }
            }
            let _ = tx.send(told);
            crate::wake::wake();
        });
        let soon = rx.recv_timeout(SOON).ok();
        self.running = Some(Running { what, done, since: Instant::now(), rx, undo });
        if let Some(told) = soon {
            self.finished(told);
        }
    }

    fn wait_for(&mut self, what: String, job: Job) {
        let (tx, rx) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let (top, s) = (self.top_dir.clone(), stop.clone());
        std::thread::spawn(move || {
            let after = job(&top, &s);
            let _ = tx.send(after);
            crate::wake::wake();
        });
        // (one at a time: what was waited for before is left)
        self.waiting = Some(Waiting { what, since: Instant::now(), rx, stop });
    }

    fn finished(&mut self, told: Vec<Told>) {
        let Some(r) = self.running.take() else { return };
        let bad = told.iter().find(|t| !t.out.ok).map(|t| (t.command.clone(), t.out.said()));
        // (`push` and `pull` say what they did: the last line)
        let last = told.last().map(|t| t.out.said()).unwrap_or_default();
        self.told.extend(told);
        let extra = self.told.len().saturating_sub(200);
        self.told.drain(..extra);
        match bad {
            None => {
                if r.undo.is_some() {
                    self.undo = r.undo;
                }
                let said = if r.done.is_empty() { last.lines().last().unwrap_or("done").trim().to_string() } else { r.done };
                self.say(said, true);
            }
            Some((command, err)) if gitrepo::wanted_a_terminal(&err) => {
                let args = self.told.last().map(|t| t.command.clone()).unwrap_or(command);
                self.confirm = Some((format!("{args} has to ask you something. Run it in the terminal?"), Step::Terminal(waits(&args))));
            }
            Some((_, err)) => {
                // the line that says why
                let why = err.lines().find(|l| ["error:", "fatal:", "CONFLICT", " ! ["].iter().any(|w| l.contains(w))).or_else(|| err.lines().find(|l| !l.trim().is_empty())).unwrap_or("it failed").trim().trim_start_matches("error: ").trim_start_matches("fatal: ").to_string();
                let more = if err.lines().count() > 1 { "  ($: all it said)" } else { "" };
                self.say(format!("{}{more}", visible(&why)), false);
            }
        }
        self.reload(SOON);
    }

    fn act(&mut self, step: Step) -> bool {
        match step {
            Step::Nothing => {}
            Step::Say(s) => self.say(s, true),
            Step::Fail(s) => self.say(s, false),
            Step::Git(ops, done) => self.start(ops, done, None),
            Step::Discard(ops, done, undo) => {
                let done = if undo.is_some() { format!("{done} · Z brings it back") } else { done };
                self.start(ops, done, undo);
            }
            Step::Confirm(q, then) => self.confirm = Some((q, *then)),
            Step::Ask(a) => self.ask = Some(a),
            Step::Menu(m) => self.menu = Some(m),
            Step::Write(m) => self.message = Some(m),
            Step::Page(p) => {
                let is_log = p.log.is_some();
                self.pages.push(p);
                self.places.push(Place::default());
                self.mark = None;
                if is_log {
                    self.fill_log();
                    match self.rows().iter().position(|r| matches!(r.kind, Kind::Commit(_))) {
                        Some(i) => self.place_mut().cur = i,
                        None => {
                            self.back();
                            self.say("there are no commits", false);
                        }
                    }
                }
            }
            Step::Search(t) => self.search(&t),
            Step::Diff(title, args) => {
                let step = self.show_diff(&title, &args);
                return self.act(step);
            }
            Step::Ignore(p) => {
                let path = self.top_dir.join(".gitignore");
                let mut text = std::fs::read_to_string(&path).unwrap_or_default();
                if !text.is_empty() && !text.ends_with('\n') {
                    text.push('\n');
                }
                match std::fs::write(&path, format!("{text}{p}\n")) {
                    Ok(()) => self.say(format!("{p} is in .gitignore"), true),
                    Err(e) => self.say(format!(".gitignore: {e}"), false),
                }
                self.reload(SOON);
            }
            Step::Refresh => {
                self.diffs.clear();
                self.reload(SOON);
            }
            Step::Wait(what, job) => self.wait_for(what, job),
            Step::Both(a, b) => return self.act(*a) && self.act(*b),
            Step::Fill(text) => match self.message.as_mut() {
                Some(m) => {
                    m.text = text.chars().collect();
                    m.cursor = m.text.iter().position(|c| *c == '\n').unwrap_or(m.text.len());
                }
                // (the box was closed meanwhile: it is there for the next)
                None => self.draft = text.chars().collect(),
            },
            Step::Notes(area, notes) => self.take_notes(area, notes),
            // (they need the terminal: `run` does them)
            Step::Terminal(_) | Step::Interactive(_) => {}
            Step::Quit => return false,
        }
        true
    }

    // ── what is chosen ──────────────────────────────────────────────────────

    fn file_at(&self, i: usize) -> Option<&(Area, File)> {
        self.repo.files.get(i)
    }

    /// The rows from the mark to the cursor, or the one of the cursor.
    fn chosen(&self) -> &[Row] {
        let cur = self.place().cur;
        let from = self.mark.unwrap_or(cur);
        self.rows().get(from.min(cur)..=from.max(cur)).unwrap_or(&[])
    }

    /// The files chosen: (their area, them), if they are all of one area.
    fn chosen_files(&self) -> Option<(Area, Vec<File>)> {
        let mut found: Option<(Area, Vec<File>)> = None;
        for r in self.chosen() {
            let several: Vec<&(Area, File)> = match r.kind {
                Kind::File(_, i) | Kind::Hunk(_, i, _) | Kind::Line(_, i, _, _) => self.file_at(i).into_iter().collect(),
                Kind::Section(s) => {
                    let area = area_of(s)?;
                    self.repo.files.iter().filter(|f| f.0 == area).collect()
                }
                _ => continue,
            };
            for (area, f) in several {
                let (a, files) = found.get_or_insert((*area, Vec::new()));
                if a != area {
                    return None;
                }
                if !files.contains(f) {
                    files.push(f.clone());
                }
            }
        }
        found
    }

    /// The piece the cursor is in, and the lines of it that are chosen.
    fn chosen_hunk(&self) -> Option<(Area, &File, usize, Option<std::ops::RangeInclusive<usize>>)> {
        let rows = self.chosen();
        let of = |r: &Row| match r.kind {
            Kind::Hunk(a, i, h) => Some((a, i, h, None)),
            Kind::Line(a, i, h, l) => Some((a, i, h, Some(l))),
            _ => None,
        };
        let (first, last) = (of(rows.first()?)?, of(rows.last()?)?);
        if (first.0, first.1, first.2) != (last.0, last.1, last.2) {
            return None;
        }
        let only = match (self.mark, first.3, last.3) {
            (Some(_), a, Some(b)) => Some(a.unwrap_or(0)..=b),
            _ => None,
        };
        Some((first.0, &self.file_at(first.1)?.1, first.2, only))
    }

    fn hunk_patch(&self, backwards: bool) -> Option<(Area, Vec<u8>)> {
        let (area, f, h, only) = self.chosen_hunk()?;
        let d = self.diffs.get(&(area, f.path.clone()))?;
        Some((area, gitrepo::patch(d, h, only, backwards)?))
    }

    fn commit_here(&self) -> Option<String> {
        match &self.here()?.kind {
            Kind::Commit(h) => Some(h.clone()),
            Kind::Blame(i) => self.blamed().and_then(|f| f.lines.get(*i)).filter(|l| !l.is_new()).map(|l| l.hash.clone()),
            _ => None,
        }
    }

    fn stage(&self) -> Step {
        match self.chosen_hunk() {
            Some((Area::Staged, ..)) => return Step::Fail("it is staged already (u: unstage)".into()),
            Some((Area::Unstaged, ..)) => {
                return match self.hunk_patch(false) {
                    Some((_, p)) => Step::Git(vec![Op { tool: None, args: words(&["apply", "--cached", "--whitespace=nowarn", "-"]), input: Some(p) }], if self.mark.is_some() { "lines staged" } else { "piece staged" }.into()),
                    None => Step::Fail("no line of those has changed".into()),
                }
            }
            _ => {}
        }
        match self.chosen_files() {
            Some((Area::Staged, _)) => Step::Fail("it is staged already (u: unstage)".into()),
            Some((area, files)) => {
                let git = Step::Git(vec![with_files(&["add", "-A"], &files)], format!("staged {}", counted(&files)));
                // (staging says that a conflict is resolved: not if its marks are still there)
                let left = files.iter().filter(|f| area == Area::Conflict && std::fs::read(self.top_dir.join(&f.path)).is_ok_and(|t| t.starts_with(b"<<<<<<< ") || t.windows(9).any(|w| w == b"\n<<<<<<< "))).count();
                if left > 0 { Step::Confirm(format!("There are still conflict marks in {}. Take it as resolved?", counted(&files)), Box::new(git)) } else { git }
            }
            None => Step::Fail("nothing to stage here".into()),
        }
    }

    fn unstage(&self) -> Step {
        if let Some((Area::Staged, ..)) = self.chosen_hunk() {
            return match self.hunk_patch(true) {
                Some((_, p)) => Step::Git(vec![Op { tool: None, args: words(&["apply", "--cached", "--reverse", "--whitespace=nowarn", "-"]), input: Some(p) }], if self.mark.is_some() { "lines unstaged" } else { "piece unstaged" }.into()),
                None => Step::Fail("no line of those has changed".into()),
            };
        }
        match self.chosen_files() {
            Some((Area::Staged, files)) => Step::Git(vec![with_files(&["reset", "-q"], &files)], format!("unstaged {}", counted(&files))),
            _ => Step::Fail("nothing staged here".into()),
        }
    }

    /// The difference of these files as a patch that `git apply` takes back.
    fn saved(&self, args: &[&str], files: &[File]) -> Option<Vec<u8>> {
        let mut all = words(args);
        all.push("--".into());
        all.extend(files.iter().flat_map(|f| f.from.iter().cloned().chain([f.path.clone()])));
        let o = gitrepo::run(&self.top_dir, &all, None, true);
        (o.ok && !o.out.is_empty()).then_some(o.out)
    }

    fn discard(&self) -> Step {
        let asked = |question: String, step: Step| if self.options.confirm { Step::Confirm(question, Box::new(step)) } else { step };
        let part = self.chosen_hunk().filter(|h| matches!(h.0, Area::Unstaged | Area::Staged)).map(|h| (h.0, h.1.path.clone()));
        if let Some((area, path)) = part {
            let Some((_, p)) = self.hunk_patch(true) else { return Step::Fail("no line of those has changed".into()) };
            let mut args = words(&["apply", "--reverse", "--whitespace=nowarn"]);
            if area == Area::Staged {
                args.push("--index".into());
            }
            args.push("-".into());
            let what = if self.mark.is_some() { "these lines" } else { "this piece" };
            return asked(format!("Discard {what} of {}?", visible(&path)), Step::Discard(vec![Op { tool: None, args, input: Some(p.clone()) }], "discarded".into(), Some(p)));
        }
        if let Some(Kind::Stash(i)) = self.here().map(|r| r.kind.clone()) {
            let Some(s) = self.repo.stashes.get(i) else { return Step::Nothing };
            // (always asked: it is the only copy)
            return Step::Confirm(format!("Drop {} ({})?", s.name, visible(&s.about)), Box::new(Step::Git(vec![op(&["stash", "drop", &s.name])], format!("{} dropped", s.name))));
        }
        let Some((area, files)) = self.chosen_files() else { return Step::Fail("nothing to discard here".into()) };
        let name = counted(&files);
        match area {
            Area::Untracked => Step::Confirm(format!("Delete {name}? It is in no commit: it cannot be brought back"), Box::new(Step::Git(vec![with_files(&["clean", "-fdq"], &files)], format!("deleted {name}")))),
            Area::Unstaged => asked(format!("Discard the changes of {name}?"), Step::Discard(vec![with_files(&["checkout", "-q"], &files)], format!("discarded {name}"), self.saved(&["diff", "--binary", "--no-ext-diff", "--src-prefix=a/", "--dst-prefix=b/"], &files))),
            Area::Staged => {
                let undo = self.saved(&["diff", "HEAD", "--binary", "--no-ext-diff", "--no-renames", "--src-prefix=a/", "--dst-prefix=b/"], &files);
                // what is in the last commit goes back to it, and what is new goes
                let (new, old): (Vec<File>, Vec<File>) = files.iter().cloned().partition(|f| matches!(f.state.as_str(), "A" | "R" | "C"));
                let mut ops = Vec::new();
                if !new.is_empty() {
                    let own: Vec<File> = new.iter().map(|f| File { from: None, ..f.clone() }).collect();
                    ops.push(with_files(&["rm", "-rfq"], &own));
                }
                let back: Vec<File> = old.into_iter().chain(new.iter().filter(|f| f.state == "R").filter_map(|f| Some(File { path: f.from.clone()?, from: None, state: "M".into() }))).collect();
                if !back.is_empty() {
                    ops.push(with_files(&["checkout", "-q", "HEAD"], &back));
                }
                asked(format!("Discard {name}, also what is staged?"), Step::Discard(ops, format!("discarded {name}"), undo))
            }
            Area::Conflict => Step::Fail("o takes ours or theirs · e edits it · s marks it as resolved".into()),
        }
    }

    /// Bring back what the last discard threw away.
    fn bring_back(&mut self) -> Step {
        match self.undo.take() {
            Some(p) => Step::Git(vec![Op { tool: None, args: words(&["apply", "--whitespace=nowarn", "-"]), input: Some(p) }], "it is back, not staged".into()),
            None => Step::Fail("nothing was discarded here (a file deleted by x cannot come back)".into()),
        }
    }

    /// The commit, whole.
    fn show_commit(&self, hash: &str) -> Step {
        let head = gitrepo::run(&self.top_dir, &words(&["show", "-s", "--format=%H%n%an <%ae>%n%ad%n%D%n%B", "--date=format:%Y-%m-%d %H:%M", hash, "--"]), None, true);
        if !head.ok {
            return Step::Fail(visible(head.said().lines().next().unwrap_or("")));
        }
        let patch = gitrepo::run(&self.top_dir, &words(&["show", "--first-parent", "-m", "--format=", "--no-ext-diff", "--src-prefix=a/", "--dst-prefix=b/", "-M", hash, "--"]), None, true);
        let th = crate::theme::colors();
        let text = head.text();
        let mut lines = text.lines();
        let full = lines.next().unwrap_or("").to_string();
        let faint = Style::default().dim();
        let mut rows = vec![plain_row(Line::from(Span::styled(format!(" {full}"), Style::default().fg(th.warn))))];
        for about in lines.by_ref().take(3).filter(|l| !l.is_empty()) {
            rows.push(plain_row(Line::from(Span::styled(format!(" {}", visible(about)), faint))));
        }
        rows.push(plain_row(Line::default()));
        let mut first = true;
        for l in text.trim_end().lines().skip(4) {
            rows.push(plain_row(Line::from(Span::styled(format!("   {}", visible(l)), if first { Style::default().bold() } else { Style::default() }))));
            first = false;
        }
        rows.extend(patch_rows(&gitrepo::parse_diffs(&patch.out), self.options.words));
        Step::Page(Page { title: format!("commit {hash}"), log: None, rows, about: full, of: Of::Nothing })
    }

    /// Differences asked with these arguments, to read them.
    fn show_diff(&self, title: &str, args: &[String]) -> Step {
        // (`diff A..B`, `stash show -p stash@{0}`: the options go after the command)
        let n = if args.first().is_some_and(|a| a == "stash") { 2 } else { 1 };
        let mut all = args[..n.min(args.len())].to_vec();
        all.extend(words(&["--no-ext-diff", "--src-prefix=a/", "--dst-prefix=b/", "-M"]));
        all.extend_from_slice(&args[n.min(args.len())..]);
        let o = gitrepo::run(&self.top_dir, &all, None, true);
        if !o.ok {
            return Step::Fail(visible(o.said().lines().next().unwrap_or("it failed")));
        }
        let rows = patch_rows(&gitrepo::parse_diffs(&o.out), self.options.words);
        if rows.is_empty() {
            return Step::Say("there are no differences".into());
        }
        Step::Page(Page { title: title.into(), log: None, rows, about: String::new(), of: Of::Nothing })
    }

    /// Read the list of commits again.
    fn fill_log(&mut self) {
        let Some((args, most)) = self.pages.last().and_then(|p| p.log.clone()) else { return };
        let list = gitrepo::log(&self.top_dir, &args, most, !args.iter().any(|a| a == "-g"));
        let mut rows = Vec::new();
        for c in &list {
            self.commit_rows(c, "log", &mut rows);
        }
        let last = rows.len().saturating_sub(1);
        if let Some(p) = self.pages.last_mut() {
            p.rows = rows;
        }
        let place = self.place_mut();
        place.cur = place.cur.min(last);
    }

    /// Everything git was told and what it said.
    fn show_told(&self) -> Step {
        let th = crate::theme::colors();
        let mut rows = Vec::new();
        for t in self.told.iter().rev() {
            let (mark, color) = if t.out.ok { ("✓", th.success) } else { ("✗", th.error) };
            let line = Line::from(vec![Span::styled(format!(" {mark} "), Style::default().fg(color)), Span::styled(visible(&t.command), Style::default().bold())]);
            rows.push(Row { line, right: format!("{} ms", t.ms), head: true, ..plain_row(Line::default()) });
            rows.extend(t.out.said().lines().take(500).map(|l| plain_row(Line::from(Span::styled(format!("     {}", visible(l)), Style::default().dim())))));
        }
        if rows.is_empty() {
            return Step::Say("git has not been told to do anything yet".into());
        }
        Step::Page(Page { title: "what git was told, the newest first".into(), log: None, rows, about: String::new(), of: Of::Nothing })
    }

    fn back(&mut self) {
        self.pages.pop();
        if self.places.len() > 1 {
            self.places.pop();
        }
        self.mark = None;
    }

    /// Unfold or fold what the cursor is on. `want`: only that way.
    fn fold(&mut self, want: Option<bool>) {
        let Some(row) = self.here().cloned() else { return };
        let cur = self.place().cur;
        // from inside of something, that something
        let at = (0..=cur).rev().find(|&i| !self.rows()[i].id.is_empty() && !matches!(self.rows()[i].kind, Kind::Line(..)));
        let Some(at) = at.filter(|_| row.kind != Kind::Plain) else { return };
        let target = self.rows()[at].clone();
        let (set, starts_open) = match target.kind {
            Kind::Section(_) | Kind::Hunk(..) => (&mut self.closed, true),
            Kind::File(..) | Kind::Commit(_) => (&mut self.open, false),
            _ => return,
        };
        let is_open = set.contains(&target.id) != starts_open;
        if want == Some(is_open) {
            // (closed already: to what it is in)
            if want == Some(false) {
                let outer = (0..at).rev().find(|&i| match target.kind {
                    Kind::Hunk(..) => matches!(self.rows()[i].kind, Kind::File(..)),
                    _ => matches!(self.rows()[i].kind, Kind::Section(_)),
                });
                self.place_mut().cur = outer.unwrap_or(cur);
            }
            return;
        }
        if !set.remove(&target.id) {
            set.insert(target.id.clone());
        }
        self.mark = None;
        self.place_mut().cur = at;
        if self.pages.is_empty() {
            self.build();
        } else {
            self.fill_log();
        }
    }

    fn search(&mut self, text: &str) {
        if !text.is_empty() {
            self.searched = text.to_lowercase();
        }
        let n = self.rows().len();
        let cur = self.place().cur;
        let found = (1..=n).map(|i| (cur + i) % n.max(1)).find(|&i| !self.searched.is_empty() && self.rows()[i].line.to_string().to_lowercase().contains(&self.searched));
        match found {
            Some(i) => self.place_mut().cur = i,
            None => self.say(format!("{}: not here", self.searched), false),
        }
    }

    /// What the message of a commit is written over.
    fn changes(&self, amend: bool) -> Vec<Line<'static>> {
        let args = if amend { words(&["diff", "--cached", "--no-ext-diff", "--src-prefix=a/", "--dst-prefix=b/", "-M", "HEAD~1"]) } else { words(&["diff", "--cached", "--no-ext-diff", "--src-prefix=a/", "--dst-prefix=b/", "-M"]) };
        patch_rows(&gitrepo::parse_diffs(&gitrepo::run(&self.top_dir, &args, None, true).out), self.options.words).into_iter().skip(1).take(5000).map(|r| r.line).collect()
    }

    // ── keys ────────────────────────────────────────────────────────────────

    fn move_to(&mut self, to: usize) {
        let last = self.rows().len().saturating_sub(1);
        self.place_mut().cur = to.min(last);
    }

    /// A key. What it asks for that has to be done outside (a command for the terminal, leaving).
    fn key(&mut self, code: KeyCode, mods: KeyModifiers) -> Step {
        let (ctrl, alt) = (mods.contains(KeyModifiers::CONTROL), mods.contains(KeyModifiers::ALT));
        let leaves = code == KeyCode::Esc || ctrl && matches!(code, KeyCode::Char('c' | 'g'));
        if leaves && self.waiting.take().is_some() {
            return Step::Say("stopped".into());
        }
        if let Some((_, step)) = self.confirm.take() {
            return match code {
                KeyCode::Char('y' | 'Y') | KeyCode::Enter => step,
                _ => Step::Say("left as it was".into()),
            };
        }
        if self.message.is_some() {
            if leaves && self.message.as_ref().is_some_and(|m| m.makes.is_some()) {
                self.message = None;
                return Step::Say("left".into());
            }
            if leaves {
                self.draft = self.message.take().map(|m| m.text).unwrap_or_default();
                return Step::Say(if self.draft.is_empty() { "not committed".into() } else { "not committed: the message is kept for the next".into() });
            }
            if ctrl && code == KeyCode::Char('r') {
                return self.write_message();
            }
            let Some(m) = self.message.as_mut() else { return Step::Nothing };
            let finishes = ctrl && matches!(code, KeyCode::Char('s' | 'd') | KeyCode::Enter) || alt && code == KeyCode::Enter;
            if !finishes {
                m.key(code, ctrl, alt);
                return Step::Nothing;
            }
            let text: String = m.text.iter().collect();
            if text.trim().is_empty() {
                return Step::Fail("the message is empty (esc: leave it)".into());
            }
            let Some(m) = self.message.take() else { return Step::Nothing };
            self.draft.clear();
            // (what was being written for it comes late)
            self.waiting = None;
            if let Some(makes) = m.makes {
                return Step::Git(makes(text.trim()), m.done);
            }
            let mut ops = vec![Op { tool: None, args: m.args, input: Some(format!("{}{}", m.about.unwrap_or_default(), text.trim_end()).into_bytes()) }];
            ops.extend(m.then);
            return Step::Git(ops, m.done);
        }
        if let Some(a) = self.ask.as_mut() {
            let n = a.shown().len();
            match code {
                _ if leaves => self.ask = None,
                KeyCode::Up => a.selected = a.selected.saturating_sub(1),
                KeyCode::Down => a.selected = (a.selected + 1).min(n.saturating_sub(1)),
                KeyCode::Char('u') if ctrl => (a.text, a.selected) = (String::new(), 0),
                KeyCode::Tab => {
                    if let Some(t) = a.shown().get(a.selected).map(|t| t.to_string()) {
                        (a.text, a.selected) = (t, 0);
                    }
                }
                KeyCode::Backspace => {
                    a.text.pop();
                    a.selected = 0;
                }
                KeyCode::Char(c) if !ctrl && !alt => {
                    a.text.push(c);
                    a.selected = 0;
                }
                KeyCode::Enter => {
                    let answer = a.answer();
                    let a = self.ask.take();
                    return match (answer, a) {
                        (Some(t), Some(a)) => (a.then)(&t),
                        // (searching for nothing: again what was searched)
                        (None, Some(a)) if a.title == SEARCH => (a.then)(""),
                        _ => Step::Say("nothing chosen".into()),
                    };
                }
                _ => {}
            }
            return Step::Nothing;
        }
        if let Some(m) = self.menu.as_mut() {
            if leaves || code == KeyCode::Char('q') && !m.items.iter().any(|i| i.key == 'q') {
                self.menu = None;
                return Step::Nothing;
            }
            let KeyCode::Char(c) = code else { return Step::Nothing };
            if std::mem::take(&mut m.dash) {
                if let Some(f) = m.flags.iter_mut().find(|f| f.key == c) {
                    f.on = !f.on;
                }
                return Step::Nothing;
            }
            if c == '-' && !m.flags.is_empty() {
                m.dash = true;
                return Step::Nothing;
            }
            let flags: Vec<String> = m.flags.iter().filter(|f| f.on).map(|f| f.flag.to_string()).collect();
            let step = m.items.iter().find(|i| i.key == c).map(|i| (i.step)(&flags));
            // (a key that is nothing here leaves the menu where it is)
            if step.is_some() {
                self.menu = None;
            }
            return step.unwrap_or(Step::Nothing);
        }
        if let Some(top) = self.help {
            // (the keys that move go through it if it does not fit)
            let page = self.help_rows.0.max(1);
            let to = match code {
                KeyCode::Down | KeyCode::Char('n') => top + 1,
                KeyCode::Up | KeyCode::Char('p') => top.saturating_sub(1),
                KeyCode::PageDown | KeyCode::Char(' ') => top + page,
                KeyCode::PageUp => top.saturating_sub(page),
                _ => usize::MAX,
            };
            let most = self.help_rows.1.saturating_sub(page);
            self.help = (most > 0 && to != usize::MAX).then(|| to.min(most));
            return Step::Nothing;
        }
        let (cur, page) = (self.place().cur, self.page);
        match code {
            KeyCode::Char('c' | 'g') if ctrl => return if self.mark.take().is_some() { Step::Nothing } else { Step::Quit },
            KeyCode::Char('d') if ctrl => self.move_to(cur + page / 2),
            KeyCode::Char('u') if ctrl => self.move_to(cur.saturating_sub(page / 2)),
            KeyCode::Char('l') if ctrl => return Step::Refresh,
            _ if ctrl || alt => {}
            KeyCode::Esc if self.mark.take().is_some() => {}
            KeyCode::Esc | KeyCode::Char('q') => {
                if self.pages.is_empty() {
                    return Step::Quit;
                }
                self.back();
            }
            KeyCode::Up | KeyCode::Char('k') => self.move_to(cur.saturating_sub(1)),
            KeyCode::Down | KeyCode::Char('j') => {
                self.move_to(cur + 1);
                // at the end of a list of commits: more of them
                let end = cur + 2 >= self.rows().len();
                if let Some((_, most)) = self.pages.last_mut().and_then(|p| p.log.as_mut()).filter(|l| end && l.1 < 20_000) {
                    if cur + 2 >= *most {
                        *most *= 2;
                        self.fill_log();
                    }
                }
            }
            KeyCode::PageUp => self.move_to(cur.saturating_sub(page)),
            KeyCode::PageDown | KeyCode::Char(' ') => self.move_to(cur + page),
            KeyCode::Home => self.move_to(0),
            KeyCode::End | KeyCode::Char('G') => self.move_to(usize::MAX),
            KeyCode::Char('n') => {
                let to = (cur + 1..self.rows().len()).find(|&i| self.rows()[i].head);
                self.move_to(to.unwrap_or(cur));
            }
            KeyCode::Char('p') => {
                let to = (0..cur).rev().find(|&i| self.rows()[i].head);
                self.move_to(to.unwrap_or(cur));
            }
            KeyCode::Tab => self.fold(None),
            KeyCode::Right => self.fold(Some(true)),
            KeyCode::Left => self.fold(Some(false)),
            KeyCode::BackTab if self.pages.is_empty() => {
                let names: Vec<String> = self.rows.iter().filter(|r| matches!(r.kind, Kind::Section(_))).map(|r| r.id.clone()).collect();
                if names.iter().all(|n| self.closed.contains(n)) {
                    self.closed.retain(|c| !names.contains(c));
                } else {
                    self.closed.extend(names);
                }
                self.rebuild();
            }
            KeyCode::Char('v') => self.mark = if self.mark.is_some() { None } else { Some(cur) },
            KeyCode::Char('g') => {
                self.say("read again", true);
                return Step::Refresh;
            }
            KeyCode::Char('?') | KeyCode::F(1) => self.help = Some(0),
            KeyCode::Char('/') => {
                return Step::Ask(Ask { title: SEARCH.into(), text: String::new(), choices: Vec::new(), free: true, selected: 0, then: Box::new(|t| Step::Search(t.to_string())) });
            }
            KeyCode::Char('y') => {
                let text = match self.here().map(|r| r.kind.clone()) {
                    Some(Kind::Commit(h)) => Some(h),
                    Some(Kind::File(_, i) | Kind::Hunk(_, i, _)) => self.file_at(i).map(|f| f.1.path.clone()),
                    Some(Kind::Line(..)) => {
                        let lines: Vec<String> = self.chosen().iter().filter_map(|r| self.raw_line(&r.kind)).collect();
                        Some(lines.join("\n"))
                    }
                    Some(Kind::Stash(i)) => self.repo.stashes.get(i).map(|s| s.name.clone()),
                    _ => self.pages.last().map(|p| p.about.clone()).or(self.repo.branch.clone()),
                };
                if let Some(t) = text.filter(|t| !t.is_empty()) {
                    let short: String = t.lines().next().unwrap_or("").chars().take(50).collect();
                    self.copied = Some(t);
                    return Step::Say(format!("copied {short}"));
                }
            }
            KeyCode::Char('$') => return self.show_told(),
            KeyCode::Char('Z') => return self.bring_back(),
            KeyCode::Char('s') if self.pages.is_empty() => return self.stage(),
            KeyCode::Char('u') if self.pages.is_empty() => return self.unstage(),
            KeyCode::Char('x') | KeyCode::Delete if self.pages.is_empty() => return if self.on_notes() { self.drop_notes() } else { self.discard() },
            KeyCode::Char('x' | 'X') if matches!(self.pages.last().map(|p| &p.of), Some(Of::Touched(_))) => return self.take_back(code == KeyCode::Char('X')),
            KeyCode::Char(',') => return self.blame_before(),
            KeyCode::Char('S') => {
                return if self.repo.files.iter().any(|f| f.0 == Area::Conflict) {
                    Step::Fail("there are conflicts: resolve them one by one (s)".into())
                } else if self.repo.files.iter().any(|f| f.0 == Area::Untracked) {
                    Step::Confirm("Stage everything, also what is untracked? (n: s on a section stages only that)".into(), Box::new(Step::Git(vec![op(&["add", "-A"])], "all staged".into())))
                } else {
                    Step::Git(vec![op(&["add", "-A"])], "all staged".into())
                }
            }
            KeyCode::Char('U') => return Step::Git(vec![op(&["reset", "-q"])], "all unstaged".into()),
            KeyCode::Char('e') => return self.edit(),
            KeyCode::Enter => match self.here().map(|r| r.kind.clone()) {
                Some(Kind::Commit(h)) => return self.show_commit(&h),
                Some(Kind::Stash(i)) => {
                    let name = self.repo.stashes.get(i).map(|s| s.name.clone()).unwrap_or_default();
                    return self.show_diff(&name, &words(&["stash", "show", "-p", &name]));
                }
                Some(Kind::Section(_)) => self.fold(None),
                Some(Kind::Note(i)) => self.go_to_note(i),
                Some(Kind::Pull(n)) => return self.see_pull(n),
                Some(Kind::Issue(n)) => return self.see_issue(n),
                Some(Kind::Blame(_)) => return self.commit_here().map_or(Step::Fail("it is not committed yet".into()), |h| self.show_commit(&h)),
                Some(Kind::Touched(..)) => return self.edit(),
                Some(Kind::File(..) | Kind::Hunk(..) | Kind::Line(..)) => return self.edit(),
                _ => {}
            },
            KeyCode::Char(c) => return self.command(c),
            _ => {}
        }
        Step::Nothing
    }

    fn raw_line(&self, k: &Kind) -> Option<String> {
        let Kind::Line(a, i, h, l) = *k else { return None };
        let d = self.diffs.get(&(a, self.file_at(i)?.1.path.clone()))?;
        Some(String::from_utf8_lossy(d.hunks.get(h)?.lines.get(l)?.get(1..)?).into_owned())
    }

    /// Open the file in the editor, at the line of the cursor.
    fn edit(&self) -> Step {
        let Some(row) = self.here() else { return Step::Nothing };
        let (i, line) = match row.kind {
            Kind::File(_, i) => (i, None),
            Kind::Hunk(_, i, h) => (i, Some((h, 0))),
            Kind::Line(_, i, h, l) => (i, Some((h, l))),
            Kind::Note(i) => return self.edit_note(i),
            Kind::Touched(..) | Kind::Blame(_) => return self.edit_on_page(),
            _ => return Step::Nothing,
        };
        let Some((area, f)) = self.file_at(i) else { return Step::Nothing };
        let path = self.top_dir.join(&f.path);
        if !path.is_file() {
            return Step::Fail(format!("{} is not there to open", visible(&f.path)));
        }
        let hunk = |h: usize| self.diffs.get(&(*area, f.path.clone())).and_then(|d| d.hunks.get(h));
        let line = line.and_then(|(h, l)| {
            let hunk = hunk(h)?;
            // (on the title of a piece: where it begins to change)
            let l = if matches!(row.kind, Kind::Hunk(..)) { hunk.lines.iter().position(|l| l.first() != Some(&b' ')).unwrap_or(0) } else { l };
            Some(hunk.line_number(l) as u32)
        });
        Step::Terminal(crate::links::editor_command(&crate::editor::command(), &path, line, None))
    }

    /// The text of a paste.
    fn paste(&mut self, text: &str) {
        if let Some(m) = self.message.as_mut() {
            m.insert(text);
        } else if let Some(a) = self.ask.as_mut() {
            a.text.extend(text.chars().filter(|c| !c.is_control()));
        }
    }
}

const SEARCH: &str = "search";

fn area_of(section: &str) -> Option<Area> {
    Some(match section {
        "Conflicts" => Area::Conflict,
        "Untracked" => Area::Untracked,
        "Changes" => Area::Unstaged,
        "Staged" => Area::Staged,
        _ => return None,
    })
}

fn with_files(args: &[&str], files: &[File]) -> Op {
    let mut all = words(args);
    all.push("--".into());
    all.extend(files.iter().flat_map(|f| f.from.iter().cloned().chain([f.path.clone()])));
    Op { tool: None, args: all, input: None }
}

fn counted(files: &[File]) -> String {
    match files {
        [f] => visible(&f.path),
        _ => format!("{} files", files.len()),
    }
}

/// `git commit -m 'a b'`, as it would be written.
fn shown_command(args: &[String]) -> String {
    let quoted: Vec<String> = args.iter().map(|a| if !a.is_empty() && a.chars().all(|c| c.is_ascii_alphanumeric() || "-_./=:@{}~^+,".contains(c)) { a.clone() } else { crate::executor::shell_quote(a) }).collect();
    format!("git {}", quoted.join(" "))
}

fn shown_op(o: &Op) -> String {
    let line = shown_command(&o.args);
    match o.tool {
        Some(t) => format!("{t}{}", line.strip_prefix("git").unwrap_or(&line)),
        None => line,
    }
}

/// A command for the terminal that, if it fails, waits for what it said to be read.
fn waits(command: &str) -> String {
    format!("sh -c {}", crate::executor::shell_quote(&format!("{command} || {{ printf '\\n(Enter goes back)'; read _; }}")))
}

mod screen;

#[cfg(test)]
mod tests;

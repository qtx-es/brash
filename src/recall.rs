//! The history panel (`Ctrl+R`): what was run, where and how it ended, searched as you type.
//!
//! The history file keeps only the commands, so what is known about each run goes in a file of
//! its own beside it (`~/.brash_history.meta`), private like the history and as long.

use std::collections::{HashMap, HashSet};
use std::time::{SystemTime, UNIX_EPOCH};

/// One time a command was run.
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    /// when it ended, in seconds since 1970
    pub at: u64,
    pub code: i32,
    pub ms: u64,
    pub branch: String,
    pub cwd: String,
    pub command: String,
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

impl Run {
    /// The line of the file; `None` if it cannot be written in one.
    pub fn line(&self) -> Option<String> {
        let clean = |s: &str| !s.contains(['\t', '\n', '\r']);
        (clean(&self.cwd) && clean(&self.branch) && !self.command.contains('\r'))
            .then(|| format!("{}\t{}\t{}\t{}\t{}\t{}", self.at, self.code, self.ms, self.branch, self.cwd, crate::multiline::kept(&self.command)))
    }

    pub fn parse(line: &str) -> Option<Run> {
        // the command comes last: it may have tabs of its own
        let mut f = line.splitn(6, '\t');
        Some(Run {
            at: f.next()?.parse().ok()?,
            code: f.next()?.parse().ok()?,
            ms: f.next()?.parse().ok()?,
            branch: f.next()?.to_string(),
            cwd: f.next()?.to_string(),
            command: crate::multiline::restored(f.next()?),
        })
    }
}

/// The shortest a command usually takes for it to be worth saying.
const WORTH_SAYING: u64 = 5000;

/// How long `command` usually takes, in milliseconds: the middle of the last times it worked,
/// here if it did here. Not for what is quick, or ran only once.
pub fn usual(runs: &[Run], command: &str, cwd: &str) -> Option<u64> {
    middle(runs, command, cwd).filter(|&ms| ms >= WORTH_SAYING)
}

/// The same, however quick it is.
pub fn middle(runs: &[Run], command: &str, cwd: &str) -> Option<u64> {
    let worked = |anywhere: bool| -> Vec<u64> { runs.iter().rev().filter(|r| r.code == 0 && r.command == command && (anywhere || r.cwd == cwd)).take(7).map(|r| r.ms).collect() };
    let mut times = worked(false);
    if times.len() < 2 {
        times = worked(true);
    }
    times.sort_unstable();
    times.get(times.len() / 2).copied().filter(|_| times.len() >= 2)
}

/// Which runs the panel looks at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Scope {
    All,
    Repo,
    Dir,
}

impl Scope {
    pub fn name(self) -> &'static str {
        match self {
            Scope::All => "everywhere",
            Scope::Repo => "this repo",
            Scope::Dir => "this directory",
        }
    }
}

/// A command that matches what was typed.
#[derive(Debug)]
pub struct Match {
    pub command: String,
    /// its last run (in the scope), if it is known
    pub run: Option<Run>,
    /// what was written about it (`brash-note`)
    pub note: Option<String>,
    /// the characters of the command that matched
    pub hits: Vec<usize>,
}

fn same(a: char, b: char, exact: bool) -> bool {
    a == b || (!exact && a.to_lowercase().eq(b.to_lowercase()))
}

/// Where `term` is in `text`: as it is if it is there, else its characters in order, as close
/// together as they come. The flag says whether it was as it is. Lower case matches both cases;
/// a capital only itself.
fn find(text: &[char], term: &[char]) -> Option<(bool, Vec<usize>)> {
    let exact = term.iter().any(|c| c.is_uppercase());
    let n = term.len();
    if let Some(i) = (0..=text.len().checked_sub(n)?).find(|&i| (0..n).all(|k| same(text[i + k], term[k], exact))) {
        return Some((true, (i..i + n).collect()));
    }
    // forwards to find where the last one can be, then backwards from there to tighten
    let mut k = 0;
    let end = text.iter().position(|&c| {
        k += same(c, term[k], exact) as usize;
        k == n
    })?;
    let mut hits = Vec::with_capacity(n);
    for i in (0..=end).rev() {
        if same(text[i], term[n - 1 - hits.len()], exact) {
            hits.push(i);
            if hits.len() == n {
                break;
            }
        }
    }
    hits.reverse();
    Some((false, hits))
}

/// How well `command` matches the words of `query` (the lower the better), and where.
fn score(command: &str, query: &str) -> Option<((bool, usize), Vec<usize>)> {
    let text: Vec<char> = command.chars().collect();
    let (mut scattered, mut spread, mut all) = (false, 0, Vec::new());
    for term in query.split_whitespace() {
        let term: Vec<char> = term.chars().collect();
        let (whole, hits) = find(&text, &term)?;
        if !whole {
            scattered = true;
            spread += hits[hits.len() - 1] - hits[0] + 1 - hits.len();
        }
        all.extend(hits);
    }
    Some(((scattered, spread), all))
}

/// Is `dir` the directory `root` or inside it?
fn inside(dir: &str, root: &str) -> bool {
    std::path::Path::new(dir).starts_with(root)
}

#[derive(Debug)]
pub struct Panel {
    pub query: String,
    pub scope: Scope,
    /// the commands of the history, each once, the last used first
    commands: Vec<String>,
    /// the runs of each command, the last first
    runs: HashMap<String, Vec<Run>>,
    notes: HashMap<String, String>,
    cwd: String,
    repo: Option<String>,
    /// the best first
    pub matches: Vec<Match>,
    pub selected: usize,
    /// the line and the cursor before the panel was opened
    pub saved: (Vec<char>, usize),
}

impl Panel {
    /// `history` oldest first, as the file has it; `runs` too.
    pub fn new(history: &[String], runs: Vec<Run>, cwd: &str, repo: Option<String>, saved: (Vec<char>, usize)) -> Panel {
        let mut seen = HashSet::new();
        let commands = history.iter().rev().filter(|c| seen.insert(c.as_str())).cloned().collect();
        let mut by_command: HashMap<String, Vec<Run>> = HashMap::new();
        for run in runs.into_iter().rev() {
            by_command.entry(run.command.clone()).or_default().push(run);
        }
        let query = saved.0.iter().collect::<String>().trim().to_string();
        let mut panel = Panel { query, scope: Scope::All, commands, runs: by_command, notes: HashMap::new(), cwd: cwd.to_string(), repo, matches: Vec::new(), selected: 0, saved };
        panel.search();
        panel
    }

    /// With the notes of the commands, that are looked in too.
    pub fn with_notes(mut self, notes: HashMap<String, String>) -> Panel {
        self.notes = notes;
        self.search();
        self
    }

    pub fn search(&mut self) {
        let mut found: Vec<((bool, usize), Match)> = Vec::new();
        for command in &self.commands {
            let note = self.notes.get(command);
            // (words that the command does not have may be in its note)
            let found_in = score(command, &self.query).or_else(|| {
                let (rank, mut hits) = score(&format!("{command} {}", note?), &self.query)?;
                hits.retain(|h| *h < command.chars().count());
                Some((rank, hits))
            });
            let Some((rank, hits)) = found_in else { continue };
            let mut runs = self.runs.get(command).into_iter().flatten();
            let run = match (self.scope, &self.repo) {
                (Scope::All, _) => runs.next(),
                (Scope::Repo, Some(root)) => runs.find(|r| inside(&r.cwd, root)),
                _ => runs.find(|r| r.cwd == self.cwd),
            };
            // outside `All`, only what is known to have been run there
            if self.scope != Scope::All && run.is_none() {
                continue;
            }
            found.push((rank, Match { command: command.clone(), run: run.cloned(), note: note.cloned(), hits }));
        }
        // (stable: among equals, the last used first)
        found.sort_by_key(|(rank, _)| *rank);
        self.matches = found.into_iter().map(|(_, m)| m).collect();
        self.selected = 0;
    }

    /// Begin in this repository (inside one) if something that matches was run there; else everywhere.
    pub fn begin_local(&mut self) {
        if self.repo.is_none() {
            return;
        }
        self.scope = Scope::Repo;
        self.search();
        if self.matches.is_empty() {
            self.scope = Scope::All;
            self.search();
        }
    }

    /// Everywhere, this repository (inside one), this directory, and round again.
    pub fn next_scope(&mut self) {
        self.scope = match self.scope {
            Scope::All if self.repo.is_some() => Scope::Repo,
            Scope::All | Scope::Repo => Scope::Dir,
            Scope::Dir => Scope::All,
        };
        self.search();
    }

    /// Towards worse and older matches (`up`), or back.
    pub fn step(&mut self, up: bool) {
        self.selected = if up {
            (self.selected + 1).min(self.matches.len().saturating_sub(1))
        } else {
            self.selected.saturating_sub(1)
        };
    }

    pub fn chosen(&self) -> Option<&str> {
        self.matches.get(self.selected).map(|m| m.command.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn how_long_it_usually_takes() {
        let run = |ms, code, cwd: &str| Run { at: 0, code, ms, branch: String::new(), cwd: cwd.into(), command: "make".into() };
        let runs = [run(9000, 0, "/a"), run(11_000, 0, "/a"), run(30_000, 0, "/a"), run(1, 1, "/a"), run(600_000, 0, "/b")];
        assert_eq!(usual(&runs, "make", "/a"), Some(11_000));
        assert_eq!(usual(&runs, "make", "/b"), Some(30_000));
        assert_eq!(usual(&runs[..1], "make", "/a"), None);
        assert_eq!(usual(&runs, "ls", "/a"), None);
    }

    fn run(command: &str, cwd: &str, code: i32) -> Run {
        Run { at: 100, code, ms: 5, branch: "main".into(), cwd: cwd.into(), command: command.into() }
    }

    fn panel(query: &str) -> Panel {
        let history: Vec<String> = ["cargo build", "git status", "ls", "cargo test", "ls", "git stash"].map(String::from).to_vec();
        let runs = vec![run("cargo build", "/r/brash", 0), run("git status", "/r/other", 0), run("cargo test", "/r/brash/src", 1), run("ls", "/tmp", 0), run("ls", "/r/brash", 2)];
        Panel::new(&history, runs, "/r/brash", Some("/r/brash".into()), (query.chars().collect(), 0))
    }

    fn shown(p: &Panel) -> Vec<&str> {
        p.matches.iter().map(|m| m.command.as_str()).collect()
    }

    #[test]
    fn the_last_used_come_first_and_each_once() {
        assert_eq!(shown(&panel("")), ["git stash", "ls", "cargo test", "git status", "cargo build"]);
    }

    #[test]
    fn a_command_is_found_by_its_note_too() {
        let noted = |q: &str| panel(q).with_notes(HashMap::from([("ls".to_string(), "what fixed nginx".to_string())]));
        assert_eq!(shown(&noted("nginx")), ["ls"]);
        // a word of the command and another of the note
        let both = noted("ls fixed");
        assert_eq!((shown(&both), &both.matches[0].hits), (vec!["ls"], &vec![0, 1]));
        assert_eq!(both.matches[0].note.as_deref(), Some("what fixed nginx"));
        assert_eq!(noted("cargo build").matches[0].note, None);
    }

    #[test]
    fn whole_words_beat_scattered_letters() {
        assert_eq!(shown(&panel("st")), ["git stash", "cargo test", "git status"]);
        // letters in order are enough, and the closer together the better
        assert_eq!(shown(&panel("gst")), ["git stash", "git status", "cargo test"]);
        assert_eq!(shown(&panel("car bui")), ["cargo build"]);
        assert_eq!(shown(&panel("zz")), Vec::<&str>::new());
        assert_eq!(panel("test").matches[0].hits, [6, 7, 8, 9]);
        // a capital asks for a capital
        assert_eq!(shown(&panel("LS")), Vec::<&str>::new());
        // the tightest place is the one marked
        assert_eq!(find(&"a-b-ab".chars().collect::<Vec<_>>(), &['a', 'b']), Some((true, vec![4, 5])));
        assert_eq!(find(&"axxa-b".chars().collect::<Vec<_>>(), &['a', 'b']), Some((false, vec![3, 5])));
    }

    #[test]
    fn the_scope_narrows_to_the_repository_and_the_directory() {
        let mut p = panel("");
        p.next_scope();
        assert_eq!((p.scope, shown(&p)), (Scope::Repo, vec!["ls", "cargo test", "cargo build"]));
        p.next_scope();
        assert_eq!((p.scope, shown(&p)), (Scope::Dir, vec!["ls", "cargo build"]));
        // the run shown is the last one there
        assert_eq!(p.matches[0].run.as_ref().map(|r| r.code), Some(2));
        p.next_scope();
        assert_eq!(p.scope, Scope::All);
    }

    #[test]
    fn moving_stays_inside_the_list() {
        let mut p = panel("git");
        p.step(false);
        assert_eq!(p.chosen(), Some("git stash"));
        p.step(true);
        p.step(true);
        assert_eq!(p.chosen(), Some("git status"));
    }

    #[test]
    fn a_run_is_written_and_read_back() {
        let r = run("printf 'a\tb'", "/x y", 130);
        assert_eq!(Run::parse(&r.line().unwrap()), Some(r));
        // several lines are kept on one
        let r = run("a\nb", "/x", 0);
        assert!(!r.line().unwrap().contains('\n'));
        assert_eq!(Run::parse(&r.line().unwrap()), Some(r));
        assert_eq!(Run::parse("garbage"), None);
    }
}

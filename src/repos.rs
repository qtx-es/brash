//! All your repositories at a glance (`brash-repos`): which have something to commit, to push or to pull.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use crate::gitrepo::{run, words};

#[derive(Debug, Clone, PartialEq, Default)]
struct Repo {
    top: PathBuf,
    branch: String,
    upstream: bool,
    ahead: usize,
    behind: usize,
    staged: usize,
    changed: usize,
    new: usize,
    conflicts: usize,
    stashes: usize,
    at: u64,
    subject: String,
}

/// The repositories in the directories of the option, and up to three levels inside of them; without any, those of the
/// directories you work in and the ones beside them.
pub fn tops(option: &str, visited: &[String]) -> Vec<PathBuf> {
    let mut found = HashSet::new();
    fn walk(d: &Path, deep: usize, found: &mut HashSet<PathBuf>) {
        if d.join(".git").exists() {
            found.insert(d.to_path_buf());
            return;
        }
        if deep == 0 || found.len() > 500 {
            return;
        }
        for e in std::fs::read_dir(d).into_iter().flatten().flatten().take(2000) {
            let name = e.file_name();
            // (not through links, that may go round)
            if e.file_type().is_ok_and(|t| t.is_dir()) && !name.to_string_lossy().starts_with('.') && name != "node_modules" {
                walk(&e.path(), deep - 1, found);
            }
        }
    }
    let home = dirs::home_dir().unwrap_or_default();
    if option.trim() != "auto" {
        for d in option.split_whitespace() {
            let d = d.strip_prefix("~").map_or_else(|| PathBuf::from(d), |r| home.join(r.trim_start_matches('/')));
            walk(&d, 3, &mut found);
        }
    } else {
        let mut parents = HashSet::new();
        for v in visited {
            if let Some(top) = Path::new(v).ancestors().find(|d| d.join(".git").exists()) {
                // (the ones beside it: in the home directory and in /tmp there is everything)
                if let Some(p) = top.parent().filter(|p| *p != home && *p != Path::new("/") && !p.starts_with(std::env::temp_dir())) {
                    parents.insert(p.to_path_buf());
                }
                found.insert(top.to_path_buf());
            }
        }
        for p in parents {
            walk(&p, 1, &mut found);
        }
    }
    let mut all: Vec<PathBuf> = found.into_iter().collect();
    all.sort();
    all
}

fn read(top: &Path) -> Repo {
    let mut r = Repo { top: top.to_path_buf(), ..Repo::default() };
    let text = run(top, &words(&["status", "--porcelain=v2", "--branch", "--show-stash"]), None, true).text();
    for l in text.lines() {
        let mut f = l.split(' ');
        match (f.next(), f.next()) {
            (Some("#"), Some("branch.head")) => r.branch = f.next().unwrap_or("").to_string(),
            (Some("#"), Some("branch.upstream")) => r.upstream = true,
            (Some("#"), Some("branch.ab")) => {
                let mut n = || f.next().and_then(|n| n.get(1..)?.parse().ok()).unwrap_or(0);
                (r.ahead, r.behind) = (n(), n());
            }
            (Some("#"), Some("stash")) => r.stashes = f.next().and_then(|n| n.parse().ok()).unwrap_or(0),
            (Some("1" | "2"), Some(xy)) => {
                r.staged += usize::from(!xy.starts_with('.'));
                r.changed += usize::from(!xy.ends_with('.'));
            }
            (Some("u"), _) => r.conflicts += 1,
            (Some("?"), _) => r.new += 1,
            _ => {}
        }
    }
    let last = run(top, &words(&["log", "-1", "--format=%ct %s"]), None, true).text();
    if let Some((at, subject)) = last.trim().split_once(' ') {
        (r.at, r.subject) = (at.parse().unwrap_or(0), crate::ai::tidy(subject));
    }
    r
}

/// Do it to all of them, a few at a time, in order.
fn each<T: Send + Default + Clone>(all: &[PathBuf], work: impl Fn(&Path) -> T + Sync) -> Vec<T> {
    let (next, out) = (AtomicUsize::new(0), Mutex::new(vec![T::default(); all.len()]));
    std::thread::scope(|s| {
        for _ in 0..8.min(all.len()) {
            s.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(top) = all.get(i) else { break };
                let found = work(top);
                out.lock().unwrap_or_else(|e| e.into_inner())[i] = found;
            });
        }
    });
    out.into_inner().unwrap_or_else(|e| e.into_inner())
}

impl Repo {
    /// How much it needs to be looked at: first what may be lost.
    fn rank(&self) -> u8 {
        match self {
            r if r.conflicts > 0 => 0,
            r if r.staged + r.changed + r.new > 0 => 1,
            r if r.ahead > 0 || !r.upstream => 2,
            r if r.behind > 0 => 3,
            _ => 4,
        }
    }

    fn state(&self) -> String {
        let mut s = Vec::new();
        for (n, sign) in [(self.conflicts, "✗"), (self.staged, "+"), (self.changed, "~"), (self.new, "?"), (self.stashes, "≡")] {
            if n > 0 {
                s.push(format!("{sign}{n}"));
            }
        }
        if s.is_empty() { "✓".into() } else { s.join(" ") }
    }

    fn remote(&self) -> String {
        if !self.upstream {
            return "not pushed".into();
        }
        [(self.ahead, "↑"), (self.behind, "↓")].iter().filter(|(n, _)| *n > 0).map(|(n, s)| format!("{s}{n}")).collect::<Vec<_>>().join(" ")
    }
}

pub fn board(option: &str, visited: Vec<String>) -> crate::board::Board {
    use crate::board::{ago, cell, short_dir, Board, Do, Item, Outcome};
    use crossterm::event::KeyCode;
    let option = option.to_string();
    let find: Arc<dyn Fn() -> Vec<PathBuf> + Send + Sync> = Arc::new(move || tops(&option, &visited));
    let look = find.clone();
    let load = move || {
        let th = crate::theme::colors();
        let mut all = each(&look(), read);
        all.sort_by_key(|r| (r.rank(), std::cmp::Reverse(r.at)));
        all.into_iter()
            .map(|r| {
                let color = match r.rank() {
                    0 => th.error,
                    1 => th.warn,
                    _ => th.success,
                };
                Item {
                    id: r.top.to_string_lossy().into_owned(),
                    cells: vec![
                        (short_dir(&r.top.to_string_lossy()), crate::ai::bold(th.path)),
                        cell(r.branch.clone(), Some(th.branch)),
                        cell(r.state(), Some(color)),
                        cell(r.remote(), (r.ahead > 0 || r.behind > 0).then_some(th.accent)),
                        cell(r.subject.clone(), None),
                    ],
                    right: if r.at > 0 { ago(r.at) } else { String::new() },
                    more: Vec::new(),
                }
            })
            .collect()
    };
    Board {
        title: "repositories".into(),
        keys: vec![("⏎", "open it in brash-git"), ("c", "go there"), ("f", "fetch all"), ("p", "pull it")],
        empty: "no repository was found: repos = ~/code in [style] says where they are".into(),
        load: Arc::new(load),
        act: Box::new(move |k, i| {
            if k == KeyCode::Char('f') {
                let find = find.clone();
                return Do::Work(
                    "fetching all of them".into(),
                    Box::new(move || {
                        let all = find();
                        let done = each(&all, |top| {
                            let has = !run(top, &words(&["remote"]), None, true).text().trim().is_empty();
                            (has, !has || run(top, &words(&["fetch", "--quiet", "--all"]), None, false).ok)
                        });
                        let bad: Vec<String> = all.iter().zip(&done).filter(|(_, d)| !d.1).map(|(t, _)| t.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()).collect();
                        if bad.is_empty() { Ok(format!("fetched {}", done.iter().filter(|d| d.0).count())) } else { Err(format!("could not fetch {}", bad.join(", "))) }
                    }),
                );
            }
            if i.id.is_empty() {
                return Do::Nothing;
            }
            let top = PathBuf::from(&i.id);
            match k {
                KeyCode::Enter => Do::Leave(Outcome::Git(top)),
                KeyCode::Char('c') => Do::Leave(Outcome::Run(format!("cd {}", crate::executor::shell_quote(&i.id)))),
                // (only if nothing has to be merged)
                KeyCode::Char('p') => Do::Work(
                    format!("pulling {}", short_dir(&i.id)),
                    Box::new(move || {
                        let o = run(&top, &words(&["pull", "--ff-only", "--quiet"]), None, false);
                        if o.ok { Ok("it is up to date".into()) } else { Err(o.err.lines().map(|l| l.trim_start_matches("fatal: ").trim_start_matches("error: ")).find(|l| !l.trim().is_empty() && !l.starts_with("hint:")).unwrap_or("it could not be pulled").to_string()) }
                    }),
                ),
                _ => Do::Nothing,
            }
        }),
        every: std::time::Duration::from_secs(30),
        deep: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gitrepo::tests::{git, repo};

    #[test]
    fn they_are_found_and_the_ones_to_look_at_are_first() {
        let r = repo("repos");
        std::fs::write(r.join("a"), "x\n").unwrap();
        git(&r, &["add", "-A"]);
        git(&r, &["commit", "-qm", "the first"]);
        let clean = read(&r);
        assert_eq!((clean.state().as_str(), clean.remote().as_str(), clean.subject.as_str(), clean.rank()), ("✓", "not pushed", "the first", 2));
        std::fs::write(r.join("a"), "y\n").unwrap();
        std::fs::write(r.join("b"), "y\n").unwrap();
        std::fs::write(r.join("c"), "y\n").unwrap();
        git(&r, &["add", "b"]);
        let r2 = read(&r);
        assert_eq!((r2.state().as_str(), r2.rank()), ("+1 ~1 ?1", 1));
        // by the option, and by where one was
        let up = r.parent().unwrap().to_string_lossy().into_owned();
        assert!(tops(&r.to_string_lossy(), &[]).contains(&r));
        assert_eq!(tops("auto", &[r.to_string_lossy().into_owned(), "/nowhere".into()]), std::slice::from_ref(&r));
        assert!(tops("auto", &[up]).is_empty());
        assert_eq!(each(&vec![r.clone(); 20], |t| t.exists()), vec![true; 20]);
        let _ = std::fs::remove_dir_all(&r);
    }
}

//! The same task given to several agents, each in a copy of the repository of its own (a worktree of git), to compare
//! what they do and keep one (`brash-try`).

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::live::State;
use crate::gitrepo::{run, words};

/// Where the copies go: not inside of the repository, where they would be seen as files of it.
fn base() -> Option<PathBuf> {
    Some(dirs::data_local_dir()?.join("brash").join("tries"))
}

/// A task that was given: `BASE/NAME/task` says it, and `BASE/NAME/AGENT/` is the copy of each.
#[derive(Debug, Clone, PartialEq, Default)]
struct Task {
    dir: PathBuf,
    /// the repository it is of
    top: PathBuf,
    /// where they all began
    commit: String,
    at: u64,
    agents: Vec<String>,
    text: String,
}

impl Task {
    fn written(&self) -> String {
        format!("top\t{}\ncommit\t{}\nat\t{}\nagents\t{}\n\n{}", self.top.display(), self.commit, self.at, self.agents.join(" "), self.text)
    }

    fn read(dir: &Path) -> Option<Task> {
        let text = std::fs::read_to_string(dir.join("task")).ok()?;
        let (head, body) = text.split_once("\n\n")?;
        let of = |k: &str| head.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix('\t')).unwrap_or("").to_string();
        let t = Task { dir: dir.to_path_buf(), top: of("top").into(), commit: of("commit"), at: of("at").parse().unwrap_or(0), agents: of("agents").split_whitespace().map(str::to_string).collect(), text: body.to_string() };
        (!t.commit.is_empty()).then_some(t)
    }

    fn branch(&self, agent: &str) -> String {
        format!("try/{}-{agent}", self.dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default())
    }
}

/// `fix-the-login`: a few words of the task, for the branch.
fn slug(text: &str) -> String {
    let words: Vec<String> = text.to_lowercase().split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| w.len() > 2).take(4).map(|w| w.chars().take(12).collect()).collect();
    if words.is_empty() { "task".into() } else { words.join("-") }
}

/// Which agents, and the task: `claude,qwen fix the login`. Without names, all that are installed (three at most).
pub fn parse(args: &str) -> Result<(Vec<String>, String), String> {
    let args = args.trim();
    let (first, rest) = args.split_once(char::is_whitespace).unwrap_or((args, ""));
    let named: Vec<&str> = first.split(',').collect();
    let (agents, text): (Vec<String>, &str) = if named.iter().all(|n| super::agent(n).is_some()) && !rest.trim().is_empty() {
        (named.iter().map(|n| n.to_string()).collect(), rest.trim())
    } else {
        (super::installed().iter().take(3).map(|a| a.name.to_string()).collect(), args)
    };
    if text.is_empty() {
        return Err("brash-try [AGENT,AGENT] TASK".into());
    }
    let mut once: Vec<String> = Vec::new();
    for a in agents {
        if !once.contains(&a) {
            once.push(a);
        }
    }
    match once.iter().find(|a| !crate::completion::on_path(a)) {
        Some(a) => Err(format!("{a} is not installed")),
        None if once.is_empty() => Err("no agent is installed".into()),
        None => Ok((once, text.to_string())),
    }
}

/// Make the copies and open an agent in each: in windows of tmux, where one can talk to them; without tmux they work
/// alone, changing files and nothing else. What to say of it.
pub fn start(cwd: &str, agents: &[String], text: &str) -> Result<Vec<String>, String> {
    let top = crate::git::repo_top(cwd).ok_or("this directory is not in a git repository")?;
    let commit = run(&top, &words(&["rev-parse", "HEAD"]), None, true);
    if !commit.ok {
        return Err("there is no commit to begin from".into());
    }
    let base = base().ok_or("there is no home directory")?;
    std::fs::create_dir_all(&base).map_err(|e| e.to_string())?;
    let name = format!("{}-{}", top.file_name().map(|n| n.to_string_lossy().replace([' ', '~', '^', ':', '?', '*', '[', '\\'], "-")).unwrap_or_default().trim_matches('.'), slug(text));
    let dir = (1..1000).map(|n| base.join(if n == 1 { name.clone() } else { format!("{name}-{n}") })).find(|d| !d.exists()).ok_or("there are too many tries of that")?;
    std::fs::create_dir(&dir).map_err(|e| e.to_string())?;
    let mut task = Task { dir: dir.clone(), top: top.clone(), commit: commit.text().trim().into(), at: crate::recall::now(), agents: Vec::new(), text: text.to_string() };
    let mut said = Vec::new();
    let in_tmux = crate::tmux::pane().is_some();
    for a in agents {
        let copy = dir.join(a);
        let made = run(&top, &words(&["worktree", "add", "-q", "-b", &task.branch(a), &copy.to_string_lossy(), &task.commit]), None, false);
        if !made.ok {
            said.push(format!("{a}: {}", made.err.lines().last().unwrap_or("git could not make its copy")));
            continue;
        }
        task.agents.push(a.clone());
        std::fs::write(dir.join("task"), task.written()).map_err(|e| e.to_string())?;
        let opened = match super::agent(a) {
            Some(agent) if in_tmux => {
                let line = super::tell::opened_with(agent, text);
                crate::tmux::tmux(&["new-window", "-d", "-n", &format!("{a} {}", slug(text)), "-c", &copy.to_string_lossy(), &crate::tmux::argument(&line)]).map(|_| "in a window of its own".to_string()).ok_or("tmux could not open a window".to_string())
            }
            Some(agent) => alone(agent, &copy, &dir, text).map(|()| "alone: it can change files, not run commands".to_string()),
            None => Err("not known".into()),
        };
        said.push(format!("{a}: {}", opened.unwrap_or_else(|e| e)));
    }
    if task.agents.is_empty() {
        let _ = std::fs::remove_dir(&dir);
        return Err(said.join(" · "));
    }
    if run(&top, &words(&["status", "--porcelain"]), None, true).out.contains(&b'\n') {
        said.push("(they begin from the last commit: what is not committed is not in their copies)".into());
    }
    said.push("brash-try shows how they go, compares them and keeps one".into());
    Ok(said)
}

/// An agent with no terminal, that goes on if brash is closed. What it says goes to `AGENT.log`, and how it ended to `AGENT.end`.
fn alone(agent: &super::Agent, copy: &Path, dir: &Path, text: &str) -> Result<(), String> {
    let q = crate::executor::shell_quote;
    let file = |x: &str| q(&dir.join(format!("{}.{x}", agent.name)).to_string_lossy());
    let mut line: Vec<String> = vec![agent.name.to_string()];
    line.extend(agent.edits.iter().map(|w| q(w)));
    let by_argument = agent.way == super::Way::Argument;
    if by_argument {
        line.push(q(&super::shortened(text, 100_000)));
    } else {
        std::fs::write(dir.join(format!("{}.asked", agent.name)), text).map_err(|e| e.to_string())?;
    }
    let from = if by_argument { "/dev/null".to_string() } else { file("asked") };
    let mut c = Command::new("sh");
    c.args(["-c", &format!("{} <{from} >{} 2>&1; echo $? >{}", line.join(" "), file("log"), file("end"))]);
    c.envs(agent.env.iter().copied()).env("PWD", copy).current_dir(copy).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).env("NO_COLOR", "1").env_remove("CLAUDECODE").env_remove("CLAUDE_CODE_ENTRYPOINT");
    let mut child = crate::executor::detach_from_tty(&mut c).spawn().map_err(|e| e.to_string())?;
    std::thread::spawn(move || {
        let _ = child.wait();
        crate::wake::wake();
    });
    Ok(())
}

fn all() -> Vec<Task> {
    let mut all: Vec<Task> = base().and_then(|b| std::fs::read_dir(b).ok()).into_iter().flatten().flatten().filter_map(|e| Task::read(&e.path())).collect();
    all.sort_by_key(|t| std::cmp::Reverse(t.at));
    all
}

fn removed(t: &Task, agent: &str) -> Result<String, String> {
    let copy = t.dir.join(agent);
    if copy.exists() {
        let o = run(&t.top, &words(&["worktree", "remove", "--force", &copy.to_string_lossy()]), None, false);
        if !o.ok {
            return Err(o.err.lines().last().unwrap_or("git could not remove it").to_string());
        }
    }
    run(&t.top, &words(&["branch", "-D", &t.branch(agent)]), None, false);
    for x in ["log", "end", "asked"] {
        let _ = std::fs::remove_file(t.dir.join(format!("{agent}.{x}")));
    }
    if !t.agents.iter().any(|a| t.dir.join(a).exists()) {
        let _ = std::fs::remove_file(t.dir.join("task"));
        let _ = std::fs::remove_dir(&t.dir);
    }
    Ok(format!("the try of {agent} is gone"))
}

/// Bring what one did to the repository, staged. The copies stay.
fn kept(t: &Task, agent: &str) -> Result<String, String> {
    let c = super::touched::since_commit(&t.dir.join(agent), &t.commit).filter(|c| c.files > 0).ok_or("it changed nothing")?;
    let o = run(&t.top, &words(&["apply", "--3way", "--whitespace=nowarn", "-"]), Some(&c.patch), false);
    if o.ok {
        return Ok(format!("{} file{} of {agent} in {}, staged: brash-git shows them", c.files, if c.files == 1 { "" } else { "s" }, crate::board::short_dir(&t.top.to_string_lossy())));
    }
    Err(if o.err.contains("with conflicts") { "it is there, with conflicts to resolve (brash-git)".into() } else { format!("it does not fit in what you have now: {}", o.err.lines().next().unwrap_or("").trim_start_matches("error: ")) })
}

pub fn board() -> crate::board::Board {
    use crate::board::{ago, cell, short_dir, Board, Do, Item, Outcome};
    use crossterm::event::KeyCode;
    let load = || {
        let th = crate::theme::colors();
        let live = super::live::list();
        let mut items = Vec::new();
        for t in all() {
            for a in t.agents.iter().filter(|a| t.dir.join(a).exists()) {
                let copy = t.dir.join(a);
                let ended = std::fs::read_to_string(t.dir.join(format!("{a}.end"))).ok();
                let log = t.dir.join(format!("{a}.log"));
                let (state, words) = match live.iter().find(|l| Path::new(&l.cwd) == copy) {
                    Some(l) => (l.state, l.state.text().1.to_string()),
                    None => match ended.as_deref().map(str::trim) {
                        Some("0") => (State::Rests, "has ended".into()),
                        Some(code) => (State::Asks, format!("failed ({code})")),
                        None if log.exists() => (State::Works, "works".into()),
                        None => (State::Unknown, "closed".into()),
                    },
                };
                let color = match state {
                    State::Asks => Some(th.warn),
                    State::Works => Some(th.accent),
                    State::Rests => Some(th.success),
                    State::Unknown => None,
                };
                let c = super::touched::since_commit(&copy, &t.commit);
                let changes = match &c {
                    Some(c) if c.files > 0 => format!("{} file{}  +{} −{}", c.files, if c.files == 1 { "" } else { "s" }, c.new, c.gone),
                    _ => "no changes".into(),
                };
                let mut more = vec![short_dir(&copy.to_string_lossy())];
                more.extend(super::tidy(&super::live::tail(&log, 4000)).lines().rev().filter(|l| !l.trim().is_empty()).take(5).collect::<Vec<_>>().into_iter().rev().map(str::to_string));
                items.push(Item {
                    id: format!("{}\0{a}", t.dir.display()),
                    cells: vec![cell(a.clone(), None), cell(words, color), cell(changes, None), cell(super::tidy(t.text.lines().next().unwrap_or("")), None)],
                    right: ago(t.at),
                    more,
                });
            }
        }
        items
    };
    Board {
        title: "tries".into(),
        keys: vec![("⏎", "see its changes"), ("k", "keep it: bring them here"), ("o", "go to it"), ("x", "delete it")],
        empty: "no task was given yet: brash-try claude,qwen TASK".into(),
        load: std::sync::Arc::new(load),
        act: Box::new(|k, i| {
            let Some((dir, agent)) = i.id.split_once('\0') else { return Do::Nothing };
            let Some(t) = Task::read(Path::new(dir)) else { return Do::Fail("it is gone".into()) };
            let agent = agent.to_string();
            match k {
                KeyCode::Enter => match super::touched::since_commit(&t.dir.join(&agent), &t.commit) {
                    Some(c) if c.files > 0 => Do::Leave(Outcome::Changes(agent, c)),
                    _ => Do::Fail("it has changed nothing".into()),
                },
                KeyCode::Char('o') => {
                    let copy = t.dir.join(&agent);
                    match super::live::list().into_iter().find(|l| Path::new(&l.cwd) == copy).and_then(|l| l.pane) {
                        Some(p) => Do::Leave(Outcome::Pane(p)),
                        None => Do::Leave(Outcome::Run(format!("cd {}", crate::executor::shell_quote(&copy.to_string_lossy())))),
                    }
                }
                KeyCode::Char('k') => Do::Sure(format!("Bring what {agent} did to {}?", short_dir(&t.top.to_string_lossy())), Box::new(Do::Work("bringing it".into(), Box::new(move || kept(&t, &agent))))),
                KeyCode::Char('x') => Do::Sure(format!("Delete the copy and the branch of {agent}, with what it did?"), Box::new(Do::Work("deleting".into(), Box::new(move || removed(&t, &agent))))),
                _ => Do::Nothing,
            }
        }),
        every: std::time::Duration::from_secs(4),
        deep: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gitrepo::tests::{git, repo};

    #[test]
    fn a_task_is_read_back() {
        assert_eq!(slug("Fix the login page, please! And more"), "fix-the-login-page");
        assert_eq!(slug("¿?"), "task");
        let d = std::env::temp_dir().join(format!("brash-task-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let t = Task { dir: d.clone(), top: "/a b".into(), commit: "abc".into(), at: 5, agents: vec!["claude".into(), "qwen".into()], text: "do\n\nthis".into() };
        std::fs::write(d.join("task"), t.written()).unwrap();
        assert_eq!(Task::read(&d), Some(t));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn one_is_kept_and_the_copies_go() {
        let r = repo("tries");
        std::fs::write(r.join("a"), "one\n").unwrap();
        git(&r, &["add", "-A"]);
        git(&r, &["commit", "-qm", "first"]);
        let d = std::env::temp_dir().join(format!("brash-tries-{}", std::process::id())).join("x-1");
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let t = Task { dir: d.clone(), top: r.clone(), commit: git(&r, &["rev-parse", "HEAD"]).trim().into(), at: 1, agents: vec!["claude".into()], text: "x".into() };
        std::fs::write(d.join("task"), t.written()).unwrap();
        git(&r, &["worktree", "add", "-q", "-b", &t.branch("claude"), &d.join("claude").to_string_lossy(), &t.commit]);
        assert!(kept(&t, "claude").is_err());
        // what it did: some committed, some not
        std::fs::write(d.join("claude/a"), "one\ntwo\n").unwrap();
        git(&d.join("claude"), &["commit", "-qam", "its"]);
        std::fs::write(d.join("claude/new"), "n\n").unwrap();
        kept(&t, "claude").unwrap();
        assert_eq!(std::fs::read_to_string(r.join("a")).unwrap(), "one\ntwo\n");
        assert_eq!(git(&r, &["diff", "--cached", "--name-only"]).trim(), "a\nnew");
        removed(&t, "claude").unwrap();
        assert!(!d.exists());
        assert!(!git(&r, &["branch", "--list"]).contains("try/"));
        let _ = std::fs::remove_dir_all(d.parent().unwrap());
        let _ = std::fs::remove_dir_all(&r);
    }
}

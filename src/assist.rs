//! brash and the agents that are installed: `? words` for a command, `brash-why`, giving them an output, seeing which are
//! open and which wait, and what they changed. (How they are asked is in `ai`.)

use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

use crate::ai::{self, live, touched, Asking};
use crate::app::App;
use crate::board::Board;

/// Something of brash's own that takes a moment, done apart: the line it was, and what it says.
type Doing = (String, Receiver<Result<Vec<String>, String>>);

#[derive(Default)]
pub struct Assist {
    /// the command that was asked for: the line, and the answer that comes
    asking: Option<(String, Asking)>,
    /// what came: the line it was asked with, what to put on the line, and what to say (an error, if not)
    ready: Option<(String, String, Result<String, String>)>,
    /// the screens that the main loop shows
    pub view: Option<ai::view::View>,
    pub board: Option<Board>,
    /// what is looked at in a moment: `brash-touched`
    pub changes: Option<(String, touched::Changes)>,
    doing: Option<Doing>,
    /// the files as they were when the agent began
    before: Option<(String, Receiver<Option<touched::Seen>>)>,
    after: Option<(String, Receiver<Option<touched::Changes>>)>,
    /// what the last one changed, and what of it was not undone
    pub last: Option<(String, touched::Changes)>,
    watcher: live::Watcher,
    looked: Option<Instant>,
}

fn apart<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Receiver<T> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let _ = tx.send(work());
        crate::wake::wake();
    });
    rx
}

/// `a.rs, b.rs and 3 more`.
fn some_names(names: &[String]) -> String {
    let short: Vec<&str> = names.iter().map(|n| n.rsplit('/').next().unwrap_or(n)).collect();
    match short.len() {
        0..=3 => short.join(", "),
        n => format!("{} and {} more", short[..2].join(", "), n - 2),
    }
}

impl App {
    // ── a command, from words ───────────────────────────────────────────────

    /// `? the biggest files here`: true if the line was that. The answer goes to the line, to be read before it is run.
    pub(crate) fn do_question(&mut self, line: &str) -> bool {
        let o = &self.config.extras;
        let Some(words) = line.strip_prefix(o.ai_prefix.as_str()).filter(|r| r.starts_with(' ')).map(str::trim).filter(|w| !w.is_empty()) else { return false };
        if o.ai == "0" {
            return false;
        }
        match ai::who(o) {
            Ok(who) => {
                let (words, _) = ai::to_send(words);
                self.assist.ready = None;
                self.assist.asking = Some((line.to_string(), Asking::start(&who, ai::for_a_command(&words))));
            }
            Err(e) => self.say(line, vec![format!("brash: {e}")], 1),
        }
        true
    }

    /// What is said at the right of the line while it is waited for.
    pub fn assist_hint(&self) -> Option<String> {
        if let Some((_, a)) = &self.assist.asking {
            return Some(a.waiting());
        }
        self.assist.doing.as_ref().map(|d| format!("{}…", d.0.split_whitespace().next().unwrap_or("")))
    }

    /// `Esc` or `Ctrl+C` while it is waited for: the words are on the line again.
    pub(crate) fn stop_asking(&mut self) -> bool {
        let Some((line, _)) = self.assist.asking.take() else { return false };
        if self.input_chars.is_empty() {
            self.take_command(&line);
        }
        true
    }

    /// Once per turn of the main loop.
    pub fn tick_assist(&mut self) {
        if let Some(answer) = self.assist.asking.as_ref().and_then(|a| a.1.poll()) {
            let (line, _) = self.assist.asking.take().unwrap_or_else(|| unreachable!("it was just polled"));
            match answer.map(|a| ai::command_of(&a)) {
                Ok(Some((command, why))) => self.assist.ready = Some((line, command, Ok(why))),
                Ok(None) => self.assist.ready = Some((line.clone(), line, Err("it gave no command for that".into()))),
                Err(e) => self.assist.ready = Some((line.clone(), line, Err(e))),
            }
        }
        // (what is being written is not taken away)
        if !self.is_running() && self.input_chars.is_empty() {
            if let Some((line, command, said)) = self.assist.ready.take() {
                // (over the bar, where all of it is read: it says if there is a danger)
                match said {
                    Ok(why) if why.is_empty() => {}
                    Ok(why) => self.say(&line, vec![why], 0),
                    Err(e) => self.say(&line, vec![e], 1),
                }
                self.take_command(&command);
            }
        }
        if !self.is_running() {
            if let Some(said) = self.assist.doing.as_ref().and_then(|d| d.1.try_recv().ok()) {
                let (line, _) = self.assist.doing.take().unwrap_or_else(|| unreachable!("it was just looked at"));
                let name = line.split_whitespace().next().unwrap_or("").to_string();
                let (lines, code) = said.map_or_else(|e| (vec![format!("{name}: {e}")], 1), |l| (l, 0));
                self.say(&line, lines, code);
            }
        }
        self.tick_changes();
        self.tick_agents();
    }

    // ── why it failed ───────────────────────────────────────────────────────

    /// `brash-why`: what the last command (or block `i`) printed, for the agent to explain.
    pub(crate) fn ask_why(&mut self, i: Option<usize>, words: &str) -> Result<(), String> {
        let o = &self.config.extras;
        let who = ai::who(o)?;
        let last = self.last_block();
        let i = i.or(last).ok_or("there is no command to explain")?;
        let b = self.blocks.get(i).ok_or("there is no command to explain")?;
        let code = match self.last.filter(|_| Some(i) == last) {
            Some(l) => l.code,
            None => i32::from(!b.ok),
        };
        let (command, h1) = ai::to_send(&b.command);
        let (output, h2) = ai::to_send(&self.blocks.output(i, &self.history).unwrap_or_default());
        let mut question = ai::for_a_failure(&command, code, &output);
        if !words.is_empty() {
            question.push_str(&format!("\nThe user asks: {words}\n"));
        }
        let about = format!("$ {command}\n{output}\n(exit code {code})");
        let first: String = command.lines().next().unwrap_or("").chars().take(60).collect();
        self.assist.view = Some(ai::view::View::new(&first, who, question, about, h1 + h2, o.ai_confirm));
        Ok(())
    }

    // ── giving something to one that is open ────────────────────────────────

    /// `brash-tell [AGENT|%PANE] [diff | FILE] [words]`, and `a` in block mode. What to say of it.
    pub(crate) fn tell_agent(&mut self, i: Option<usize>, args: &str) -> Result<(), String> {
        if crate::tmux::pane().is_none() {
            return Err("it works inside tmux, where the agents are in other panes".into());
        }
        let split = |t: &str| t.trim().split_once(char::is_whitespace).map_or((t.trim().to_string(), String::new()), |(a, b)| (a.to_string(), b.trim().to_string()));
        let (first, rest) = split(args);
        let to = (first.starts_with('%') || ai::agent(&first).is_some()).then_some(first);
        let args = if to.is_some() { rest } else { args.trim().to_string() };
        let (first, rest) = split(&args);
        let file = std::path::Path::new(&self.cwd).join(&first);
        let (text, hidden) = if first == "diff" {
            let top = crate::git::repo_top(&self.cwd).ok_or("this directory is not in a git repository")?;
            let diff = crate::gitrepo::run(&top, &crate::gitrepo::words(&["diff", "HEAD"]), None, true).text();
            if diff.trim().is_empty() {
                return Err("there are no changes".into());
            }
            ai::tell::of_block("git diff HEAD", true, &diff, &rest)
        } else if !first.is_empty() && file.is_file() {
            // (it reads it itself, if it is let to)
            (format!("{}{}{} ", rest, if rest.is_empty() { "" } else { "\n\n" }, file.display()), 0)
        } else {
            let i = i.or_else(|| self.last_block()).ok_or("there is no command to give")?;
            let (command, ok) = self.blocks.get(i).map(|b| (b.command.clone(), b.ok)).ok_or("there is no command to give")?;
            let out = self.blocks.output(i, &self.history).ok_or("that command left no output")?;
            ai::tell::of_block(&command, ok, &out, &args)
        };
        let note = crate::actions::hidden_note(hidden);
        let own = crate::tmux::pane();
        if let Some(pane) = to.as_ref().filter(|t| t.starts_with('%')) {
            ai::tell::type_in(pane, &text, false)?;
            self.show_toast(format!("it is written in {pane}: go there and send it{note}"));
            return Ok(());
        }
        let mut open: Vec<live::Live> = live::list();
        open.retain(|l| l.pane.is_some() && l.pane != own && to.as_ref().is_none_or(|t| *t == l.name));
        match &open[..] {
            [] => {
                let name = match to {
                    Some(t) if crate::completion::on_path(&t) => t,
                    Some(t) => return Err(format!("{t} is not installed")),
                    None => ai::who(&self.config.extras)?.name,
                };
                ai::tell::beside(&name, &text, &self.cwd)?;
                self.show_toast(format!("no agent was open: {name} has it, beside{note}"));
            }
            [one] => {
                ai::tell::type_in(one.pane.as_deref().unwrap_or(""), &text, false)?;
                self.show_toast(format!("it is written in {}: go there and send it (Alt+M){note}", one.name));
            }
            _ => {
                let mut b = live::board(move || open.clone());
                b.title = "give it to".into();
                b.keys = vec![("⏎", "write it there, and go")];
                b.act = Box::new(move |k, i| match (k, i.id.split_once('|')) {
                    (crossterm::event::KeyCode::Enter, Some((_, pane))) => match ai::tell::type_in(pane, &text, false) {
                        Ok(()) => crate::board::Do::Leave(crate::board::Outcome::Pane(pane.to_string())),
                        Err(e) => crate::board::Do::Fail(e),
                    },
                    _ => crate::board::Do::Nothing,
                });
                b.every = Duration::ZERO;
                self.assist.board = Some(b);
            }
        }
        Ok(())
    }

    // ── the screens ─────────────────────────────────────────────────────────

    /// `brash-agents`, `brash-chats`, `brash-repos`, `brash-try`: the list each of them is.
    pub(crate) fn board_of(&self, name: &str) -> Option<Board> {
        Some(match name {
            "brash-agents" => live::board(live::list),
            "brash-chats" => ai::chats::board(dirs::home_dir()?, &self.cwd),
            "brash-try" => ai::tries::board(),
            "brash-repos" => {
                let mut seen = std::collections::HashSet::new();
                let visited = std::iter::once(self.cwd.clone()).chain(self.history_store().meta().runs().iter().rev().map(|r| r.cwd.clone())).filter(|d| seen.insert(d.clone())).take(300).collect();
                crate::repos::board(&self.config.extras.repos, visited)
            }
            _ => return None,
        })
    }

    /// `brash-try claude,qwen TASK`.
    pub(crate) fn start_tries(&mut self, line: &str, args: &str) -> Result<(), String> {
        let (agents, text) = ai::tries::parse(args)?;
        if self.assist.doing.is_some() {
            return Err("wait for the one before to begin".into());
        }
        let cwd = self.cwd.clone();
        self.assist.doing = Some((line.to_string(), apart(move || ai::tries::start(&cwd, &agents, &text))));
        Ok(())
    }

    // ── what an agent changed ───────────────────────────────────────────────

    /// A command starts: if it is an agent, the files are looked at as they are.
    pub(crate) fn agent_begins(&mut self, command: &str) {
        self.assist.before = None;
        if !self.config.extras.agent_changes || cfg!(test) || !crate::executor::runs_agent(command) || crate::git::repo_top(&self.cwd).is_none() {
            return;
        }
        let line = crate::executor::behind_alias(command);
        let name = line.split_whitespace().find(|t| !t.contains('=')).unwrap_or("agent").rsplit('/').next().unwrap_or("agent").to_string();
        let cwd = self.cwd.clone();
        // (apart, so that it opens at once: it changes nothing until it is told to)
        self.assist.before = Some((name, apart(move || touched::see(&cwd, None))));
    }

    /// It ended: what is different.
    pub(crate) fn agent_ended(&mut self) {
        let Some((name, seen)) = self.assist.before.take() else { return };
        self.assist.after = Some((
            name,
            apart(move || {
                let before = seen.recv_timeout(Duration::from_secs(60)).ok().flatten()?;
                let changes = touched::since(&before);
                touched::forget(&before);
                changes
            }),
        ));
    }

    fn tick_changes(&mut self) {
        let Some(found) = self.assist.after.as_ref().and_then(|a| a.1.try_recv().ok()) else { return };
        let Some((name, _)) = self.assist.after.take() else { return };
        let Some(c) = found else { return };
        let names: Vec<String> = crate::gitrepo::parse_diffs(&c.patch).iter().filter_map(crate::magit::name_of).collect();
        self.show_toast(format!("{name} changed {} file{} +{} −{}: {} · brash-touched", c.files, if c.files == 1 { "" } else { "s" }, c.new, c.gone, some_names(&names)));
        self.assist.last = Some((name, c));
    }

    /// `brash-touched`.
    pub(crate) fn see_touched(&mut self) -> Result<(), String> {
        let last = self.assist.last.clone().ok_or(if self.assist.after.is_some() { "still looking at what changed" } else { "no agent has changed anything here since brash was opened" })?;
        self.assist.changes = Some(last);
        Ok(())
    }

    // ── the ones that wait ──────────────────────────────────────────────────

    fn tick_agents(&mut self) {
        if !self.config.extras.agent_notify || cfg!(test) || self.assist.looked.is_some_and(|t| t.elapsed() < Duration::from_secs(2)) {
            return;
        }
        self.assist.looked = Some(Instant::now());
        for (l, state) in self.assist.watcher.look(&self.cwd) {
            // (whoever has it in front sees it)
            if l.pane.as_deref().is_some_and(|p| self.focused && crate::tmux::in_front(p)) {
                continue;
            }
            // (nor is this one told of what it has on the screen itself)
            if self.relay.active && self.focused && l.pane == crate::tmux::pane() {
                continue;
            }
            let what = if state == live::State::Asks { "waits for you" } else { "has ended" };
            let text = format!("{} {what} · {}", l.name, crate::board::short_dir(&l.cwd));
            let how = crate::keymap::Action::Agents;
            let key = self.config.keymap.label(how);
            self.show_toast(if key.is_empty() { text.clone() } else { format!("{text} · {key}") });
            let cfg = &self.config;
            match (cfg.notify, cfg.notify_command.as_deref()) {
                (crate::notify::How::Command, Some(command)) => crate::notify::run(command, "brash", &text, 0, &l.name),
                (crate::notify::How::Osc, _) => self.notice.extend(crate::notify::sequence(crate::notify::How::Osc, "brash", &text).unwrap_or_default()),
                _ => self.notice.extend(crate::notify::sequence(crate::notify::How::Bell, "brash", &text).unwrap_or_default()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_few_names_are_said() {
        let n = |s: &str| s.split(' ').map(str::to_string).collect::<Vec<_>>();
        assert_eq!(some_names(&n("src/a.rs b.rs")), "a.rs, b.rs");
        assert_eq!(some_names(&n("a b c d e")), "a, b and 3 more");
    }
}

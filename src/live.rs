//! What the bar says of the line while it is written: the result of a sum, the files a command would touch, the picture
//! that is chosen. The slow part of each is done in the background.

use std::sync::{Arc, Mutex};

use crate::app::App;
use crate::extras::{Impact, Pictures};
use crate::impact::Seen;
use crate::palette::{Action, Entry, Palette};

#[derive(Default)]
pub struct Looked {
    line: String,
    cwd: String,
    seen: Option<Arc<Seen>>,
    busy: bool,
}

pub type Shared = Arc<Mutex<Looked>>;

impl App {
    fn line(&self) -> String {
        self.input_chars.iter().collect()
    }

    // ── sums ────────────────────────────────────────────────────────────────

    /// The result of the sum on the line, or what is wrong with it.
    pub fn sum(&self) -> Option<Result<crate::calc::Done, String>> {
        let o = &self.config.extras;
        // (asked for in every turn: most lines are not sums)
        if !o.calc || self.is_running() || self.ed.search.is_some() || self.input_chars.iter().find(|c| !c.is_whitespace()) != o.calc_prefix.chars().next().as_ref() {
            return None;
        }
        let line = self.line();
        crate::calc::asked(&line, o).map(|s| crate::calc::work_out(s, o, self.ans.as_ref()))
    }

    /// The result, to be shown after what is written.
    pub fn sum_text(&self) -> Option<(String, bool)> {
        if self.input_cursor != self.input_chars.len() {
            return None;
        }
        self.sum().map(|r| match r {
            Ok(d) => (format!(" = {}", d.text), true),
            Err(e) => (format!("  {e}"), false),
        })
    }

    /// `→` at the end of a sum: its result takes its place on the line.
    pub(crate) fn take_sum(&mut self) -> bool {
        let Some(Ok(done)) = self.sum().filter(|_| self.input_cursor == self.input_chars.len()) else { return false };
        self.input_chars = done.text.chars().collect();
        self.input_cursor = self.input_chars.len();
        self.ans = Some(done);
        true
    }

    /// `Enter` on a sum. False: it is not one.
    pub(crate) fn do_sum(&mut self, line: &str) -> bool {
        let o = self.config.extras.clone();
        let Some(sum) = crate::calc::asked(line, &o) else { return false };
        match crate::calc::work_out(sum, &o, self.ans.as_ref()) {
            Ok(done) => {
                self.say(line, vec![done.text.clone()], 0);
                if o.calc_copy {
                    self.clipboard = Some(("the result", done.text.clone()));
                }
                self.ans = Some(done);
            }
            Err(e) => self.say(line, vec![e], 1),
        }
        true
    }

    // ── what a command would touch ──────────────────────────────────────────

    /// Look at the files of the line, if it is a command that changes them (once per turn).
    pub fn tick_impact(&mut self) {
        let o = &self.config.extras;
        if o.impact == Impact::Off || self.is_running() || self.input_chars.is_empty() {
            return;
        }
        let line = self.line();
        let mut st = self.looked.lock().unwrap_or_else(|e| e.into_inner());
        if st.busy || (st.line == line && st.cwd == self.cwd) {
            return;
        }
        if crate::impact::program(&line, &o.impact_commands).is_none() {
            *st = Looked { line, cwd: self.cwd.clone(), ..Looked::default() };
            return;
        }
        st.busy = true;
        drop(st);
        let (slot, cwd, known) = (self.looked.clone(), self.cwd.clone(), o.impact_commands.clone());
        std::thread::spawn(move || {
            let seen = crate::impact::look(&line, &cwd, &known).map(Arc::new);
            *slot.lock().unwrap_or_else(|e| e.into_inner()) = Looked { line, cwd, seen, busy: false };
            crate::wake::wake();
        });
    }

    /// What the line would touch, if it is known. While the next letter is looked at, what was known before stays.
    pub fn impact(&self) -> Option<Arc<Seen>> {
        if self.config.extras.impact == Impact::Off || self.is_running() || self.input_chars.is_empty() || self.search_view().is_some() {
            return None;
        }
        let st = self.looked.lock().unwrap_or_else(|e| e.into_inner());
        let seen = st.seen.clone().filter(|_| st.cwd == self.cwd)?;
        let line = self.line();
        (st.line == line || (st.busy || line.starts_with(&st.line)) && line.trim_start().starts_with(st.line.split_whitespace().next()?)).then_some(seen)
    }

    /// In a few words, at the right of the line.
    pub fn impact_hint(&self) -> Option<String> {
        if self.config.extras.impact != Impact::Line {
            return None;
        }
        self.impact().map(|s| s.summary())
    }

    /// Are there so many files that `Enter` has to be pressed twice (`impact_confirm`)? What to say.
    pub(crate) fn too_many(&self, line: &str) -> Option<String> {
        let o = &self.config.extras;
        if o.impact_confirm == 0 || self.danger_asked.as_deref() == Some(line) {
            return None;
        }
        let known = {
            let st = self.looked.lock().unwrap_or_else(|e| e.into_inner());
            (st.line == line && st.cwd == self.cwd && !st.busy).then(|| st.seen.clone())
        };
        let seen = known.unwrap_or_else(|| crate::impact::look(line, &self.cwd, &o.impact_commands).map(Arc::new))?;
        (seen.loses() && seen.files + seen.dirs >= o.impact_confirm).then(|| format!("{}: {} · Enter again runs it", seen.program, seen.summary()))
    }

    // ── pictures ────────────────────────────────────────────────────────────

    /// The file or folder chosen with `Tab`, if it is one.
    fn chosen_file(&self) -> Option<std::path::PathBuf> {
        if !self.completion_chosen || self.completions.is_empty() || self.is_running() {
            return None;
        }
        let word: String = self.input_chars.get(self.completion_base..self.input_cursor)?.iter().collect();
        // (the first word of a command is a program: `test` is no file because there is a folder with that name)
        let before = self.input_chars[..self.completion_base].iter().rev().find(|c| !c.is_whitespace());
        if before.is_none_or(|c| matches!(c, '|' | ';' | '&' | '(')) && !word.contains('/') {
            return None;
        }
        crate::peek::path_of(word.trim_end(), &self.cwd)
    }

    /// What is in the file chosen with `Tab`, in the room there is (`avail` rows above the bar).
    pub fn picture(&self, avail: u16) -> Option<Arc<crate::picture::Picture>> {
        let o = &self.config.extras;
        if (o.images == Pictures::Off && o.previews == 0) || !self.completion_chosen {
            return None;
        }
        let path = self.chosen_file()?;
        let (_, room, text) = crate::panel::picture_room(self, self.term_cols, avail)?;
        let stamp = crate::picture::Want::stamp_of(&path);
        let want = crate::picture::Want { path, cols: room.0, rows: room.1, cell: self.cell, setting: o.images, text, kinds: o.previews, secrets: o.preview_secrets, full: false, stamp };
        self.pictures.get(&want).filter(|p| !p.is_nothing())
    }

    /// `brash-peek [FILE]`, `Alt+I`: the file named, the one chosen in the list, or the one the cursor is on.
    pub(crate) fn open_peek(&mut self, named: &str) -> Result<(), String> {
        let path = if named.is_empty() {
            let c = &self.input_chars;
            let edge = |c: &char| c.is_whitespace() || matches!(c, '|' | ';' | '&' | '<' | '>');
            let from = c[..self.input_cursor].iter().rposition(edge).map_or(0, |i| i + 1);
            let to = c[self.input_cursor..].iter().position(edge).map_or(c.len(), |i| self.input_cursor + i);
            let word: String = c[from..to].iter().collect();
            self.chosen_file().or_else(|| crate::peek::path_of(&word, &self.cwd)).unwrap_or_else(|| std::path::PathBuf::from(&self.cwd))
        } else {
            crate::peek::path_of(named, &self.cwd).ok_or_else(|| format!("{named} is not there"))?
        };
        self.peek = Some(path);
        Ok(())
    }

    // ── what was copied ─────────────────────────────────────────────────────

    /// Keep what was copied, the newest last.
    pub fn keep_clip(&mut self, text: &str) {
        let most = self.config.extras.clip_history;
        if text.is_empty() || most == 0 {
            return;
        }
        self.clips.retain(|c| c != text);
        self.clips.push(text.to_string());
        let extra = self.clips.len().saturating_sub(most);
        self.clips.drain(..extra);
    }

    /// `brash-clips`: what was copied from brash, to paste it again.
    pub(crate) fn open_clips(&mut self) -> Result<(), String> {
        if self.clips.is_empty() {
            return Err(if self.config.extras.clip_history == 0 { "nothing is kept: clip_history = 50 in [style] keeps the last 50" } else { "nothing has been copied from brash yet" }.into());
        }
        self.chooser_saved = Some((self.input_chars.clone(), self.input_cursor));
        self.palette = Some(Palette::clips(&self.clips));
        Ok(())
    }

    // ── ports ───────────────────────────────────────────────────────────────

    /// `brash-ports [WORDS]`: who listens on each port.
    pub(crate) fn open_ports(&mut self, query: &str) -> Result<(), String> {
        let all = crate::ports::list();
        if all.is_empty() {
            return Err("nothing is listening on any port".into());
        }
        self.chooser_saved = Some((self.input_chars.clone(), self.input_cursor));
        self.palette = Some(Palette::ports(&all, query));
        Ok(())
    }
}

impl Palette {
    pub fn clips(all: &[String]) -> Palette {
        let entries = all
            .iter()
            .rev()
            .map(|c| {
                let lines = c.lines().count();
                let title: String = c.trim_start().lines().next().unwrap_or("").chars().map(|c| if c.is_control() { ' ' } else { c }).take(200).collect();
                let how = if lines > 1 { format!("{lines} lines") } else { format!("{} chars", c.chars().count()) };
                Entry { title, how, action: Action::Paste(c.clone()), seen: if lines > 1 { shown(c, 6) } else { Vec::new() } }
            })
            .collect();
        Palette::of(entries, "", "paste it · ^Y copy it")
    }

    pub fn ports(all: &[crate::ports::Port], query: &str) -> Palette {
        let home = dirs::home_dir().map(|h| h.to_string_lossy().into_owned()).unwrap_or_default();
        let short = |d: &str| d.strip_prefix(&home).filter(|r| !home.is_empty() && (r.is_empty() || r.starts_with('/'))).map_or(d.to_string(), |r| format!("~{r}"));
        let q = |s: &str| crate::executor::shell_quote(s);
        let entries = all
            .iter()
            .map(|p| {
                let name = p.program.split_whitespace().next().map(|w| w.rsplit('/').next().unwrap_or(w)).unwrap_or("(of another user)").to_string();
                let item = |title: String, how: String, action: Action| Entry { title, how, action, seen: Vec::new() };
                let address = format!("localhost:{}", p.number);
                let mut menu = Vec::new();
                let opener = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
                if p.kind == "tcp" {
                    menu.push(item("open it in the browser".into(), format!("http://{address}"), Action::Run(format!("{opener} http://{address} >/dev/null 2>&1"))));
                }
                if !p.cwd.is_empty() {
                    menu.push(item("go to its directory".into(), short(&p.cwd), Action::Run(format!("cd {}", q(&p.cwd)))));
                }
                if let Some(pid) = p.pid {
                    menu.push(item(format!("end {name}"), format!("kill {pid}"), Action::Run(format!("kill {pid}"))));
                    menu.push(item(format!("end {name} by force"), format!("kill -9 {pid}"), Action::Run(format!("kill -9 {pid}"))));
                    menu.push(item("see its process".into(), "ps".into(), Action::Run(format!("ps -o pid,ppid,user,etime,pcpu,pmem,args -p {pid}"))));
                    menu.push(item("put its number on the line".into(), pid.to_string(), Action::Insert(pid.to_string())));
                } else {
                    menu.push(item("see whose it is".into(), "sudo".into(), Action::Line(if cfg!(target_os = "macos") { format!("sudo lsof -nP -i :{}", p.number) } else { format!("sudo ss -lntup 'sport = :{}'", p.number) })));
                }
                menu.push(item("copy its address".into(), address.clone(), Action::Copy(address)));
                let about = p.pid.map_or(String::new(), |pid| format!("pid {pid}"));
                let place = if p.local { "this machine only" } else { "open to the network" };
                Entry {
                    title: format!("{:<6} {}  {name:<16} {}", p.number, p.kind, short(&p.cwd)),
                    how: about,
                    action: Action::Menu(menu),
                    seen: vec![if p.program.is_empty() { "of another user: sudo tells whose".to_string() } else { shown(&p.program, 1).join("") }, place.to_string()],
                }
            })
            .collect();
        Palette::of(entries, query, "what to do with it")
    }
}

/// The first `n` lines of a text, without what could not be shown.
fn shown(text: &str, n: usize) -> Vec<String> {
    text.lines().take(n).map(|l| l.chars().filter(|c| !c.is_control() || *c == '\t').map(|c| if c == '\t' { ' ' } else { c }).take(200).collect()).collect()
}

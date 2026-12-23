//! The palette (`Alt+P` or `F1`): what brash can do, each with its key, found by typing. And your
//! recipes.

use crossterm::event::{KeyCode, KeyModifiers};

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    /// as if the key were pressed
    Key(KeyCode, KeyModifiers),
    /// put this on the line
    Line(String),
    /// add this where the cursor is
    Insert(String),
    /// open the line in the editor
    Edit,
    /// what a key of `[keys]` does, whatever key it has
    Do(crate::keymap::Action),
    Run(String),
    /// put this in the clipboard
    Copy(String),
    /// go to this pane of tmux
    Pane(String),
    /// put this on the line as if it were pasted
    Paste(String),
    /// open another list: what can be done with it
    Menu(Vec<Entry>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub title: String,
    /// the key or the command that does the same
    pub how: String,
    pub action: Action,
    /// more of it, shown while it is the one chosen
    pub seen: Vec<String>,
}

pub struct Palette {
    pub query: String,
    entries: Vec<Entry>,
    /// those that match, as positions in `entries`
    pub shown: Vec<usize>,
    pub selected: usize,
    /// what `Enter` does, to say it
    pub verb: &'static str,
    /// more of the one chosen (a log, a process): what is listed, and where to see it
    pub preview: Option<Preview>,
}

/// The few lines that show more of the entry chosen, asked for in the background.
pub struct Preview {
    pub kind: crate::chooser::Kind,
    /// what came last, and the turn it was asked in
    pub slot: std::sync::Arc<std::sync::Mutex<(u64, Vec<String>)>>,
    asked: String,
    turn: u64,
}

impl std::fmt::Debug for Preview {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Preview({:?})", self.kind)
    }
}

fn entries(recipes: &[crate::recipes::Recipe], keys: &crate::keymap::Keymap) -> Vec<Entry> {
    use Action::*;
    let key = |title: &str, how: &str, code, mods| Entry { title: title.into(), how: how.into(), action: Key(code, mods), seen: Vec::new() };
    let run = |title: &str, command: &str| Entry { title: title.into(), how: command.into(), action: Run(command.into()), seen: Vec::new() };
    let (none, ctrl, alt) = (KeyModifiers::NONE, KeyModifiers::CONTROL, KeyModifiers::ALT);
    let configured = |title: &str, a: crate::keymap::Action| Entry { title: title.into(), how: keys.label(a), action: Do(a), seen: Vec::new() };
    let mut all = vec![
        key("Search the history", "Ctrl+R", KeyCode::Char('r'), ctrl),
        key("Search the output", "Alt+/", KeyCode::Char('/'), alt),
        key("Command blocks: copy, fold, compare, share", "Ctrl+Up", KeyCode::Up, ctrl),
        key("Change the bar", "Shift+Tab", KeyCode::BackTab, none),
        key("Clear the screen", "Ctrl+L", KeyCode::Char('l'), ctrl),
        Entry { title: "Edit the line in your editor".into(), how: "Ctrl+X Ctrl+E".into(), action: Edit, seen: Vec::new() },
        key("Take something from the output", "Alt+O", KeyCode::Char('o'), alt),
        run("See the last output as a table", "brash-table"),
        key("What the options on the line do", "Alt+H", KeyCode::Char('h'), alt),
        run("Compare outputs side by side", "brash-side"),
        Entry { title: "Decode a timestamp, base64 or a JWT".into(), how: "brash-decode".into(), action: Line("brash-decode ".into()), seen: Vec::new() },
        run("See the last output as a JSON tree", "brash-json"),
        key("Open the next file:line of an error", "Alt+E", KeyCode::Char('e'), alt),
        Entry { title: "Give the last output to a command".into(), how: "| command".into(), action: Line("| ".into()), seen: Vec::new() },
        run("Keep the last output above the bar", "brash-pin"),
        run("Copy the last output to the clipboard", "brash-copy"),
        configured("Git: stage, commit, branches, log... (brash-git)", crate::keymap::Action::Git),
        configured("Paste again something copied before", crate::keymap::Action::Clips),
        configured("Who uses each port", crate::keymap::Action::Ports),
        configured("See what is in a file, a folder or a .zip", crate::keymap::Action::Peek),
        Entry { title: "Say what you want and get the command (your AI)".into(), how: "? ...".into(), action: Line("? ".into()), seen: Vec::new() },
        configured("Why did it fail? (your AI explains the last output)", crate::keymap::Action::Why),
        configured("AI agents that are open: which work, which wait for you", crate::keymap::Action::Agents),
        configured("Try the line apart and see what it would change", crate::keymap::Action::Rehearse),
        configured("Move the number under the cursor with the arrows", crate::keymap::Action::Knob),
        run("Which command made a file, and from which others", "brash-origin"),
        run("The commands of the session as a clean script", "brash-script"),
        run("The day as a river: what ran, when and how it ended", "brash-river"),
        run("The commits of all the branches as a sky", "brash-sky"),
        Entry { title: "Make a theme from a photo".into(), how: "brash-themes from".into(), action: Line("brash-themes from ".into()), seen: Vec::new() },
        Entry { title: "Give the last output, a file or the diff to an agent in tmux".into(), how: "brash-tell".into(), action: Line("brash-tell ".into()), seen: Vec::new() },
        run("What the last agent changed, to read it or undo it", "brash-touched"),
        run("Go on with a conversation you had with an agent", "brash-chats"),
        Entry { title: "Give one task to several agents, each in its copy, and compare".into(), how: "brash-try".into(), action: Line("brash-try ".into()), seen: Vec::new() },
        run("All your repositories: what is left to commit or push", "brash-repos"),
        Entry { title: "Work out a sum: 3GB / 12MB/s, 0xff, 20% * 80".into(), how: "= ...".into(), action: Line("= ".into()), seen: Vec::new() },
        run("New tmux window in this directory", "brash-win"),
        configured("See the tmux panes with brash, and go to one", crate::keymap::Action::Panes),
        configured("Run the line in a tmux pane beside", crate::keymap::Action::Beside),
        Entry { title: "Bring the output of another tmux pane".into(), how: "brash-grab".into(), action: Line("brash-grab ".into()), seen: Vec::new() },
        Entry { title: "Send a command to another tmux pane".into(), how: "brash-send".into(), action: Line("brash-send ".into()), seen: Vec::new() },
        run("Let go what is pinned", "brash-unpin"),
        Entry { title: "Write a note about the last command".into(), how: "brash-note".into(), action: Line("brash-note ".into()), seen: Vec::new() },
        run("The notes you wrote about commands", "brash-note"),
        Entry { title: "Save the session: script, Markdown or recording".into(), how: "brash-save".into(), action: Line("brash-save ".into()), seen: Vec::new() },
        run("Compare the last command with its run before", "brash-diff"),
        run("Save the last command as a picture (SVG)", "brash-share"),
        run("Copy the last command as Markdown", "brash-share md"),
        run("Run the last command again when files change", "brash-watch"),
        Entry { title: "Keep a recipe, with {{holes}} to fill".into(), how: "recipe add".into(), action: Line("recipe add ".into()), seen: Vec::new() },
        Entry { title: "Go to a directory you use".into(), how: "z".into(), action: Line("z ".into()), seen: Vec::new() },
        configured("Back to the directory before", crate::keymap::Action::CdBack),
        configured("Forward to the directory after", crate::keymap::Action::CdForward),
        configured("Put an environment variable on the line", crate::keymap::Action::Variables),
        configured("Show the jobs in the background", crate::keymap::Action::Jobs),
        configured("Choose one of your recipes", crate::keymap::Action::Recipes),
        configured("Put sudo before the command (or the last one)", crate::keymap::Action::Sudo),
        Entry { title: "Run a command again every few seconds".into(), how: "brash-every".into(), action: Line("brash-every 5 ".into()), seen: Vec::new() },
        Entry { title: "Give a long command a short name (alias)".into(), how: "brash-alias".into(), action: Line("brash-alias ".into()), seen: Vec::new() },
        Entry { title: "Tell me when a command ends".into(), how: "brash-notify".into(), action: Line("brash-notify ".into()), seen: Vec::new() },
        run("Take the tour of brash", "brash-tour"),
        run("Choose a few settings, with examples", "brash-config"),
        run("Choose a theme", "brash-themes"),
        run("Update brash", "brash-update"),
    ];
    all.extend(recipes.iter().map(|r| Entry { title: format!("{}: {}", r.name, r.command), how: "recipe".into(), action: Line(crate::recipes::with_holes(&r.command)), seen: Vec::new() }));
    all
}

impl Palette {
    pub fn new(recipes: &[crate::recipes::Recipe], keys: &crate::keymap::Keymap) -> Palette {
        let entries = entries(recipes, keys);
        let shown = (0..entries.len()).collect();
        Palette { query: String::new(), entries, shown, selected: 0, verb: "do it", preview: None }
    }

    /// A list of `entries`, with something already written to find them.
    pub fn of(entries: Vec<Entry>, query: &str, verb: &'static str) -> Palette {
        let mut p = Palette { query: query.to_string(), entries, shown: Vec::new(), selected: 0, verb, preview: None };
        p.search();
        p
    }

    /// The things in `lines` (the newest first), to put one on the line.
    pub fn picker(lines: &[String]) -> Palette {
        let entries: Vec<Entry> = things(lines).into_iter().map(|t| Entry { title: t.clone(), how: String::new(), action: Action::Insert(t), seen: Vec::new() }).collect();
        let shown = (0..entries.len()).collect();
        Palette { query: String::new(), entries, shown, selected: 0, verb: "take it", preview: None }
    }

    /// Say what to show of the one chosen, of this kind of list (`preview_argv`).
    pub fn with_preview(mut self, kind: crate::chooser::Kind) -> Palette {
        self.preview = Some(Preview { kind, slot: Default::default(), asked: String::new(), turn: 0 });
        self
    }

    /// Branches, processes or containers (what goes on the line, and what is known of it),
    /// those that have what was already written.
    pub fn chooser(found: &[(String, String)], query: &str) -> Palette {
        let widest = found.iter().map(|f| f.0.chars().count()).max().unwrap_or(0).min(32);
        let entries: Vec<Entry> = found.iter().map(|(value, about)| Entry { title: format!("{value:<widest$}  {about}"), how: String::new(), action: Action::Insert(value.clone()), seen: Vec::new() }).collect();
        let mut p = Palette { query: query.to_string(), entries, shown: Vec::new(), selected: 0, verb: "take it", preview: None };
        p.search();
        p
    }

    /// What can be done with a word of the output (a right click): a file, a directory, a web
    /// address, an IP address or a commit. `None`: it is nothing of that.
    pub fn for_word(word: &str, cwd: &str) -> Option<Palette> {
        let q = |s: &str| format!("'{}'", s.replace('\'', "'\\''"));
        let text = crate::links::copyable(word, cwd)?;
        let item = |title: &str, how: String, action: Action| Entry { title: title.to_string(), how, action, seen: Vec::new() };
        let mut entries = Vec::new();
        let opener = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
        match crate::links::read(&text, cwd) {
            Some(crate::links::Link::Url(url)) => {
                entries.push(item("open in the browser", String::new(), Action::Run(format!("{opener} {} >/dev/null 2>&1", q(&url)))));
                entries.push(item("see its headers", "curl -I".into(), Action::Run(format!("curl -sSI {}", q(&url)))));
            }
            Some(crate::links::Link::File { path, .. }) => {
                let dir = path.parent().map(|d| d.display().to_string()).unwrap_or_default();
                let file = path.display().to_string();
                entries.push(item("edit it", "$EDITOR".into(), Action::Line(format!("${{EDITOR:-vi}} {}", q(&file)))));
                entries.push(item("see its first lines", "head".into(), Action::Run(format!("head -n 40 {}", q(&file)))));
                entries.push(item("details", "ls -l".into(), Action::Run(format!("ls -l {}", q(&file)))));
                entries.push(item("go to its directory", "cd".into(), Action::Run(format!("cd {}", q(&dir)))));
            }
            None => {
                let name = text.split_once(':').map_or(text.as_str(), |(h, _)| h);
                let path = if let (Some(rest), Some(home)) = (text.strip_prefix("~/"), dirs::home_dir()) { home.join(rest) } else { std::path::Path::new(cwd).join(&text) };
                let is_ip = name.split('.').count() == 4 && name.split('.').all(|p| p.parse::<u8>().is_ok());
                let hex = text.len() >= 7 && text.len() <= 40 && text.chars().all(|c| c.is_ascii_hexdigit());
                if path.is_dir() {
                    entries.push(item("go there", "cd".into(), Action::Run(format!("cd {}", q(&path.display().to_string())))));
                    entries.push(item("list it", "ls -l".into(), Action::Run(format!("ls -l {}", q(&path.display().to_string())))));
                } else if is_ip {
                    entries.push(item("ping it", "ping -c 3".into(), Action::Run(format!("ping -c 3 {}", q(name)))));
                    entries.push(item("connect with ssh", "ssh".into(), Action::Line(format!("ssh {name}"))));
                } else if hex && crate::links::git_hash_exists(&text, cwd) {
                    entries.push(item("see the commit", "git show".into(), Action::Run(format!("git show --stat {}", q(&text)))));
                }
            }
        }
        let shown: String = text.chars().take(40).collect();
        entries.push(item(&format!("copy {shown}"), String::new(), Action::Copy(text)));
        let shown = (0..entries.len()).collect();
        Some(Palette { query: String::new(), entries, shown, selected: 0, verb: "do it", preview: None })
    }

    /// What can be done with the jobs of the shell.
    pub fn jobs(jobs: &[crate::session::Job]) -> Palette {
        let mut entries = Vec::new();
        for j in jobs {
            let n = j.number;
            let what = format!("[{n}] {}  {}", if j.stopped { "stopped" } else { "running" }, j.command);
            entries.push(Entry { title: format!("bring to the front   {what}"), how: format!("fg %{n}"), action: Action::Run(format!("fg %{n}")), seen: Vec::new() });
            if j.stopped {
                entries.push(Entry { title: format!("go on behind       {what}"), how: format!("bg %{n}"), action: Action::Run(format!("bg %{n}")), seen: Vec::new() });
            }
            entries.push(Entry { title: format!("end it              {what}"), how: format!("kill %{n}"), action: Action::Run(format!("kill %{n}")), seen: Vec::new() });
        }
        let shown = (0..entries.len()).collect();
        Palette { query: String::new(), entries, shown, selected: 0, verb: "do it", preview: None }
    }

    /// The panes of tmux, to go to one.
    pub fn panes(all: &[crate::tmux::Row]) -> Palette {
        let entries: Vec<Entry> = all.iter().map(|r| Entry { title: r.text.clone(), how: r.when.clone(), action: Action::Pane(r.pane.clone()), seen: Vec::new() }).collect();
        let shown = (0..entries.len()).collect();
        Palette { query: String::new(), entries, shown, selected: 0, verb: "go there", preview: None }.with_preview(crate::chooser::Kind::Pane)
    }

    /// The recipes you keep, to put one on the line (its `{{holes}}` are filled with Tab).
    pub fn recipes(all: &[crate::recipes::Recipe]) -> Palette {
        let entries: Vec<Entry> = all.iter().map(|r| Entry { title: r.name.clone(), how: r.command.clone(), action: Action::Line(crate::recipes::with_holes(&r.command)), seen: Vec::new() }).collect();
        let shown = (0..entries.len()).collect();
        Palette { query: String::new(), entries, shown, selected: 0, verb: "put it on the line", preview: None }
    }

    /// Those that have every word of what is typed.
    pub fn search(&mut self) {
        let words: Vec<String> = self.query.split_whitespace().map(str::to_lowercase).collect();
        self.shown = (0..self.entries.len())
            .filter(|&i| {
                let text = format!("{} {}", self.entries[i].title, self.entries[i].how).to_lowercase();
                words.iter().all(|w| text.contains(w.as_str()))
            })
            .collect();
        self.selected = 0;
    }

    /// The value that is chosen, if it is one to put on the line.
    pub fn chosen_value(&self) -> Option<&str> {
        match &self.entry(self.selected)?.action {
            Action::Insert(v) | Action::Pane(v) => Some(v),
            _ => None,
        }
    }

    /// What is shown of the one chosen: always `PREVIEW_ROWS` lines in a list that has a preview,
    /// so the box does not move while walking through it. Until the answer for the one chosen is
    /// there, what was shown before stays.
    pub fn preview_lines(&self) -> Vec<String> {
        let Some(pv) = &self.preview else {
            // (as many rows for all of them: the box does not move)
            let most = self.entries.iter().map(|e| e.seen.len()).max().unwrap_or(0);
            let mut lines = self.entry(self.selected).map(|e| e.seen.clone()).unwrap_or_default();
            lines.resize(most, String::new());
            return lines;
        };
        let mut lines = match self.chosen_value() {
            Some(_) => pv.slot.lock().unwrap_or_else(|e| e.into_inner()).1.clone(),
            None => Vec::new(),
        };
        lines.resize(PREVIEW_ROWS, String::new());
        lines
    }

    /// Ask for the preview of what is chosen now, if it is not the one already asked.
    pub fn update_preview(&mut self, cwd: &str) {
        let Some(value) = self.chosen_value().map(String::from) else { return };
        let Some(pv) = self.preview.as_mut() else { return };
        if pv.asked == value {
            return;
        }
        pv.asked = value.clone();
        pv.turn += 1;
        let turn = pv.turn;
        let Some(argv) = crate::chooser::preview_argv(&pv.kind, &value, cwd) else {
            *pv.slot.lock().unwrap_or_else(|e| e.into_inner()) = (turn, Vec::new());
            return;
        };
        let (slot, cwd) = (pv.slot.clone(), cwd.to_string());
        std::thread::spawn(move || {
            let lines = crate::chooser::preview_run(&argv, &cwd, PREVIEW_ROWS, std::time::Duration::from_millis(1500));
            let mut s = slot.lock().unwrap_or_else(|e| e.into_inner());
            // (a slow answer must not take the place of a later one)
            if turn > s.0 {
                *s = (turn, lines);
            }
            drop(s);
            crate::wake::wake();
        });
    }

    pub fn entry(&self, i: usize) -> Option<&Entry> {
        self.entries.get(*self.shown.get(i)?)
    }

    pub fn step(&mut self, down: bool) {
        self.selected = if down { (self.selected + 1).min(self.shown.len().saturating_sub(1)) } else { self.selected.saturating_sub(1) };
    }
}

/// The lines of the preview.
const PREVIEW_ROWS: usize = 6;

/// The most things offered.
const MOST: usize = 3000;

/// The words of `lines` that may be wanted again (paths, names, hashes, numbers...), each once,
/// without the punctuation around them. The value of a `name=value` comes too.
fn things(lines: &[String]) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for line in lines {
        for word in line.split_whitespace() {
            let trimmed = word.trim_start_matches(|c: char| "\"'`([{<,;|".contains(c)).trim_end_matches(|c: char| "\"'`)]}>,;|:.".contains(c));
            let value = trimmed.split_once('=').map(|(_, v)| v.trim_matches(|c: char| "\"'".contains(c)));
            // (of `name="value"`, only the value is whole)
            let whole = (!trimmed.contains("=\"") && !trimmed.contains("='")).then_some(trimmed);
            for thing in [whole, value].into_iter().flatten() {
                if thing.chars().count() >= 2 && thing.chars().any(char::is_alphanumeric) && seen.insert(thing.to_string()) {
                    out.push(thing.to_string());
                }
            }
            if out.len() >= MOST {
                return out;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_things_of_the_output() {
        let lines = ["error: see (src/ui.rs:42).".to_string(), "id=\"abc123\" ◆ ❯ x src/ui.rs:42".to_string()];
        assert_eq!(things(&lines), ["error", "see", "src/ui.rs:42", "abc123"]);
    }

    #[test]
    fn the_preview_keeps_its_height_and_what_it_showed() {
        let found = [("a".to_string(), String::new()), ("b".to_string(), String::new())];
        let mut p = Palette::chooser(&found, "").with_preview(crate::chooser::Kind::Branch(crate::chooser::Scope::All));
        assert_eq!(p.preview_lines(), vec![String::new(); PREVIEW_ROWS]);
        *p.preview.as_ref().unwrap().slot.lock().unwrap() = (1, vec!["first".into()]);
        p.step(true);
        // the answer for `b` is not there yet
        assert_eq!(p.preview_lines().len(), PREVIEW_ROWS);
        assert_eq!(p.preview_lines()[0], "first");
    }

    #[test]
    fn found_by_any_of_its_words() {
        let recipes = crate::recipes::parse("dsh = docker exec -it {{box}} bash");
        let mut p = Palette::new(&recipes, &crate::keymap::Keymap::default());
        p.query = "history".into();
        p.search();
        assert_eq!(p.entry(0).map(|e| e.how.as_str()), Some("Ctrl+R"));
        p.query = "docker dsh".into();
        p.search();
        assert_eq!(p.entry(0).map(|e| e.action.clone()), Some(Action::Line("docker exec -it ‹box› bash".into())));
        p.query = "nothing at all".into();
        p.search();
        assert!(p.entry(0).is_none());
    }
}

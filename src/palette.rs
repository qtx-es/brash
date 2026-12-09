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
}

#[derive(Debug)]
pub struct Entry {
    pub title: String,
    /// the key or the command that does the same
    pub how: String,
    pub action: Action,
}

pub struct Palette {
    pub query: String,
    entries: Vec<Entry>,
    /// those that match, as positions in `entries`
    pub shown: Vec<usize>,
    pub selected: usize,
    /// what `Enter` does, to say it
    pub verb: &'static str,
}

fn entries(recipes: &[crate::recipes::Recipe], keys: &crate::keymap::Keymap) -> Vec<Entry> {
    use Action::*;
    let key = |title: &str, how: &str, code, mods| Entry { title: title.into(), how: how.into(), action: Key(code, mods) };
    let run = |title: &str, command: &str| Entry { title: title.into(), how: command.into(), action: Run(command.into()) };
    let (none, ctrl, alt) = (KeyModifiers::NONE, KeyModifiers::CONTROL, KeyModifiers::ALT);
    let configured = |title: &str, a: crate::keymap::Action| Entry { title: title.into(), how: keys.label(a), action: Do(a) };
    let mut all = vec![
        key("Search the history", "Ctrl+R", KeyCode::Char('r'), ctrl),
        key("Search the output", "Alt+/", KeyCode::Char('/'), alt),
        key("Command blocks: copy, fold, compare, share", "Ctrl+Up", KeyCode::Up, ctrl),
        key("Change the bar", "Shift+Tab", KeyCode::BackTab, none),
        key("Clear the screen", "Ctrl+L", KeyCode::Char('l'), ctrl),
        Entry { title: "Edit the line in your editor".into(), how: "Ctrl+X Ctrl+E".into(), action: Edit },
        key("Take something from the output", "Alt+O", KeyCode::Char('o'), alt),
        run("See the last output as a table", "brash-table"),
        key("What the options on the line do", "Alt+H", KeyCode::Char('h'), alt),
        run("Compare outputs side by side", "brash-side"),
        Entry { title: "Decode a timestamp, base64 or a JWT".into(), how: "brash-decode".into(), action: Line("brash-decode ".into()) },
        run("See the last output as a JSON tree", "brash-json"),
        key("Open the next file:line of an error", "Alt+E", KeyCode::Char('e'), alt),
        Entry { title: "Give the last output to a command".into(), how: "| command".into(), action: Line("| ".into()) },
        run("Keep the last output above the bar", "brash-pin"),
        run("Let go what is pinned", "brash-unpin"),
        Entry { title: "Save the session: script, Markdown or recording".into(), how: "brash-save".into(), action: Line("brash-save ".into()) },
        run("Compare the last command with its run before", "brash-diff"),
        run("Save the last command as a picture (SVG)", "brash-share"),
        run("Copy the last command as Markdown", "brash-share md"),
        run("Run the last command again when files change", "brash-watch"),
        Entry { title: "Keep a recipe, with {{holes}} to fill".into(), how: "recipe add".into(), action: Line("recipe add ".into()) },
        Entry { title: "Go to a directory you use".into(), how: "z".into(), action: Line("z ".into()) },
        configured("Back to the directory before", crate::keymap::Action::CdBack),
        configured("Forward to the directory after", crate::keymap::Action::CdForward),
        configured("Put an environment variable on the line", crate::keymap::Action::Variables),
        configured("Show the jobs in the background", crate::keymap::Action::Jobs),
        Entry { title: "Run a command again every few seconds".into(), how: "brash-every".into(), action: Line("brash-every 5 ".into()) },
        Entry { title: "Give a long command a short name (alias)".into(), how: "brash-alias".into(), action: Line("brash-alias ".into()) },
        Entry { title: "Tell me when a command ends".into(), how: "brash-notify".into(), action: Line("brash-notify ".into()) },
        run("Take the tour of brash", "brash-tour"),
        run("Choose a theme", "brash-themes"),
        run("Update brash", "brash-update"),
    ];
    all.extend(recipes.iter().map(|r| Entry { title: format!("{}: {}", r.name, r.command), how: "recipe".into(), action: Line(crate::recipes::with_holes(&r.command)) }));
    all
}

impl Palette {
    pub fn new(recipes: &[crate::recipes::Recipe], keys: &crate::keymap::Keymap) -> Palette {
        let entries = entries(recipes, keys);
        let shown = (0..entries.len()).collect();
        Palette { query: String::new(), entries, shown, selected: 0, verb: "do it" }
    }

    /// The things in `lines` (the newest first), to put one on the line.
    pub fn picker(lines: &[String]) -> Palette {
        let entries: Vec<Entry> = things(lines).into_iter().map(|t| Entry { title: t.clone(), how: String::new(), action: Action::Insert(t) }).collect();
        let shown = (0..entries.len()).collect();
        Palette { query: String::new(), entries, shown, selected: 0, verb: "take it" }
    }

    /// Branches, processes or containers (what goes on the line, and what is known of it),
    /// those that have what was already written.
    pub fn chooser(found: &[(String, String)], query: &str) -> Palette {
        let widest = found.iter().map(|f| f.0.chars().count()).max().unwrap_or(0).min(32);
        let entries: Vec<Entry> = found.iter().map(|(value, about)| Entry { title: format!("{value:<widest$}  {about}"), how: String::new(), action: Action::Insert(value.clone()) }).collect();
        let mut p = Palette { query: query.to_string(), entries, shown: Vec::new(), selected: 0, verb: "take it" };
        p.search();
        p
    }

    /// What can be done with the jobs of the shell.
    pub fn jobs(jobs: &[crate::session::Job]) -> Palette {
        let mut entries = Vec::new();
        for j in jobs {
            let n = j.number;
            let what = format!("[{n}] {}  {}", if j.stopped { "stopped" } else { "running" }, j.command);
            entries.push(Entry { title: format!("bring to the front   {what}"), how: format!("fg %{n}"), action: Action::Run(format!("fg %{n}")) });
            if j.stopped {
                entries.push(Entry { title: format!("go on behind       {what}"), how: format!("bg %{n}"), action: Action::Run(format!("bg %{n}")) });
            }
            entries.push(Entry { title: format!("end it              {what}"), how: format!("kill %{n}"), action: Action::Run(format!("kill %{n}")) });
        }
        let shown = (0..entries.len()).collect();
        Palette { query: String::new(), entries, shown, selected: 0, verb: "do it" }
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

    pub fn entry(&self, i: usize) -> Option<&Entry> {
        self.entries.get(*self.shown.get(i)?)
    }

    pub fn step(&mut self, down: bool) {
        self.selected = if down { (self.selected + 1).min(self.shown.len().saturating_sub(1)) } else { self.selected.saturating_sub(1) };
    }
}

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

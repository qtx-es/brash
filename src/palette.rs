//! The palette (`Alt+P` or `F1`): what brash can do, each with its key, found by typing. And your
//! recipes.

use crossterm::event::{KeyCode, KeyModifiers};

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    /// as if the key were pressed
    Key(KeyCode, KeyModifiers),
    /// put this on the line
    Line(String),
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
}

fn entries(recipes: &[crate::recipes::Recipe]) -> Vec<Entry> {
    use Action::*;
    let key = |title: &str, how: &str, code, mods| Entry { title: title.into(), how: how.into(), action: Key(code, mods) };
    let run = |title: &str, command: &str| Entry { title: title.into(), how: command.into(), action: Run(command.into()) };
    let (none, ctrl, alt) = (KeyModifiers::NONE, KeyModifiers::CONTROL, KeyModifiers::ALT);
    let mut all = vec![
        key("Search the history", "Ctrl+R", KeyCode::Char('r'), ctrl),
        key("Search the output", "Alt+/", KeyCode::Char('/'), alt),
        key("Command blocks: copy, fold, compare, share", "Ctrl+Up", KeyCode::Up, ctrl),
        key("Change the bar", "Shift+Tab", KeyCode::BackTab, none),
        key("Clear the screen", "Ctrl+L", KeyCode::Char('l'), ctrl),
        run("Compare the last command with its run before", "brash-diff"),
        run("Save the last command as a picture (SVG)", "brash-share"),
        run("Copy the last command as Markdown", "brash-share md"),
        run("Run the last command again when files change", "brash-watch"),
        Entry { title: "Keep a recipe, with {{holes}} to fill".into(), how: "recipe add".into(), action: Line("recipe add ".into()) },
        Entry { title: "Go to a directory you use".into(), how: "z".into(), action: Line("z ".into()) },
        run("Choose a theme", "brash-themes"),
        run("Update brash", "brash-update"),
    ];
    all.extend(recipes.iter().map(|r| Entry { title: format!("{}: {}", r.name, r.command), how: "recipe".into(), action: Line(crate::recipes::with_holes(&r.command)) }));
    all
}

impl Palette {
    pub fn new(recipes: &[crate::recipes::Recipe]) -> Palette {
        let entries = entries(recipes);
        let shown = (0..entries.len()).collect();
        Palette { query: String::new(), entries, shown, selected: 0 }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn found_by_any_of_its_words() {
        let recipes = crate::recipes::parse("dsh = docker exec -it {{box}} bash");
        let mut p = Palette::new(&recipes);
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

//! Notes on what ran (`brash-note`, `n` on a block): “this is the one that fixed nginx”. A note is seen under its block and
//! next to the command in the history panel, that finds it by its words too.
//!
//! They are kept in a file beside the history (`~/.brash_history.notes`), private like it: a line for each, the last one of a
//! command being the one that counts (empty: it was taken away).

use std::collections::HashMap;

use crate::app::App;

#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    /// when it was written, in seconds since 1970
    pub at: u64,
    pub cwd: String,
    pub text: String,
    pub command: String,
}

impl Note {
    fn line(&self) -> Option<String> {
        let clean = |s: &str| !s.contains(['\t', '\n', '\r']);
        (clean(&self.cwd) && clean(&self.text) && !self.command.contains('\r')).then(|| format!("{}\t{}\t{}\t{}", self.at, self.cwd, self.text, self.command))
    }

    fn parse(line: &str) -> Option<Note> {
        // the command comes last: it may have tabs of its own
        let mut f = line.splitn(4, '\t');
        Some(Note { at: f.next()?.parse().ok()?, cwd: f.next()?.to_string(), text: f.next()?.to_string(), command: f.next()?.to_string() })
    }
}

/// The last note of each command, the newest first.
fn standing(lines: &[String]) -> Vec<Note> {
    let mut seen = std::collections::HashSet::new();
    lines.iter().rev().filter_map(|l| Note::parse(l)).filter(|n| seen.insert(n.command.clone())).filter(|n| !n.text.is_empty()).collect()
}

/// What was written, without the quotes around it, and in one line.
fn plain(text: &str) -> String {
    let text = text.trim();
    let bare = ['"', '\''].iter().find_map(|q| text.strip_prefix(*q)?.strip_suffix(*q)).unwrap_or(text);
    bare.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl App {
    /// The note of each command that has one.
    pub(crate) fn notes(&self) -> HashMap<String, String> {
        standing(&self.history_store().notes().load()).into_iter().map(|n| (n.command, n.text)).collect()
    }

    /// `n` on block `i`: the line is ready to write the note, or to change the one it has.
    pub fn begin_note(&mut self, i: usize) {
        let Some(b) = self.blocks.get(i) else { return };
        let line = format!("brash-note {}", b.note.as_deref().unwrap_or_default());
        self.note_on = Some(self.blocks.number(i));
        self.take_command(&line);
    }

    /// `brash-note [-d | TEXT]`. `None`: it is done, and seen on the block.
    pub(crate) fn note_command(&mut self, rest: &str) -> Result<Option<Vec<String>>, String> {
        let on = self.note_on.take().and_then(|n| self.blocks.numbered(n));
        // (alone it lists them, unless it was being written about one: then that one loses it)
        if rest.is_empty() && on.is_none() {
            return self.list_notes().map(Some);
        }
        let i = on.or_else(|| self.last_block()).ok_or("there is no command to write about")?;
        let text = if matches!(rest, "-d" | "--delete") { String::new() } else { plain(rest) };
        let Some(command) = self.blocks.get(i).map(|b| b.command.clone()) else { return Err("that command is no longer remembered".into()) };
        // a command that the history does not have (typed after a space) is not written in this file either
        let kept = self.cmd_history.contains(&command);
        if kept {
            let note = Note { at: crate::recall::now(), cwd: self.cwd.clone(), text: text.clone(), command: command.clone() };
            if let Some(line) = note.line() {
                self.history_store().notes().append(&line);
            }
        }
        let shown: String = crate::multiline::one_line(&command).chars().take(40).collect();
        self.show_toast(match (text.is_empty(), kept) {
            (true, _) => format!("no note now: {shown}"),
            (_, true) => format!("note kept: {shown}"),
            (_, false) => format!("only on the screen: the history does not have {shown}"),
        });
        // (what is waiting to be written goes before: the main loop puts it in its place)
        self.noting = Some((self.blocks.number(i), text));
        Ok(None)
    }

    fn list_notes(&self) -> Result<Vec<String>, String> {
        let all = standing(&self.history_store().notes().load());
        if all.is_empty() {
            return Err("there are no notes: brash-note TEXT writes one about the last command (n on a block, about that one)".into());
        }
        let mut hider = crate::secrets::Hider::new(self.config.hide_secrets);
        let now = crate::recall::now();
        Ok(all
            .iter()
            .flat_map(|n| {
                let age = crate::panel::age(now.saturating_sub(n.at));
                [format!("\x1b[1m✎ {}\x1b[0m", n.text), format!("  {}  \x1b[2m· {age}\x1b[0m", hider.text(&crate::multiline::one_line(&n.command)))]
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(at: u64, text: &str, command: &str) -> Note {
        Note { at, cwd: "/w".into(), text: text.into(), command: command.into() }
    }

    #[test]
    fn a_note_is_written_and_read_back() {
        let n = note(5, "the one that fixed nginx", "printf 'a\tb'");
        assert_eq!(Note::parse(&n.line().unwrap()), Some(n));
        assert_eq!(Note::parse("garbage"), None);
        assert_eq!(note(1, "two\nlines", "ls").line(), None);
    }

    #[test]
    fn the_last_note_of_a_command_is_the_one_that_counts() {
        let lines: Vec<String> = [note(1, "old", "a"), note(2, "b's", "b"), note(3, "new", "a"), note(4, "", "b")].iter().filter_map(Note::line).collect();
        assert_eq!(standing(&lines), [note(3, "new", "a")]);
    }

    #[test]
    fn the_quotes_around_it_are_not_of_it() {
        assert_eq!(plain(" \"it's  this one\" "), "it's this one");
        assert_eq!(plain("it's this"), "it's this");
        assert_eq!(plain("\""), "\"");
    }
}

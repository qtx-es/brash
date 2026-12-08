//! The commands of brash that work on what ran (`brash-diff`, `brash-share`, `brash-watch`,
//! `recipe`), the palette and what is offered after a failure.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::app::App;
use crate::palette::Action;

/// The most lines of output looked at to guess what you meant.
const LOOKED_AT: usize = 60;
/// The most lines of output `Alt+O` takes things from.
const PICKED_FROM: usize = 500;

impl App {
    /// The block of the last command that is not one of these.
    fn last_block(&self) -> Option<usize> {
        (0..self.blocks.len()).rev().find(|&i| self.blocks.get(i).is_some_and(|b| !b.command.starts_with("brash-") && !b.command.starts_with("recipe")))
    }

    /// What changed in the output of block `i` since the run before of the same command.
    pub(crate) fn diff_block(&self, i: usize) -> Result<Vec<String>, String> {
        let command = &self.blocks.get(i).ok_or("there is no command to compare")?.command;
        let before = (0..i).rev().find(|&k| self.blocks.get(k).is_some_and(|b| &b.command == command));
        let before = before.ok_or_else(|| format!("\"{command}\" ran only once here: run it again to compare"))?;
        let text = |k| self.blocks.output(k, &self.history).unwrap_or_default();
        let changes = crate::diff::report(&text(before), &text(i));
        Ok(if changes.is_empty() { vec!["the same output both times".to_string()] } else { changes })
    }

    /// Write block `i` as a picture in the directory, and ask for its text (SVG) to be copied;
    /// returns where.
    pub(crate) fn picture_of_block(&mut self, i: usize) -> Result<String, String> {
        let lines = self.blocks.lines(i, &self.history).ok_or("that command is no longer remembered")?;
        let at = crate::recall::now();
        let path = (0..100)
            .map(|n| std::path::Path::new(&self.cwd).join(if n == 0 { format!("brash-{at}.svg") } else { format!("brash-{at}-{n}.svg") }))
            .find(|p| !p.exists())
            .ok_or("no name left for the picture")?;
        let picture = crate::share::svg(&lines);
        std::fs::write(&path, &picture).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        self.clipboard = Some(("the picture (SVG)", picture));
        Ok(path.to_string_lossy().to_string())
    }

    pub(crate) fn markdown_of_block(&self, i: usize) -> Option<String> {
        let b = self.blocks.get(i)?;
        Some(crate::share::markdown(&b.command, &self.blocks.output(i, &self.history).unwrap_or_default()))
    }

    /// The table in what block `i` printed.
    pub(crate) fn table_of_block(&self, i: usize) -> Result<crate::table::Table, String> {
        let output = self.blocks.output(i, &self.history).ok_or("that command left no output")?;
        crate::table::parse(&output).ok_or_else(|| "there are no columns in that output".to_string())
    }

    /// `brash-diff`, `brash-share`, `brash-watch`, `brash-table`, `brash-tour` and `recipe`: true if `line` was one of them.
    pub(crate) fn own_command(&mut self, line: &str) -> bool {
        let (name, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let rest = rest.trim();
        let said: Result<Vec<String>, String> = match name {
            "brash-diff" => self.last_block().ok_or_else(|| "there is no command to compare".to_string()).and_then(|i| self.diff_block(i)),
            "brash-share" => match (rest, self.last_block()) {
                (_, None) => Err("there is no command to share".to_string()),
                ("" | "svg", Some(i)) => self.picture_of_block(i).map(|p| vec![format!("written: {p}")]),
                ("md" | "markdown", Some(i)) => {
                    let text = self.markdown_of_block(i).unwrap_or_default();
                    self.clipboard = Some(("Markdown", text));
                    Ok(vec!["copied as Markdown".to_string()])
                }
                _ => Err("brash-share [svg|md]".to_string()),
            },
            "brash-watch" => return self.start_watch(rest),
            "brash-tour" if rest.is_empty() => {
                self.tour = true;
                return true;
            }
            "brash-table" => {
                let found = match rest {
                    "" => self.last_block().ok_or_else(|| "there is no command to look at".to_string()).and_then(|i| self.table_of_block(i)),
                    file => std::fs::read_to_string(std::path::Path::new(&self.cwd).join(file))
                        .map_err(|e| format!("cannot read {file}: {e}"))
                        .and_then(|text| crate::table::parse(&text).ok_or_else(|| format!("there are no columns in {file}"))),
                };
                match found {
                    Ok(table) => {
                        self.table = Some(table);
                        return true;
                    }
                    Err(e) => Err(e),
                }
            }
            // (yours, if you have one, wins)
            "recipe" if !crate::executor::is_alias("recipe") && !crate::session::has_name("recipe") && !crate::completion::on_path("recipe") => match self.recipe(rest) {
                Ok(Some(lines)) => Ok(lines),
                Ok(None) => return true, // it went to the line
                Err(e) => Err(e),
            },
            _ => return false,
        };
        let code = said.is_err() as i32;
        let lines = said.unwrap_or_else(|e| vec![format!("{name}: {e}")]);
        self.say(line, lines, code);
        true
    }

    /// `recipe`, `recipe NAME`, `recipe add NAME COMMAND`, `recipe rm NAME`. `Ok(None)`: the
    /// recipe is on the line, to fill.
    fn recipe(&mut self, args: &str) -> Result<Option<Vec<String>>, String> {
        let path = crate::recipes::path().ok_or("there is no home directory")?;
        let (first, rest) = args.split_once(char::is_whitespace).unwrap_or((args, ""));
        let rest = rest.trim();
        let failed = |e: std::io::Error| format!("cannot write {}: {e}", path.display());
        match first {
            "" => {
                let all = crate::recipes::load(&path);
                Ok(Some(if all.is_empty() {
                    vec!["no recipes yet: recipe add NAME command with {{holes}}".to_string()]
                } else {
                    all.iter().map(|r| format!("{:<12} {}", r.name, r.command)).collect()
                }))
            }
            "add" => {
                let (name, command) = rest.split_once(char::is_whitespace).ok_or("recipe add NAME COMMAND")?;
                if name.contains('=') {
                    return Err("a name cannot have `=`".into());
                }
                crate::recipes::save(&path, name, Some(command.trim())).map_err(failed)?;
                Ok(Some(vec![format!("kept: `recipe {name}` puts it on the line")]))
            }
            "rm" => match crate::recipes::save(&path, rest, None).map_err(failed)? {
                true => Ok(Some(vec![format!("{rest} forgotten")])),
                false => Err(format!("there is no recipe \"{rest}\"")),
            },
            name => {
                let all = crate::recipes::load(&path);
                let r = all.iter().find(|r| r.name == name).ok_or_else(|| format!("there is no recipe \"{name}\""))?;
                self.take_command(&crate::recipes::with_holes(&r.command));
                if let Some(&(from, _)) = crate::recipes::holes(&self.input_chars).first() {
                    self.input_cursor = from;
                }
                Ok(None)
            }
        }
    }

    fn start_watch(&mut self, rest: &str) -> bool {
        if rest == "stop" {
            self.watch = None;
            return true;
        }
        let command = match rest {
            "" => self.last_block().and_then(|i| self.blocks.get(i)).map(|b| b.command.clone()),
            c => Some(c.to_string()),
        };
        let Some(command) = command.filter(|c| !c.starts_with("brash-watch")) else {
            self.say("brash-watch", vec!["brash-watch: there is no command to watch".to_string()], 1);
            return true;
        };
        self.run_command(command.clone());
        self.watch = Some(crate::watch::Watch::new(command, self.cwd.clone()));
        self.show_toast("watching the files · Esc stops");
        true
    }

    /// Run the watched command again if its files changed. Call once per turn of the main loop.
    pub fn tick_watch(&mut self) {
        let idle = !self.is_running() && self.input_chars.is_empty() && self.scroll_off == 0 && self.blocks.selected.is_none() && self.find.is_none() && self.recall.is_none() && self.palette.is_none();
        let Some(watch) = self.watch.as_mut().filter(|_| idle) else { return };
        if watch.due() {
            let command = watch.command.clone();
            let kept = self.watch.take();
            self.run_command(command);
            self.watch = kept;
        }
    }

    /// What the bar says while it watches.
    pub fn watch_hint(&self) -> Option<String> {
        let w = self.watch.as_ref()?;
        (!self.is_running() && self.input_chars.is_empty()).then(|| format!("watching: {} · esc", crate::multiline::one_line(&w.command)))
    }

    /// `Alt+O`: choose something of what was printed, to put it on the line.
    pub(crate) fn open_picker(&mut self) {
        // what the commands printed (not the lines brash puts around), the newest first
        let mut lines: Vec<String> = Vec::new();
        for i in (0..self.blocks.len()).rev() {
            if let Some(output) = self.blocks.output(i, &self.history) {
                lines.extend(output.lines().rev().map(String::from));
            }
            if lines.len() >= PICKED_FROM {
                lines.truncate(PICKED_FROM);
                break;
            }
        }
        self.dismiss_completions();
        self.palette = Some(crate::palette::Palette::picker(&lines));
    }

    /// Put `thing` where the cursor is, apart from the word before and written for the shell.
    pub(crate) fn insert_thing(&mut self, thing: &str) {
        let special = |c: char| c.is_whitespace() || "\"'$&;|<>()`*?[]{}!#\\".contains(c);
        let thing = if thing.contains(special) { crate::completion::escape_path(thing) } else { thing.to_string() };
        let at = self.input_cursor.min(self.input_chars.len());
        let apart = at > 0 && !matches!(self.input_chars[at - 1], ' ' | '\n' | '=' | '/' | '"' | '\'' | ':');
        let text: Vec<char> = if apart { format!(" {thing}") } else { thing }.chars().collect();
        self.input_cursor = at + text.len();
        self.input_chars.splice(at..at, text);
    }

    pub(crate) fn open_palette(&mut self) {
        let recipes = crate::recipes::path().map(|p| crate::recipes::load(&p)).unwrap_or_default();
        self.dismiss_completions();
        self.palette = Some(crate::palette::Palette::new(&recipes));
    }

    /// A key while the palette is open. A key to act on as if it had been pressed, if that is
    /// what was chosen.
    pub fn palette_key(&mut self, key: KeyEvent) -> Option<KeyEvent> {
        let palette = self.palette.as_mut()?;
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Up => palette.step(false),
            KeyCode::Down => palette.step(true),
            KeyCode::Char('p') if ctrl => palette.step(false),
            KeyCode::Char('n') if ctrl => palette.step(true),
            KeyCode::Char('c' | 'g') if ctrl => self.palette = None,
            KeyCode::Esc | KeyCode::F(1) => self.palette = None,
            KeyCode::Backspace => {
                palette.query.pop();
                palette.search();
            }
            KeyCode::Char(c) if !ctrl && !key.modifiers.contains(KeyModifiers::ALT) => {
                palette.query.push(c);
                palette.search();
            }
            KeyCode::Enter | KeyCode::Tab => {
                let action = palette.entry(palette.selected).map(|e| e.action.clone());
                self.palette = None;
                match action? {
                    Action::Key(code, mods) => return Some(KeyEvent::new(code, mods)),
                    Action::Line(text) => {
                        self.take_command(&text);
                        if let Some(&(from, _)) = crate::recipes::holes(&self.input_chars).first() {
                            self.input_cursor = from;
                        }
                    }
                    Action::Run(command) => self.run_command(command),
                    Action::Insert(thing) => self.insert_thing(&thing),
                    Action::Edit => self.edit = Some(crate::editor::Edit::Line),
                }
            }
            _ => {}
        }
        None
    }

    /// After a command that failed, offer what it may have meant.
    pub(crate) fn suggest(&mut self, code: i32, from: usize) {
        if !self.config.suggest || code == 0 {
            return;
        }
        let skip = from.saturating_sub(self.blocks.base);
        let lines: Vec<String> = self.history.iter().chain(&self.scrollback).skip(skip).map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect()).collect();
        let output = lines[lines.len().saturating_sub(LOOKED_AT)..].join("\n");
        let names = if code == 127 { crate::completion::command_names() } else { Vec::new() };
        self.suggestion = crate::suggest::after(&self.running_command, code, &output, &names, &self.cmd_history);
        if self.suggestion.is_some() {
            self.show_toast("did you mean this? → takes it");
        }
    }
}

//! The commands of brash that work on what ran (`brash-diff`, `brash-share`, `brash-watch`,
//! `recipe`), the palette and what is offered after a failure.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::text::Line;

use crate::app::App;
use crate::palette::Action;

/// The most lines of output looked at to guess what you meant.
const LOOKED_AT: usize = 60;
/// The most lines of output `Alt+O` takes things from.
const PICKED_FROM: usize = 500;

/// What a command printed, kept above the bar (`p` on a block, `brash-pin`).
pub struct Pin {
    pub command: String,
    pub lines: Vec<Line<'static>>,
    /// the command ran again: take what it printed now
    stale: bool,
}

fn own(command: &str) -> bool {
    // (what `brash-grab` brings is output like any other)
    (command.starts_with("brash-") && !command.starts_with("brash-grab ")) || command.starts_with("recipe") || command.starts_with("? ")
}

/// What to add after sharing, if something was hidden.
pub(crate) fn hidden_note(hidden: usize) -> String {
    match hidden {
        0 => String::new(),
        n => format!(" · {n} secret{} hidden", if n == 1 { "" } else { "s" }),
    }
}

impl App {
    /// The block of the last command that is not one of these.
    pub(crate) fn last_block(&self) -> Option<usize> {
        (0..self.blocks.len()).rev().find(|&i| self.blocks.get(i).is_some_and(|b| !own(&b.command)))
    }

    /// What changed in the output of block `i` since the run before of the same command.
    /// The earlier runs of the command of block `i` (the nearest first).
    fn earlier_runs(&self, i: usize) -> Vec<usize> {
        let Some(command) = self.blocks.get(i).map(|b| &b.command) else { return Vec::new() };
        (0..i).rev().filter(|&k| self.blocks.get(k).is_some_and(|b| &b.command == command)).collect()
    }

    /// `brash-diff list`: the earlier runs of the last command, numbered, to compare with `brash-diff N`.
    pub(crate) fn diff_list(&self, i: usize) -> Result<Vec<String>, String> {
        let runs = self.earlier_runs(i);
        if runs.is_empty() {
            return Err("it ran only once here: run it again to compare".to_string());
        }
        let command = &self.blocks.get(i).ok_or("there is no command to compare")?.command;
        let mut out = vec![format!("{} earlier run{} of {command}: brash-diff N compares the last one with it", runs.len(), if runs.len() == 1 { "" } else { "s" })];
        for (n, &k) in runs.iter().enumerate() {
            let b = self.blocks.get(k).ok_or("that run is no longer remembered")?;
            let lines = self.blocks.output(k, &self.history).map_or(0, |o| o.lines().count());
            out.push(format!("  {}  {}  {} · {} line{}", n + 1, if b.ok { "✓" } else { "✗" }, crate::progress::time(b.ms as u64), lines, if lines == 1 { "" } else { "s" }));
        }
        Ok(out)
    }

    /// What changed since the run `back` before this one (1: the one before), of block `i`.
    pub(crate) fn diff_block_with(&self, i: usize, back: usize) -> Result<Vec<String>, String> {
        let command = &self.blocks.get(i).ok_or("there is no command to compare")?.command;
        let runs = self.earlier_runs(i);
        let before = runs.get(back.saturating_sub(1)).copied();
        let before = before.ok_or_else(|| if runs.is_empty() { format!("\"{command}\" ran only once here: run it again to compare") } else { format!("it ran {} time{} before: brash-diff list", runs.len(), if runs.len() == 1 { "" } else { "s" }) })?;
        let text = |k| self.blocks.output(k, &self.history).unwrap_or_default();
        let changes = crate::diff::report(&text(before), &text(i));
        Ok(if changes.is_empty() { vec!["the same output both times".to_string()] } else { changes })
    }

    pub(crate) fn diff_block(&self, i: usize) -> Result<Vec<String>, String> {
        let command = &self.blocks.get(i).ok_or("there is no command to compare")?.command;
        let before = (0..i).rev().find(|&k| self.blocks.get(k).is_some_and(|b| &b.command == command));
        let before = before.ok_or_else(|| format!("\"{command}\" ran only once here: run it again to compare"))?;
        let text = |k| self.blocks.output(k, &self.history).unwrap_or_default();
        let changes = crate::diff::report(&text(before), &text(i));
        Ok(if changes.is_empty() { vec!["the same output both times".to_string()] } else { changes })
    }

    /// Write block `i` as a picture in the directory, and ask for its text (SVG) to be copied;
    /// returns where, and how many secrets were hidden in it.
    pub(crate) fn picture_of_block(&mut self, i: usize) -> Result<(String, usize), String> {
        let mut hider = crate::secrets::Hider::new(self.config.hide_secrets);
        let lines = self.blocks.lines(i, &self.history).ok_or("that command is no longer remembered")?;
        let lines: Vec<Line<'static>> = lines.iter().map(|l| hider.line(l)).collect();
        let at = crate::recall::now();
        let path = (0..100)
            .map(|n| std::path::Path::new(&self.cwd).join(if n == 0 { format!("brash-{at}.svg") } else { format!("brash-{at}-{n}.svg") }))
            .find(|p| !p.exists())
            .ok_or("no name left for the picture")?;
        let picture = crate::share::svg(&lines);
        std::fs::write(&path, &picture).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        self.clipboard = Some(("the picture (SVG)", picture));
        Ok((path.to_string_lossy().to_string(), hider.hidden))
    }

    /// Block `i` as Markdown, and how many secrets were hidden in it.
    pub(crate) fn markdown_of_block(&self, i: usize) -> Option<(String, usize)> {
        let b = self.blocks.get(i)?;
        let mut hider = crate::secrets::Hider::new(self.config.hide_secrets);
        let command = hider.text(&b.command);
        let output = hider.text(&self.blocks.output(i, &self.history).unwrap_or_default());
        Some((crate::share::markdown(&command, &output), hider.hidden))
    }

    /// The JSON in what block `i` printed.
    pub(crate) fn json_of_block(&self, i: usize) -> Result<crate::json::View, String> {
        let output = self.blocks.output(i, &self.history).ok_or("that command left no output")?;
        crate::json::parse(&output).map(crate::json::View::new).ok_or_else(|| "there is no JSON in that output".to_string())
    }

    /// Keep what block `i` printed above the bar, or let it go if it is the one there.
    pub(crate) fn pin_block(&mut self, i: usize) -> Result<bool, String> {
        let command = self.blocks.get(i).ok_or("that command is no longer remembered")?.command.clone();
        let lines = self.blocks.body(i, &self.history).filter(|l| !l.is_empty()).ok_or("that command left no output")?.to_vec();
        self.repaint = true;
        if self.pin.as_ref().is_some_and(|p| p.command == command && p.lines == lines) {
            self.pin = None;
            return Ok(false);
        }
        self.pin = Some(Pin { command, lines, stale: false });
        Ok(true)
    }

    pub(crate) fn pin_is_stale(&mut self, ran: &str) {
        if let Some(pin) = self.pin.as_mut().filter(|p| p.command == ran) {
            pin.stale = true;
        }
    }

    /// What is pinned follows its command. Call when everything printed is in the history.
    pub fn refresh_pin(&mut self) {
        if !self.scrollback.is_empty() || !self.pin.as_ref().is_some_and(|p| p.stale) {
            return;
        }
        let Some(pin) = self.pin.as_mut() else { return };
        pin.stale = false;
        let last = (0..self.blocks.len()).rev().find(|&i| self.blocks.get(i).is_some_and(|b| b.command == pin.command));
        if let Some(lines) = last.and_then(|i| self.blocks.body(i, &self.history)) {
            self.repaint |= pin.lines.len() != lines.len();
            pin.lines = lines.to_vec();
        }
    }

    /// `brash-save FILE`: the marked blocks, or every command that worked.
    /// `brash-win [-d] [-n NAME] [DIR]`: a new tmux window in the directory (this one by default), where tmux starts what it starts.
    fn tmux_window(&mut self, args: &str) -> Result<(), String> {
        const USAGE: &str = "brash-win [-d] [-n NAME] [DIR]: a new tmux window here (-d: without going to it)";
        if std::env::var_os("TMUX").is_none() {
            return Err("brash-win works inside tmux".to_string());
        }
        let mut words = args.split_whitespace();
        let (mut detached, mut name, mut dir) = (false, None, None);
        while let Some(w) = words.next() {
            match w {
                "-d" => detached = true,
                "-n" => name = Some(words.next().ok_or(USAGE)?),
                _ if w.starts_with('-') || dir.is_some() => return Err(USAGE.to_string()),
                _ => dir = Some(w),
            }
        }
        let dir = match dir {
            Some(d) => {
                let home = dirs::home_dir().map(|h| h.to_string_lossy().into_owned()).unwrap_or_default();
                let path = if d == "~" { home } else if let Some(r) = d.strip_prefix("~/") { format!("{home}/{r}") } else { d.to_string() };
                let abs = if path.starts_with('/') { path } else { format!("{}/{path}", self.cwd.trim_end_matches('/')) };
                if !std::path::Path::new(&abs).is_dir() {
                    return Err(format!("{d} is not a directory"));
                }
                abs
            }
            None => self.cwd.clone(),
        };
        let mut argv = vec!["new-window", "-c", &dir];
        if detached {
            argv.push("-d");
        }
        if let Some(n) = name {
            argv.extend(["-n", n]);
        }
        crate::tmux::tmux(&argv).ok_or("tmux did not open the window")?;
        self.show_toast("new tmux window");
        Ok(())
    }

    /// `brash-send [-n] [-o] TARGET [TEXT]`: type TEXT and Enter in another tmux pane (or window); with -o, paste the output of the last command (or of the Nth: `-o TARGET N`).
    fn tmux_send(&mut self, args: &str) -> Result<(), String> {
        const USAGE: &str = "brash-send [-n] TARGET TEXT: type TEXT and Enter in a tmux pane (-n: without Enter); brash-send -o TARGET [N]: paste the output of the last command";
        if std::env::var_os("TMUX").is_none() {
            return Err("brash-send works inside tmux".to_string());
        }
        let (mut rest, mut enter, mut output) = (args.trim_start(), true, false);
        loop {
            if let Some(r) = rest.strip_prefix("-n ") {
                (rest, enter) = (r.trim_start(), false);
            } else if let Some(r) = rest.strip_prefix("-o ") {
                (rest, output) = (r.trim_start(), true);
            } else {
                break;
            }
        }
        let (target, text) = rest.split_once(char::is_whitespace).map_or((rest, ""), |(t, x)| (t, x.trim()));
        if target.is_empty() || target.starts_with('-') || (!output && text.is_empty()) {
            return Err(USAGE.to_string());
        }
        let failed = || format!("tmux could not send to {target} (a pane like %3, 1.2 or work:2.1?)");
        if output {
            let n = if text.is_empty() { 1 } else { text.parse::<usize>().ok().filter(|n| *n > 0).ok_or(USAGE)? };
            let i = (0..self.blocks.len()).rev().filter(|&i| self.blocks.get(i).is_some_and(|b| !own(&b.command))).nth(n - 1).ok_or("there is no such command")?;
            let out = self.blocks.output(i, &self.history).ok_or("that command left no output")?;
            crate::tmux::tmux(&["set-buffer", "-b", "brash-send", "--", &crate::tmux::argument(&out)]).ok_or_else(failed)?;
            crate::tmux::tmux(&["paste-buffer", "-b", "brash-send", "-d", "-t", target]).ok_or_else(failed)?;
        } else {
            crate::tmux::tmux(&["send-keys", "-t", target, "-l", "--", &crate::tmux::argument(text)]).ok_or_else(failed)?;
            if enter {
                crate::tmux::tmux(&["send-keys", "-t", target, "Enter"]).ok_or_else(failed)?;
            }
        }
        self.show_toast(format!("sent to {target}"));
        Ok(())
    }

    /// `Alt+3`: to the window 3 of tmux (`tmux_windows_keys`). False: the key is not that.
    pub(crate) fn window_key(&mut self, key: &KeyEvent) -> bool {
        let KeyCode::Char(c @ '0'..='9') = key.code else { return false };
        if self.config.tmux.keys != Some(key.modifiers) || self.relay.active || crate::tmux::pane().is_none() {
            return false;
        }
        if !crate::tmux::go(&format!(":{c}")) {
            self.show_toast(format!("there is no window {c}"));
        }
        true
    }

    /// The window of tmux at that place of the bar.
    pub(crate) fn window_at(&self, x: u16, y: u16) -> Option<u32> {
        self.window_areas.borrow().iter().find(|(r, _)| x >= r.x && x < r.x + r.width && y == r.y).map(|w| w.1)
    }

    /// A command as the other panes are told of it: without what looks like a password, and only its program if it was typed to be kept out of the history.
    pub(crate) fn told_command(&self, command: &str) -> String {
        self.told(command, self.untold)
    }

    fn told(&self, command: &str, secret: bool) -> String {
        if secret {
            return crate::executor::program_name(command).unwrap_or("command").to_string();
        }
        crate::secrets::Hider::new(self.config.hide_secrets).text(&crate::multiline::one_line(command))
    }

    /// What this brash does, for the other panes (`tmux_state`).
    pub(crate) fn tell_state(&self, title: &mut crate::tmux::Title) {
        if self.config.tmux.state {
            let running = self.is_running().then(|| self.told_command(&self.running_command));
            title.state(running.as_deref(), self.last.map(|l| (l.code, l.ms as u64)), &self.cwd);
        }
    }

    /// `brash-panes`: the panes of tmux with brash, what each runs and how it went.
    fn open_panes(&mut self) -> Result<(), String> {
        let rows = crate::tmux::panes(&self.config.tmux)?;
        if rows.is_empty() {
            return Err("no pane says what it does (tmux_state = 1 in [style], and brash in them)".into());
        }
        self.chooser_saved = Some((self.input_chars.clone(), self.input_cursor));
        self.palette = Some(crate::palette::Palette::panes(&rows));
        Ok(())
    }

    /// `brash-beside COMMAND`: in a pane of tmux beside this one, and its result comes back here.
    fn run_beside(&mut self, line: &str) -> Result<(), String> {
        if crate::tmux::pane().is_none() {
            return Err("brash-beside works inside tmux".into());
        }
        if line.trim().is_empty() {
            return Err("brash-beside COMMAND: run it in a tmux pane beside, and tell here how it went".into());
        }
        let shown = self.told(line.trim(), line.starts_with([' ', '\t']));
        crate::beside::run(line, &shown, &self.cwd, &self.config.tmux, &crate::app::own_path())?;
        self.show_toast(format!("beside: {}", shown.chars().take(60).collect::<String>()));
        Ok(())
    }

    /// `brash-grab TARGET [N]`: what the last command of another pane printed.
    fn grab(&mut self, args: &str) -> Result<Vec<String>, String> {
        const USAGE: &str = "brash-grab TARGET [N]: the output of the last command of another tmux pane (N: the one N-1 before)";
        let own_pane = crate::tmux::pane().ok_or("brash-grab works inside tmux")?;
        let mut words = args.split_whitespace();
        let target = words.next().filter(|t| !t.starts_with('-')).ok_or(USAGE)?;
        let n = words.next().map_or(Ok(1), |w| w.parse::<usize>().ok().filter(|n| *n > 0).ok_or(USAGE))?;
        if words.next().is_some() {
            return Err(USAGE.into());
        }
        let (pane, state) = crate::tmux::pane_of(target).ok_or_else(|| format!("there is no pane {target} (like %3, 1.2 or work:2.1)"))?;
        if pane == own_pane {
            return Err("that is this pane: its output is here already".into());
        }
        let lines = |text: &str| text.lines().map(str::to_string).collect::<Vec<_>>();
        if let Some(said) = state.filter(|s| !s.socket.is_empty()).and_then(|s| crate::grab::ask(&s.socket, n)) {
            let (command, output) = said?;
            self.show_toast(format!("from {target}: {}", command.chars().take(60).collect::<String>()));
            return Ok(lines(&output));
        }
        if n > 1 {
            return Err(format!("{target} has no brash that answers: only what is on its screen can be brought"));
        }
        let from = format!("-{}", self.config.tmux.grab_lines);
        let text = crate::tmux::tmux(&["-u", "capture-pane", "-p", "-J", "-S", &from, "-t", &pane]).ok_or("tmux does not say what is there")?;
        let text = text.lines().map(str::trim_end).collect::<Vec<_>>().join("\n");
        if text.trim().is_empty() {
            return Err(format!("there is nothing on {target}"));
        }
        self.show_toast(format!("from the screen of {target}"));
        Ok(lines(text.trim_matches('\n')))
    }

    /// The output another pane asks for: of the last command (also of the one that runs, as far as it goes) or of one before.
    fn output_to_give(&self, n: usize) -> Result<(String, String), String> {
        let mut n = n;
        let runs = self.is_running() && !self.relay.active;
        if runs {
            if n == 1 {
                let skip = self.running_body.saturating_sub(self.blocks.base);
                let text: Vec<String> = self.history.iter().chain(&self.scrollback).skip(skip).map(|l| crate::look::text_of(l).trim_end().to_string()).collect();
                return Ok((self.told_command(&self.running_command), text.join("\n")));
            }
            n -= 1;
        }
        let last = self.blocks.len().saturating_sub(usize::from(self.is_running()));
        let i = (0..last).rev().filter(|&i| self.blocks.get(i).is_some_and(|b| !own(&b.command))).nth(n - 1).ok_or("there is no such command there")?;
        let command = self.blocks.get(i).map(|b| b.command.clone()).unwrap_or_default();
        let output = self.blocks.output(i, &self.history).ok_or_else(|| format!("{command} left no output"))?;
        Ok((command, output))
    }

    /// What the other panes ask, and how what ran beside went.
    pub(crate) fn tick_tmux(&mut self) {
        // (what was just printed is not in the history yet: in the next turn)
        if self.scrollback.is_empty() || self.is_running() {
            for q in crate::grab::questions() {
                let said = self.output_to_give(q.n);
                q.answer(said);
            }
        }
        for e in crate::beside::ended() {
            let short: String = e.shown.chars().take(60).collect();
            let (ok, text) = match e.result {
                Some((0, ms)) => (true, format!("✓ {short} · {}", crate::progress::time(ms))),
                Some((code, ms)) => (false, format!("✗ {short} · exit {code} · {}", crate::progress::time(ms))),
                None => (false, format!("✗ {short} · its pane was closed")),
            };
            if let (Some((code, ms)), Some(command)) = (e.result, e.command) {
                let run = crate::recall::Run { at: crate::recall::now(), code, ms, branch: String::new(), cwd: e.cwd, command };
                if let Some(line) = run.line() {
                    self.history_store().meta().append(&line);
                }
            }
            let tell = self.config.tmux.tell;
            if tell != crate::tmux::Tell::Output {
                self.show_toast(format!("beside: {text}"));
            }
            if tell != crate::tmux::Tell::Bar {
                let th = crate::theme::colors();
                let style = ratatui::style::Style::default().fg(if ok { th.success } else { th.error });
                self.beside_told.push(ratatui::text::Line::from(ratatui::text::Span::styled(format!("beside: {text}"), style)));
            }
        }
        if !self.is_running() && !self.beside_told.is_empty() {
            self.scrollback.append(&mut self.beside_told);
        }
    }

    /// `brash-copy [-c] [N]`: the output (or with `-c` the command) of the last command, or of the one N-1 before it, to the clipboard.
    fn copy_block(&mut self, args: &str) -> Result<(), String> {
        const USAGE: &str = "brash-copy [-c] [N]: the output of the last command (-c: the command itself; N: the one N-1 before)";
        let (mut command, mut n) = (false, 1usize);
        for w in args.split_whitespace() {
            match w {
                "-c" | "--command" => command = true,
                _ => match w.parse::<usize>() {
                    Ok(k) if k > 0 => n = k,
                    _ => return Err(USAGE.to_string()),
                },
            }
        }
        let i = (0..self.blocks.len()).rev().filter(|&i| self.blocks.get(i).is_some_and(|b| !own(&b.command))).nth(n - 1).ok_or("there is no such command")?;
        if command {
            let text = self.blocks.get(i).map(|b| b.command.clone()).unwrap_or_default();
            self.clipboard = Some(("the command", text));
        } else {
            let text = self.blocks.output(i, &self.history).ok_or("that command left no output")?;
            self.clipboard = Some(("the output", text));
        }
        Ok(())
    }

    fn save_session(&mut self, file: &str) -> Result<Vec<String>, String> {
        let kind = std::path::Path::new(file).extension().and_then(|e| e.to_str()).unwrap_or("");
        if !matches!(kind, "sh" | "md" | "cast") {
            return Err("brash-save FILE.sh, FILE.md or FILE.cast (`x` on a block marks it; with no marks, all that worked)".into());
        }
        let all = || (0..self.blocks.len()).filter_map(|i| self.blocks.get(i).map(|b| (i, b)));
        let mut chosen: Vec<usize> = all().filter(|(_, b)| b.marked).map(|(i, _)| i).collect();
        if chosen.is_empty() {
            chosen = all().filter(|(_, b)| b.ok && !own(&b.command)).map(|(i, _)| i).collect();
        }
        if chosen.is_empty() {
            return Err("there is no command to save".into());
        }
        let mut hider = crate::secrets::Hider::new(self.config.hide_secrets);
        let steps: Vec<crate::save::Step> = chosen
            .iter()
            .filter_map(|&i| {
                let b = self.blocks.get(i)?;
                let command = hider.text(&b.command);
                let output = self.blocks.body(i, &self.history).unwrap_or_default().iter().map(|l| hider.line(l)).collect();
                Some(crate::save::Step { command, output, ms: b.ms })
            })
            .collect();
        let text = match kind {
            "sh" => crate::save::script(&steps),
            "md" => crate::save::markdown(&steps),
            _ => crate::save::cast(&steps, self.term_cols, self.term_rows),
        };
        let path = std::path::Path::new(&self.cwd).join(file);
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        if kind == "sh" {
            std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o777);
        }
        use std::io::Write;
        options.open(&path).and_then(|mut f| f.write_all(text.as_bytes())).map_err(|e| format!("cannot write {file}: {e}"))?;
        let n = steps.len();
        Ok(vec![format!("written: {} ({n} command{}{})", path.display(), if n == 1 { "" } else { "s" }, hidden_note(hider.hidden))])
    }

    /// `| command`: what runs, with the output of a command before as its input. `None`: the
    /// line is not that.
    pub(crate) fn pipe_command(&mut self, line: &str) -> Option<Result<String, String>> {
        let from = self.pipe_from.take();
        let rest = line.strip_prefix('|').filter(|r| !r.starts_with('|'))?.trim();
        if rest.is_empty() {
            return Some(Err("| command: what was printed before goes into it".into()));
        }
        // the last that was not itself one of these: another filter works on the same
        let source = from.or_else(|| (0..self.blocks.len()).rev().find(|&i| self.blocks.get(i).is_some_and(|b| !own(&b.command) && !b.command.starts_with('|'))));
        let Some(output) = source.and_then(|i| self.blocks.output(i, &self.history)) else {
            return Some(Err("there is no output to work on".into()));
        };
        Some(match crate::editor::scratch(&(output + "\n"), "txt") {
            Ok(file) => {
                let exec = format!("cat {} | {rest}", crate::executor::shell_quote(&file.to_string_lossy()));
                if let Some(old) = self.pipe_file.replace(file) {
                    let _ = std::fs::remove_file(old);
                }
                Ok(exec)
            }
            Err(e) => Err(format!("cannot keep the output to read it: {e}")),
        })
    }

    /// `Alt+E` (`back`: `Alt+Shift+E`): the next place the last command that spoke of any did.
    pub(crate) fn jump_to_place(&mut self, back: bool) {
        let found = (0..self.blocks.len()).rev().take(10).find_map(|i| {
            let places = crate::errors::places(&self.blocks.output(i, &self.history)?, &self.cwd);
            (!places.is_empty()).then_some((i, places))
        });
        let Some((i, places)) = found else {
            self.show_toast("no file:line in what was printed");
            return;
        };
        let which = format!("{i} {:?}", places);
        let n = places.len();
        let at = match &self.error_at {
            Some((seen, at)) if *seen == which => (at + if back { n - 1 } else { 1 }) % n,
            _ => {
                if back {
                    n - 1
                } else {
                    0
                }
            }
        };
        self.error_at = Some((which, at));
        let p = &places[at];
        let command = crate::links::editor_command(&crate::editor::command(), &p.path, Some(p.line), p.column);
        let said = format!("{}/{n} {} · alt+e: the next", at + 1, p.said);
        self.edit = Some(crate::editor::Edit::File(command, said));
    }

    /// A command that worked and is often run with one word changed: offer to keep it.
    pub(crate) fn offer_recipe(&mut self, code: i32) {
        if !self.config.suggest || code != 0 || self.suggestion.is_some() || self.cmd_history.last() != Some(&self.running_command) {
            return;
        }
        let Some((mut name, template)) = crate::repeats::proposal(&self.cmd_history, &self.running_command) else { return };
        let mut hider = crate::secrets::Hider::new(true);
        hider.text(&template);
        let kept = crate::recipes::path().map(|p| crate::recipes::load(&p)).unwrap_or_default();
        if hider.hidden > 0 || kept.iter().any(|r| r.command == template) || !self.offered.insert(template.clone()) {
            return;
        }
        if kept.iter().any(|r| r.name == name) {
            name.push_str("-2");
        }
        self.suggestion = Some(format!("recipe add {name} {template}"));
        self.show_toast("→ keeps it as a recipe");
    }

    /// A command that worked and is long, and was run again and again: offer a short name.
    pub(crate) fn offer_alias(&mut self, code: i32) {
        if !self.config.suggest || code != 0 || self.suggestion.is_some() || self.cmd_history.last() != Some(&self.running_command) {
            return;
        }
        let command = self.running_command.trim().to_string();
        if !crate::aliases::wanted(&self.cmd_history, &command) || self.offered.contains(&command) {
            return;
        }
        let mut hider = crate::secrets::Hider::new(true);
        hider.text(&command);
        let kept = crate::aliases::all();
        if hider.hidden > 0 || kept.iter().any(|(_, c)| *c == command) || crate::executor::expand_builtin_alias(&command) != command {
            return;
        }
        // (the first word of the command being an alias already: there is a short way)
        let first = command.split_whitespace().next().unwrap_or("");
        if crate::executor::is_alias(first) && command.split_whitespace().count() <= 2 {
            return;
        }
        self.offered.insert(command.clone());
        let taken = |n: &str| crate::executor::is_alias(n) || crate::session::has_name(n) || crate::completion::on_path(n) || crate::builtins::NAMES.contains(&n);
        let name = crate::aliases::name_for(&command, &taken);
        self.suggestion = Some(format!("brash-alias {name} {command}"));
        self.show_toast("→ keeps it as an alias");
    }

    /// `brash-alias`: list them; `brash-alias NAME COMMAND` keeps one; `brash-alias -d NAME` forgets it.
    fn alias_command(&mut self, args: &str) -> Result<Vec<String>, String> {
        let args = args.trim();
        if args.is_empty() {
            let all = crate::aliases::all();
            let mine = crate::aliases::host_names();
            return Ok(if all.is_empty() { vec!["no aliases yet: brash-alias NAME COMMAND   (--host: only on this machine)".to_string()] } else { all.iter().map(|(n, c)| format!("{n:<10} {c}{}", if mine.contains(n) { format!("   ({} only)", crate::aliases::host_name()) } else { String::new() })).collect() });
        }
        // `--host NAME COMMAND`: kept for this machine only
        let (host, args) = match args.strip_prefix("--host") {
            Some(rest) if rest.starts_with(char::is_whitespace) => (true, rest.trim_start()),
            _ => (false, args),
        };
        let (first, rest) = args.split_once(char::is_whitespace).unwrap_or((args, ""));
        if matches!(first, "-d" | "rm" | "remove") {
            let name = rest.trim();
            return match crate::aliases::remove(name) {
                Ok(true) => Ok(vec![format!("{name}: gone (a shell that is already open keeps it until it ends: unalias {name})")]),
                Ok(false) => Err(format!("there is no alias {name}")),
                Err(e) => Err(format!("cannot write the file of aliases: {e}")),
            };
        }
        // `NAME=COMMAND` too, as in the shell
        let (name, command) = match first.split_once('=') {
            Some((n, c)) => (n, format!("{c} {rest}").trim().to_string()),
            None => (first, rest.trim().to_string()),
        };
        if !crate::aliases::valid_name(name) {
            return Err(format!("\"{name}\" is not a name for an alias (letters, numbers, - _ .)"));
        }
        if command.is_empty() {
            return Err("brash-alias NAME COMMAND".to_string());
        }
        if crate::builtins::NAMES.contains(&name) {
            return Err(format!("{name} is one of brash's own commands"));
        }
        let hides = (crate::completion::on_path(name) && !crate::aliases::all().iter().any(|(n, _)| n == name)).then(|| format!("(it hides the program {name})"));
        crate::aliases::save(name, &command, host).map_err(|e| format!("cannot write the file of aliases: {e}"))?;
        if let Some(shell) = self.session.as_mut() {
            shell.before_next(crate::aliases::line(name, &command));
        }
        let mut said = vec![format!("{name} → {command}{}", if host { format!("   (only on {})", crate::aliases::host_name()) } else { String::new() })];
        said.extend(hides);
        Ok(said)
    }

    /// `brash-timer 5m message`: tell me when it is time. Alone it lists them; `stop` takes them all away.
    fn timer_command(&mut self, args: &str) -> Result<Vec<String>, String> {
        let args = args.trim();
        let now = std::time::Instant::now();
        if args.is_empty() {
            self.timers.sort_by_key(|t| t.0);
            return Ok(if self.timers.is_empty() {
                vec!["no timers: brash-timer 5m \"look at the deploy\"".to_string()]
            } else {
                self.timers.iter().map(|(at, text)| format!("in {:<8} {text}", describe_interval(std::time::Duration::from_secs(at.saturating_duration_since(now).as_secs())))).collect()
            });
        }
        if matches!(args, "stop" | "clear" | "off") {
            let n = std::mem::take(&mut self.timers).len();
            return Ok(vec![format!("{n} timer{} taken away", if n == 1 { "" } else { "s" })]);
        }
        let (first, rest) = args.split_once(char::is_whitespace).unwrap_or((args, ""));
        let Some(wait) = parse_interval(first).filter(|d| d.as_secs() >= 1 || first.ends_with("ms")) else {
            return Err("brash-timer TIME [message]   (TIME: 90, 30s, 5m, 2h; brash-timer alone lists them, stop clears them)".to_string());
        };
        let text = rest.trim().trim_matches(|c| c == '"' || c == '\'').to_string();
        let text = if text.is_empty() { format!("{} are up", describe_interval(wait)) } else { text };
        self.timers.push((now + wait, text.clone()));
        Ok(vec![format!("in {}: {text}", describe_interval(wait))])
    }

    /// A timer that has run out: said on the bar, in the output and, if you are elsewhere, to the terminal.
    pub fn poll_timers(&mut self) {
        let now = std::time::Instant::now();
        if !self.timers.iter().any(|t| t.0 <= now) {
            return;
        }
        let (due, waiting): (Vec<_>, Vec<_>) = std::mem::take(&mut self.timers).into_iter().partition(|t| t.0 <= now);
        self.timers = waiting;
        for (_, text) in due {
            self.show_toast(format!("⏰ {text}"));
            self.scrollback.push(crate::ui::ansi_line(&format!("⏰ {text}")));
            let how = if self.config.notify == crate::notify::How::Off { crate::notify::How::Bell } else { self.config.notify };
            let how = if how == crate::notify::How::Command { crate::notify::How::Bell } else { how };
            self.notice.extend(crate::notify::sequence(how, "brash", &text).unwrap_or_default());
        }
    }

    /// `brash-every [SECONDS] COMMAND`: run it again and again, saying if the output changed.
    fn start_every(&mut self, rest: &str) -> bool {
        if rest == "stop" {
            self.watch = None;
            return true;
        }
        let (first, tail) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
        let (every, command) = match parse_interval(first) {
            Some(d) if !tail.trim().is_empty() => (d, tail.trim().to_string()),
            _ => (std::time::Duration::from_secs(2), rest.to_string()),
        };
        if command.is_empty() || command.starts_with("brash-every") || command.starts_with("brash-watch") {
            self.say("brash-every", vec!["brash-every [SECONDS] COMMAND   (every 5s, 500ms, 2m; stop with Esc)".to_string()], 1);
            return true;
        }
        self.run_command(command.clone());
        self.watch = Some(crate::watch::Watch::timed(command, self.cwd.clone(), every));
        self.show_toast(format!("every {} · Esc stops", describe_interval(every)));
        true
    }

    /// The command ended after a while, or you asked (`brash-notify`): tell if you are elsewhere.
    pub(crate) fn tell_ended(&mut self, code: i32, ms: u128) {
        if self.config.audit_log {
            crate::audit::record(&self.running_cwd, code, ms, &self.running_command);
        }
        let forced = std::mem::take(&mut self.notify_next);
        let cfg = &self.config;
        let long = cfg.notify_after > 0 && ms >= u128::from(cfg.notify_after) * 1000;
        if long && cfg.tmux_done {
            self.ended_mark = Some((code == 0, self.running_command.clone()));
        }
        let cfg = &self.config;
        let wanted = forced || (cfg.notify != crate::notify::How::Off && long);
        if !wanted || (!forced && self.focused && !cfg.notify_always) {
            return;
        }
        let how = if cfg.notify == crate::notify::How::Off { crate::notify::How::Bell } else { cfg.notify };
        let (title, body) = crate::notify::message(&self.running_command, code, ms);
        match (how, cfg.notify_command.as_deref()) {
            (crate::notify::How::Command, Some(command)) => crate::notify::run(command, &title, &body, code, &self.running_command),
            (crate::notify::How::Command, None) => self.notice.extend(crate::notify::sequence(crate::notify::How::Bell, &title, &body).unwrap_or_default()),
            (how, _) => self.notice.extend(crate::notify::sequence(how, &title, &body).unwrap_or_default()),
        }
    }

    /// The unfinished line of the running command, as text.
    fn unfinished_line(&self) -> String {
        crate::ui::ansi_line(self.running_line_buffer.partial()).spans.iter().map(|s| s.content.as_ref()).collect()
    }

    /// Does the running command wait for you? It has left a line unfinished, a question, and been
    /// quiet for a moment. Call once per turn of the main loop.
    pub fn tick_ask(&mut self) {
        /// how long it has to be quiet
        const QUIET: std::time::Duration = std::time::Duration::from_millis(350);
        if self.relay.active {
            self.hint_hidden_answer();
        }
        if !self.config.ask_bar || !self.is_running() || self.relay.active || self.typing_next.is_some() {
            (self.waiting, self.ask_keys) = (None, 0);
            return;
        }
        let line = self.unfinished_line();
        // what you type is added to the question: it is the same one until the command writes more
        if self.waiting.as_ref().is_some_and(|a| line.starts_with(&a.prompt)) {
            return;
        }
        (self.waiting, self.ask_keys) = (None, 0);
        if line.trim().is_empty() || self.last_output.elapsed() < QUIET {
            return;
        }
        let (canonical, echo) = self.pty_handle.as_ref().and_then(|h| h.modes()).unwrap_or((true, true));
        self.waiting = crate::ask::detect(&line, echo, canonical);
        self.asked |= self.waiting.is_some();
    }

    /// A program that has the screen (`ssh`, `ssh-add`, `sudo`...) asks for a passphrase or a password:
    /// there is no bar to say that it is hidden, so it is said after the question, on the same line.
    fn hint_hidden_answer(&mut self) {
        if !self.config.ask_bar || self.relay_hinted || self.relay.in_alt || self.relay.used_alt || self.relay_tail.is_empty() || self.last_output.elapsed() < std::time::Duration::from_millis(350) {
            return;
        }
        let Some((true, false)) = self.pty_handle.as_ref().and_then(|h| h.modes()) else { return };
        let text: String = crate::ui::ansi_line(&String::from_utf8_lossy(&self.relay_tail)).spans.iter().map(|s| s.content.as_ref()).collect();
        let lower = text.to_lowercase();
        if !(lower.contains("passphrase") || lower.contains("password") || lower.contains("contraseña")) || !text.trim_end().ends_with(':') {
            return;
        }
        self.relay_hinted = true;
        self.notice.extend_from_slice("\x1b[2m🔒 hidden · ⏎ send\x1b[0m ".as_bytes());
    }

    /// What has been typed after the question (dots, if it is not shown).
    pub(crate) fn ask_typed(&self) -> String {
        let Some(ask) = &self.waiting else { return String::new() };
        if ask.kind == crate::ask::Kind::Secret {
            return "•".repeat(self.ask_keys);
        }
        self.unfinished_line().strip_prefix(&ask.prompt).unwrap_or_default().to_string()
    }

    /// An action of `[keys]`. False: the key is not for it now (it does what it always did).
    pub(crate) fn run_key_action(&mut self, action: crate::keymap::Action) -> bool {
        use crate::keymap::Action as A;
        match action {
            A::CdBack | A::CdForward => {
                // on a line with text `Alt+←` and `Alt+→` move by words
                if !self.input_chars.is_empty() && self.config.keymap.key_of(action).is_some_and(|k| k.moves_by_words()) {
                    return false;
                }
                self.dismiss_completions();
                self.cd_step(action == A::CdBack);
            }
            A::Variables => {
                self.dismiss_completions();
                self.open_variables();
            }
            A::HistoryUp | A::HistoryDown => {
                let up = action == A::HistoryUp;
                // (set to the arrow itself, it still moves in the list of completions, and in the lines of a command)
                if !self.completions.is_empty() {
                    return false;
                }
                if !self.line_step(up) {
                    self.nav_history(up, true);
                }
            }
            A::Jobs => {
                self.dismiss_completions();
                self.open_jobs();
            }
            // (outside tmux the key does what it always did)
            A::Panes | A::Beside if crate::tmux::pane().is_none() => return false,
            A::Panes => {
                self.dismiss_completions();
                if let Err(e) = self.open_panes() {
                    self.show_toast(e);
                }
            }
            A::Git => {
                self.dismiss_completions();
                match crate::git::repo_top(&self.cwd) {
                    Some(_) => self.magit = Some(String::new()),
                    None => self.show_toast("this directory is not in a git repository"),
                }
            }
            A::Peek => {
                // (the one chosen in the list is known before it closes)
                if let Err(e) = self.open_peek("") {
                    self.show_toast(e);
                }
                self.dismiss_completions();
            }
            A::Why | A::Agents => {
                self.dismiss_completions();
                if action == A::Agents {
                    self.assist.board = self.board_of("brash-agents");
                } else if let Err(e) = self.ask_why(None, "") {
                    self.show_toast(e);
                }
            }
            A::Clips | A::Ports => {
                self.dismiss_completions();
                if let Err(e) = if action == A::Clips { self.open_clips() } else { self.open_ports("") } {
                    self.show_toast(e);
                }
            }
            A::Beside => {
                self.dismiss_completions();
                let line: String = self.input_chars.iter().collect();
                match self.run_beside(&line) {
                    Ok(()) => {
                        let line = line.trim();
                        if crate::history::should_record(line, self.cmd_history.last().map(String::as_str)) {
                            self.push_cmd(line);
                        }
                        self.take_command("");
                    }
                    Err(e) => self.show_toast(e),
                }
            }
            A::Rehearse => {
                self.dismiss_completions();
                let line: String = self.input_chars.iter().collect();
                if line.trim().is_empty() {
                    self.show_toast("write a command first: this shows what it would change, and changes nothing");
                } else {
                    self.take_command("");
                    self.run_command(format!("brash-rehearse {}", line.trim()));
                }
            }
            A::Knob => {
                self.dismiss_completions();
                self.toggle_knob();
            }
            A::Recipes => {
                self.dismiss_completions();
                let all = crate::recipes::path().map(|p| crate::recipes::load(&p)).unwrap_or_default();
                if all.is_empty() {
                    self.show_toast("no recipes yet: recipe add NAME command with {{holes}}");
                } else {
                    self.chooser_saved = Some((self.input_chars.clone(), self.input_cursor));
                    self.palette = Some(crate::palette::Palette::recipes(&all));
                }
            }
            A::Sudo => {
                self.dismiss_completions();
                self.toggle_sudo();
            }
        }
        true
    }

    /// `Alt+S`: `sudo ` before what is written, or taken off if it is there; on an empty line, the last command
    /// with `sudo` (you see it before it runs).
    fn toggle_sudo(&mut self) {
        let line: String = self.input_chars.iter().collect();
        let text = if line.trim().is_empty() {
            match self.cmd_history.iter().rev().find(|c| !c.trim().is_empty()) {
                Some(last) if last.trim_start().starts_with("sudo ") => last.clone(),
                Some(last) => format!("sudo {}", last.trim_start()),
                None => {
                    self.show_toast("no command to run with sudo yet");
                    return;
                }
            }
        } else if let Some(rest) = line.strip_prefix("sudo ") {
            rest.trim_start().to_string()
        } else {
            format!("sudo {line}")
        };
        let end = text.chars().count();
        // (the cursor stays where it was in the text, which moves with the word that is added or taken off)
        let moved = end as isize - line.chars().count() as isize;
        let cursor = if line.trim().is_empty() { end } else { (self.input_cursor as isize + moved).clamp(0, end as isize) as usize };
        self.input_chars = text.chars().collect();
        self.input_cursor = cursor;
    }

    /// Go to the directory before this one (or the one after, if you came back).
    pub(crate) fn cd_step(&mut self, back: bool) {
        loop {
            let stack = if back { &mut self.dir_back } else { &mut self.dir_forward };
            let Some(target) = stack.pop() else {
                self.show_toast(if back { "no directory before this one" } else { "no directory after this one" });
                return;
            };
            if target == self.cwd || !std::path::Path::new(&target).is_dir() {
                continue;
            }
            let here = self.cwd.clone();
            if back { &mut self.dir_forward } else { &mut self.dir_back }.push(here);
            self.moving = true;
            self.run_command(format!("cd {}", crate::completion::escape_path(&target)));
            // (with the shell that stays the directory changes when the command ends, not now: `on_pty_exit` ends it)
            self.moving = self.is_running();
            return;
        }
    }

    /// The list of environment variables, to put one on the line.
    pub(crate) fn open_variables(&mut self) {
        let cursor = self.input_cursor.min(self.input_chars.len());
        let start = crate::completion::get_word_boundary(&self.input_chars, cursor);
        let word: String = self.input_chars[start..cursor].iter().collect();
        let list = crate::chooser::variables();
        let (query, takes_word) = match word.strip_prefix('$') {
            Some(q) => (q.trim_start_matches('{').to_string(), true),
            None => (String::new(), false),
        };
        let palette = crate::palette::Palette::chooser(&list, &query);
        if palette.shown.is_empty() {
            self.show_toast("no variable begins like that");
            return;
        }
        self.chooser_saved = Some((self.input_chars.clone(), self.input_cursor));
        if takes_word {
            self.input_chars.drain(start..cursor);
            self.input_cursor = start;
        }
        self.palette = Some(palette);
    }

    /// The jobs of the shell that stays, to bring one back, send it behind or end it.
    pub(crate) fn open_jobs(&mut self) {
        if self.is_running() {
            self.show_toast("a command is running");
            return;
        }
        let jobs = self.session.as_ref().map(|s| s.jobs_list()).unwrap_or_default();
        if jobs.is_empty() {
            self.show_toast(if self.session.is_some() { "no jobs in the background" } else { "jobs need the persistent shell (persistent_shell = 1)" });
            return;
        }
        self.palette = Some(crate::palette::Palette::jobs(&jobs));
    }

    /// The table in what block `i` printed.
    pub(crate) fn table_of_block(&self, i: usize) -> Result<crate::table::Table, String> {
        let output = self.blocks.output(i, &self.history).ok_or("that command left no output")?;
        crate::table::parse(&output).ok_or_else(|| "there are no columns in that output".to_string())
    }

    /// `brash-diff`, `brash-share`, `brash-watch`, `brash-table`, `brash-json`, `brash-pin`,
    /// `brash-save`, `brash-tour` and `recipe`: true if `line` was one of them.
    pub(crate) fn own_command(&mut self, line: &str) -> bool {
        let (name, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let rest = rest.trim();
        let said: Result<Vec<String>, String> = match name {
            "brash-diff" => self.last_block().ok_or_else(|| "there is no command to compare".to_string()).and_then(|i| match rest {
                "" => self.diff_block(i),
                "list" => self.diff_list(i),
                n => n.parse::<usize>().ok().filter(|n| *n > 0).map(|n| self.diff_block_with(i, n)).unwrap_or_else(|| Err("brash-diff [list | N]".to_string())),
            }),
            "brash-share" => match (rest, self.last_block()) {
                (_, None) => Err("there is no command to share".to_string()),
                ("" | "svg", Some(i)) => self.picture_of_block(i).map(|(p, hidden)| vec![format!("written: {p}{}", hidden_note(hidden))]),
                ("md" | "markdown", Some(i)) => {
                    let (text, hidden) = self.markdown_of_block(i).unwrap_or_default();
                    self.clipboard = Some(("Markdown", text));
                    Ok(vec![format!("copied as Markdown{}", hidden_note(hidden))])
                }
                _ => Err("brash-share [svg|md]".to_string()),
            },
            "brash-doctor" => {
                let env = |k: &str| match k {
                    "@tmux set-clipboard" => std::process::Command::new("tmux").args(["show-options", "-gv", "set-clipboard"]).output().ok().and_then(|o| String::from_utf8(o.stdout).ok()),
                    _ => std::env::var(k).ok(),
                };
                let terminal = crate::doctor::terminal_report(&env, (self.term_cols, self.term_rows), self.config.fixed_bar, self.own_selection);
                // (Tab was not used yet: it is asked now, but not waited for long)
                let from = self.config.completion_from;
                if !crate::timings::known("tab") && from != crate::external::Source::None {
                    let (tx, rx) = std::sync::mpsc::channel();
                    let cwd = self.cwd.clone();
                    std::thread::spawn(move || {
                        crate::external::ask(from, "git che", "che", &cwd);
                        let _ = tx.send(());
                    });
                    let _ = rx.recv_timeout(std::time::Duration::from_millis(1500));
                }
                Ok(crate::executor::shell_report().into_iter().chain([format!("persistent:  {}", if self.config.persistent_shell { "on" } else { "off" })]).chain(terminal).chain(crate::timings::report()).collect())
            }
            "brash-trust" => match self.project_in_use.clone() {
                None => Err("there is no .brash here or above".to_string()),
                Some((path, hash)) if matches!(rest, "yes" | "y" | "trust") => crate::project::trust(&path, &hash)
                    .map_err(|e| format!("cannot write the list of trusted files: {e}"))
                    .map(|_| {
                        self.project_in_use = None;
                        self.check_project();
                        vec![format!("{}: trusted as it is now; if it changes, it is asked again", path.display())]
                    }),
                Some((path, hash)) => {
                    let text = std::fs::read_to_string(&path).unwrap_or_default();
                    let mut out = vec![format!("{} ({})", path.display(), if crate::project::is_trusted(&path, &hash) { "trusted" } else { "NOT trusted" }), String::new()];
                    out.extend(text.lines().map(|l| format!("  {l}")));
                    out.extend([String::new(), "brash-trust yes  loads what it says (aliases and segments; it runs nothing by itself)".to_string()]);
                    Ok(out)
                }
            },
            "brash-session" => {
                let (what, name) = rest.split_once(char::is_whitespace).map_or((rest, ""), |(a, b)| (a, b.trim()));
                match what {
                    "" | "list" => {
                        let all = crate::sessions::list();
                        Ok(if all.is_empty() { vec!["no sessions yet: brash-session save NAME".to_string()] } else { all.iter().map(|(n, d)| format!("{n:<16} {d}")).collect() })
                    }
                    "save" | "open" | "rm" if !crate::sessions::valid_name(name) => Err(format!("brash-session {what} NAME (letters, numbers, - _ .)")),
                    "save" => {
                        let now: Vec<(String, String)> = std::env::vars().collect();
                        let cmds: Vec<String> = self.cmd_history.iter().rev().take(crate::sessions::COMMANDS).rev().cloned().collect();
                        let s = crate::sessions::Session { cwd: self.cwd.clone(), env: crate::sessions::changed(&self.env_at_start, &now), cmds };
                        crate::sessions::save(name, &s).map_err(|e| format!("cannot write the session: {e}")).map(|_| vec![format!("{name}: {} · {} variables · {} commands", s.cwd, s.env.len(), s.cmds.len())])
                    }
                    "open" => match crate::sessions::load(name) {
                        None => Err(format!("there is no session {name}")),
                        Some(s) => {
                            for (k, v) in &s.env {
                                std::env::set_var(k, v);
                                if let Some(shell) = self.session.as_mut() {
                                    shell.before_next(format!("export {k}='{}'", v.replace('\'', "'\\''")));
                                }
                            }
                            self.cmd_history.extend(s.cmds.iter().cloned());
                            if !s.cwd.is_empty() && s.cwd != self.cwd {
                                self.run_command(format!("cd '{}'", s.cwd.replace('\'', "'\\''")));
                            }
                            Ok(vec![format!("{name}: {} · {} variables · {} commands in the arrows", s.cwd, s.env.len(), s.cmds.len())])
                        }
                    },
                    "rm" => if crate::sessions::remove(name) { Ok(vec![format!("{name}: gone")]) } else { Err(format!("there is no session {name}")) },
                    _ => Err("brash-session [list] | save NAME | open NAME | rm NAME".to_string()),
                }
            }
            "brash-grep" => {
                if rest.is_empty() {
                    Err("brash-grep TEXT: the lines of the output of this session that have it, command by command".to_string())
                } else {
                    let commands: Vec<(String, String)> = (0..self.blocks.len()).filter_map(|i| Some((self.blocks.get(i)?.command.clone(), self.blocks.output(i, &self.history)?))).collect();
                    Ok(crate::find::only_matching(rest, &commands))
                }
            }
            "brash-stats" => {
                let runs = self.history_store().meta().runs();
                Ok(crate::stats::report(&runs))
            }
            "brash-timer" => self.timer_command(rest),
            "brash-log" => {
                let mut words = rest.split_whitespace();
                let (n, filter) = match words.next().map(|w| (w, w.parse::<usize>())) {
                    Some((_, Ok(n))) => (n, words.collect::<Vec<_>>().join(" ")),
                    Some((first, Err(_))) => (20, std::iter::once(first).chain(words).collect::<Vec<_>>().join(" ")),
                    None => (20, String::new()),
                };
                let mut lines = crate::audit::last(n, &filter);
                if lines.is_empty() {
                    lines.push(if self.config.audit_log { "nothing recorded yet".to_string() } else { "nothing is recorded: audit_log = 1 in [style] starts it".to_string() });
                } else if !self.config.audit_log {
                    lines.push("(audit_log = 0: no more is being added)".to_string());
                }
                Ok(lines)
            }
            "brash-watch" => return self.start_watch(rest),
            "brash-every" => return self.start_every(rest),
            "brash-alias" => self.alias_command(rest),
            "brash-notify" => {
                self.notify_next = true;
                if rest.is_empty() {
                    self.show_toast("the next command tells you when it ends");
                } else {
                    self.run_command(rest.to_string());
                }
                return true;
            }
            "brash-themes" if rest.split_whitespace().next() == Some("from") => {
                let words = crate::script::unquoted(rest);
                let said = match words.get(1) {
                    Some(what) => crate::gallery::from_what(what, words.get(2).map(String::as_str), &self.cwd).map(|(name, said)| {
                        // (it is seen at once; brash-themes is where it is chosen to stay)
                        crate::theme::use_theme(&name, &self.config.colors);
                        self.repaint = true;
                        said
                    }),
                    None => Err("brash-themes from COLOR|PHOTO [NAME]: a theme made from a color, as #5f87ff, or from a photo".to_string()),
                };
                self.show_toast(match &said {
                    Ok(_) => "theme written: brash-themes shows it".to_string(),
                    Err(e) => e.clone(),
                });
                self.scrollback.push(crate::ui::ansi_line(&match said {
                    Ok(m) | Err(m) => m,
                }));
                return true;
            }
            "brash-config" => {
                let mut words = rest.split_whitespace();
                let said: Result<Vec<String>, String> = match words.next() {
                    Some("export") => crate::settings::export(&self.config, words.next().unwrap_or("mine")).map(|m| vec![m]),
                    Some("import") => match words.next() {
                        Some(what) => crate::settings::import(what).map(|(m, _)| vec![m, "the next brash has them".to_string()]),
                        None => Err("brash-config import NAME (or a file): the settings you kept with brash-config export".to_string()),
                    },
                    Some("doctor") if words.next() == Some("fix") => crate::settings::doctor_fix().map(|m| vec![m]),
                    Some("doctor") => crate::settings::doctor(),
                    _ => {
                        self.settings = Some(rest.to_string());
                        return true;
                    }
                };
                match said {
                    Ok(lines) => self.scrollback.extend(lines.iter().map(|l| crate::ui::ansi_line(l))),
                    Err(e) => {
                        self.show_toast(e.clone());
                        self.scrollback.push(crate::ui::ansi_line(&e));
                    }
                }
                return true;
            }
            "brash-tour" => {
                self.tour = true;
                self.tour_ask = rest.to_string();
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
            "brash-json" => {
                let found = match rest {
                    "" => self.last_block().ok_or_else(|| "there is no command to look at".to_string()).and_then(|i| self.json_of_block(i)),
                    file => std::fs::read_to_string(std::path::Path::new(&self.cwd).join(file))
                        .map_err(|e| format!("cannot read {file}: {e}"))
                        .and_then(|text| crate::json::parse(&text).map(crate::json::View::new).ok_or_else(|| format!("there is no JSON in {file}"))),
                };
                match found {
                    Ok(view) => {
                        self.json = Some(view);
                        return true;
                    }
                    Err(e) => Err(e),
                }
            }
            "brash-pin" if rest.is_empty() => match self.last_block().ok_or_else(|| "there is no command to pin".to_string()).and_then(|i| self.pin_block(i)) {
                Ok(_) => return true,
                Err(e) => Err(e),
            },
            "brash-unpin" if rest.is_empty() => {
                self.repaint |= self.pin.take().is_some();
                return true;
            }
            "brash-note" => match self.note_command(rest) {
                Ok(Some(lines)) => Ok(lines),
                Ok(None) => return true,
                Err(e) => Err(e),
            },
            "brash-save" => self.save_session(rest),
            "brash-win" => match self.tmux_window(rest) {
                Ok(()) => return true,
                Err(e) => Err(e),
            },
            "brash-send" => match self.tmux_send(rest) {
                Ok(()) => return true,
                Err(e) => Err(e),
            },
            "brash-panes" if rest.is_empty() => match self.open_panes() {
                Ok(()) => return true,
                Err(e) => Err(e),
            },
            "brash-beside" => match self.run_beside(rest) {
                Ok(()) => return true,
                Err(e) => Err(e),
            },
            "brash-grab" => self.grab(rest),
            "brash-git" => match crate::git::repo_top(&self.cwd) {
                Some(_) => {
                    self.magit = Some(rest.to_string());
                    return true;
                }
                None => Err("this directory is not in a git repository".into()),
            },
            "brash-why" => match self.ask_why(None, rest) {
                Ok(()) => return true,
                Err(e) => Err(e),
            },
            "brash-tell" => match self.tell_agent(None, rest) {
                Ok(()) => return true,
                Err(e) => Err(e),
            },
            "brash-touched" if rest.is_empty() => match self.see_touched() {
                Ok(()) => return true,
                Err(e) => Err(e),
            },
            "brash-try" if !rest.is_empty() => match self.start_tries(line, rest) {
                Ok(()) => return true,
                Err(e) => Err(e),
            },
            "brash-agents" | "brash-chats" | "brash-repos" | "brash-try" if rest.is_empty() => {
                self.assist.board = self.board_of(name);
                return true;
            }
            "brash-rehearse" if rest.is_empty() => Err("brash-rehearse COMMAND: runs it in a copy of this folder, and shows what it would change".into()),
            "brash-rehearse" => match self.rehearse(rest) {
                Ok(()) => return true,
                Err(e) => Err(e),
            },
            "brash-origin" => match self.origin(rest) {
                Ok(Some(lines)) => Ok(lines),
                Ok(None) => return true,
                Err(e) => Err(e),
            },
            "brash-river" if rest.is_empty() => {
                let view = crate::river::View::new(self.history_store().meta().runs().to_vec());
                if view.is_empty() {
                    Err("nothing is known of what ran yet".into())
                } else {
                    self.scene = Some(Box::new(view));
                    return true;
                }
            }
            "brash-script" => {
                let runs = self.history_store().meta().runs();
                let view = crate::script::View::new([self.session_runs.clone(), runs.to_vec()], crate::script::file_for(rest, &self.cwd), true);
                if view.is_empty() {
                    Err("there are no commands in this session, nor in the last day".into())
                } else {
                    self.scene = Some(Box::new(view));
                    return true;
                }
            }
            "brash-sky" if rest.is_empty() => match crate::git::repo_top(&self.cwd) {
                Some(top) => {
                    let name = top.file_name().unwrap_or_default().to_string_lossy().into_owned();
                    let view = crate::sky::View::new(name, crate::gitrepo::nodes(&top, crate::sky::MOST));
                    if view.is_empty() {
                        Err("there are no commits yet".into())
                    } else {
                        self.scene = Some(Box::new(view));
                        return true;
                    }
                }
                None => Err("this directory is not in a git repository".into()),
            },
            "brash-clips" if rest.is_empty() => match self.open_clips() {
                Ok(()) => return true,
                Err(e) => Err(e),
            },
            "brash-peek" => match self.open_peek(rest) {
                Ok(()) => return true,
                Err(e) => Err(e),
            },
            "brash-ports" => match self.open_ports(rest) {
                Ok(()) => return true,
                Err(e) => Err(e),
            },
            "brash-copy" => match self.copy_block(rest) {
                Ok(()) => return true,
                Err(e) => Err(e),
            },
            "brash-side" if rest.is_empty() => {
                let last: Vec<usize> = (0..self.blocks.len()).rev().filter(|&i| self.blocks.get(i).is_some_and(|b| !own(&b.command))).take(2).collect();
                match last[..] {
                    [b, a] => {
                        self.side = self.side_view(a, b);
                        return true;
                    }
                    _ => Err("there are not two commands to compare".to_string()),
                }
            }
            "brash-decode" if rest.is_empty() => Err("brash-decode TEXT (a timestamp, base64, a JWT or %-escapes)".to_string()),
            "brash-decode" => crate::decode::decode(rest, crate::recall::now()).ok_or_else(|| "not a timestamp, base64, a JWT or %-escapes".to_string()),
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

    /// Run `command` in a copy of the folder; what it would change is shown when it ends.
    fn rehearse(&mut self, command: &str) -> Result<(), String> {
        let command = command.strip_prefix("brash-rehearse ").unwrap_or(command).trim();
        let r = crate::rehearse::Rehearsal::new(command, &self.cwd)?;
        let line = r.line(&crate::app::own_path(), &crate::executor::shell(), &self.cwd, &crate::executor::with_aliases(command));
        let handle = crate::executor::spawn_command(&line, &self.cwd, self.term_cols, self.term_rows, self.event_tx.clone()).map_err(|e| e.to_string())?;
        let (last, git) = (self.last, self.git_info());
        self.begin_run(handle, format!("brash-rehearse {command}"), last, git);
        self.rehearsing = Some(r);
        Ok(())
    }

    /// The rehearsal is over: see what it wrote (in the background: there may be a lot).
    pub(crate) fn rehearsal_ended(&mut self, code: i32) {
        let Some(r) = self.rehearsing.take() else { return };
        // (it could not be done here: it has said why)
        if !r.ran() {
            return;
        }
        let (slot, cwd) = (self.rehearsed.clone(), self.config.extras.origins.then(|| self.cwd.clone()));
        std::thread::spawn(move || {
            let (changes, elsewhere) = r.changes();
            let mut view = crate::rehearse::view::View::new(r, code, changes, elsewhere);
            view.origin = cwd;
            *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(Box::new(view));
            crate::wake::wake();
        });
    }

    /// What a rehearsal would have changed is known: to its screen. (Not over something else that is open.)
    pub fn tick_rehearsal(&mut self) {
        if self.is_running() || self.scene.is_some() {
            return;
        }
        let Some(view) = self.rehearsed.lock().unwrap_or_else(|e| e.into_inner()).take() else { return };
        if view.is_empty() {
            let more = if view.elsewhere > 0 { " (only out of here, in your home)" } else { "" };
            self.show_toast(format!("it would change nothing here{more}"));
            if self.input_chars.is_empty() {
                self.take_command(view.command());
            }
        } else {
            self.scene = Some(view);
        }
    }

    /// `brash-origin [--again] [FILE]`. `None`: it opened a list, or put the command on the line.
    fn origin(&mut self, rest: &str) -> Result<Option<Vec<String>>, String> {
        let (again, file) = match rest.strip_prefix("--again") {
            Some(f) if f.is_empty() || f.starts_with(' ') => (true, f.trim()),
            _ => (false, rest),
        };
        if file.is_empty() {
            let known = crate::origin::known();
            if known.is_empty() {
                return Err(if self.config.extras.origins { "no file made from brash is known yet".into() } else { "nothing is kept: origins = 1 in [style] starts it".into() });
            }
            let entry = |(path, about): &(String, String)| crate::palette::Entry {
                title: format!("{}  {about}", crate::board::short_dir(path)),
                how: String::new(),
                action: crate::palette::Action::Run(format!("brash-origin {}{}", if again { "--again " } else { "" }, crate::executor::shell_quote(path))),
                seen: Vec::new(),
            };
            self.palette = Some(crate::palette::Palette::of(known.iter().map(entry).collect(), "", "where it comes from"));
            return Ok(None);
        }
        let found = crate::origin::ask(file, &self.cwd)?;
        if again {
            let line = found.again?;
            self.take_command(&line);
            self.show_toast("⏎ makes it again");
            return Ok(None);
        }
        let mut lines = found.lines;
        if found.again.is_ok() {
            lines.push(format!("  \x1b[2mbrash-origin --again {file}  puts the command on the line\x1b[0m"));
        }
        Ok(Some(lines))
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
            let timed = watch.every.is_some();
            let mut kept = self.watch.take();
            if let (true, Some(w)) = (timed, kept.as_mut()) {
                // what the run that ended printed, against the one before
                let now = self.last_block().and_then(|i| self.blocks.output(i, &self.history)).unwrap_or_default();
                if let Some(before) = w.prev.replace(now.clone()) {
                    let (old, new): (Vec<&str>, Vec<&str>) = (before.lines().collect(), now.lines().collect());
                    let changes = crate::diff::changes(&old, &new);
                    let count = |c| changes.iter().filter(|(k, _)| *k == c).count();
                    let (gone, added) = (count(crate::diff::Change::Gone), count(crate::diff::Change::New));
                    self.show_toast(if gone + added == 0 { "same output as before".to_string() } else { format!("changed: +{added} −{gone}") });
                }
            }
            self.run_command(command);
            self.watch = kept;
        }
    }

    /// What the bar says while it watches.
    pub fn watch_hint(&self) -> Option<String> {
        let w = self.watch.as_ref()?;
        let what = match w.every {
            Some(d) => format!("every {}", describe_interval(d)),
            None => "watching".to_string(),
        };
        (!self.is_running() && self.input_chars.is_empty()).then(|| format!("{what}: {} · esc", crate::multiline::one_line(&w.command)))
    }

    pub(crate) fn toggle_explain(&mut self) {
        if self.explain.take().is_some() {
            return;
        }
        let line: String = self.input_chars[..self.input_cursor.min(self.input_chars.len())].iter().collect();
        self.dismiss_completions();
        match crate::explain::Explain::new(&line, &self.cwd) {
            Ok(found) => self.explain = Some(found),
            Err(e) => self.show_toast(e),
        }
    }

    /// Say what `word` says, if it is a timestamp, base64 and the like.
    pub(crate) fn decode_word(&mut self, word: &str) -> bool {
        let Some(said) = crate::decode::decode(word, crate::recall::now()) else { return false };
        let short: String = word.chars().take(40).collect();
        let more = if word.chars().count() > 40 { "…" } else { "" };
        self.say(&format!("brash-decode {short}{more}"), said, 0);
        true
    }

    /// Blocks `a` and `b` side by side.
    pub(crate) fn side_view(&self, a: usize, b: usize) -> Option<crate::side::View> {
        let side = |i: usize| {
            let title = format!("{}: {}", i + 1, crate::multiline::one_line(&self.blocks.get(i)?.command));
            Some((title, self.blocks.output(i, &self.history).unwrap_or_default()))
        };
        let (left, right) = (side(a)?, side(b)?);
        Some(crate::side::View::new((left.0, &left.1), (right.0, &right.1)))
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
        // a variable (from `Alt+V`) is written as it is: the shell is to read its `$`
        let variable = thing.strip_prefix('$').is_some_and(|n| !n.is_empty() && !n.starts_with(|c: char| c.is_ascii_digit()) && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
        let special = |c: char| c.is_whitespace() || "\"'$&;|<>()`*?[]{}!#\\".contains(c);
        let thing = if thing.contains(special) && !variable { crate::completion::escape_path(thing) } else { thing.to_string() };
        self.insert_word(thing);
    }

    /// Put `thing`, already written for the shell, where the cursor is.
    pub(crate) fn insert_word(&mut self, thing: String) {
        let at = self.input_cursor.min(self.input_chars.len());
        let apart = at > 0 && !matches!(self.input_chars[at - 1], ' ' | '\n' | '=' | '/' | '"' | '\'' | ':');
        let text: Vec<char> = if apart { format!(" {thing}") } else { thing }.chars().collect();
        self.input_cursor = at + text.len();
        self.input_chars.splice(at..at, text);
    }

    /// Leave the palette, or a list, without taking anything.
    fn close_palette(&mut self) {
        self.palette = None;
        if let Some((line, cursor)) = self.chooser_saved.take() {
            (self.input_chars, self.input_cursor) = (line, cursor);
        }
    }

    pub(crate) fn open_palette(&mut self) {
        let recipes = crate::recipes::path().map(|p| crate::recipes::load(&p)).unwrap_or_default();
        self.dismiss_completions();
        self.palette = Some(crate::palette::Palette::new(&recipes, &self.config.keymap));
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
            KeyCode::Char('c' | 'g') if ctrl => self.close_palette(),
            KeyCode::Char('y') if ctrl => {
                let text = match palette.entry(palette.selected).map(|e| &e.action) {
                    Some(Action::Paste(t) | Action::Copy(t) | Action::Insert(t) | Action::Line(t) | Action::Run(t)) => Some(t.clone()),
                    _ => None,
                };
                if let Some(t) = text {
                    self.close_palette();
                    self.clipboard = Some(("it", t));
                }
            }
            KeyCode::Esc | KeyCode::F(1) => self.close_palette(),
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
                if action.is_none() {
                    self.close_palette();
                } else {
                    (self.palette, self.chooser_saved) = (None, None);
                }
                match action? {
                    Action::Key(code, mods) => return Some(KeyEvent::new(code, mods)),
                    Action::Line(text) => {
                        self.take_command(&text);
                        if let Some(&(from, _)) = crate::recipes::holes(&self.input_chars).first() {
                            self.input_cursor = from;
                        }
                    }
                    Action::Run(command) => self.run_command(command),
                    Action::Pane(pane) => {
                        if !crate::tmux::go(&pane) {
                            self.show_toast("that pane is gone");
                        }
                    }
                    Action::Copy(text) => self.clipboard = Some(("it", text)),
                    Action::Paste(text) => self.handle_paste(&text),
                    Action::Menu(entries) => {
                        // (what was on the line is still there to go back to)
                        self.chooser_saved = Some((self.input_chars.clone(), self.input_cursor));
                        self.palette = Some(crate::palette::Palette::of(entries, "", "do it"));
                    }
                    Action::Insert(thing) => self.insert_thing(&thing),
                    Action::Edit => self.edit = Some(crate::editor::Edit::Line),
                    Action::Do(action) => {
                        self.run_key_action(action);
                    }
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
        // a function of your shell (oh-my-zsh is full of them) does not exist in a command run apart:
        // that is what to say, not a guess at a typo
        let function = if self.config.persistent_shell { None } else { crate::executor::missing_command(&output).filter(|n| crate::executor::is_shell_function(n)) };
        if let Some(name) = function {
            self.show_toast(format!("{name} is a function of your shell: persistent_shell = 1 in [system] makes it work"));
            return;
        }
        self.suggestion = crate::suggest::after(&self.running_command, code, &output, &names, &self.cmd_history);
        if self.suggestion.is_some() {
            self.show_toast("did you mean this? → takes it");
        }
    }
}

impl App {
    /// A program said how to resume its session as it went: that is offered on the empty line.
    pub(crate) fn suggest_resume(&mut self, parting: &[String]) {
        if !self.config.suggest {
            return;
        }
        let text: Vec<String> = parting.iter().map(|l| crate::ui::ansi_line(l).spans.iter().map(|s| s.content.as_ref()).collect()).collect();
        if let Some(hint) = crate::suggest::resume(&text.join("\n")) {
            let used = self.running_command.split_whitespace().next().unwrap_or("");
            let with_alias = crate::executor::stands_for(used).and_then(|_| crate::suggest::resume_with(&hint, used, &crate::executor::behind_alias(used)));
            let command = with_alias.unwrap_or(hint);
            self.resume = Some(command.clone());
            self.suggestion = Some(command);
            self.show_toast("→ resumes the session");
        }
    }
}

/// `5`, `5s`, `500ms` or `2m` as a time (at least a fifth of a second).
fn parse_interval(text: &str) -> Option<std::time::Duration> {
    let (digits, unit) = text.split_at(text.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(text.len()));
    let n: f64 = digits.parse().ok()?;
    let secs = match unit {
        "" | "s" => n,
        "ms" => n / 1000.0,
        "m" => n * 60.0,
        "h" => n * 3600.0,
        _ => return None,
    };
    (secs.is_finite() && secs <= 86_400.0).then(|| std::time::Duration::from_secs_f64(secs.max(0.2)))
}

fn describe_interval(d: std::time::Duration) -> String {
    let ms = d.as_millis();
    if ms < 1000 {
        format!("{ms}ms")
    } else if ms.is_multiple_of(60_000) {
        format!("{}m", ms / 60_000)
    } else if ms.is_multiple_of(1000) {
        format!("{}s", ms / 1000)
    } else {
        format!("{:.1}s", ms as f64 / 1000.0)
    }
}

#[cfg(test)]
mod interval_tests {
    use super::*;

    #[test]
    fn intervals() {
        let ms = |t: &str| parse_interval(t).map(|d| d.as_millis());
        assert_eq!(ms("5"), Some(5000));
        assert_eq!(ms("5s"), Some(5000));
        assert_eq!(ms("500ms"), Some(500));
        assert_eq!(ms("2m"), Some(120_000));
        assert_eq!(ms("1.5"), Some(1500));
        assert_eq!(ms("10ms"), Some(200), "not faster than a fifth of a second");
        assert_eq!(ms("ls"), None);
        assert_eq!(ms("5x"), None);
        assert_eq!(describe_interval(std::time::Duration::from_secs(120)), "2m");
        assert_eq!(describe_interval(std::time::Duration::from_millis(500)), "500ms");
        assert_eq!(describe_interval(std::time::Duration::from_secs(5)), "5s");
    }
}

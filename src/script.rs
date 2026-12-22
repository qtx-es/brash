//! `brash-script [FILE]`: the commands of the session (or of today) as a clean script. Those that failed, were repeated or only
//! looked are left out until you take them, and what is written again and again becomes a variable.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crossterm::event::{KeyCode, KeyEvent};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Widget};

use crate::ai::bold;
use crate::recall::Run;
use crate::stage::{self, faint, Next, Out, Scene};

#[derive(Debug, Clone, PartialEq)]
struct Step {
    run: Run,
    on: bool,
    /// why it is left out
    why: &'static str,
}

pub struct View {
    /// those of the session, and those of the last day (of all the sessions)
    runs: [Vec<Run>; 2],
    all_day: bool,
    steps: Vec<Step>,
    variables: bool,
    file: PathBuf,
    hide: bool,
    chosen: usize,
    top: usize,
    page: usize,
}

/// What brash does itself, or moves around: the script has the directories on its own.
fn moves(command: &str) -> bool {
    let first = command.split_whitespace().next().unwrap_or("");
    let alone = !command.contains([';', '&', '|']);
    alone && matches!(first, "cd" | "z" | "pushd" | "popd" | "+" | "-")
}

fn steps(runs: &[Run]) -> Vec<Step> {
    let mut out: Vec<Step> = Vec::new();
    for r in runs.iter().filter(|r| !moves(&r.command)) {
        let first = r.command.split_whitespace().next().unwrap_or("");
        if first.starts_with("brash") || matches!(first, "recipe" | "clear" | "exit" | "quit" | "?" | "=" | "=?") {
            continue;
        }
        // (the last time is the one that counts: the ones before were trying)
        if let Some(b) = out.iter_mut().rev().find(|s| s.run.command == r.command && s.run.cwd == r.cwd && s.on) {
            (b.on, b.why) = (false, "again later");
        }
        let why = if r.code != 0 {
            "failed"
        } else if crate::pipes::line_only_reads(&r.command, &r.cwd) {
            "only looks"
        } else {
            ""
        };
        out.push(Step { run: r.clone(), on: why.is_empty(), why });
    }
    out
}

/// Where the words of a line are, and whether each means only itself, out of quotes.
fn words(line: &str) -> Vec<(usize, usize, bool)> {
    let plain = |c: char| c.is_ascii_alphanumeric() || "_./:@+-~%,".contains(c);
    let (mut out, mut from, mut quote, mut good, mut escaped) = (Vec::new(), None, None, true, false);
    for (i, c) in line.char_indices().chain([(line.len(), ' ')]) {
        if quote.is_none() && !escaped && (c.is_whitespace() || matches!(c, ';' | '|' | '&' | ')')) {
            if let Some(f) = from.take() {
                out.push((f, i, good));
            }
            good = true;
            continue;
        }
        from.get_or_insert(i);
        good &= plain(c) && quote.is_none();
        if std::mem::take(&mut escaped) {
            continue;
        }
        match (quote, c) {
            (Some('\''), '\\') => {}
            (_, '\\') => escaped = true,
            (Some(q), c) if q == c => quote = None,
            (None, '\'' | '"') => quote = Some(c),
            _ => {}
        }
    }
    out
}

/// The words of a line without their quotes: `from "a photo.jpg" name`.
pub fn unquoted(line: &str) -> Vec<String> {
    let (mut out, mut word, mut quote): (Vec<String>, Option<String>, Option<char>) = (Vec::new(), None, None);
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(q), c) if q == c => quote = None,
            (None, '\'' | '"') => {
                quote = Some(c);
                word.get_or_insert_default();
            }
            (q, '\\') if q != Some('\'') => word.get_or_insert_default().extend(chars.next()),
            (None, c) if c.is_whitespace() => out.extend(word.take()),
            (_, c) => word.get_or_insert_default().push(c),
        }
    }
    out.extend(word);
    let home = dirs::home_dir().map(|h| h.to_string_lossy().into_owned());
    out.into_iter().map(|w| w.strip_prefix("~/").zip(home.as_ref()).map(|(rest, h)| format!("{h}/{rest}")).unwrap_or(w)).collect()
}

/// What a value is, to give it a name.
fn kind(v: &str) -> &'static str {
    let last = v.rsplit('/').next().unwrap_or(v);
    if v.contains("://") {
        "URL"
    } else if v.contains('@') {
        "HOST"
    } else if last.contains('.') && !last.ends_with('.') && last.rsplit('.').next().is_some_and(|e| e.len() < 6 && e.chars().any(|c| c.is_ascii_alphabetic())) {
        "FILE"
    } else if v.contains('/') || v.starts_with('~') {
        "DIR"
    } else {
        "NAME"
    }
}

/// What is written in several commands: the name it will have and what it is.
fn variables(lines: &[&str]) -> Vec<(String, String)> {
    let mut seen: HashMap<&str, usize> = HashMap::new();
    let mut order = Vec::new();
    for l in lines {
        let all = words(l);
        let mut here = std::collections::HashSet::new();
        for (i, &(a, b, plain)) in all.iter().enumerate() {
            let w = &l[a..b];
            let long = w.len() >= 6 && (w.contains(['/', '.', '@', ':']) || w.len() >= 8);
            // (the program, an option, a subcommand: a word of a dictionary says more than a variable)
            let is_name = w.contains(['/', '.', '@', ':', '_']) || w.chars().any(|c| c.is_ascii_digit());
            if i == 0 || !plain || w.starts_with(['-', '+']) || !long || !is_name || !here.insert(w) {
                continue;
            }
            let n = seen.entry(w).or_insert_with(|| {
                order.push(w);
                0
            });
            *n += 1;
        }
    }
    let mut names: HashMap<&str, usize> = HashMap::new();
    order
        .into_iter()
        .filter(|w| seen[w] >= 2)
        .take(12)
        .map(|w| {
            let k = kind(w);
            let n = names.entry(k).or_insert(0);
            *n += 1;
            (if *n == 1 { k.to_string() } else { format!("{k}{n}") }, w.to_string())
        })
        .collect()
}

fn replaced(line: &str, vars: &[(String, String)]) -> String {
    let mut out = String::new();
    let mut at = 0;
    for (i, (a, b, plain)) in words(line).into_iter().enumerate() {
        if let Some((name, _)) = vars.iter().find(|v| i > 0 && plain && v.1 == line[a..b]) {
            out.push_str(&line[at..a]);
            out.push_str(&format!("\"${name}\""));
            at = b;
        }
    }
    out + &line[at..]
}

/// The script. `shell`: which one it is for.
fn script(steps: &[&Step], with_variables: bool, shell: &str) -> String {
    let lines: Vec<&str> = steps.iter().map(|s| s.run.command.as_str()).collect();
    let vars = if with_variables { variables(&lines) } else { Vec::new() };
    let zsh = shell.ends_with("zsh");
    let mut out = format!("#!/usr/bin/env {}\nset -euo pipefail\n", if zsh { "zsh" } else { "bash" });
    if !vars.is_empty() {
        out.push('\n');
        vars.iter().for_each(|(n, v)| out.push_str(&format!("{n}={v}\n")));
    }
    let mut here = "";
    for s in steps {
        if s.run.cwd != here {
            here = &s.run.cwd;
            let home = dirs::home_dir().map(|h| h.to_string_lossy().into_owned()).unwrap_or_default();
            // (another user or another machine has another home)
            let dir = match here.strip_prefix(&home).filter(|r| !home.is_empty() && (r.is_empty() || r.starts_with('/'))) {
                Some("") => "~".to_string(),
                Some(rest) => format!("~{}", crate::completion::escape_path(rest)),
                None => crate::completion::escape_path(here),
            };
            out.push_str(&format!("\ncd {dir}\n"));
        }
        out.push_str(&replaced(&s.run.command, &vars));
        out.push('\n');
    }
    out
}

impl View {
    /// `runs`: those of this session, and all that are known. `file`: where it is written.
    pub fn new(mut runs: [Vec<Run>; 2], file: PathBuf, hide: bool) -> View {
        let day = crate::recall::now().saturating_sub(24 * 3600);
        runs[1].retain(|r| r.at >= day);
        let mut v = View { runs, all_day: false, steps: Vec::new(), variables: true, file, hide, chosen: 0, top: 0, page: 1 };
        v.steps = steps(&v.runs[0]);
        // (nothing was done in this one yet)
        if v.steps.is_empty() {
            v.all_day = true;
            v.steps = steps(&v.runs[1]);
        }
        v.chosen = v.steps.iter().position(|s| s.on).unwrap_or(0);
        v
    }

    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    fn text(&self) -> (String, usize) {
        let on: Vec<&Step> = self.steps.iter().filter(|s| s.on).collect();
        let mut hider = crate::secrets::Hider::new(self.hide);
        let text = script(&on, self.variables, &crate::executor::shell());
        let text: Vec<String> = text.lines().map(|l| hider.text(l)).collect();
        let mut text = text.join("\n") + "\n";
        if hider.hidden > 0 {
            text = text.replacen('\n', "\n# a password was here: put it from a variable or a file (it is written ••••)\n", 1);
        }
        (text, hider.hidden)
    }

    fn write(&self) -> Result<Out, String> {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let (text, _) = self.text();
        let name = |n: usize| if n == 0 { self.file.clone() } else { self.file.with_file_name(format!("{}-{n}.{}", self.file.file_stem().unwrap_or_default().to_string_lossy(), self.file.extension().unwrap_or_default().to_string_lossy())) };
        // (what is there is never written over)
        let path = (0..100).map(name).find(|p| p.symlink_metadata().is_err()).ok_or("there is no name left for it")?;
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o755).open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        f.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
        let n = self.steps.iter().filter(|s| s.on).count();
        Ok(Out::Say(format!("written: {} ({n} command{})", crate::board::short_dir(&path.to_string_lossy()), if n == 1 { "" } else { "s" }), true))
    }
}

/// The file it goes to: the one named, or `session.sh`, in the directory.
pub fn file_for(name: &str, cwd: &str) -> PathBuf {
    let name = if name.is_empty() { "session.sh" } else { name };
    let path = Path::new(cwd).join(crate::impact::one_path(name).unwrap_or(name.to_string()));
    if path.extension().is_none() { path.with_extension("sh") } else { path }
}

impl Scene for View {
    fn draw(&mut self, area: Rect, buf: &mut Buffer) {
        let th = crate::theme::colors();
        let on = self.steps.iter().filter(|s| s.on).count();
        let title = vec![Span::styled("script ", bold(th.accent)), Span::raw(format!("{on} of {} ", self.steps.len())), Span::styled(if self.all_day { "of the last day" } else { "of this session" }, faint())];
        stage::head(area, buf, title, &self.file.file_name().unwrap_or_default().to_string_lossy());
        let body = Rect::new(area.x, area.y + 2, area.width, area.height - 4);
        let wide = area.width >= 100;
        let (list, text) = if wide {
            let w = area.width / 2 - 1;
            (Rect { width: w, ..body }, Rect { x: body.x + w + 2, width: body.width - w - 3, ..body })
        } else {
            let h = body.height / 2;
            (Rect { height: h, ..body }, Rect { x: body.x + 1, y: body.y + h + 1, width: body.width - 2, height: body.height - h - 1 })
        };
        if wide {
            (body.y..body.bottom()).for_each(|y| {
                buf[(list.right(), y)].set_symbol("│").set_fg(th.border);
            });
        } else {
            stage::rule(area, list.bottom(), buf, th.border);
        }
        self.page = list.height as usize;
        self.top = self.top.clamp((self.chosen + 1).saturating_sub(self.page), self.chosen);
        for (k, s) in self.steps.iter().enumerate().skip(self.top).take(self.page) {
            let row = Rect::new(list.x, list.y + (k - self.top) as u16, list.width, 1);
            if k == self.chosen {
                stage::lit(row, buf);
            }
            let room = (list.width as usize).saturating_sub(s.why.len() + 6);
            let command = crate::peek::cut(&crate::multiline::one_line(&s.run.command), room);
            let mark = if s.on { Span::styled(" ● ", Style::default().fg(th.success)) } else { Span::styled(" ○ ", faint()) };
            Paragraph::new(Line::from(vec![mark, Span::styled(command, if s.on { Style::default() } else { faint() })])).render(row, buf);
            let color = if s.why == "failed" { Style::default().fg(th.error) } else { faint() };
            Paragraph::new(Line::from(Span::styled(format!("{} ", s.why), color)).right_aligned()).render(row, buf);
        }
        let (written, _) = self.text();
        // (the end, if it is not all seen: it is what changes)
        let lines: Vec<&str> = written.lines().collect();
        for (k, l) in lines.iter().take(text.height as usize).enumerate() {
            let chars: Vec<char> = l.chars().collect();
            let style = if l.starts_with('#') || l.starts_with("set -") { faint() } else if l.starts_with("cd ") { Style::default().fg(th.path) } else { Style::default() };
            let mut spans = Vec::new();
            // the variables, where they are given and where they are used
            match l.split_once('=').filter(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())) {
                Some((n, v)) => spans.extend([Span::styled(n.to_string(), bold(th.warn)), Span::raw(format!("={v}"))]),
                None => {
                    let mut at = 0;
                    while let Some(from) = (at..chars.len()).find(|&i| chars[i] == '"' && chars.get(i + 1) == Some(&'$')) {
                        let to = (from + 1..chars.len()).find(|&i| chars[i] == '"').map_or(chars.len(), |i| i + 1);
                        spans.push(Span::styled(chars[at..from].iter().collect::<String>(), style));
                        spans.push(Span::styled(chars[from..to].iter().collect::<String>(), bold(th.warn)));
                        at = to;
                    }
                    spans.push(Span::styled(chars[at..].iter().collect::<String>(), style));
                }
            }
            Paragraph::new(Line::from(spans)).render(Rect::new(text.x, text.y + k as u16, text.width, 1), buf);
        }
        if lines.len() > text.height as usize {
            Paragraph::new(Line::from(Span::styled(format!(" … {} more ", lines.len() - text.height as usize), faint())).right_aligned()).render(Rect::new(text.x, text.bottom() - 1, text.width, 1), buf);
        }
        let variables = if self.variables { "without variables" } else { "with variables" };
        stage::foot(area, buf, &[("space", "take it, or not"), ("⏎", "write it"), ("c", "copy it"), ("v", variables), ("t", if self.all_day { "this session" } else { "the last day" }), ("a", "all, none"), ("q", "leave")]);
    }

    fn key(&mut self, key: KeyEvent) -> Next {
        let last = self.steps.len().saturating_sub(1);
        match key.code {
            _ if stage::leaves(&key) => return Next::Leave(None),
            KeyCode::Down | KeyCode::Char('j') => self.chosen = (self.chosen + 1).min(last),
            KeyCode::Up | KeyCode::Char('k') => self.chosen = self.chosen.saturating_sub(1),
            KeyCode::PageDown => self.chosen = (self.chosen + self.page).min(last),
            KeyCode::PageUp => self.chosen = self.chosen.saturating_sub(self.page),
            KeyCode::Home => self.chosen = 0,
            KeyCode::End => self.chosen = last,
            KeyCode::Char(' ') => {
                if let Some(s) = self.steps.get_mut(self.chosen) {
                    s.on = !s.on;
                }
                self.chosen = (self.chosen + 1).min(last);
            }
            KeyCode::Char('a') => {
                let on = !self.steps.iter().all(|s| s.on);
                self.steps.iter_mut().for_each(|s| s.on = on);
            }
            KeyCode::Char('v') => self.variables = !self.variables,
            KeyCode::Char('t') => {
                self.all_day = !self.all_day;
                self.steps = steps(&self.runs[usize::from(self.all_day)]);
                self.chosen = 0;
            }
            KeyCode::Char('c') => return Next::Leave(Some(Out::Copy(self.text().0))),
            KeyCode::Enter if self.steps.iter().any(|s| s.on) => {
                return Next::Leave(Some(match self.write() {
                    Ok(out) => out,
                    Err(e) => Out::Say(format!("it could not be written: {e}"), false),
                }))
            }
            _ => {}
        }
        Next::Stay
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(at: u64, code: i32, cwd: &str, command: &str) -> Run {
        Run { at, code, ms: 10, branch: String::new(), cwd: cwd.into(), command: command.into() }
    }

    fn session() -> Vec<Run> {
        vec![
            run(10, 0, "/srv", "ls -l"),
            run(11, 0, "/srv", "cd app"),
            run(12, 1, "/srv/app", "make instal"),
            run(13, 0, "/srv/app", "scp dist.tar.gz root@10.0.0.1:/opt"),
            run(14, 0, "/srv/app", "cp dist.tar.gz /var/backups/app"),
            run(15, 0, "/srv/app", "make install"),
            run(16, 0, "/srv/app", "make install"),
            run(17, 0, "/srv", "echo 'keep dist.tar.gz here' > /var/backups/app"),
            run(18, 0, "/srv", "brash-stats"),
        ]
    }

    #[test]
    fn it_takes_what_worked_and_did_something() {
        let s = steps(&session());
        let why: Vec<(&str, &str)> = s.iter().map(|s| (s.run.command.split(' ').next().unwrap(), s.why)).collect();
        assert_eq!(why, [("ls", "only looks"), ("make", "failed"), ("scp", ""), ("cp", ""), ("make", "again later"), ("make", ""), ("echo", "")]);
        let on: Vec<&Step> = s.iter().filter(|s| s.on).collect();
        let text = script(&on, true, "/bin/bash");
        assert_eq!(
            text,
            "#!/usr/bin/env bash\nset -euo pipefail\n\nFILE=dist.tar.gz\nDIR=/var/backups/app\n\ncd /srv/app\nscp \"$FILE\" root@10.0.0.1:/opt\ncp \"$FILE\" \"$DIR\"\nmake install\n\ncd /srv\necho 'keep dist.tar.gz here' > \"$DIR\"\n"
        );
        assert!(!script(&on, false, "/bin/zsh").contains('$') && script(&on, false, "/bin/zsh").contains("env zsh"));
    }

    #[test]
    fn the_shell_reads_it_as_it_was() {
        // what is in quotes, escaped or has something of the shell in it is not touched
        let vars = [("DIR".to_string(), "/a/long/dir".to_string())];
        for (line, want) in [
            ("ls /a/long/dir", "ls \"$DIR\""),
            ("ls '/a/long/dir'", "ls '/a/long/dir'"),
            ("echo \"in /a/long/dir now\"", "echo \"in /a/long/dir now\""),
            ("ls /a/long/dir/x", "ls /a/long/dir/x"),
            ("ls $H/a/long/dir", "ls $H/a/long/dir"),
            ("(cd /a/long/dir)", "(cd \"$DIR\")"),
            ("/a/long/dir x", "/a/long/dir x"),
        ] {
            assert_eq!(replaced(line, &vars), want);
        }
        assert_eq!(variables(&["git commit --amend", "git commit --amend"]), []);
        assert_eq!(unquoted(r#"from "a photo.jpg" b\ c 'd"e' "#), ["from", "a photo.jpg", "b c", "d\"e"]);
        assert_eq!(kind("https://x.y/z"), "URL");
        assert_eq!((kind("me@host"), kind("src/a.rs"), kind("src/dir"), kind("v1_22")), ("HOST", "FILE", "DIR", "NAME"));
    }

    #[test]
    fn it_is_chosen_and_written() {
        let d = std::env::temp_dir().join(format!("brash-script-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let mut runs = session();
        runs.push(run(19, 0, "/srv", "mysql -u root -pHunter2hunter2 app"));
        let mut v = View::new([runs, Vec::new()], file_for("deploy", &d.to_string_lossy()), true);
        for w in [60, 120] {
            let t = stage::drawn(&mut v, w, 24);
            assert!(t.contains("5 of 8") && t.contains("deploy.sh") && t.contains("failed"), "{t}");
        }
        assert!(stage::drawn(&mut v, 120, 24).contains("cp \"$FILE\" \"$DIR\""));
        stage::press(&mut v, KeyCode::Home);
        stage::press(&mut v, KeyCode::Char(' '));
        for _ in 0..2 {
            assert!(matches!(stage::press(&mut v, KeyCode::Enter), Next::Leave(Some(Out::Say(_, true)))));
        }
        let text = std::fs::read_to_string(d.join("deploy.sh")).unwrap();
        assert!(text.contains("ls -l\n") && !text.contains("instal\n") && !text.contains("Hunter2") && text.contains("# a password was here"), "{text}");
        assert!(d.join("deploy-1.sh").exists());
        assert_eq!(file_for("", "/x"), Path::new("/x/session.sh"));
        let _ = std::fs::remove_dir_all(&d);
    }
}

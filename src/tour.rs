//! `brash-tour`: a walk through what brash does, on a screen of its own. Each page plays a small
//! demonstration, and `Enter` takes its example to your line. Nothing is run by the tour.

use std::io;
use std::time::{Duration, Instant};

use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Paragraph, Widget, Wrap};

/// One moment of a demonstration.
#[derive(Clone, Copy)]
enum Step {
    /// typed at the prompt, letter by letter
    Type(&'static str),
    /// a key of its own is pressed
    Key(&'static str),
    /// what was typed runs: it goes up with the output
    Run,
    /// a line of output; its first character says the color: `+` good, `!` bad, `~` faint,
    /// `*` chosen, anything else (a space) plain
    Out(&'static str),
    Pause(u64),
}
use Step::*;

struct Page {
    title: &'static str,
    /// what it is, in a few words
    text: &'static str,
    /// the key or command, and what it does
    keys: &'static [(&'static str, &'static str)],
    demo: &'static [Step],
    /// what `Enter` puts on the line
    example: &'static str,
}

const PAGES: &[Page] = &[
    Page {
        title: "Welcome",
        text: "brash keeps a bar at the bottom where you write, and your own shell runs what you write. Here is what it adds. Nothing in this tour runs anything.",
        keys: &[("→ space", "next page"), ("←", "back"), ("Enter", "take the example to your line"), ("q", "leave")],
        demo: &[Pause(300), Type("echo hello"), Pause(300), Run, Out(" hello"), Out("+ ✓  3ms")],
        example: "",
    },
    Page {
        title: "It helps while you type",
        text: "Commands are colored as you write them, a command that does not exist shows in red, and Tab completes names, options and subcommands.",
        keys: &[("Tab", "complete, with a list"), ("→", "take the suggestion"), ("Alt+P", "everything brash can do")],
        demo: &[Type("gti status"), Pause(500), Run, Out("! gti: command not found"), Out("! ✗ exit 127"), Out("~ did you mean: git status   → takes it"), Pause(600), Key("→"), Type("git status"), Pause(300), Run, Out(" On branch main"), Out("+ ✓  8ms")],
        example: "git status",
    },
    Page {
        title: "Commands of several lines",
        text: "An unfinished command goes on to the next line instead of failing. Move around it with the arrows, or open it in your editor.",
        keys: &[("Alt+Enter", "a new line anywhere"), ("Ctrl+X Ctrl+E", "edit in your editor")],
        demo: &[Type("for f in *.rs; do"), Key("Enter"), Type("\n  wc -l \"$f\""), Key("Enter"), Type("\ndone"), Pause(300), Run, Out("  210 main.rs"), Out("   64 lib.rs"), Out("+ ✓  6ms")],
        example: "for f in *; do\n  echo \"$f\"\ndone",
    },
    Page {
        title: "Every command is a block",
        text: "Go back through what ran: copy the output, edit the command again, fold it, or search all of it.",
        keys: &[("Ctrl+↑", "choose a block"), ("c  y  m", "copy output, command, Markdown"), ("space", "fold"), ("Alt+/", "search the output"), ("Ctrl+R", "search the history")],
        demo: &[Type("make test"), Run, Out(" running 12 tests"), Out(" test result: ok. 12 passed"), Out("+ ✓  2.1s"), Pause(500), Key("Ctrl+↑"), Out("* ▎block 1/1 ✓ make test"), Pause(500), Key("c"), Out("~ copied the output")],
        example: "",
    },
    Page {
        title: "Use what the output says",
        text: "Pick a path, a hash or a number out of what was printed, or see columns as a table you can sort and filter.",
        keys: &[("Alt+O", "take a word of the output"), ("t on a block", "see it as a table"), ("brash-table", "the last output, or a file")],
        demo: &[Type("git log --oneline -2"), Run, Out(" f929aac Version 0.1.18"), Out(" 5843ece Version 0.1.17"), Pause(400), Type("git show "), Key("Alt+O"), Out("* ▸ f929aac"), Pause(500), Key("Enter"), Type("f929aac")],
        example: "df -h",
    },
    Page {
        title: "Compare, share, watch",
        text: "See what changed since the last run, save a command and its output as a picture, or run it again every time your files change.",
        keys: &[("brash-diff", "against the run before"), ("brash-share", "SVG, or md for Markdown"), ("brash-watch", "again when files change")],
        demo: &[Type("ls"), Run, Out(" a.txt  b.txt  new.txt"), Out("+ ✓  4ms"), Type("brash-diff"), Run, Out("! - a.txt  b.txt"), Out("+ + a.txt  b.txt  new.txt")],
        example: "brash-share",
    },
    Page {
        title: "Recipes and shortcuts",
        text: "Keep the commands you always have to look up, with holes to fill. And jump to a directory by a piece of its name.",
        keys: &[("recipe add NAME …", "keep one, with {{holes}}"), ("Tab", "go to the next hole"), ("z words", "jump to a directory")],
        demo: &[Type("recipe add find find . -name '{{what}}'"), Run, Out("~ kept: find"), Type("find . -name '‹what›'"), Pause(700), Key("Tab"), Pause(300), Run, Out(" ./notes.md"), Type("z proj"), Run, Out("~ ~/code/projects")],
        example: "recipe add find find . -name '{{what}}'",
    },
    Page {
        title: "Go on from an output",
        text: "Filter what was printed without running it again, jump through the errors, open JSON as a tree, keep an output in sight, or save the session.",
        keys: &[("| command", "on the last output"), ("Alt+E", "open the next error"), ("brash-json", "JSON as a tree"), ("brash-pin", "keep it above the bar"), ("brash-save x.sh", "also .md and .cast")],
        demo: &[Type("make"), Run, Out(" warning: unused variable"), Out("! main.c:12:5: error: expected ';'"), Out("! ✗ exit 2"), Pause(400), Type("| grep error"), Run, Out(" main.c:12:5: error: expected ';'"), Pause(500), Key("Alt+E"), Out("~ your editor opens main.c at line 12")],
        example: "brash-save session.md",
    },
    Page {
        title: "Less to remember",
        text: "Ask what the options do, pick a branch or a process from a list, leave the next command waiting, and compare two outputs.",
        keys: &[("Alt+H", "what the options do"), ("Tab", "choose a branch, a process…"), ("Alt+Q", "queue while one runs"), ("v twice", "two blocks side by side"), ("Ctrl+click", "decode a timestamp or JWT")],
        demo: &[Type("tar -xzf"), Key("Alt+H"), Out("* -x  extract files from an archive"), Out("* -z  filter the archive through gzip"), Out("* -f  use archive file"), Pause(900), Type("git switch "), Key("Tab"), Out("* ▸ feature/login   2 days ago · add the form"), Out("   fix/typo        a week ago · readme")],
        example: "git switch ",
    },
    Page {
        title: "At hand",
        text: "Go back to the directory before with a key, put an environment variable on the line, run a command again every few seconds, and let a long one tell you when it ends.",
        keys: &[("Alt+←  Alt+→", "back / forward in directories"), ("Alt+V", "an environment variable"), ("brash-every 5 cmd", "again every 5 seconds"), ("brash-alias", "a short name for a long command"), ("brash-notify cmd", "tell me when it ends")],
        demo: &[Type("cd /etc"), Run, Type("cd /var/log"), Run, Key("Alt+←"), Out("~ back in /etc"), Pause(700), Type("brash-every 5 df -h /"), Run, Out(" /dev/sda1  100G  41G  59G  41% /"), Out("~ again in 5s: it says if the output changed")],
        example: "brash-every 5 date",
    },
    Page {
        title: "A shell that stays",
        text: "With bash or zsh, one shell runs everything (persistent_shell = 0 turns it off): variables, source and background jobs stay from one command to the next.",
        keys: &[("Ctrl+Z", "stop the program"), ("fg  bg  jobs", "as always")],
        demo: &[Type("export STAGE=test"), Run, Type("sleep 100"), Run, Key("Ctrl+Z"), Out("~ [1]+  Stopped   sleep 100"), Type("bg; echo $STAGE"), Run, Out(" [1]+ sleep 100 &"), Out(" test")],
        example: "jobs",
    },
    Page {
        title: "Make it yours",
        text: "Several bars, dozens of themes and prompt tokens, your own segments. Click the branch or the directory on the bar to copy it.",
        keys: &[("Shift+Tab", "another bar"), ("brash-themes", "choose a theme"), ("brash --dump-config", "every option")],
        demo: &[Type("brash-themes"), Run, Out("* ▸ dracula"), Out("   nord"), Out("   gruvbox-dark"), Out("   tokyo-night"), Pause(500), Out("~ that is the tour: Alt+P has it all at hand")],
        example: "brash-themes",
    },
];

/// Between letters, and what a key, a run and a line of output take, in milliseconds.
const LETTER: u64 = 35;
const KEY: u64 = 450;
const RUN: u64 = 300;
const OUT: u64 = 110;

/// The demonstration at some moment.
#[derive(Default, PartialEq, Debug)]
struct Shown {
    /// what has gone up, with its color character
    above: Vec<(char, String)>,
    typed: String,
    key: Option<&'static str>,
    done: bool,
}

fn at(demo: &[Step], mut ms: u64) -> Shown {
    let mut s = Shown::default();
    for step in demo {
        let takes = match step {
            Type(t) => t.chars().count() as u64 * LETTER,
            Key(_) => KEY,
            Run => RUN,
            Out(_) => OUT,
            Pause(p) => *p,
        };
        match step {
            Type(t) => {
                s.key = None;
                // (a new line is the same command going on; anything else starts one)
                if !t.starts_with('\n') && !s.typed.ends_with(' ') {
                    s.typed.clear();
                }
                s.typed.extend(t.chars().take((ms / LETTER) as usize));
            }
            Key(k) => s.key = Some(k),
            Run => {
                for (i, line) in std::mem::take(&mut s.typed).split('\n').enumerate() {
                    s.above.push((if i == 0 { '$' } else { '>' }, line.to_string()));
                }
                s.key = None;
            }
            Out(line) => {
                let mut c = line.chars();
                let color = c.next().unwrap_or(' ');
                s.above.push((color, c.as_str().to_string()));
            }
            Pause(_) => {}
        }
        if ms < takes {
            return s;
        }
        ms -= takes;
    }
    s.done = true;
    s
}

struct Colors {
    accent: Color,
    good: Color,
    bad: Color,
    border: Color,
}

fn demo_lines(shown: &Shown, c: &Colors, height: usize) -> Vec<Line<'static>> {
    let prompt = Style::default().fg(c.accent).add_modifier(Modifier::BOLD);
    let command = Style::default().add_modifier(Modifier::BOLD);
    let faint = Style::default().add_modifier(Modifier::DIM);
    let mut lines: Vec<Line<'static>> = shown
        .above
        .iter()
        .map(|(color, text)| {
            let text = text.clone();
            match color {
                '$' => Line::from(vec![Span::styled("❯ ", prompt), Span::styled(text, command)]),
                '>' => Line::from(vec![Span::styled("> ", faint), Span::styled(text, command)]),
                '+' => Line::from(Span::styled(text, Style::default().fg(c.good))),
                '!' => Line::from(Span::styled(text, Style::default().fg(c.bad))),
                '~' => Line::from(Span::styled(text, faint)),
                '*' => Line::from(Span::styled(text, Style::default().fg(c.accent).add_modifier(Modifier::REVERSED))),
                _ => Line::from(text),
            }
        })
        .collect();
    // the line being written, with its cursor and the key just pressed
    let typed: Vec<&str> = shown.typed.split('\n').collect();
    for (i, text) in typed.iter().enumerate() {
        let mut spans = vec![Span::styled(if i == 0 { "❯ " } else { "> " }, if i == 0 { prompt } else { faint }), Span::styled(text.to_string(), command)];
        if i + 1 == typed.len() {
            spans.push(Span::styled(" ", Style::default().add_modifier(Modifier::REVERSED)));
            if let Some(k) = shown.key {
                spans.push(Span::raw("   "));
                spans.push(Span::styled(format!(" {k} "), Style::default().fg(c.accent).add_modifier(Modifier::REVERSED | Modifier::BOLD)));
            }
        }
        lines.push(Line::from(spans));
    }
    let extra = lines.len().saturating_sub(height);
    lines.split_off(extra)
}

pub struct Tour {
    page: usize,
    /// when the page was opened
    since: Instant,
    logo: Vec<Line<'static>>,
}

/// What a key asks for: `Some` ends the tour, with what goes on the line.
type Done = Option<Option<&'static str>>;

impl Tour {
    pub fn new(logo: Vec<Line<'static>>) -> Tour {
        Tour { page: 0, since: Instant::now(), logo }
    }

    fn go(&mut self, page: usize) {
        if page != self.page {
            (self.page, self.since) = (page, Instant::now());
        }
    }

    fn key(&mut self, k: KeyEvent) -> Done {
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        match k.code {
            KeyCode::Esc | KeyCode::Char('q') => return Some(None),
            KeyCode::Char('c' | 'g' | 'd') if ctrl => return Some(None),
            KeyCode::Right | KeyCode::Down | KeyCode::PageDown | KeyCode::Char(' ' | 'l' | 'j' | 'n') | KeyCode::Tab => {
                if self.page + 1 == PAGES.len() {
                    return Some(None);
                }
                self.go(self.page + 1);
            }
            KeyCode::Left | KeyCode::Up | KeyCode::PageUp | KeyCode::Backspace | KeyCode::BackTab | KeyCode::Char('h' | 'k' | 'p') => self.go(self.page.saturating_sub(1)),
            KeyCode::Home => self.go(0),
            KeyCode::End => self.go(PAGES.len() - 1),
            KeyCode::Char(c @ '1'..='9') => self.go((c as usize - '1' as usize).min(PAGES.len() - 1)),
            // again
            KeyCode::Char('r') => self.since = Instant::now(),
            KeyCode::Enter => {
                let example = PAGES[self.page].example;
                if example.is_empty() {
                    return self.key(KeyEvent::new(KeyCode::Right, KeyModifiers::NONE));
                }
                return Some(Some(example));
            }
            _ => {}
        }
        None
    }

    fn draw(&self, area: Rect, buf: &mut Buffer, elapsed: u64) {
        let theme = crate::theme::colors();
        let c = Colors { accent: theme.accent, good: theme.success, bad: theme.error, border: theme.border };
        let page = &PAGES[self.page];
        let width = area.width.saturating_sub(4).min(76);
        let left = area.x + (area.width - width) / 2;
        let bottom = area.bottom().saturating_sub(1);
        let mut y = area.y;
        let mut put = |y: u16, h: u16, lines: Vec<Line<'static>>| {
            let h = h.min(bottom.saturating_sub(y));
            if h > 0 {
                Paragraph::new(lines).wrap(Wrap { trim: false }).render(Rect::new(left, y, width, h), buf);
            }
        };

        // the logo, only where it leaves room for the rest
        if self.page == 0 && !self.logo.is_empty() && area.height as usize >= self.logo.len() + 19 && width >= 50 {
            y += 1;
            put(y, self.logo.len() as u16, self.logo.clone());
            y += self.logo.len() as u16;
        }
        y += 1;
        let title = Line::from(vec![
            Span::styled(format!(" {} ", self.page + 1), Style::default().fg(c.accent).add_modifier(Modifier::REVERSED | Modifier::BOLD)),
            Span::raw(" "),
            Span::styled(page.title, Style::default().fg(c.accent).add_modifier(Modifier::BOLD)),
        ]);
        put(y, 1, vec![title]);
        y += 2;
        let text = Paragraph::new(page.text).wrap(Wrap { trim: true });
        let rows = text.line_count(width.max(1)) as u16;
        put(y, rows, vec![Line::from(page.text)]);
        y += rows + 1;

        // the demonstration takes what the keys leave
        let keys = page.keys.len() as u16;
        let room = bottom.saturating_sub(y).saturating_sub(keys + 1);
        let boxed = room.clamp(0, 11);
        if boxed >= 4 {
            let frame = Rect::new(left, y, width, boxed);
            let shown = at(page.demo, elapsed);
            let mark = if shown.done { " r: again " } else { "" };
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(c.border))
                .title_bottom(Line::from(Span::styled(mark, Style::default().add_modifier(Modifier::DIM))).right_aligned())
                .render(frame, buf);
            let inside = Rect::new(left + 2, y + 1, width.saturating_sub(4), boxed - 2);
            Paragraph::new(demo_lines(&shown, &c, inside.height as usize)).render(inside, buf);
            y += boxed + 1;
        }

        let wide = page.keys.iter().map(|(k, _)| k.chars().count()).max().unwrap_or(0);
        let lines: Vec<Line> = page
            .keys
            .iter()
            .map(|(k, what)| Line::from(vec![Span::styled(format!("{k:<wide$}  "), Style::default().fg(c.accent).add_modifier(Modifier::BOLD)), Span::raw(*what)]))
            .collect();
        let h = keys.min(bottom.saturating_sub(y));
        if h > 0 {
            Paragraph::new(lines).render(Rect::new(left, y, width, h), buf);
        }

        // where you are, and how to move
        let dots: String = (0..PAGES.len()).map(|i| if i == self.page { '●' } else { '·' }).collect();
        let enter = if page.example.is_empty() { "" } else { "⏎ try it · " };
        let last = if self.page + 1 == PAGES.len() { "→ finish" } else { "← → pages" };
        let footer = Line::from(vec![
            Span::styled(format!(" {dots}  "), Style::default().fg(c.accent)),
            Span::styled(format!("{enter}{last} · q leave"), Style::default().add_modifier(Modifier::DIM)),
        ]);
        Paragraph::new(footer).render(Rect::new(area.x, bottom, area.width, 1), buf);
    }

    /// Show it until it is left. Returns what is to be put on the line.
    pub fn show(mut self) -> io::Result<Option<&'static str>> {
        use crossterm::terminal::{EnterAlternateScreen, LeaveAlternateScreen};
        crossterm::execute!(io::stdout(), EnterAlternateScreen)?;
        let result = self.run();
        crossterm::execute!(io::stdout(), LeaveAlternateScreen)?;
        result
    }

    fn run(&mut self) -> io::Result<Option<&'static str>> {
        let mut terminal = ratatui::Terminal::new(ratatui::backend::CrosstermBackend::new(io::stdout()))?;
        terminal.clear()?;
        self.since = Instant::now();
        loop {
            let elapsed = self.since.elapsed().as_millis() as u64;
            terminal.draw(|f| {
                let area = f.area();
                self.draw(area, f.buffer_mut(), elapsed);
            })?;
            // while it plays, a frame every little while; then only keys move it
            let wait = if at(PAGES[self.page].demo, elapsed).done { 3_600_000 } else { 30 };
            if event::poll(Duration::from_millis(wait))? {
                if let Event::Key(k) = event::read()? {
                    if k.kind != KeyEventKind::Release {
                        if let Some(done) = self.key(k) {
                            return Ok(done);
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drawn(tour: &Tour, w: u16, h: u16, elapsed: u64) -> String {
        let area = Rect::new(0, 0, w, h);
        let mut buf = Buffer::empty(area);
        tour.draw(area, &mut buf, elapsed);
        (0..h).map(|y| (0..w).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>() + "\n").collect()
    }

    #[test]
    fn a_demonstration_is_typed_and_then_runs() {
        let demo = &[Type("ls -l"), Pause(100), Run, Out("+ok")];
        assert_eq!(at(demo, 2 * LETTER).typed, "ls");
        let end = at(demo, 60_000);
        assert!(end.done && end.typed.is_empty());
        assert_eq!(end.above, [('$', "ls -l".to_string()), ('+', "ok".to_string())]);
    }

    #[test]
    fn lines_of_one_command_stay_together() {
        let demo = &[Type("for x; do"), Key("Enter"), Type("\ndone"), Run];
        assert_eq!(at(demo, 60_000).above, [('$', "for x; do".to_string()), ('>', "done".to_string())]);
    }

    #[test]
    fn every_page_fits_in_a_small_terminal_and_none_breaks_in_a_tiny_one() {
        let mut tour = Tour::new(Vec::new());
        for (i, page) in PAGES.iter().enumerate() {
            tour.page = i;
            let screen = drawn(&tour, 80, 24, 60_000);
            assert!(screen.contains(page.title) && screen.contains("q leave"), "{screen}");
            // the last of its keys is in sight too
            assert!(screen.contains(page.keys.last().unwrap().1), "{screen}");
            for (w, h) in [(40, 12), (20, 5), (4, 1), (1, 1)] {
                drawn(&tour, w, h, 500);
            }
        }
    }

    #[test]
    fn keys_move_and_take_the_example() {
        let press = |t: &mut Tour, code| t.key(KeyEvent::new(code, KeyModifiers::NONE));
        let mut tour = Tour::new(Vec::new());
        // the first page has nothing to take: Enter goes on
        assert_eq!(press(&mut tour, KeyCode::Enter), None);
        assert_eq!(tour.page, 1);
        assert_eq!(press(&mut tour, KeyCode::Enter), Some(Some("git status")));
        assert_eq!(press(&mut tour, KeyCode::Left), None);
        assert_eq!(tour.page, 0);
        press(&mut tour, KeyCode::End);
        assert_eq!(press(&mut tour, KeyCode::Right), Some(None));
        assert_eq!(press(&mut tour, KeyCode::Char('q')), Some(None));
    }
}

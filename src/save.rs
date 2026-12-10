//! `brash-save`: several commands of the session as a script, as Markdown step by step, or as a
//! recording (asciicast v2, what `asciinema` plays).

use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;

/// A command that ran: what it printed (as it looked) and how long it took.
pub struct Step {
    pub command: String,
    pub output: Vec<Line<'static>>,
    pub ms: u128,
}

fn plain(line: &Line) -> String {
    line.spans.iter().map(|s| s.content.as_ref()).collect::<String>().trim_end().to_string()
}

pub fn script(steps: &[Step]) -> String {
    let mut out = String::from("#!/usr/bin/env bash\nset -e\n\n");
    for s in steps {
        // (`| grep x` worked on what was printed before: it goes on from the line above)
        if s.command.starts_with('|') {
            out.push_str("# then, on what that printed: ");
        }
        out.push_str(&s.command);
        out.push('\n');
    }
    out
}

pub fn markdown(steps: &[Step]) -> String {
    let mut out = String::new();
    for (i, s) in steps.iter().enumerate() {
        let output = s.output.iter().map(plain).collect::<Vec<_>>().join("\n");
        out.push_str(&format!("## {}. `{}`\n\n", i + 1, crate::multiline::one_line(&s.command).replace('`', "'")));
        out.push_str(&crate::share::markdown(&s.command, output.trim_end()));
        out.push('\n');
    }
    out
}

fn color(c: Color, base: u8) -> Option<String> {
    use Color::*;
    let named = [Black, Red, Green, Yellow, Blue, Magenta, Cyan, Gray, DarkGray, LightRed, LightGreen, LightYellow, LightBlue, LightMagenta, LightCyan, White];
    match c {
        Reset => None,
        Rgb(r, g, b) => Some(format!("{};2;{r};{g};{b}", base + 8)),
        Indexed(i) => Some(format!("{};5;{i}", base + 8)),
        c => named.iter().position(|&n| n == c).map(|i| if i < 8 { (base + i as u8).to_string() } else { (base + 60 + i as u8 - 8).to_string() }),
    }
}

/// The line with its colors, as a terminal takes it.
fn ansi(line: &Line) -> String {
    let mut out = String::new();
    for span in &line.spans {
        let style: Style = line.style.patch(span.style);
        let mut codes: Vec<String> = [(Modifier::BOLD, "1"), (Modifier::DIM, "2"), (Modifier::ITALIC, "3"), (Modifier::UNDERLINED, "4"), (Modifier::REVERSED, "7")]
            .iter()
            .filter(|(m, _)| style.add_modifier.contains(*m))
            .map(|(_, c)| c.to_string())
            .collect();
        codes.extend(style.fg.and_then(|c| color(c, 30)));
        codes.extend(style.bg.and_then(|c| color(c, 40)));
        let text: String = span.content.chars().filter(|c| !c.is_control()).collect();
        if codes.is_empty() {
            out.push_str(&text);
        } else {
            out.push_str(&format!("\x1b[{}m{text}\x1b[0m", codes.join(";")));
        }
    }
    out
}

fn json_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The recording: each command is typed, and its output comes over the time it took (not more
/// than a few seconds: it is to be watched).
pub fn cast(steps: &[Step], cols: u16, rows: u16) -> String {
    let mut out = format!("{{\"version\": 2, \"width\": {cols}, \"height\": {rows}}}\n");
    let mut at = 0.2;
    let say = |out: &mut String, at: f64, text: &str| out.push_str(&format!("[{at:.3}, \"o\", {}]\n", json_string(text)));
    for s in steps {
        // a marker for each command: the player can jump from one to the next
        out.push_str(&format!("[{at:.3}, \"m\", {}]\n", json_string(s.command.lines().next().unwrap_or(""))));
        say(&mut out, at, "\x1b[1;32m$\x1b[0m ");
        at += 0.4;
        for c in s.command.chars() {
            say(&mut out, at, &if c == '\n' { "\r\n> ".to_string() } else { c.to_string() });
            at += 0.04;
        }
        at += 0.3;
        say(&mut out, at, "\r\n");
        let took = (s.ms as f64 / 1000.0).clamp(0.1, 4.0);
        // (a long output goes in a few pieces)
        let pieces = s.output.len().clamp(1, 40);
        for chunk in s.output.chunks(s.output.len().div_ceil(pieces).max(1)) {
            at += took / pieces as f64;
            say(&mut out, at, &chunk.iter().map(|l| ansi(l) + "\r\n").collect::<String>());
        }
        // the time to read what came out: more for a longer output
        at += (0.8 + s.output.len() as f64 * 0.06).clamp(1.0, 6.0);
    }
    say(&mut out, at + 1.0, "");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::text::Span;

    fn steps() -> Vec<Step> {
        let red = Line::from(Span::styled("a \"b\"", Style::default().fg(Color::Red)));
        vec![Step { command: "ls".into(), output: vec![red], ms: 100 }, Step { command: "| wc".into(), output: vec![], ms: 0 }]
    }

    #[test]
    fn as_a_script_and_as_markdown() {
        assert_eq!(script(&steps()), "#!/usr/bin/env bash\nset -e\n\nls\n# then, on what that printed: | wc\n");
        assert!(markdown(&steps()).starts_with("## 1. `ls`\n\n```console\n$ ls\na \"b\"\n```\n\n## 2."));
    }

    #[test]
    fn as_a_recording() {
        let out = cast(&steps(), 80, 24);
        assert!(out.starts_with("{\"version\": 2, \"width\": 80, \"height\": 24}\n[0.200, \"m\", \"ls\"]\n[0.200, \"o\", "));
        // a marker for each command, and the pause after a longer output is longer
        assert_eq!(out.matches("\"m\"").count(), 2);
        assert!(out.contains(r#""\u001b[31ma \"b\"\u001b[0m\r\n""#), "{out}");
    }
}

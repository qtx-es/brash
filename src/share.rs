//! A command and its output to be shown to others: a picture (SVG) with the colors of the screen,
//! or Markdown to paste. Nothing is sent anywhere.

use ratatui::style::{Color, Modifier};
use ratatui::text::{Line, Span};

const BACK: &str = "#16161e";
const FRONT: &str = "#d8dae5";
/// A character cell, and the margin around.
const CELL: f64 = 8.4;
const ROW: usize = 19;
const MARGIN: usize = 18;

/// The sixteen colors a terminal has by name, as many themes draw them.
const NAMED: [&str; 16] = [
    "#1d1f27", "#e5646e", "#8fc76a", "#e2b55c", "#6a9bf4", "#c285e0", "#56c2cf", "#c5c8d6",
    "#6b7089", "#f27c86", "#a6dc84", "#f0ca77", "#86b1ff", "#d49cf0", "#74d8e4", "#ffffff",
];

fn hex(color: Color) -> Option<String> {
    use Color::*;
    let named = |i: usize| Some(NAMED[i].to_string());
    match color {
        Reset => None,
        Black => named(0),
        Red => named(1),
        Green => named(2),
        Yellow => named(3),
        Blue => named(4),
        Magenta => named(5),
        Cyan => named(6),
        Gray => named(7),
        DarkGray => named(8),
        LightRed => named(9),
        LightGreen => named(10),
        LightYellow => named(11),
        LightBlue => named(12),
        LightMagenta => named(13),
        LightCyan => named(14),
        White => named(15),
        Rgb(r, g, b) => Some(format!("#{r:02x}{g:02x}{b:02x}")),
        Indexed(i) if i < 16 => named(i as usize),
        Indexed(i) if i < 232 => {
            let level = |n: u8| if n == 0 { 0 } else { 55 + 40 * n };
            let n = i - 16;
            Some(format!("#{:02x}{:02x}{:02x}", level(n / 36), level(n / 6 % 6), level(n % 6)))
        }
        Indexed(i) => {
            let g = 8 + 10 * (i - 232);
            Some(format!("#{g:02x}{g:02x}{g:02x}"))
        }
    }
}

fn escape(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).collect::<String>().replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

pub fn svg(lines: &[Line]) -> String {
    let cols = lines.iter().map(Line::width).max().unwrap_or(0).max(40);
    let width = (cols as f64 * CELL).ceil() as usize + 2 * MARGIN;
    let height = lines.len() * ROW + 2 * MARGIN;
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\">\n\
         <rect width=\"100%\" height=\"100%\" rx=\"10\" fill=\"{BACK}\"/>\n\
         <g font-family=\"ui-monospace, 'JetBrains Mono', 'DejaVu Sans Mono', Menlo, monospace\" font-size=\"14\" fill=\"{FRONT}\">\n"
    );
    for (row, line) in lines.iter().enumerate() {
        let top = MARGIN + row * ROW;
        let mut col = 0;
        for span in &line.spans {
            let w = Span::width(span);
            let style = line.style.patch(span.style);
            let reversed = style.add_modifier.contains(Modifier::REVERSED);
            let (mut fg, mut bg) = (style.fg.and_then(hex), style.bg.and_then(hex));
            if reversed {
                (fg, bg) = (Some(bg.unwrap_or_else(|| BACK.into())), Some(fg.unwrap_or_else(|| FRONT.into())));
            }
            let (x, len) = (MARGIN as f64 + col as f64 * CELL, w as f64 * CELL);
            if let Some(bg) = bg {
                out.push_str(&format!("<rect x=\"{x:.1}\" y=\"{top}\" width=\"{len:.1}\" height=\"{ROW}\" fill=\"{bg}\"/>\n"));
            }
            if !span.content.trim().is_empty() {
                let mut extra = fg.map(|c| format!(" fill=\"{c}\"")).unwrap_or_default();
                if style.add_modifier.contains(Modifier::BOLD) {
                    extra.push_str(" font-weight=\"bold\"");
                }
                if style.add_modifier.contains(Modifier::DIM) {
                    extra.push_str(" opacity=\"0.6\"");
                }
                if style.add_modifier.contains(Modifier::UNDERLINED) {
                    extra.push_str(" text-decoration=\"underline\"");
                }
                // (the length is said so that the columns line up whatever the font)
                out.push_str(&format!("<text x=\"{x:.1}\" y=\"{}\" textLength=\"{len:.1}\" xml:space=\"preserve\"{extra}>{}</text>\n", top + 14, escape(&span.content)));
            }
            col += w;
        }
    }
    out.push_str("</g>\n</svg>\n");
    out
}

pub fn markdown(command: &str, output: &str) -> String {
    // a fence longer than any inside
    let mut fence = "```".to_string();
    while output.contains(&fence) || command.contains(&fence) {
        fence.push('`');
    }
    let output = if output.is_empty() { String::new() } else { format!("\n{output}") };
    format!("{fence}console\n$ {command}{output}\n{fence}\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::style::Style;

    #[test]
    fn a_picture_with_its_colors() {
        let line = Line::from(vec![Span::styled("a<b ", Style::default().fg(Color::Red)), Span::styled("ok", Style::default().fg(Color::Rgb(1, 2, 3)).add_modifier(Modifier::BOLD))]);
        let out = svg(&[line]);
        assert!(out.contains(">a&lt;b </text>") && out.contains("fill=\"#e5646e\"") && out.contains("fill=\"#010203\" font-weight=\"bold\""), "{out}");
        assert!(out.starts_with("<svg") && out.ends_with("</svg>\n"));
        assert_eq!(hex(Color::Indexed(196)).as_deref(), Some("#ff0000"));
    }

    #[test]
    fn markdown_to_paste() {
        assert_eq!(markdown("ls", "a\nb"), "```console\n$ ls\na\nb\n```\n");
        assert_eq!(markdown("cat x.md", "```"), "````console\n$ cat x.md\n```\n````\n");
    }
}

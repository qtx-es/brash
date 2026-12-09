//! How things look, beyond the theme's colors: the border of the boxes, a gradient on the lines, icons
//! for files, a stripe on every other row, colors for the levels of a log. Set once from the
//! configuration; read where things are drawn.

use ratatui::style::Color;
use ratatui::widgets::BorderType;
use std::sync::RwLock;

/// An RGB color, and the two ends of a gradient.
pub type Rgb = (u8, u8, u8);
pub type Ends = (Rgb, Rgb);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Icons {
    None,
    /// Nerd Font glyphs (the font has to be one of those)
    Nerd,
    Emoji,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub border: BorderType,
    /// the two ends of the gradient of the lines and the logo
    pub gradient: Option<Ends>,
    pub icons: Icons,
    /// the background of every other line of output (`None`: no stripes)
    pub zebra: Option<Color>,
    pub log_colors: bool,
    pub block_bar: bool,
    pub block_time: bool,
    pub fade: bool,
}

impl Default for Look {
    fn default() -> Look {
        Look { border: BorderType::Plain, gradient: None, icons: Icons::None, zebra: None, log_colors: true, block_bar: false, block_time: false, fade: true }
    }
}

static LOOK: RwLock<Look> = RwLock::new(Look { border: BorderType::Plain, gradient: None, icons: Icons::None, zebra: None, log_colors: true, block_bar: false, block_time: false, fade: true });

pub fn set(look: Look) {
    *LOOK.write().unwrap_or_else(|e| e.into_inner()) = look;
}

pub fn get() -> Look {
    *LOOK.read().unwrap_or_else(|e| e.into_inner())
}

pub fn parse_border(s: &str) -> Option<BorderType> {
    match s.trim().to_ascii_lowercase().as_str() {
        "plain" | "square" | "" => Some(BorderType::Plain),
        "rounded" | "round" => Some(BorderType::Rounded),
        "double" => Some(BorderType::Double),
        "thick" | "heavy" => Some(BorderType::Thick),
        _ => None,
    }
}

pub fn parse_icons(s: &str) -> Option<Icons> {
    match s.trim().to_ascii_lowercase().as_str() {
        "none" | "0" | "off" | "" => Some(Icons::None),
        "nerd" | "nerdfont" => Some(Icons::Nerd),
        "emoji" => Some(Icons::Emoji),
        _ => None,
    }
}

/// `zebra`: `dark` (or 1) and `light` for the stripe that suits the background; 0 for none.
pub fn parse_zebra(s: &str) -> Option<Option<Color>> {
    match s.trim().to_ascii_lowercase().as_str() {
        "0" | "off" | "none" | "" => Some(None),
        "1" | "on" | "dark" => Some(Some(Color::Indexed(235))),
        "light" => Some(Some(Color::Indexed(254))),
        _ => None,
    }
}

/// Put the color of its level on the word of a log line that says it (`ERROR`, `WARN`...), if the
/// line has no color of its own.
pub fn color_level(line: ratatui::text::Line<'static>) -> ratatui::text::Line<'static> {
    use ratatui::text::{Line, Span};
    if !get().log_colors || line.spans.iter().any(|s| s.style.fg.is_some()) {
        return line;
    }
    let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
    let Some(level) = level_of(&text) else { return line };
    let word = match level {
        Level::Error => ["ERROR", "ERR", "FATAL", "CRITICAL", "PANIC", "SEVERE"].as_slice(),
        Level::Warn => ["WARNING", "WARN"].as_slice(),
        Level::Info => ["INFO", "NOTICE"].as_slice(),
        Level::Debug => ["DEBUG", "TRACE", "VERBOSE"].as_slice(),
    };
    let head: String = text.chars().take(48).collect();
    let Some((at, found)) = word.iter().filter_map(|w| head.find(w).map(|i| (i, *w))).min_by_key(|(i, _)| *i) else { return line };
    let th = crate::theme::colors();
    let style = match level {
        Level::Error => ratatui::style::Style::default().fg(th.error).add_modifier(ratatui::style::Modifier::BOLD),
        Level::Warn => ratatui::style::Style::default().fg(th.warn),
        Level::Info => ratatui::style::Style::default().fg(th.accent),
        Level::Debug => ratatui::style::Style::default().add_modifier(ratatui::style::Modifier::DIM),
    };
    let base = line.spans.first().map(|s| s.style).unwrap_or_default();
    let (before, after) = (&text[..at], &text[at + found.len()..]);
    let mut out = Line::from(vec![Span::styled(before.to_string(), base), Span::styled(found.to_string(), style), Span::styled(after.to_string(), base)]);
    out.style = line.style;
    out.alignment = line.alignment;
    out
}

/// `"#ff5f87, #5f87ff"`: two colors. `"theme"` is the theme's accent to its success color (None here).
pub fn parse_gradient(s: &str) -> Option<Ends> {
    let rgb = |t: &str| crate::theme::parse_color(t).map(crate::theme::spec_rgb).map(|h| ((h >> 16) as u8, (h >> 8) as u8, h as u8));
    let (a, b) = s.split_once(',')?;
    Some((rgb(a)?, rgb(b)?))
}

/// The color at `t` (0.0 to 1.0) between two.
pub fn lerp(a: (u8, u8, u8), b: (u8, u8, u8), t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    let m = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    Color::Rgb(m(a.0, b.0), m(a.1, b.1), m(a.2, b.2))
}

/// A color between two of the theme (when both are RGB; otherwise the second).
pub fn mix(a: Color, b: Color, t: f32) -> Color {
    match (a, b) {
        (Color::Rgb(r1, g1, b1), Color::Rgb(r2, g2, b2)) => lerp((r1, g1, b1), (r2, g2, b2), t),
        _ => b,
    }
}

/// The gradient's color for column `i` of `n`, if there is a gradient.
pub fn along(i: usize, n: usize) -> Option<Color> {
    let (a, b) = get().gradient?;
    Some(lerp(a, b, if n <= 1 { 0.0 } else { i as f32 / (n - 1) as f32 }))
}

/// An icon for a file or directory name, with the space after it ("" with no icons).
pub fn icon(name: &str, dir: bool) -> &'static str {
    let icons = get().icons;
    if icons == Icons::None {
        return "";
    }
    let ext = name.rsplit_once('.').map_or("", |(_, e)| e).to_ascii_lowercase();
    let kind = if dir {
        "dir"
    } else {
        match ext.as_str() {
            "rs" => "rust",
            "py" => "python",
            "js" | "ts" | "jsx" | "tsx" | "mjs" => "js",
            "go" => "go",
            "c" | "h" | "cpp" | "hpp" | "cc" => "c",
            "sh" | "bash" | "zsh" | "fish" => "shell",
            "md" | "txt" | "rst" => "text",
            "json" | "yaml" | "yml" | "toml" | "ini" | "conf" => "config",
            "png" | "jpg" | "jpeg" | "gif" | "svg" | "webp" => "image",
            "zip" | "gz" | "tar" | "xz" | "bz2" | "zst" => "archive",
            "lock" => "lock",
            _ => "file",
        }
    };
    match (icons, kind) {
        (Icons::Nerd, "dir") => "\u{f07b} ",
        (Icons::Nerd, "rust") => "\u{e7a8} ",
        (Icons::Nerd, "python") => "\u{e73c} ",
        (Icons::Nerd, "js") => "\u{e74e} ",
        (Icons::Nerd, "go") => "\u{e627} ",
        (Icons::Nerd, "c") => "\u{e61e} ",
        (Icons::Nerd, "shell") => "\u{f489} ",
        (Icons::Nerd, "text") => "\u{f15c} ",
        (Icons::Nerd, "config") => "\u{e615} ",
        (Icons::Nerd, "image") => "\u{f1c5} ",
        (Icons::Nerd, "archive") => "\u{f1c6} ",
        (Icons::Nerd, "lock") => "\u{f023} ",
        (Icons::Nerd, _) => "\u{f15b} ",
        (_, "dir") => "📁 ",
        (_, "image") => "🖼 ",
        (_, "archive") => "📦 ",
        (_, "shell") => "🐚 ",
        (_, "lock") => "🔒 ",
        (_, "text") => "📄 ",
        (_, "config") => "⚙ ",
        (_, _) => "📄 ",
    }
}

/// The level a line of a log says (`ERROR`, `WARN`, `INFO`, `DEBUG`...), by its first words.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Level {
    Error,
    Warn,
    Info,
    Debug,
}

pub fn level_of(line: &str) -> Option<Level> {
    // the word that says it, near the start (after a time, a bracket...): not any "error" in a sentence
    let head: String = line.chars().take(48).collect();
    for word in head.split(|c: char| !c.is_ascii_alphabetic()).filter(|w| !w.is_empty()).take(4) {
        let found = match word {
            "ERROR" | "ERR" | "FATAL" | "CRITICAL" | "PANIC" | "SEVERE" => Level::Error,
            "WARN" | "WARNING" => Level::Warn,
            "INFO" | "NOTICE" => Level::Info,
            "DEBUG" | "TRACE" | "VERBOSE" => Level::Debug,
            _ => continue,
        };
        return Some(found);
    }
    None
}

/// Is this line of output an error (`Some(true)`) or a warning (`Some(false)`)? For the marks at the side.
pub fn trouble(line: &str) -> Option<bool> {
    match level_of(line) {
        Some(Level::Error) => return Some(true),
        Some(Level::Warn) => return Some(false),
        _ => {}
    }
    let t = line.trim_start();
    let lower: String = t.chars().take(80).collect::<String>().to_lowercase();
    if lower.starts_with("error") || lower.contains(" error:") || lower.contains("error[") || lower.contains("panicked at") || lower.starts_with("npm err!") || lower.starts_with("fatal:") {
        Some(true)
    } else if lower.starts_with("warning") || lower.contains(" warning:") {
        Some(false)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_config_says() {
        assert_eq!(parse_border("Rounded"), Some(BorderType::Rounded));
        assert_eq!(parse_border("zigzag"), None);
        assert_eq!(parse_icons("nerd"), Some(Icons::Nerd));
        assert_eq!(parse_gradient("#000000, #ffffff"), Some(((0, 0, 0), (255, 255, 255))));
        assert_eq!(parse_gradient("#000000"), None);
    }

    #[test]
    fn a_gradient_goes_from_one_end_to_the_other() {
        assert_eq!(lerp((0, 0, 0), (200, 100, 50), 0.0), Color::Rgb(0, 0, 0));
        assert_eq!(lerp((0, 0, 0), (200, 100, 50), 1.0), Color::Rgb(200, 100, 50));
        assert_eq!(lerp((0, 0, 0), (200, 100, 50), 0.5), Color::Rgb(100, 50, 25));
    }

    #[test]
    fn the_level_gets_its_color_and_the_text_stays() {
        use ratatui::text::Line;
        let out = color_level(Line::from("2024-01-01 ERROR db: down"));
        let text: String = out.spans.iter().map(|s| s.content.as_ref()).collect();
        assert_eq!(text, "2024-01-01 ERROR db: down");
        assert_eq!(out.spans.iter().find(|s| s.content == "ERROR").map(|s| s.style.fg.is_some()), Some(true));
        // a line that has colors of its own, or says nothing, is left alone
        let own = Line::from(ratatui::text::Span::styled("ERROR x", ratatui::style::Style::default().fg(Color::Red)));
        assert_eq!(color_level(own.clone()), own);
        assert_eq!(color_level(Line::from("fine")), Line::from("fine"));
    }

    #[test]
    fn errors_and_warnings_for_the_side_marks() {
        assert_eq!(trouble("error[E0432]: unresolved import"), Some(true));
        assert_eq!(trouble("src/a.c:3:4: warning: unused"), Some(false));
        assert_eq!(trouble("thread 'x' panicked at src/a.rs:1:1"), Some(true));
        assert_eq!(trouble("0 errors, all fine"), None);
        assert_eq!(trouble("hello"), None);
    }

    #[test]
    fn levels_of_a_log() {
        assert_eq!(level_of("2024-01-01T10:00:00Z ERROR db: down"), Some(Level::Error));
        assert_eq!(level_of("[WARN] disk at 90%"), Some(Level::Warn));
        assert_eq!(level_of("INFO starting"), Some(Level::Info));
        assert_eq!(level_of("a sentence with an ERROR much later than the start of the line, see"), None);
        assert_eq!(level_of("nothing to see"), None);
    }
}

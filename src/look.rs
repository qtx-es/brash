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
    /// no `gradient` of its own was given: the lines take it from the theme (accent to path)
    pub gradient_theme: bool,
    pub icons: Icons,
    /// the background of every other line of output (`None`: no stripes)
    pub zebra: Option<Color>,
    pub log_colors: bool,
    pub block_bar: bool,
    pub block_time: bool,
    /// the result of a command (`✓ 3ms`) goes at the right end of its command line
    pub result_right: bool,
    pub fade: bool,
    /// the bar's lines glow slowly while a command runs
    pub breathe: bool,
    /// how long it has been running, at the right end of the bar's top line
    pub run_timer: bool,
    /// faint vertical guides in the indentation of the output
    pub indent_guides: bool,
    /// colors for diffs and JSON keys in the output
    pub syntax: bool,
    /// what goes between one command and the next
    pub gap: Gap,
    /// how the cursor of the line looks, and how it moves
    pub cursor: CursorStyle,
    pub cursor_blink: Blink,
    /// a command that took this many seconds or more gets a line that says when it ended (0: none)
    pub long_run: u32,
    /// what fills the empty part of the screen after a while without touching anything
    pub idle_fx: IdleFx,
    /// seconds without touching anything before it begins
    pub idle_after: u32,
    /// the color of those effects
    pub idle_color: IdleColor,
    pub idle_density: Density,
    /// the idle screen stays until Enter (not a security measure)
    pub idle_lock: bool,
    /// a command that fails shakes the bar for a moment
    pub glitch: bool,
    /// a light runs along the bar when the directory changes
    pub sweep: bool,
}

/// What can fill the screen when nothing is touched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdleKind {
    /// green (or themed) characters that fall
    Matrix,
    /// the same, with zeros and ones
    Binary,
    /// rows of hexadecimal bytes that are typed and erased
    Hex,
    /// drops of water, that splash on the last row
    Rain,
    /// flames that rise from the last row
    Fire,
}

/// (kind, its name, what it is)
pub const IDLE_KINDS: [(IdleKind, &str, &str); 5] = [
    (IdleKind::Matrix, "matrix", "characters that fall over the empty screen"),
    (IdleKind::Binary, "binary", "the same, with zeros and ones"),
    (IdleKind::Hex, "hex", "rows of hexadecimal bytes, typed and erased"),
    (IdleKind::Rain, "rain", "drops of water that splash on the last row"),
    (IdleKind::Fire, "fire", "flames that rise from the last row"),
];

/// The effects chosen (none: off). With several they take turns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IdleFx(pub u8);

impl IdleFx {
    pub const OFF: IdleFx = IdleFx(0);

    pub fn is_off(self) -> bool {
        self.0 == 0
    }

    /// The effects, in the order they take turns.
    pub fn kinds(self) -> Vec<IdleKind> {
        IDLE_KINDS.iter().enumerate().filter(|(i, _)| self.0 & (1 << i) != 0).map(|(_, (k, _, _))| *k).collect()
    }

    /// As it is written in the configuration: `0`, `matrix`, `matrix,pipes`.
    pub fn text(self) -> String {
        if self.is_off() {
            return "0".to_string();
        }
        if self.0 == (1 << IDLE_KINDS.len()) - 1 {
            return "all".to_string();
        }
        IDLE_KINDS.iter().enumerate().filter(|(i, _)| self.0 & (1 << i) != 0).map(|(_, (_, n, _))| *n).collect::<Vec<_>>().join(",")
    }
}

/// `matrix`, `matrix, pipes`, `all`, `0`.
pub fn parse_idle(s: &str) -> Option<IdleFx> {
    let mut bits = 0u8;
    for word in s.split(|c: char| c == ',' || c.is_whitespace()).filter(|w| !w.is_empty()) {
        match word.to_ascii_lowercase().as_str() {
            "0" | "off" | "none" => {}
            "all" => bits = (1 << IDLE_KINDS.len()) - 1,
            name => bits |= 1 << IDLE_KINDS.iter().position(|(_, n, _)| *n == name)?,
        }
    }
    Some(IdleFx(bits))
}

/// The color of the effects of the idle screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum IdleColor {
    /// the accent of the theme
    Theme,
    /// the green of the films
    Green,
    Rgb(u8, u8, u8),
}

pub fn parse_idle_color(s: &str) -> Option<IdleColor> {
    match s.trim().to_ascii_lowercase().as_str() {
        "" | "theme" | "auto" => Some(IdleColor::Theme),
        "green" | "matrix" => Some(IdleColor::Green),
        other => {
            let h = crate::theme::spec_rgb(crate::theme::parse_color(other)?);
            Some(IdleColor::Rgb((h >> 16) as u8, (h >> 8) as u8, h as u8))
        }
    }
}

/// How many columns (or rows) of the idle screen have something.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Density {
    Low,
    Medium,
    High,
}

pub fn parse_density(s: &str) -> Option<Density> {
    match s.trim().to_ascii_lowercase().as_str() {
        "low" | "few" | "1" => Some(Density::Low),
        "" | "medium" | "mid" | "2" => Some(Density::Medium),
        "high" | "many" | "3" => Some(Density::High),
        _ => None,
    }
}

impl Density {
    /// One in how many.
    pub fn one_in(self) -> u32 {
        match self {
            Density::Low => 6,
            Density::Medium => 3,
            Density::High => 2,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CursorStyle {
    Block,
    Underline,
    /// the letter in the accent color, bold
    Soft,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Blink {
    Still,
    Blinking,
    Breathing,
}

pub fn parse_cursor(s: &str) -> Option<CursorStyle> {
    match s.trim().to_ascii_lowercase().as_str() {
        "block" | "" => Some(CursorStyle::Block),
        "underline" | "line" => Some(CursorStyle::Underline),
        "soft" | "color" => Some(CursorStyle::Soft),
        _ => None,
    }
}

pub fn parse_blink(s: &str) -> Option<Blink> {
    match s.trim().to_ascii_lowercase().as_str() {
        "0" | "still" | "none" | "off" | "" => Some(Blink::Still),
        "1" | "blink" | "on" => Some(Blink::Blinking),
        "breathe" | "breath" => Some(Blink::Breathing),
        _ => None,
    }
}

/// The line before each command.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Gap {
    Blank,
    Rule,
}

const DEFAULT: Look = Look {
    border: BorderType::Plain,
    gradient: None,
    gradient_theme: true,
    icons: Icons::None,
    zebra: None,
    log_colors: true,
    block_bar: false,
    block_time: false,
    result_right: false,
    fade: true,
    breathe: true,
    run_timer: true,
    indent_guides: false,
    syntax: true,
    gap: Gap::Blank,
    cursor: CursorStyle::Block,
    cursor_blink: Blink::Still,
    long_run: 120,
    idle_fx: IdleFx::OFF,
    idle_after: 120,
    idle_color: IdleColor::Theme,
    idle_density: Density::Medium,
    idle_lock: false,
    glitch: false,
    sweep: false,
};

impl Default for Look {
    fn default() -> Look {
        DEFAULT
    }
}

static LOOK: RwLock<Look> = RwLock::new(DEFAULT);

pub fn parse_gap(s: &str) -> Option<Gap> {
    match s.trim().to_ascii_lowercase().as_str() {
        "blank" | "" | "0" | "none" => Some(Gap::Blank),
        "rule" | "line" | "1" => Some(Gap::Rule),
        _ => None,
    }
}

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

/// The text of a line, without its colors (only copied if it is in several pieces).
pub fn text_of<'a>(line: &'a ratatui::text::Line<'_>) -> std::borrow::Cow<'a, str> {
    match &line.spans[..] {
        [] => "".into(),
        [one] => one.content.as_ref().into(),
        many => many.iter().map(|s| s.content.as_ref()).collect::<String>().into(),
    }
}

/// Put the color of its level on the word of a log line that says it (`ERROR`, `WARN`...), if the
/// line has no color of its own.
pub fn color_level(line: ratatui::text::Line<'static>) -> ratatui::text::Line<'static> {
    use ratatui::text::{Line, Span};
    if !get().log_colors || line.spans.iter().any(|s| s.style.fg.is_some()) {
        return line;
    }
    let text = text_of(&line);
    let Some(level) = level_of(&text) else { return line };
    let text = text.into_owned();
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

/// Color the lines of a diff (`+` new, `-` gone, `@@` where) and the keys of JSON, in the output of
/// a command, if the line has no color of its own. `in_diff` is whether the command has printed
/// something that begins a diff: only then are `+` and `-` read as changes (a list of `- item` is not
/// one). It is reset when a command starts.
pub fn syntax(line: ratatui::text::Line<'static>, in_diff: &mut bool) -> ratatui::text::Line<'static> {
    use ratatui::style::{Modifier, Style};
    use ratatui::text::{Line, Span};
    if !get().syntax || line.spans.iter().any(|s| s.style.fg.is_some()) {
        return line;
    }
    // (most lines are neither a key of JSON nor the beginning of a diff)
    if !*in_diff && !text_of(&line).trim_start().starts_with(['"', 'd', '@', '+', 'I']) {
        return line;
    }
    let text = text_of(&line).into_owned();
    if text.starts_with("diff --git ") || text.starts_with("@@ ") || text.starts_with("+++ ") || text.starts_with("Index: ") {
        *in_diff = true;
    }
    let th = crate::theme::colors();
    let whole = |style: Style| {
        let mut out = Line::from(Span::styled(text.clone(), line.spans.first().map(|s| s.style).unwrap_or_default().patch(style)));
        out.style = line.style;
        out.alignment = line.alignment;
        out
    };
    if *in_diff {
        let style = if text.starts_with("+++") || text.starts_with("---") || text.starts_with("diff --git ") || text.starts_with("index ") {
            Some(Style::default().add_modifier(Modifier::BOLD))
        } else if text.starts_with("@@") {
            Some(Style::default().fg(th.accent))
        } else if text.starts_with('+') {
            Some(Style::default().fg(th.success))
        } else if text.starts_with('-') {
            Some(Style::default().fg(th.error))
        } else {
            None
        };
        return style.map_or_else(|| line.clone(), whole);
    }
    // a key of JSON: `"name":` at the start of the line
    let trimmed = text.trim_start();
    if let Some(rest) = trimmed.strip_prefix('"') {
        if let Some(end) = rest.find("\":").filter(|&i| !rest[..i].contains('"') && i > 0) {
            let lead = text.len() - trimmed.len();
            let key_end = lead + end + 2;
            let base = line.spans.first().map(|s| s.style).unwrap_or_default();
            let mut out = Line::from(vec![
                Span::styled(text[..lead].to_string(), base),
                Span::styled(text[lead..key_end].to_string(), base.patch(Style::default().fg(th.accent))),
                Span::styled(text[key_end..].to_string(), base),
            ]);
            out.style = line.style;
            out.alignment = line.alignment;
            return out;
        }
    }
    line
}

/// Faint vertical guides in the indentation of the lines `from..` of `lines` (the ones before are
/// read to know the unit of the indentation: 2 or 4 columns, the first that the run of indented
/// lines shows). The lines are drawn like this; the history keeps them as they are.
pub fn guides(lines: &[ratatui::text::Line<'static>], from: usize) -> Vec<ratatui::text::Line<'static>> {
    use ratatui::style::Style;
    use ratatui::text::{Line, Span};
    let guide = Style::default().fg(crate::theme::colors().border).add_modifier(ratatui::style::Modifier::DIM);
    let mut unit = 4usize;
    let mut fresh = true;
    let mut out = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let plain: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
        let indent = plain.chars().take_while(|&c| c == ' ').count();
        // (the line that ends a command, indented and green or red, is not part of its output)
        let th = crate::theme::colors();
        let result = line.spans.iter().find(|s| !s.content.trim().is_empty()).is_some_and(|s| s.style.fg.is_some_and(|c| c == th.success || c == th.error));
        let blank = plain.trim().is_empty() || result;
        if !blank && indent == 0 {
            fresh = true;
        } else if !blank && fresh {
            unit = if indent == 2 || indent == 4 { indent } else if indent % 4 == 0 { 4 } else { 2 };
            fresh = false;
        }
        if i < from {
            continue;
        }
        if blank || indent < unit {
            out.push(line.clone());
            continue;
        }
        // the guides take the place of the first space of each step; the rest stays as it was
        let mut spans: Vec<Span<'static>> = Vec::new();
        for p in 0..indent {
            spans.push(if p % unit == 0 { Span::styled("│", guide) } else { Span::raw(" ") });
        }
        let mut skip = indent;
        for s in &line.spans {
            let n = s.content.chars().count();
            if skip >= n {
                skip -= n;
                continue;
            }
            let rest: String = s.content.chars().skip(skip).collect();
            skip = 0;
            spans.push(Span::styled(rest, s.style));
        }
        let mut guided = Line::from(spans);
        guided.style = line.style;
        guided.alignment = line.alignment;
        out.push(guided);
    }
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

/// The RGB of a color, to fade it: a basic color is taken as the usual one of terminals.
pub(crate) fn rgb_of(c: Color) -> Option<Color> {
    use Color::*;
    let (r, g, b) = match c {
        Rgb(r, g, b) => (r, g, b),
        Red => (205, 49, 49),
        Green => (13, 188, 121),
        Yellow => (229, 229, 16),
        Blue => (36, 114, 200),
        Magenta => (188, 63, 188),
        Cyan => (17, 168, 205),
        LightRed => (241, 76, 76),
        LightGreen => (35, 209, 139),
        LightYellow => (245, 245, 67),
        LightBlue => (59, 142, 234),
        LightMagenta => (214, 112, 214),
        LightCyan => (41, 184, 219),
        _ => return None,
    };
    Some(Rgb(r, g, b))
}

/// The terminal's background, as far as it can be told (COLORFGBG says if it is light); a fade goes towards it.
pub(crate) fn terminal_background() -> Color {
    let light = std::env::var("COLORFGBG").ok().and_then(|v| v.rsplit(';').next().map(str::to_string)).is_some_and(|b| b == "7" || b == "15");
    if light { Color::Rgb(250, 250, 250) } else { Color::Rgb(24, 24, 28) }
}

/// What a cell is drawn in, as an RGB (the terminal's own text color, which is not known, as the opposite of its background).
fn cell_rgb(c: Color, base: Color) -> Option<Color> {
    match c {
        Color::Reset => Some(if matches!(base, Color::Rgb(r, _, _) if r > 128) { Color::Rgb(40, 40, 40) } else { Color::Rgb(215, 215, 215) }),
        other => rgb_of(other),
    }
}

/// The cells of `rect` as they would be at `level` (1: as they are, 0: the terminal's background): the colors of
/// the text go into the background. A color that cannot be mixed (indexed, for instance) goes faint at the half.
pub fn fade_cells(buf: &mut ratatui::buffer::Buffer, rect: ratatui::layout::Rect, level: f32) {
    use ratatui::style::Modifier;
    let rect = rect.intersection(buf.area);
    let base = terminal_background();
    let level = level.clamp(0.0, 1.0);
    for y in rect.top()..rect.bottom() {
        for x in rect.left()..rect.right() {
            let cell = &mut buf[(x, y)];
            // (a blank has no color of its own: it takes that of the text, so that words are not cut by codes)
            if cell.symbol().trim().is_empty() && cell.fg != Color::Reset {
                continue;
            }
            match cell_rgb(cell.fg, base) {
                Some(fg) => cell.fg = mix(base, fg, level),
                None if level < 0.5 => cell.modifier.insert(Modifier::DIM),
                None => {}
            }
        }
    }
}

/// A color between two of the theme (when both are RGB; otherwise the second).
pub fn mix(a: Color, b: Color, t: f32) -> Color {
    match (a, b) {
        (Color::Rgb(r1, g1, b1), Color::Rgb(r2, g2, b2)) => lerp((r1, g1, b1), (r2, g2, b2), t),
        _ => if t < 0.5 { a } else { b },
    }
}

/// The two ends of the gradient of the lines: the one you chose, or (by default) the theme's accent going to its path color.
/// `None` when it is off, or when the theme has no colors that can be mixed (a 256-color terminal).
pub fn gradient_ends() -> Option<Ends> {
    let look = get();
    if look.gradient.is_some() || !look.gradient_theme {
        return look.gradient;
    }
    let th = crate::theme::colors();
    let rgb = |c: Color| match rgb_of(c)? {
        Color::Rgb(r, g, b) => Some((r, g, b)),
        _ => None,
    };
    let (a, b) = (rgb(th.accent)?, rgb(th.path)?);
    // (two colors that are the same make no gradient)
    (a != b).then_some((a, b))
}

/// The gradient's color for column `i` of `n`, if there is a gradient.
pub fn along(i: usize, n: usize) -> Option<Color> {
    let (a, b) = gradient_ends()?;
    Some(lerp(a, b, if n <= 1 { 0.0 } else { i as f32 / (n - 1) as f32 }))
}

/// An icon for the kind of a command (`git`, `docker`, `cargo`...), with the space after it ("" with no
/// icons). `sudo` and variables before the program are not what it is about.
pub fn command_icon(command: &str) -> &'static str {
    let icons = get().icons;
    if icons == Icons::None {
        return "";
    }
    let program = command
        .split_whitespace()
        .find(|w| !w.contains('=') && !matches!(*w, "sudo" | "doas" | "env" | "time" | "nohup" | "command"))
        .unwrap_or("");
    let program = program.rsplit('/').next().unwrap_or(program);
    let kind = match program {
        "git" | "gh" | "tig" | "lazygit" => "git",
        "docker" | "podman" | "docker-compose" | "compose" => "docker",
        "cargo" | "rustc" | "rustup" => "rust",
        "npm" | "npx" | "yarn" | "pnpm" | "node" | "deno" | "bun" => "js",
        "python" | "python3" | "pip" | "pip3" | "uv" | "poetry" => "python",
        "go" => "go",
        "ssh" | "scp" | "sftp" | "mosh" | "rsync" => "remote",
        "kubectl" | "helm" | "k9s" | "minikube" => "kube",
        "make" | "cmake" | "ninja" | "gcc" | "g++" | "clang" => "build",
        "ls" | "cd" | "z" | "tree" | "find" | "fd" | "mkdir" | "cp" | "mv" | "rm" => "files",
        "curl" | "wget" | "http" | "ping" | "dig" => "net",
        "vim" | "nvim" | "nano" | "emacs" | "code" | "hx" => "edit",
        "systemctl" | "journalctl" | "service" => "system",
        "apt" | "apt-get" | "dnf" | "pacman" | "yay" | "brew" | "zypper" | "apk" => "package",
        "brash-doctor" | "brash-stats" | "brash-tour" | "brash-themes" => "brash",
        _ => "other",
    };
    match (icons, kind) {
        (Icons::Nerd, "git") => "\u{e702} ",
        (Icons::Nerd, "docker") => "\u{e7b0} ",
        (Icons::Nerd, "rust") => "\u{e7a8} ",
        (Icons::Nerd, "js") => "\u{e718} ",
        (Icons::Nerd, "python") => "\u{e73c} ",
        (Icons::Nerd, "go") => "\u{e627} ",
        (Icons::Nerd, "remote") => "\u{f0ac} ",
        (Icons::Nerd, "kube") => "\u{e7b2} ",
        (Icons::Nerd, "build") => "\u{e779} ",
        (Icons::Nerd, "files") => "\u{f07b} ",
        (Icons::Nerd, "net") => "\u{f0ac} ",
        (Icons::Nerd, "edit") => "\u{e62b} ",
        (Icons::Nerd, "system") => "\u{f013} ",
        (Icons::Nerd, "package") => "\u{f487} ",
        (Icons::Nerd, _) => "\u{f120} ",
        (_, "git") => "🌿 ",
        (_, "docker") => "🐳 ",
        (_, "rust") => "🦀 ",
        (_, "js") => "📦 ",
        (_, "python") => "🐍 ",
        (_, "remote") => "🔑 ",
        (_, "kube") => "☸ ",
        (_, "build") => "🔨 ",
        (_, "files") => "📂 ",
        (_, "net") => "🌐 ",
        (_, "edit") => "📝 ",
        (_, "system") => "⚙ ",
        (_, "package") => "📦 ",
        (_, _) => "▸ ",
    }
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
    let head = &line[..line.char_indices().nth(48).map_or(line.len(), |(i, _)| i)];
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

    fn text(l: &ratatui::text::Line<'static>) -> String {
        l.spans.iter().map(|s| s.content.as_ref()).collect()
    }

    #[test]
    fn a_diff_is_colored_only_after_it_begins() {
        use ratatui::text::Line;
        let th = crate::theme::colors();
        let mut in_diff = false;
        // a list is not a diff
        let item = syntax(Line::from("- item one"), &mut in_diff);
        assert!(!in_diff && item.spans[0].style.fg.is_none());
        for l in ["diff --git a/x b/x", "--- a/x", "+++ b/x", "@@ -1,2 +1,2 @@"] {
            syntax(Line::from(l), &mut in_diff);
        }
        assert!(in_diff);
        let new = syntax(Line::from("+added"), &mut in_diff);
        let gone = syntax(Line::from("-removed"), &mut in_diff);
        let same = syntax(Line::from(" context"), &mut in_diff);
        assert_eq!((new.spans[0].style.fg, gone.spans[0].style.fg, same.spans[0].style.fg), (Some(th.success), Some(th.error), None));
        // the text is as it was
        assert_eq!(text(&new), "+added");
        // a line with a color of its own keeps it
        let own = Line::from(ratatui::text::Span::styled("+x", ratatui::style::Style::default().fg(ratatui::style::Color::Red)));
        assert_eq!(syntax(own, &mut in_diff).spans[0].style.fg, Some(ratatui::style::Color::Red));
    }

    #[test]
    fn the_keys_of_json_have_the_accent() {
        use ratatui::text::Line;
        let mut d = false;
        let l = syntax(Line::from("  \"name\": \"brash\","), &mut d);
        assert_eq!(text(&l), "  \"name\": \"brash\",");
        assert_eq!(l.spans[1].content, "\"name\"");
        assert_eq!(l.spans[1].style.fg, Some(crate::theme::colors().accent));
        // a sentence that begins with a quote is not a key
        let s = syntax(Line::from("\"hello\" he said"), &mut d);
        assert_eq!(s.spans.len(), 1);
    }

    #[test]
    fn indentation_gets_guides_and_the_text_is_the_same_width() {
        use ratatui::text::Line;
        let lines: Vec<Line<'static>> = ["{", "  \"a\": {", "    \"b\": 1", "  }", "}"].iter().map(|s| Line::from(*s)).collect();
        let out = guides(&lines, 0);
        assert_eq!(out.len(), lines.len());
        assert_eq!(text(&out[0]), "{");
        assert_eq!(text(&out[1]), "│ \"a\": {");
        assert_eq!(text(&out[2]), "│ │ \"b\": 1");
        for (a, b) in lines.iter().zip(&out) {
            assert_eq!(a.width(), b.width());
        }
        // only from the line asked for, but the unit comes from the lines before
        let part = guides(&lines, 2);
        assert_eq!(part.len(), 3);
        assert_eq!(text(&part[0]), "│ │ \"b\": 1");
        // four columns: a guide at each
        let four: Vec<Line<'static>> = ["fn x() {", "    a;", "        b;"].iter().map(|s| Line::from(*s)).collect();
        assert_eq!(text(&guides(&four, 0)[2]), "│   │   b;");
    }

    #[test]
    fn commands_have_their_icon_when_icons_are_on() {
        assert_eq!(command_icon("git status"), "");
        let on = Look { icons: Icons::Emoji, ..Look::default() };
        let before = get();
        set(on);
        assert_eq!(command_icon("sudo GIT_X=1 git status"), "🌿 ");
        assert_eq!(command_icon("/usr/bin/docker ps"), "🐳 ");
        assert_eq!(command_icon("unknowncmd"), "▸ ");
        set(Look { icons: Icons::Nerd, ..on });
        assert_eq!(command_icon("cargo build"), "\u{e7a8} ");
        set(before);
    }
}

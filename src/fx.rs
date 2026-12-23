//! Entrance effects for the startup logo (`logo_fx` in `[style]`).
//!
//! An effect turns the finished logo, drawn once into a buffer, into the frame to show at
//! time `t` (0.0 = start, 1.0 = done). The frame at `t = 1.0` is always the logo itself.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Fx {
    /// no effect: the logo just appears (`logo_fx = "none"`)
    #[default]
    None,
    /// slides in from the left edge of the screen
    Scroll,
    /// slides in from the right edge
    ScrollRight,
    /// uncovered from left to right, as a wipe
    Reveal,
    /// one row after another, from the top
    Lines,
    /// typed out character by character, in reading order
    Type,
    /// shakes sideways three times; used for the logo when the configuration has errors
    /// (it has no name: it cannot be chosen)
    Shake,
}

/// Names accepted by `logo_fx`: (name, other spellings that also work, what it does).
pub const FX_INFO: &[(&str, &[&str], &str)] = &[
    ("none", &["off", "no", "0"], "no effect: the logo appears at once"),
    ("scroll", &["scroll_left", "slide", "slide_left", "left"], "slides in from the left edge of the screen (the default)"),
    ("scroll_right", &["slide_right", "right"], "slides in from the right edge of the screen"),
    ("reveal", &["wipe"], "uncovered from left to right"),
    ("lines", &["line", "rows"], "one row after another, from the top"),
    ("type", &["typewriter", "typing"], "typed out character by character, in reading order"),
];

/// The effect names alone, for messages.
pub fn names() -> Vec<&'static str> {
    FX_INFO.iter().map(|(n, _, _)| *n).collect()
}

/// Text printed by `brash --list-logo-fx`.
pub fn help() -> String {
    let mut out = String::from(
        "Entrance effects for the logo, set with logo_fx in the [style] section of brash.conf:\n\
         \n\
         \x20   logo_fx    = \"scroll\"      # one of the names below (default: scroll)\n\
         \x20   logo_fx_ms = 700            # how long it takes, 50-5000 ms (default: 700)\n\
         \n\
         Pressing any key (or resizing the window) skips the effect.\n\
         It applies to the built-in logo and to a banner file alike.\n\
         \n",
    );
    let width = FX_INFO.iter().map(|(n, _, _)| n.len()).max().unwrap_or(0);
    for (name, aliases, desc) in FX_INFO {
        out.push_str(&format!("  {:<w$}  {}\n", name, desc, w = width));
        out.push_str(&format!("  {:<w$}  also: {}\n", "", aliases.join(", "), w = width));
    }
    out
}

impl Fx {
    /// `"Scroll"`, `"scroll-right"`, `"slide"`... Unknown names give `None` (the Option).
    pub fn parse(s: &str) -> Option<Fx> {
        let n = s.trim().to_lowercase().replace(['-', ' '], "_");
        Some(match n.as_str() {
            "" | "none" | "off" | "no" | "0" => Fx::None,
            "scroll" | "scroll_left" | "slide" | "slide_left" | "left" => Fx::Scroll,
            "scroll_right" | "slide_right" | "right" => Fx::ScrollRight,
            "reveal" | "wipe" => Fx::Reveal,
            "lines" | "rows" | "line" => Fx::Lines,
            "type" | "typewriter" | "typing" => Fx::Type,
            _ => return None,
        })
    }
}

/// Starts fast and settles gently.
fn ease_out(t: f64) -> f64 {
    1.0 - (1.0 - t).powi(3)
}

/// The frame of `src` (whose area must start at 0,0) for the effect at time `t`.
pub fn frame(src: &Buffer, fx: Fx, t: f64) -> Buffer {
    let area = src.area;
    let (w, h) = (area.width, area.height);
    let t = t.clamp(0.0, 1.0);
    let mut out = Buffer::empty(Rect::new(0, 0, w, h));
    match fx {
        Fx::None => return src.clone(),
        Fx::Scroll => {
            // everything shifted right by `off` columns, entering at the left edge
            let off = ((1.0 - ease_out(t)) * w as f64).round() as u16;
            for y in 0..h {
                for x in off..w {
                    out[(x, y)] = src[(x - off, y)].clone();
                }
            }
        }
        Fx::ScrollRight => {
            let off = ((1.0 - ease_out(t)) * w as f64).round() as u16;
            for y in 0..h {
                for x in 0..w.saturating_sub(off) {
                    out[(x, y)] = src[(x + off, y)].clone();
                }
            }
        }
        Fx::Reveal => {
            let cols = (t * w as f64).ceil() as u16;
            for y in 0..h {
                for x in 0..cols.min(w) {
                    out[(x, y)] = src[(x, y)].clone();
                }
            }
        }
        Fx::Lines => {
            let rows = (t * h as f64).ceil() as u16;
            for y in 0..rows.min(h) {
                for x in 0..w {
                    out[(x, y)] = src[(x, y)].clone();
                }
            }
        }
        Fx::Shake => {
            // three quick swings left and right, dying down to the logo in its place
            let swing = (t * 3.0 * std::f64::consts::TAU).sin() * 2.0 * (1.0 - t * 0.5);
            let off = swing.round() as i32;
            for y in 0..h {
                for x in 0..w {
                    let sx = x as i32 - off;
                    if (0..w as i32).contains(&sx) {
                        out[(x, y)] = src[(sx as u16, y)].clone();
                    }
                }
            }
            if t >= 1.0 {
                return src.clone();
            }
        }
        Fx::Type => {
            let total = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).filter(|&(x, y)| src[(x, y)].symbol() != " ").count();
            let mut left = (t * total as f64).ceil() as usize;
            'rows: for y in 0..h {
                for x in 0..w {
                    if src[(x, y)].symbol() == " " {
                        continue;
                    }
                    if left == 0 {
                        break 'rows;
                    }
                    out[(x, y)] = src[(x, y)].clone();
                    left -= 1;
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::style::{Color, Style};

    /// 6x2: "ABC   " / "  DE  "
    fn logo() -> Buffer {
        let mut b = Buffer::empty(Rect::new(0, 0, 6, 2));
        b.set_string(0, 0, "ABC", Style::default().fg(Color::Red));
        b.set_string(2, 1, "DE", Style::default());
        b
    }

    fn rows(b: &Buffer) -> Vec<String> {
        (0..b.area.height).map(|y| (0..b.area.width).map(|x| b[(x, y)].symbol().to_string()).collect()).collect()
    }

    const ALL: [Fx; 6] = [Fx::None, Fx::Scroll, Fx::ScrollRight, Fx::Reveal, Fx::Lines, Fx::Type];

    #[test]
    fn the_last_frame_is_the_logo_itself() {
        let src = logo();
        for fx in ALL {
            assert_eq!(frame(&src, fx, 1.0), src, "{fx:?}");
            assert_eq!(frame(&src, fx, 7.0), src, "{fx:?} (t clamped)");
        }
    }

    #[test]
    fn effects_start_empty_except_none() {
        let src = logo();
        for fx in ALL {
            let f = frame(&src, fx, 0.0);
            if fx == Fx::None {
                assert_eq!(f, src);
            } else {
                assert!(rows(&f).iter().all(|r| r.trim().is_empty()), "{fx:?} starts with something on screen: {:?}", rows(&f));
            }
        }
    }

    #[test]
    fn scroll_enters_from_the_left_with_its_colors() {
        let src = logo();
        // at t=0.5 the easing has covered 7/8 of the way: shifted right by one column
        let mid = frame(&src, Fx::Scroll, 0.5);
        assert_eq!(rows(&mid), vec![" ABC  ", "   DE "]);
        assert_eq!(mid[(1, 0)].fg, Color::Red); // styles travel with the text
        // earlier on, it is further to the left edge of the screen... and nearer to its place later
        let pos = |t: f64| rows(&frame(&src, Fx::Scroll, t))[0].find('A');
        assert_eq!(pos(0.0), None);
        assert!(pos(0.2).unwrap() > pos(0.5).unwrap());
        assert_eq!(pos(1.0), Some(0));
    }

    #[test]
    fn scroll_right_is_the_mirror_image() {
        let src = logo();
        // shifted left by one: the first column falls off the left edge
        assert_eq!(rows(&frame(&src, Fx::ScrollRight, 0.5)), vec!["BC    ", " DE   "]);
    }

    #[test]
    fn reveal_uncovers_columns_from_the_left() {
        let src = logo();
        // 0.34 * 6 columns -> 3 columns uncovered
        assert_eq!(rows(&frame(&src, Fx::Reveal, 0.34)), vec!["ABC   ", "  D   "]);
        assert_eq!(rows(&frame(&src, Fx::Reveal, 0.1)), vec!["A     ", "      "]);
    }

    #[test]
    fn lines_appear_top_down() {
        let src = logo();
        assert_eq!(rows(&frame(&src, Fx::Lines, 0.4)), vec!["ABC   ", "      "]);
        assert_eq!(rows(&frame(&src, Fx::Lines, 1.0)), rows(&src));
    }

    #[test]
    fn type_counts_only_visible_characters() {
        let src = logo(); // A B C D E: 5 characters, spaces are free
        let shown = |t: f64| rows(&frame(&src, Fx::Type, t)).join("|");
        assert_eq!(shown(0.2), "A     |      ");
        assert_eq!(shown(0.6), "ABC   |      ");
        assert_eq!(shown(0.8), "ABC   |  D   ");
    }

    #[test]
    fn names_and_aliases() {
        assert_eq!(Fx::parse("scroll"), Some(Fx::Scroll));
        assert_eq!(Fx::parse(" Scroll "), Some(Fx::Scroll));
        assert_eq!(Fx::parse("slide"), Some(Fx::Scroll));
        assert_eq!(Fx::parse("scroll-right"), Some(Fx::ScrollRight));
        assert_eq!(Fx::parse("wipe"), Some(Fx::Reveal));
        assert_eq!(Fx::parse("typewriter"), Some(Fx::Type));
        assert_eq!(Fx::parse("none"), Some(Fx::None));
        assert_eq!(Fx::parse(""), Some(Fx::None));
        assert_eq!(Fx::parse("explode"), None);
        for (n, aliases, _) in FX_INFO {
            let fx = Fx::parse(n).unwrap_or_else(|| panic!("{n}"));
            // every spelling listed in the help really works, and means the same effect
            for a in *aliases {
                assert_eq!(Fx::parse(a), Some(fx), "{a} should be {n}");
            }
        }
        // every effect has an entry in the help (and the default one is marked)
        let help = help();
        for (n, _, _) in FX_INFO {
            assert!(help.contains(n), "{n}");
        }
        assert!(help.contains("(the default)") && help.contains("logo_fx_ms"));
        assert_eq!(names().len(), 6);
    }

    #[test]
    fn shake_swings_three_times_and_ends_on_the_logo() {
        let area = Rect::new(0, 0, 10, 1);
        let mut src = Buffer::empty(area);
        src.set_string(4, 0, "X", ratatui::style::Style::default());
        let pos = |t: f64| (0..10).find(|&x| frame(&src, Fx::Shake, t)[(x, 0)].symbol() == "X");
        assert_eq!(frame(&src, Fx::Shake, 1.0), src);
        let mut sides = Vec::new();
        for i in 0..200 {
            let p = pos(i as f64 / 200.0 * 0.999).map(|x| x as i32 - 4).unwrap_or(0);
            if p != 0 && sides.last() != Some(&p.signum()) {
                sides.push(p.signum());
            }
        }
        assert!(sides.len() >= 6, "{sides:?}"); // left/right three times
        assert_eq!(Fx::parse("shake"), None); // not selectable
    }
}

// ───────────────────────── effects of the bar and the screen ─────────────────────────

fn hash(a: u32, b: u32, c: u32) -> u32 {
    let mut h = a.wrapping_mul(0x9E37_79B1) ^ b.wrapping_mul(0x85EB_CA6B) ^ c.wrapping_mul(0xC2B2_AE35);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^ (h >> 15)
}

const KATAKANA: &[char] = &[
    'ｱ', 'ｲ', 'ｳ', 'ｴ', 'ｵ', 'ｶ', 'ｷ', 'ｸ', 'ｹ', 'ｺ', 'ｻ', 'ｼ', 'ｽ', 'ｾ', 'ｿ', 'ﾀ', 'ﾁ', 'ﾂ', 'ﾃ', 'ﾄ', 'ﾅ', 'ﾆ', 'ﾇ', 'ﾈ', 'ﾉ', 'ﾊ', 'ﾋ', 'ﾌ', 'ﾍ', 'ﾎ', 'ﾏ', 'ﾐ', 'ﾑ', 'ﾒ', 'ﾓ', 'ﾔ', 'ﾕ', 'ﾖ', 'ﾗ', 'ﾘ', 'ﾙ', 'ﾚ', 'ﾛ', 'ﾜ', 'ﾝ', '0', '1', '2', '3', '4', '5', '7', '8', '9', ':', '.', '=', '*', '+', '-', '<', '>', '|',
];

pub type Rgb = (u8, u8, u8);

/// The colors of the idle effects: the main one first. `Theme` takes those of the theme (accent, path, branch...).
pub fn palette(color: crate::look::IdleColor) -> Vec<Rgb> {
    use crate::look::IdleColor;
    let green = vec![(0, 255, 65), (0, 200, 90), (140, 255, 170)];
    let of = |c: ratatui::style::Color| match crate::look::rgb_of(c) {
        Some(ratatui::style::Color::Rgb(r, g, b)) => Some((r, g, b)),
        _ => None,
    };
    match color {
        IdleColor::Green => green,
        IdleColor::Rgb(r, g, b) => vec![(r, g, b), (r / 2, g / 2, b / 2), (r / 2 + 127, g / 2 + 127, b / 2 + 127)],
        IdleColor::Theme => {
            let th = crate::theme::colors();
            let found: Vec<Rgb> = [th.accent, th.path, th.branch, th.success, th.warn].into_iter().filter_map(of).collect();
            if found.is_empty() { green } else { found }
        }
    }
}

/// The colors of `kind`: a fire that is not told its color has that of the fire, and not that of the theme.
pub fn palette_of(kind: crate::look::IdleKind, color: crate::look::IdleColor) -> Vec<Rgb> {
    match (kind, color) {
        (crate::look::IdleKind::Fire, crate::look::IdleColor::Theme) => vec![(255, 120, 20), (180, 30, 10), (255, 220, 120)],
        _ => palette(color),
    }
}

/// What an idle effect needs to draw one frame.
pub struct IdleView {
    pub kind: crate::look::IdleKind,
    /// about every 80 ms
    pub frame: u32,
    /// 0.0 (not seen) to 1.0 (all of it): the effect comes in and goes out
    pub level: f32,
    /// the main color first, then the others that go with it
    pub colors: Vec<Rgb>,
    pub density: crate::look::Density,
    pub locked: bool,
    /// the lock can ask for a password (otherwise Enter takes it away)
    pub asks: bool,
    /// the box of the password, when something was touched
    /// what the box says (the password as dots, or how it went) and if it is an error
    pub prompt: Option<(String, bool)>,
}

/// `c` with its light turned to `k` (0.0: dark, 1.0: as it is).
fn shade(c: Rgb, k: f32) -> ratatui::style::Color {
    let m = |v: u8| (f32::from(v) * k.clamp(0.0, 1.0)) as u8;
    ratatui::style::Color::Rgb(m(c.0), m(c.1), m(c.2))
}

/// `c` toward white.
fn lighter(c: Rgb, t: f32) -> ratatui::style::Color {
    let m = |v: u8| (f32::from(v) + (255.0 - f32::from(v)) * t) as u8;
    ratatui::style::Color::Rgb(m(c.0), m(c.1), m(c.2))
}

/// The idle effect over the first `rows` rows of `buf`: it is drawn apart, faded by `level`, and put only where the row
/// has nothing more to say (right of what is written on it): the text stays as it is.
pub fn idle(buf: &mut Buffer, rows: u16, v: &IdleView) {
    use crate::look::IdleKind;
    let width = buf.area.width;
    if rows == 0 || width == 0 || v.colors.is_empty() {
        return;
    }
    let area = Rect::new(0, 0, width, rows);
    let mut scratch = Buffer::empty(area);
    match v.kind {
        IdleKind::Matrix => rain(&mut scratch, rows, v, KATAKANA),
        IdleKind::Binary => rain(&mut scratch, rows, v, &['0', '1']),
        IdleKind::Hex => hex(&mut scratch, rows, v),
        IdleKind::Rain => water(&mut scratch, rows, v),
        IdleKind::Fire => fire(&mut scratch, rows, v),
    }
    crate::look::fade_cells(&mut scratch, area, v.level);
    let edge: Vec<u16> = (0..rows).map(|y| (0..width).rev().find(|&x| buf[(x, y)].symbol() != " ").map_or(0, |x| x + 1)).collect();
    for y in 0..rows {
        for x in edge[y as usize]..width {
            let from = &scratch[(x, y)];
            if from.symbol() != " " {
                let to = &mut buf[(x, y)];
                to.set_symbol(from.symbol());
                to.set_fg(from.fg);
                to.set_bg(from.bg);
                to.modifier = from.modifier;
            }
        }
    }
    if let (true, Some((text, bad))) = (v.locked, &v.prompt) {
        lock_box(buf, rows, v, text, *bad);
    } else if v.locked && rows > 1 {
        let hint = if v.asks { " locked · press a key " } else { " locked · Enter " };
        let x0 = width.saturating_sub(hint.chars().count() as u16 + 1);
        if (x0..width).all(|x| buf[(x, rows - 1)].symbol() == " ") {
            buf.set_string(x0, rows - 1, hint, ratatui::style::Style::default().fg(lighter(v.colors[0], 0.3)).add_modifier(ratatui::style::Modifier::REVERSED | ratatui::style::Modifier::DIM));
        }
    }
}

/// The box of the password, in the middle of the screen: a frame, a title (with a lock if there are icons) and the dots.
fn lock_box(buf: &mut Buffer, rows: u16, v: &IdleView, text: &str, bad: bool) {
    use ratatui::style::{Color, Modifier, Style};
    let width = buf.area.width;
    let icon = match crate::look::get().icons {
        crate::look::Icons::Nerd => "\u{f023} ",
        crate::look::Icons::Emoji => "🔒 ",
        crate::look::Icons::None => "",
    };
    let (w, h) = (34u16.min(width), 5u16);
    if w < 20 || rows < h {
        let line = format!(" {text} ");
        buf.set_string(width.saturating_sub(line.chars().count() as u16) / 2, rows / 2, line, Style::default().add_modifier(Modifier::REVERSED));
        return;
    }
    let (x0, y0) = ((width - w) / 2, (rows - h) / 2);
    let accent = if bad { Color::Rgb(255, 85, 85) } else { lighter(v.colors[0], 0.25) };
    let frame = Style::default().fg(accent);
    let inner = (w - 2) as usize;
    let blank = " ".repeat(inner);
    let title = format!(" {icon}Locked ");
    let tl = title.chars().count();
    let top = format!("╭{title}{}╮", "─".repeat(inner.saturating_sub(tl)));
    buf.set_string(x0, y0, top, frame);
    for dy in 1..h - 1 {
        buf.set_string(x0, y0 + dy, format!("│{blank}│"), frame);
    }
    buf.set_string(x0, y0 + h - 1, format!("╰{}╯", "─".repeat(inner)), frame);
    let hint = if bad { "try again" } else { "password, then Enter" };
    buf.set_string(x0 + 2, y0 + 1, hint, Style::default().fg(shade((200, 200, 200), 0.55)));
    let cursor = if bad || text == "checking…" || v.frame % 10 >= 5 { "" } else { "▏" };
    let (shown, style) = if bad || text == "checking…" {
        (text.to_string(), Style::default().fg(accent).add_modifier(Modifier::BOLD))
    } else {
        (format!("❯ {text}{cursor}"), Style::default().fg(lighter(v.colors[0], 0.6)))
    };
    let shown: String = shown.chars().take(inner - 2).collect();
    buf.set_string(x0 + 2, y0 + 3, shown, style);
}

/// Characters that fall: one column in `density` has a drop, with a tail.
fn rain(buf: &mut Buffer, rows: u16, v: &IdleView, glyphs: &[char]) {
    let main = v.colors[0];
    for x in 0..buf.area.width {
        let h = hash(x as u32, 7, 0);
        if !h.is_multiple_of(v.density.one_in()) {
            continue;
        }
        let tail = 5 + (h >> 4) % 11;
        let speed = 1 + (h >> 9) % 3;
        let cycle = rows as u32 + tail * 2;
        let head = (v.frame * speed / 2 + (h >> 13)) % cycle;
        for d in 0..=tail {
            let Some(y) = head.checked_sub(d) else { break };
            if y >= rows as u32 {
                continue;
            }
            // the head changes at each frame, the rest more slowly
            let g = hash(x as u32, y, if d == 0 { v.frame } else { v.frame / 6 });
            let k = 1.0 - d as f32 / (tail + 1) as f32;
            let cell = &mut buf[(x, y as u16)];
            cell.set_char(glyphs[g as usize % glyphs.len()]);
            cell.set_fg(if d == 0 { lighter(main, 0.8) } else { shade(main, 0.18 + 0.82 * k * k) });
        }
    }
}

/// Rain: each column has its drop, that falls straight and faster the nearer it is, and splashes on the last row.
fn water(buf: &mut Buffer, rows: u16, v: &IdleView) {
    let (main, floor) = (v.colors[0], u32::from(rows) - 1);
    let width = buf.area.width;
    for x in 0..width {
        let h = hash(u32::from(x), 17, 0);
        if !h.is_multiple_of(v.density.one_in()) {
            continue;
        }
        // (near: fast, long and bright; far: slow, short and dim)
        let near = (h >> 5) % 3;
        let speed = 1 + near;
        // it falls, splashes for three frames, and the next one takes a while to come
        let fall = floor / speed + 1;
        let cycle = fall + 3 + (h >> 8) % 14;
        let at = (v.frame + (h >> 13)) % cycle;
        let light = 0.35 + 0.3 * near as f32;
        if at < fall {
            let head = at * speed;
            for d in 0..=near {
                let Some(y) = head.checked_sub(d) else { break };
                if y > floor {
                    continue;
                }
                let cell = &mut buf[(x, y as u16)];
                cell.set_char(if d == 0 { '╷' } else { '│' });
                cell.set_fg(shade(main, light * (1.0 - 0.25 * d as f32)));
            }
        } else if at < fall + 3 {
            let step = at - fall;
            let color = shade(main, light * (1.0 - 0.25 * step as f32));
            let mut put = |x: Option<u16>, c: char| {
                if let Some(x) = x.filter(|x| *x < width) {
                    buf[(x, floor as u16)].set_char(c).set_fg(color);
                }
            };
            match step {
                0 => put(Some(x), 'o'),
                1 => {
                    put(x.checked_sub(1), '\'');
                    put(Some(x), '.');
                    put(x.checked_add(1), '\'');
                }
                _ => {
                    put(x.checked_sub(1), '.');
                    put(x.checked_add(1), '.');
                }
            }
        }
    }
}

/// A value from 0.0 to 1.0 that changes smoothly from one place to the next.
fn smooth(x: f32, y: f32, seed: u32) -> f32 {
    let (x0, y0) = (x.floor(), y.floor());
    let ease = |t: f32| t * t * (3.0 - 2.0 * t);
    let (tx, ty) = (ease(x - x0), ease(y - y0));
    let at = |dx: i64, dy: i64| (hash((x0 as i64 + dx) as u32, (y0 as i64 + dy) as u32, seed) % 1000) as f32 / 999.0;
    let above = at(0, 0) + (at(1, 0) - at(0, 0)) * tx;
    let below = at(0, 1) + (at(1, 1) - at(0, 1)) * tx;
    above + (below - above) * ty
}

/// Fire: tongues that rise from the last row, hot below and dark at their end, with some sparks above.
fn fire(buf: &mut Buffer, rows: u16, v: &IdleView) {
    const FLAMES: [char; 7] = ['.', ':', '*', '░', '▒', '▓', '█'];
    let main = v.colors[0];
    let dark = v.colors.get(1).copied().unwrap_or(main);
    let hot = v.colors.get(2).copied().unwrap_or(main);
    let rgb = |c: Rgb| ratatui::style::Color::Rgb(c.0, c.1, c.2);
    // how far up it goes, by how much of it was asked for
    let reach = match v.density {
        crate::look::Density::Low => 0.35,
        crate::look::Density::Medium => 0.55,
        crate::look::Density::High => 0.8,
    } * f32::from(rows);
    let t = v.frame as f32;
    for y in 0..rows {
        let up = f32::from(rows - 1 - y);
        for x in 0..buf.area.width {
            let fx = f32::from(x);
            // each part of the fire has its height, that changes slowly; what burns in it goes up
            let tall = reach * (0.35 + 0.9 * smooth(fx / 9.0, t / 22.0, 41));
            let burns = 0.65 * smooth(fx / 3.5, (f32::from(y) + t * 0.9) / 3.0, 42) + 0.35 * smooth(fx / 1.6, (f32::from(y) + t * 1.4) / 1.5, 43);
            let heat = (1.0 - up / tall.max(1.0)) + (burns - 0.5) * 0.9;
            let cell = &mut buf[(x, y)];
            if heat > 0.08 {
                let k = heat.min(1.0);
                cell.set_char(FLAMES[((k * FLAMES.len() as f32) as usize).min(FLAMES.len() - 1)]);
                cell.set_fg(if k < 0.5 { crate::look::mix(rgb(dark), rgb(main), k * 2.0) } else { crate::look::mix(rgb(main), rgb(hot), (k - 0.5) * 2.0) });
            } else if up < reach * 1.5 && hash(u32::from(x), (u32::from(y) + v.frame) / 2, 44).is_multiple_of(260) {
                cell.set_char('·');
                cell.set_fg(rgb(main));
            }
        }
    }
}

/// Rows of hexadecimal bytes, typed from the left and erased, each row at its own time.
fn hex(buf: &mut Buffer, rows: u16, v: &IdleView) {
    let main = v.colors[0];
    const CYCLE: u32 = 120;
    let width = buf.area.width as u32;
    for y in 0..rows {
        let offset = hash(y as u32, 3, 0) % CYCLE;
        let at = (v.frame + offset) % CYCLE;
        let epoch = (v.frame + offset) / CYCLE;
        // some rows rest this time
        if !hash(y as u32, epoch, 9).is_multiple_of(v.density.one_in()) {
            continue;
        }
        // typed in 60 frames, kept for 30 and erased in 30
        let (typed_to, erased_to) = if at < 60 { (at * width / 60, 0) } else if at < 90 { (width, 0) } else { (width, (at - 90) * width / 30) };
        for x in erased_to..typed_to.min(width) {
            // pairs of digits apart by a space
            if x % 3 == 2 {
                continue;
            }
            let h = hash(x, y as u32, epoch);
            let digit = std::char::from_digit(h % 16, 16).unwrap_or('0');
            let newest = typed_to.saturating_sub(x) < 3 && at < 60;
            let cell = &mut buf[(x as u16, y)];
            cell.set_char(digit);
            cell.set_fg(if newest { lighter(main, 0.8) } else { shade(main, 0.35 + 0.4 * ((h >> 8) % 4) as f32 / 3.0) });
        }
    }
}

/// A short digital glitch over the bar after a failure: `level` goes from 1.0 to 0.0, `seed` changes at every frame. The
/// text stays readable: pieces of rows slide sideways, the colors split in cyan and magenta (as a screen that lost its
/// sync), and a few small blocks of noise flash. The first frames are tinted with the color of the error.
pub fn glitch(buf: &mut Buffer, area: Rect, level: f32, seed: u32, error: ratatui::style::Color) {
    use ratatui::style::Color;
    let (cyan, magenta) = (Color::Rgb(0, 230, 255), Color::Rgb(255, 40, 200));
    let err = crate::look::rgb_of(error).unwrap_or(Color::Rgb(255, 60, 60));
    let tint = |c: Color, color: Color, k: f32| crate::look::mix(crate::look::rgb_of(c).unwrap_or(color), color, k);
    for y in area.top()..area.bottom() {
        let h = hash(y as u32, seed, 3);
        // a piece of the row slides to one side
        if h % 100 < (level * 55.0) as u32 {
            let width = area.width as u32;
            let from = area.left() + (hash(y as u32, seed, 4) % width) as u16;
            let len = (6 + hash(y as u32, seed, 5) % (width / 2 + 1)) as u16;
            let to = (from + len).min(area.right());
            let by = 1 + (hash(y as u32, seed, 6) % (1 + (level * 4.0) as u32)) as u16;
            let left = hash(y as u32, seed, 7).is_multiple_of(2);
            let row: Vec<ratatui::buffer::Cell> = (from..to).map(|x| buf[(x, y)].clone()).collect();
            for (i, cell) in row.into_iter().enumerate() {
                let x = if left { from + i as u16 - by.min(from + i as u16 - area.left()) } else { from + i as u16 + by };
                if x < area.right() && x >= area.left() {
                    let mut moved = cell;
                    let color = if left { cyan } else { magenta };
                    moved.set_fg(tint(moved.fg, color, 0.7));
                    buf[(x, y)] = moved;
                }
            }
        }
        // the colors of the text split a little
        if hash(y as u32, seed, 8) % 100 < (level * 70.0) as u32 {
            let split = if hash(y as u32, seed, 9).is_multiple_of(2) { cyan } else { magenta };
            let from = area.left() + (hash(y as u32, seed, 10) % area.width as u32) as u16;
            for x in from..area.right().min(from + 14) {
                let cell = &mut buf[(x, y)];
                if cell.symbol() != " " {
                    let fg = tint(cell.fg, split, 0.55);
                    cell.set_fg(fg);
                }
            }
        }
        // a few small blocks of noise
        let blocks = hash(y as u32, seed, 11) % 100 < (level * 30.0) as u32;
        if blocks {
            let x0 = area.left() + (hash(y as u32, seed, 12) % area.width as u32) as u16;
            for x in x0..area.right().min(x0 + 1 + (hash(y as u32, seed, 13) % 4) as u16) {
                let cell = &mut buf[(x, y)];
                cell.set_char(['▒', '░', '▚', '▞'][hash(x as u32, y as u32, seed) as usize % 4]);
                cell.set_fg([err, cyan, magenta][hash(x as u32, seed, 14) as usize % 3]);
            }
        }
        // the first frames: everything flashes in the color of the error
        if level > 0.75 {
            for x in area.left()..area.right() {
                let cell = &mut buf[(x, y)];
                if cell.symbol() != " " {
                    let fg = tint(cell.fg, err, (level - 0.75) * 2.0);
                    cell.set_fg(fg);
                }
            }
        }
    }
}

/// A light that runs along the row `y` of the bar: `t` goes from 0.0 to 1.0.
pub fn sweep(buf: &mut Buffer, area: Rect, y: u16, t: f32, color: ratatui::style::Color) {
    let width = area.width as f32;
    let head = t * (width + 12.0) - 2.0;
    for x in area.left()..area.right() {
        let d = head - (x - area.left()) as f32;
        if !(0.0..12.0).contains(&d) {
            continue;
        }
        let cell = &mut buf[(x, y)];
        let strength = 1.0 - d / 12.0;
        let base = cell.fg;
        let white = ratatui::style::Color::Rgb(255, 255, 255);
        let color = crate::look::rgb_of(color).unwrap_or(white);
        let lit = crate::look::mix(color, white, if d < 1.0 { 0.8 } else { 0.0 });
        cell.set_fg(crate::look::mix(crate::look::rgb_of(base).unwrap_or(color), lit, strength));
        if d < 3.0 && matches!(cell.symbol(), "─" | "━" | "═" | "╌" | "┄") {
            cell.set_symbol("━");
        }
    }
}

#[cfg(test)]
mod effect_tests {
    use super::*;

    fn view(kind: crate::look::IdleKind, frame: u32) -> IdleView {
        IdleView { kind, frame, level: 1.0, colors: vec![(0, 255, 65), (255, 0, 128), (0, 200, 255)], density: crate::look::Density::High, locked: false, asks: true, prompt: None }
    }

    #[test]
    fn every_effect_leaves_the_text_alone_and_draws_in_the_empty_part() {
        use crate::look::IDLE_KINDS;
        for (kind, name, _) in IDLE_KINDS {
            let mut buf = Buffer::empty(Rect::new(0, 0, 60, 14));
            buf.set_string(0, 0, "x".repeat(60), ratatui::style::Style::default());
            buf.set_string(0, 5, "text here", ratatui::style::Style::default());
            for frame in (0..400).step_by(7) {
                idle(&mut buf, 14, &view(kind, frame));
            }
            // row 0 is all text: nothing was written over it; the text of row 5 is where it was
            assert!((0..60).all(|x| buf[(x, 0)].symbol() == "x"), "{name} wrote over the text");
            assert_eq!((0..9).map(|x| buf[(x, 5)].symbol().to_string()).collect::<String>(), "text here", "{name}");
            // and something was drawn on the rest
            assert!((0..60).flat_map(|x| (1..14).map(move |y| (x, y))).any(|p| buf[p].symbol() != " "), "{name} drew nothing");
        }
    }

    #[test]
    fn the_fire_burns_below_and_the_rain_reaches_the_floor() {
        let empty = || Buffer::empty(Rect::new(0, 0, 60, 20));
        let full = |buf: &Buffer, y: u16| (0..60).filter(|&x| buf[(x, y)].symbol() != " ").count();
        let mut splashes = 0;
        for frame in 0..200 {
            let mut buf = empty();
            idle(&mut buf, 20, &view(crate::look::IdleKind::Fire, frame));
            assert!(full(&buf, 19) > 50 && full(&buf, 0) < 30, "frame {frame}: {} {}", full(&buf, 19), full(&buf, 0));
            let mut buf = empty();
            idle(&mut buf, 20, &view(crate::look::IdleKind::Rain, frame));
            splashes += (0..60).filter(|&x| matches!(buf[(x, 19)].symbol(), "o" | "." | "'")).count();
        }
        assert!(splashes > 100, "{splashes}");
        // a fire has its own color, unless it is told another
        use crate::look::{IdleColor, IdleKind};
        assert_eq!(palette_of(IdleKind::Fire, IdleColor::Theme)[0], (255, 120, 20));
        assert_eq!(palette_of(IdleKind::Fire, IdleColor::Rgb(1, 2, 3))[0], (1, 2, 3));
    }

    #[test]
    fn a_tiny_screen_is_not_an_error() {
        let mut small = Buffer::empty(Rect::new(0, 0, 5, 2));
        for kind in crate::look::IDLE_KINDS.map(|k| k.0) {
            for frame in 0..300 {
                idle(&mut small, 2, &view(kind, frame));
            }
        }
    }

    #[test]
    fn the_effects_are_named_and_combined() {
        use crate::look::{parse_idle, IdleKind};
        assert_eq!(parse_idle("0"), Some(crate::look::IdleFx::OFF));
        assert_eq!(parse_idle("matrix, hex").map(|f| f.kinds()), Some(vec![IdleKind::Matrix, IdleKind::Hex]));
        assert_eq!(parse_idle("hex,matrix").map(|f| f.text()), Some("matrix,hex".to_string()));
        assert_eq!(parse_idle("all").map(|f| f.kinds().len()), Some(5));
        assert_eq!(parse_idle("rain fire").map(|f| f.text()), Some("rain,fire".to_string()));
        assert_eq!(parse_idle("pipes"), None);
        assert_eq!(parse_idle("matrix,nothing"), None);
    }

    #[test]
    fn the_glitch_goes_away_with_the_level_and_leaves_the_text_readable() {
        let area = Rect::new(0, 0, 40, 3);
        let text = "error: the build failed here";
        let fresh = || {
            let mut buf = Buffer::empty(area);
            buf.set_string(0, 1, text, ratatui::style::Style::default().fg(ratatui::style::Color::Rgb(200, 200, 200)));
            buf
        };
        let mut calm = fresh();
        glitch(&mut calm, area, 0.0, 5, ratatui::style::Color::Red);
        assert_eq!(calm, fresh());
        let mut changed = false;
        for seed in 0..20 {
            let mut buf = fresh();
            glitch(&mut buf, area, 1.0, seed, ratatui::style::Color::Red);
            changed |= buf != fresh();
        }
        assert!(changed);
        // at the end of it, still most of the letters where they were
        let mut buf = fresh();
        glitch(&mut buf, area, 0.3, 3, ratatui::style::Color::Red);
        let kept = (0..text.len() as u16).filter(|&x| buf[(x, 1)].symbol() == fresh()[(x, 1)].symbol()).count();
        assert!(kept * 10 >= text.len() * 5, "{kept}");
    }
}

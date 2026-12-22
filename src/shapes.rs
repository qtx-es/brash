//! The prompts of the bar in blocks of color (`bar_shape`): arrows, round ends, slanted... each with its fill.

use ratatui::style::{Color, Modifier, Style};

use crate::extras::{Extras, Fill, Shape};
use crate::prompt::{Role, Seg};

/// Something to write, and the piece of the prompt it comes from (a click on it copies that).
pub struct Piece {
    pub text: String,
    pub style: Style,
    pub from: Option<usize>,
}

/// The signs of a shape: the end of a block, its beginning, and what goes between two of the same color (towards
/// the right and towards the left).
fn signs(shape: Shape) -> [&'static str; 4] {
    match shape {
        Shape::None => ["", "", "", ""],
        Shape::Arrow => ["\u{e0b0}", "\u{e0b2}", "\u{e0b1}", "\u{e0b3}"],
        Shape::Round => ["\u{e0b4}", "\u{e0b6}", "\u{e0b5}", "\u{e0b7}"],
        Shape::Slant => ["\u{e0bc}", "\u{e0ba}", "\u{e0bb}", "\u{e0bb}"],
        Shape::Flame => ["\u{e0c0}", "\u{e0c2}", "\u{e0c1}", "\u{e0c3}"],
        Shape::Fade => ["▓▒░", "░▒▓", "│", "│"],
        Shape::Block => ["", "", "│", "│"],
    }
}

/// Black or white, what is read better over `bg`.
fn over(bg: Color) -> Color {
    match crate::look::rgb_of(bg) {
        Some(Color::Rgb(r, g, b)) => {
            let line = |c: u8| {
                let c = f32::from(c) / 255.0;
                if c <= 0.04 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
            };
            let light = 0.2126 * line(r) + 0.7152 * line(g) + 0.0722 * line(b);
            // (the same contrast with both is at 0.18)
            if light > 0.18 { Color::Rgb(18, 18, 22) } else { Color::Rgb(250, 250, 250) }
        }
        _ => Color::Black,
    }
}

/// Text that only sets others apart.
fn between(s: &Seg) -> bool {
    matches!(s.role, Role::Plain) && s.text.chars().all(|c| c.is_whitespace() || "·|│┃─━—•".contains(c))
}

struct Block {
    segs: Vec<(usize, String)>,
    color: Color,
}

fn blocks(p: &[Seg]) -> Vec<Block> {
    let mut groups: Vec<Vec<(usize, String)>> = vec![Vec::new()];
    for (i, s) in p.iter().enumerate() {
        if s.text.is_empty() {
            continue;
        }
        let space = |c: Option<char>| c.is_some_and(char::is_whitespace);
        if between(s) || space(s.text.chars().next()) {
            groups.push(Vec::new());
        }
        if !between(s) {
            if let Some(g) = groups.last_mut() {
                g.push((i, s.text.trim().to_string()));
            }
            if space(s.text.chars().last()) {
                groups.push(Vec::new());
            }
        }
    }
    let th = crate::theme::colors();
    groups
        .into_iter()
        .filter(|g| g.iter().any(|s| !s.1.is_empty()))
        .map(|segs| {
            let color = segs.iter().filter(|s| !matches!(p[s.0].role, Role::Plain)).find_map(|s| crate::ui::role_style(p[s.0].role).fg).unwrap_or(th.border);
            Block { segs, color }
        })
        .collect()
}

/// `p` cut in blocks. `align`: 0 at the left, 1 in the middle, 2 at the right (the blocks point to the edge).
pub fn cut(p: &[Seg], align: u8, o: &Extras) -> Vec<Piece> {
    let all = blocks(p);
    let n = all.len();
    let base = crate::look::terminal_background();
    let th = crate::theme::colors();
    let ends = crate::look::gradient_ends().map(|(a, b)| (Color::Rgb(a.0, a.1, a.2), Color::Rgb(b.0, b.1, b.2))).unwrap_or((th.accent, th.path));
    let backs: Vec<Color> = all
        .iter()
        .enumerate()
        .map(|(i, b)| {
            let rgb = crate::look::rgb_of(b.color).unwrap_or(b.color);
            match o.shape_fill {
                Fill::Solid => rgb,
                Fill::Soft => crate::look::mix(base, rgb, 0.24),
                Fill::Gradient => crate::look::mix(ends.0, ends.1, if n < 2 { 0.0 } else { i as f32 / (n - 1) as f32 }),
            }
        })
        .collect();
    let [end, begin, thin_right, thin_left] = signs(o.shape);
    let mut out = Vec::new();
    let mut put = |text: &str, style: Style, from: Option<usize>| {
        if !text.is_empty() {
            // (a plain space lets the line of the bar be seen through: these do not)
            out.push(Piece { text: text.replace(' ', "\u{a0}"), style, from });
        }
    };
    let gap = o.shape_gap || o.shape == Shape::Fade;
    let edge = |c: Color| Style::default().fg(c);
    for (i, b) in all.iter().enumerate() {
        let bg = backs[i];
        let ink = if o.shape_fill == Fill::Soft { b.color } else { over(bg) };
        // the beginning
        let first = i == 0;
        if (first && (align > 0 || o.shape == Shape::Round)) || (!first && gap) {
            put(begin, edge(bg), None);
        }
        put(" ", Style::default().bg(bg), None);
        for (from, text) in &b.segs {
            let own = crate::ui::role_style(p[*from].role).fg.filter(|_| o.shape_fill == Fill::Soft);
            let mut style = Style::default().bg(bg).fg(own.unwrap_or(ink));
            if matches!(p[*from].role, Role::Window(_, crate::tmux::Look::Here)) {
                style = style.add_modifier(Modifier::BOLD);
            }
            put(text, style, Some(*from));
        }
        put(" ", Style::default().bg(bg), None);
        // the end, or what joins it to the next
        if i + 1 == n {
            if align < 2 || o.shape == Shape::Round {
                put(end, edge(bg), None);
            }
        } else if gap {
            put(end, edge(bg), None);
            if o.shape != Shape::Fade {
                put(" ", Style::default(), None);
            }
        } else if backs[i + 1] == bg {
            put(if align == 2 { thin_left } else { thin_right }, Style::default().bg(bg).fg(crate::look::mix(bg, ink, 0.6)), None);
        } else if align == 2 {
            put(begin, edge(backs[i + 1]).bg(bg), None);
        } else {
            put(end, edge(bg).bg(backs[i + 1]), None);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seg(text: &str, role: Role) -> Seg {
        Seg { text: text.into(), role }
    }

    fn drawn(align: u8, set: &[(&str, &str)]) -> String {
        let mut o = Extras::default();
        for (k, v) in set {
            o.set(k, v).unwrap();
        }
        let p = [seg("me", Role::User), seg("@", Role::Plain), seg("box", Role::Host), seg(" ", Role::Plain), seg("~/x", Role::Cwd), seg(" · ", Role::Plain), seg("12:00", Role::Time)];
        cut(&p, align, &o).iter().map(|p| p.text.replace('\u{a0}', "_")).collect()
    }

    #[test]
    fn a_prompt_in_blocks() {
        assert_eq!(drawn(0, &[("bar_shape", "arrow")]), "_me@box_\u{e0b0}_~/x_\u{e0b0}_12:00_\u{e0b0}");
        assert_eq!(drawn(2, &[("bar_shape", "arrow")]), "\u{e0b2}_me@box_\u{e0b2}_~/x_\u{e0b2}_12:00_");
        assert_eq!(drawn(0, &[("bar_shape", "round"), ("bar_shape_gap", "1")]), "\u{e0b6}_me@box_\u{e0b4}_\u{e0b6}_~/x_\u{e0b4}_\u{e0b6}_12:00_\u{e0b4}");
        assert_eq!(drawn(0, &[("bar_shape", "block")]), "_me@box__~/x__12:00_");
        assert_eq!(drawn(1, &[("bar_shape", "fade")]), "░▒▓_me@box_▓▒░░▒▓_~/x_▓▒░░▒▓_12:00_▓▒░");
        assert!(cut(&[seg("  ", Role::Plain)], 0, &Extras::default()).is_empty());
    }

    #[test]
    fn what_is_written_over_a_color_is_read() {
        assert_eq!(over(Color::Rgb(255, 230, 120)), Color::Rgb(18, 18, 22));
        assert_eq!(over(Color::Rgb(40, 40, 120)), Color::Rgb(250, 250, 250));
        // a click still knows what each piece was
        let p = [seg("~/x", Role::Cwd)];
        let o = Extras { shape: Shape::Arrow, ..Extras::default() };
        assert_eq!(cut(&p, 0, &o).iter().filter_map(|p| p.from).collect::<Vec<_>>(), [0]);
    }
}

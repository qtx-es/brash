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

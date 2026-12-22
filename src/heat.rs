//! Sizes, times and percentages of the output in a color that goes with how much they are, so that the big ones are seen
//! at a glance (`heat`). A piece that has a color of its own keeps it.

use std::ops::Range;

use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};

/// The programs whose percentages say how full or busy something is. (In others, `100%` is not something to look at.)
const FULL: [&str; 12] = ["df", "duf", "dysk", "top", "ps", "docker", "podman", "kubectl", "zpool", "zfs", "btrfs", "vmstat"];

/// Those that list disks and memory: a big size is no news there (it may be what is free).
const ROOM: [&str; 9] = ["df", "duf", "dysk", "free", "lsblk", "zpool", "zfs", "btrfs", "vmstat"];

/// What is painted of the output of a command.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Paints {
    pub percents: bool,
    pub sizes: bool,
}

pub fn paints(command: &str) -> Paints {
    let program = command.split_whitespace().find(|w| !w.contains('=') && *w != "sudo").map_or("", |p| p.rsplit('/').next().unwrap_or(p));
    Paints { percents: FULL.contains(&program), sizes: !ROOM.contains(&program) }
}

/// How hot it is, from 0 to 1: the logarithm of `v` between two ends.
fn between(v: f64, from: f64, to: f64) -> f32 {
    if v <= from { 0.0 } else { ((v / from).ln() / (to / from).ln()).min(1.0) as f32 }
}

/// The amounts of `text`: where they are and how hot. Written by hand: it goes over all that is printed.
fn amounts(text: &str, what: Paints) -> Vec<(Range<usize>, f32)> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if !b[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let from = i;
        let free = from == 0 || matches!(b[from - 1], b' ' | b'\t' | b'(' | b'[' | b'|' | b'=' | b'~' | b'+');
        let mut dots = 0;
        while i < b.len() && (b[i].is_ascii_digit() || matches!(b[i], b'.' | b',') && b.get(i + 1).is_some_and(u8::is_ascii_digit)) {
            dots += usize::from(!b[i].is_ascii_digit());
            i += 1;
        }
        if !free || dots > 1 {
            // (a version, an address, the end of a name)
            while i < b.len() && !b[i].is_ascii_whitespace() {
                i += 1;
            }
            continue;
        }
        let Ok(n) = text[from..i].replace(',', ".").parse::<f64>() else { continue };
        let number_end = i;
        // the unit goes next to it, or after a space if it is written whole
        let unit = |at: usize| {
            let end = b[at..].iter().position(|c| !c.is_ascii_alphabetic()).map_or(b.len(), |n| at + n);
            (&text[at..end], end)
        };
        let closes = |end: usize| b.get(end).is_none_or(|c| matches!(c, b' ' | b'\t' | b')' | b']' | b'|' | b',' | b';' | b'/' | b'\r'));
        if b.get(i) == Some(&b'%') {
            i += 1;
            if what.percents && closes(i) && n <= 1000.0 {
                out.push((from..i, ((n - 50.0) / 45.0).clamp(0.0, 1.0) as f32));
            }
            continue;
        }
        let near = b.get(i).is_some_and(u8::is_ascii_alphabetic);
        let at = if near { i } else if b.get(i) == Some(&b' ') && b.get(i + 1).is_some_and(u8::is_ascii_alphabetic) { i + 1 } else { continue };
        let (word, end) = unit(at);
        i = i.max(number_end);
        // `1h20m`, `2m03s`
        if near && matches!(word, "h" | "m") && b.get(end).is_some_and(u8::is_ascii_digit) {
            let stop = b[from..].iter().position(|c| !(c.is_ascii_digit() || matches!(c, b'h' | b'm' | b's' | b'.'))).map_or(b.len(), |n| from + n);
            let (mut total, mut part) = (0.0, String::new());
            for c in text[from..stop].chars() {
                match c {
                    'h' | 'm' | 's' => total += std::mem::take(&mut part).parse::<f64>().unwrap_or(0.0) * [("h", 3600.0), ("m", 60.0), ("s", 1.0)].iter().find(|u| u.0 == c.to_string()).map_or(0.0, |u| u.1),
                    c => part.push(c),
                }
            }
            if what.sizes && closes(stop) && part.is_empty() {
                out.push((from..stop, between(total, 1.0, 3600.0)));
            }
            i = stop.max(i);
            continue;
        }
        if !closes(end) || (!near && word.len() < 2) {
            continue;
        }
        let size = |p: i32| Some(between(n * 1000f64.powi(p), 1e6, 1e12));
        let time = |s: f64| (!(n.fract() == 0.0 && s == 1.0 && (1900.0..2100.0).contains(&n))).then(|| between(n * s, 0.1, 3600.0));
        let hot = match word {
            "K" | "k" | "KB" | "kB" | "KiB" | "Ki" => size(1),
            "M" | "MB" | "MiB" | "Mi" => size(2),
            "G" | "GB" | "GiB" | "Gi" => size(3),
            "T" | "TB" | "TiB" | "Ti" => size(4),
            "ns" | "us" => Some(0.0),
            "ms" => time(0.001),
            "s" | "sec" | "secs" | "seconds" => time(1.0),
            _ => None,
        };
        if let Some(h) = hot {
            if what.sizes {
                out.push((from..end, h));
            }
            i = end;
        }
    }
    out
}

/// From what is not worth a look to what is: faint, the accent, the warning, the error.
pub fn color(hot: f32) -> Color {
    let th = crate::theme::colors();
    let at = [crate::look::mix(th.border, th.accent, 0.35), th.accent, th.warn, th.error];
    let x = hot.clamp(0.0, 1.0) * 3.0;
    let i = (x as usize).min(2);
    let rgb = |c| crate::look::rgb_of(c).unwrap_or(c);
    crate::look::mix(rgb(at[i]), rgb(at[i + 1]), x - i as f32)
}

pub fn paint(line: Line<'static>, what: Paints) -> Line<'static> {
    // (most lines have no number: they are not even copied)
    if !line.spans.iter().any(|s| s.style.fg.is_none() && s.content.bytes().any(|b| b.is_ascii_digit())) {
        return line;
    }
    let found = amounts(&crate::look::text_of(&line), what);
    if found.is_empty() {
        return line;
    }
    // where each span begins, to leave alone those that have a color
    let mut at = 0;
    let own: Vec<Range<usize>> = line
        .spans
        .iter()
        .map(|s| {
            at += s.content.len();
            (at - s.content.len()..at, s.style.fg.is_some())
        })
        .filter(|s| s.1)
        .map(|s| s.0)
        .collect();
    let free = found.into_iter().filter(|(r, _)| !own.iter().any(|o| o.start < r.end && r.start < o.end));
    over(line, free.map(|(r, h)| (r, Style::default().fg(color(h)))))
}

/// `line` with a style over some of its bytes (in order), without losing those it has.
pub fn over(line: Line<'static>, parts: impl Iterator<Item = (Range<usize>, Style)>) -> Line<'static> {
    let mut parts = parts.peekable();
    if parts.peek().is_none() {
        return line;
    }
    let mut out = Line { spans: Vec::new(), ..line };
    let mut at = 0;
    for s in line.spans {
        let (from, to) = (at, at + s.content.len());
        at = to;
        let mut here = from;
        while let Some((r, style)) = parts.peek().filter(|p| p.0.start < to).cloned() {
            let (a, b) = (r.start.max(here), r.end.min(to));
            if a > here {
                out.spans.push(Span::styled(s.content[here - from..a - from].to_string(), s.style));
            }
            if b > a {
                out.spans.push(Span::styled(s.content[a - from..b - from].to_string(), s.style.patch(style)));
            }
            here = b.max(here);
            if r.end > to {
                break; // it goes on in the next one
            }
            parts.next();
        }
        if here < to {
            out.spans.push(if here == from { s } else { Span::styled(s.content[here - from..].to_string(), s.style) });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: Paints = Paints { percents: true, sizes: true };

    fn found(text: &str) -> Vec<&str> {
        amounts(text, ALL).into_iter().map(|(r, _)| &text[r]).collect()
    }

    #[test]
    fn amounts_are_found_and_nothing_else() {
        assert_eq!(found("4,0K\t./a"), ["4,0K"]);
        assert_eq!(found("/dev/sda1  294G  27G 253G  10% /"), ["294G", "27G", "253G", "10%"]);
        assert_eq!(found("took 1.2 GB in 350ms (2m03s)"), ["1.2 GB", "350ms", "2m03s"]);
        assert_eq!(found("Finished in 12.40s"), ["12.40s"]);
        for no in ["version 1.2.3", "10.0.0.1", "a12K", "in the 1980s", "3 files", "5 m", "2026-12-22", "12:30", "0x12G", "7 Good", "port 8080", "ñ", "1", "3GHz", "5Mbps"] {
            assert_eq!(found(no), Vec::<&str>::new(), "{no}");
        }
        assert!(amounts("80%", Paints { percents: false, sizes: true }).is_empty());
        assert_eq!(amounts("253G 10%", paints("df -h")).len(), 1);
    }

    #[test]
    fn the_more_the_hotter() {
        let h = |t: &str| amounts(t, ALL)[0].1;
        assert!(h("900K") == 0.0 && h("5M") < h("5G") && h("5G") < h("2T"));
        assert!(h("20ms") < h("3s") && h("3s") < h("9m30s") && h("30%") == 0.0 && h("99%") == 1.0);
        assert!(paints("sudo df -h").percents && paints("LC_ALL=C /bin/df").percents && !paints("cargo test").percents);
    }

    #[test]
    fn the_text_and_the_colors_it_had_stay() {
        let l = Line::from(vec![Span::raw("a 5"), Span::raw("G b "), Span::styled("9G", Style::default().fg(Color::Red)), Span::raw(" ñ")]);
        let out = paint(l.clone(), ALL);
        assert_eq!(crate::look::text_of(&out), crate::look::text_of(&l));
        let lit: String = out.spans.iter().filter(|s| s.style.fg.is_some_and(|c| c != Color::Red)).map(|s| s.content.as_ref()).collect();
        assert_eq!(lit, "5G");
        assert_eq!(out.spans.iter().filter(|s| s.style.fg == Some(Color::Red)).count(), 1);
    }
}

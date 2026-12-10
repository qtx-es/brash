//! `\X{what}`: a small graph of how something has gone lately (`▁▂▅▇`): the processors, the memory,
//! the network or the number a segment prints. A sample is taken at most once a second, while a
//! prompt that has the token is shown.

use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const BARS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
/// How wide a graph is when the token does not say, and at most.
const WIDTH: usize = 8;
const MAX_WIDTH: usize = 60;

type Samples = HashMap<String, (VecDeque<f64>, Instant)>;
static SAMPLES: Mutex<Option<Samples>> = Mutex::new(None);

/// What is between the braces: what to draw, and how many columns (`cpu`, `net:20`).
pub fn parse(arg: &str) -> Option<(&str, usize)> {
    let (what, width) = match arg.split_once(':') {
        Some((what, n)) => (what, n.parse::<usize>().ok().filter(|n| (1..=MAX_WIDTH).contains(n))?),
        None => (arg, WIDTH),
    };
    (!what.is_empty()).then_some((what, width))
}

/// Is `what` one of brash's own (and not the name of a segment)?
pub fn is_builtin(what: &str) -> bool {
    matches!(what, "cpu" | "mem" | "net" | "down" | "up" | "load" | "temp")
}

/// The first number in `text`.
fn number(text: &str) -> Option<f64> {
    let start = text.find(|c: char| c.is_ascii_digit())?;
    let rest = &text[start..];
    let end = rest.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(rest.len());
    let n = rest[..end].trim_end_matches('.').parse::<f64>().ok()?;
    Some(if text[..start].ends_with('-') { -n } else { n })
}

fn read(what: &str, cwd: &str) -> Option<f64> {
    match what {
        "cpu" => number(&crate::sysinfo::cpu_usage()),
        "mem" => {
            let (total, free) = crate::sysinfo::parse_meminfo(&std::fs::read_to_string("/proc/meminfo").ok()?)?;
            (total > 0).then(|| (total - free) as f64 * 100.0 / total as f64)
        }
        "load" => std::fs::read_to_string("/proc/loadavg").ok().and_then(|t| crate::sysinfo::parse_loadavg(&t)),
        "temp" => crate::sysinfo::temperature_degrees(),
        "net" => crate::sysinfo::net_bytes().map(|(down, up)| (down + up) as f64),
        "down" => crate::sysinfo::net_bytes().map(|(down, _)| down as f64),
        "up" => crate::sysinfo::net_bytes().map(|(_, up)| up as f64),
        segment => number(&crate::segments::value(segment, cwd)),
    }
}

/// The last `width` of `values`, the newest at the right, as bars between 0 and `top` (or the
/// biggest of them, if no `top` is given and it is bigger than `floor`).
fn draw(values: &VecDeque<f64>, width: usize, top: Option<f64>, floor: f64) -> String {
    let shown = values.iter().skip(values.len().saturating_sub(width));
    let top = top.unwrap_or_else(|| shown.clone().copied().fold(floor, f64::max));
    // (a real space where there is nothing yet: a plain one is see-through on the bar's lines)
    let mut out = "\u{a0}".repeat(width.saturating_sub(values.len()));
    out.extend(shown.map(|v| BARS[((v / top).clamp(0.0, 1.0) * 7.0).round() as usize]));
    out
}

/// What a graph of `what` is measured against: the top it is fixed to (if any), and the least the top can be.
fn scale(what: &str) -> (Option<f64>, f64) {
    match what {
        "cpu" | "mem" | "temp" => (Some(100.0), 0.0),
        "load" => (None, crate::sysinfo::cpu_count().max(1) as f64),
        "net" | "down" | "up" => (None, 10.0 * 1024.0),
        _ => (None, 1.0),
    }
}

/// Take a new value of `what` if the last one is a second old, and give what there is.
fn sampled(what: &str, cwd: &str) -> Option<VecDeque<f64>> {
    let mut guard = SAMPLES.lock().unwrap_or_else(|e| e.into_inner());
    let samples = guard.get_or_insert_with(HashMap::new);
    let due = samples.get(what).is_none_or(|(_, at)| at.elapsed() >= Duration::from_secs(1));
    if due {
        if let Some(value) = read(what, cwd) {
            let (values, at) = samples.entry(what.to_string()).or_insert_with(|| (VecDeque::new(), Instant::now()));
            values.push_back(value);
            if values.len() > MAX_WIDTH {
                values.pop_front();
            }
            *at = Instant::now();
        }
    }
    samples.get(what).map(|(values, _)| values.clone())
}

/// The graph of `what`, `width` columns wide. Empty until there is a first sample.
pub fn graph(what: &str, width: usize, cwd: &str) -> String {
    let Some(values) = sampled(what, cwd) else { return String::new() };
    let (top, floor) = scale(what);
    draw(&values, width, top, floor)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_argument_is_what_and_how_wide() {
        assert_eq!(parse("cpu"), Some(("cpu", 8)));
        assert_eq!(parse("my seg:20"), Some(("my seg", 20)));
        assert_eq!(parse("cpu:0"), None);
        assert_eq!(parse("cpu:99"), None);
        assert_eq!(parse(":4"), None);
        assert_eq!(parse(""), None);
    }

    #[test]
    fn bars_go_from_the_lowest_to_the_highest() {
        let v: VecDeque<f64> = [0.0, 50.0, 100.0, 200.0].into();
        assert_eq!(draw(&v, 4, Some(100.0), 0.0), "▁▅██");
        assert_eq!(draw(&v, 2, None, 1.0), "▅█");
        assert_eq!(draw(&v, 6, Some(100.0), 0.0), "\u{a0}\u{a0}▁▅██");
        // a quiet network is not drawn as a busy one
        let quiet: VecDeque<f64> = [10.0, 20.0].into();
        assert_eq!(draw(&quiet, 2, None, 1000.0), "▁▁");
    }

    #[test]
    fn the_number_a_segment_prints() {
        assert_eq!(number("load 0.52 0.40"), Some(0.52));
        assert_eq!(number("12%"), Some(12.0));
        assert_eq!(number("-3 degrees"), Some(-3.0));
        assert_eq!(number("v."), None);
    }
}

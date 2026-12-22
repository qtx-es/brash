//! The number the cursor is on, as a knob (`Alt++`): the arrows move it, with its limits if they are known (`-crf`, `--jobs`,
//! `-quality`...).

use crossterm::event::{KeyCode, KeyEvent};

use crate::app::App;

#[derive(Debug, Clone, PartialEq)]
pub struct Knob {
    /// where it is on the line
    pub from: usize,
    pub to: usize,
    pub name: String,
    pub value: f64,
    decimals: usize,
    /// its limits; `known`: they are those of the option and not a guess
    pub low: f64,
    pub high: f64,
    pub known: bool,
    /// as it was
    was: String,
}

/// The numbers of a line that can be moved: not those of a version, a date, an address or a name.
pub fn numbers(c: &[char]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < c.len() {
        if !c[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let from = i;
        let mut dots = 0;
        while i < c.len() && (c[i].is_ascii_digit() || c[i] == '.' && c.get(i + 1).is_some_and(char::is_ascii_digit)) {
            dots += usize::from(c[i] == '.');
            i += 1;
        }
        let word = c[..from].iter().rposition(|x| x.is_whitespace()).map_or(0, |p| p + 1);
        let before: String = c[word..from].iter().collect();
        // alone, after `=` or `:`, or stuck to an option (`-j4`, `-10`)
        let letters = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphabetic());
        let fits = before.is_empty() || before == "-" || before == "+" || before.ends_with('=') || before.strip_prefix('-').is_some_and(letters) || before.strip_suffix(':').is_some_and(letters);
        let after = c.get(i).copied().unwrap_or(' ');
        let closes = after.is_whitespace() || matches!(after, '%' | 'k' | 'K' | 'M' | 'G' | 's' | 'm' | 'h' | 'd' | 'p' | 'x' | ';' | '|' | ')' | ',' | '"' | '\'');
        if fits && closes && dots < 2 && i - from < 13 {
            out.push((from, i));
        }
    }
    out
}

/// The option a number is for.
fn name_of(c: &[char], from: usize) -> String {
    let word = c[..from].iter().rposition(|x| x.is_whitespace()).map_or(0, |p| p + 1);
    let stuck: String = c[word..from].iter().collect();
    let stuck = stuck.trim_end_matches([':', '=']);
    if !stuck.is_empty() && stuck != "-" && stuck != "+" {
        return stuck.to_string();
    }
    let line: String = c[..word].iter().collect();
    line.split_whitespace().last().filter(|w| w.starts_with('-') && !w.contains('=')).map(str::to_string).unwrap_or(stuck.to_string())
}

/// The limits an option is known to have.
fn limits(name: &str, value: f64, decimal: bool, line: &str) -> Option<(f64, f64)> {
    let n = name.trim_start_matches('-').to_ascii_lowercase();
    let n = n.rsplit(['.', '_', '-']).next().unwrap_or(&n);
    let cpus = crate::sysinfo::cpu_count().max(1) as f64;
    let found = match n {
        "crf" if line.contains("vp9") || line.contains("av1") => (0.0, 63.0),
        "crf" => (0.0, 51.0),
        "quality" | "opacity" | "alpha" | "volume" | "brightness" | "saturation" | "percent" if decimal => (0.0, 1.0),
        "quality" | "opacity" | "volume" | "percent" => (0.0, 100.0),
        "j" | "jobs" | "threads" | "workers" | "procs" | "parallel" => (1.0, cpus.max(value)),
        "nice" => (0.0, 19.0),
        "port" => (1.0, 65535.0),
        "compression" | "level" => (1.0, if line.contains("zstd") { 19.0 } else { 9.0 }),
        "temperature" => (0.0, 2.0),
        "gravity" => return None,
        _ => return None,
    };
    // (it is already out of them: they are of something else)
    (found.0 <= value && value <= found.1).then_some(found)
}

impl Knob {
    /// The number the cursor is on, or the nearest one.
    pub fn at(c: &[char], cursor: usize) -> Option<Knob> {
        let far = |(from, to): &(usize, usize)| if cursor < *from { from - cursor } else { cursor.saturating_sub(*to) };
        let (from, to) = numbers(c).into_iter().min_by_key(far)?;
        Some(Knob::of(c, from, to))
    }

    fn of(c: &[char], from: usize, to: usize) -> Knob {
        let was: String = c[from..to].iter().collect();
        let value: f64 = was.parse().unwrap_or(0.0);
        let decimals = was.split_once('.').map_or(0, |d| d.1.len());
        let name = name_of(c, from);
        let line: String = c.iter().collect();
        let known = limits(&name, value, decimals > 0, &line);
        // (not known: from nothing to twice what it is, in a round number)
        let round = |v: f64| {
            let p = 10f64.powf(v.log10().floor());
            (v / p).ceil() * p
        };
        let (low, high) = known.unwrap_or((0.0, round((value * 2.0).max(10f64.powi(1 - decimals as i32)))));
        Knob { from, to, name, value, decimals, low, high, known: known.is_some(), was }
    }

    pub fn text(&self) -> String {
        format!("{:.*}", self.decimals, self.value)
    }

    fn step(&self) -> f64 {
        10f64.powi(-(self.decimals as i32))
    }

    /// How far along its way it is, from 0 to 1.
    pub fn place(&self) -> f32 {
        ((self.value - self.low) / (self.high - self.low).max(f64::EPSILON)).clamp(0.0, 1.0) as f32
    }

    fn go(&mut self, steps: f64) {
        let v = self.value + steps * self.step();
        self.value = if self.known { v.clamp(self.low, self.high) } else { v.clamp(0.0, 1e12) };
        while !self.known && self.value > self.high {
            self.high *= 2.0;
        }
    }
}

impl App {
    /// `Alt++`: take the number near the cursor, or let it go.
    pub(crate) fn toggle_knob(&mut self) {
        if self.knob.take().is_some() || self.is_running() {
            return;
        }
        self.knob = Knob::at(&self.input_chars, self.input_cursor);
        match &self.knob {
            Some(k) => self.input_cursor = k.to,
            None => self.show_toast("there is no number on the line to move"),
        }
    }

    /// A key while a number is held. False: it is let go, and the key does what it always does.
    pub(crate) fn knob_key(&mut self, key: &KeyEvent) -> bool {
        let Some(mut k) = self.knob.take() else { return false };
        // (something else has changed the line)
        if self.input_chars.get(k.from..k.to).is_none_or(|c| c.iter().collect::<String>() != k.text()) {
            return false;
        }
        let ten = if key.modifiers.is_empty() { 1.0 } else { 10.0 };
        match key.code {
            KeyCode::Right => k.go(ten),
            KeyCode::Left => k.go(-ten),
            KeyCode::Up => k.go(10.0),
            KeyCode::Down => k.go(-10.0),
            KeyCode::Home if k.known => k.value = k.low,
            KeyCode::End if k.known => k.value = k.high,
            KeyCode::Enter => return true,
            KeyCode::Tab | KeyCode::BackTab => {
                let all = numbers(&self.input_chars);
                let i = all.iter().position(|n| n.0 == k.from).unwrap_or(0);
                let next = if key.code == KeyCode::Tab { (i + 1) % all.len().max(1) } else { (i + all.len() - 1) % all.len().max(1) };
                if let Some(&(from, to)) = all.get(next) {
                    self.input_cursor = to;
                    self.knob = Some(Knob::of(&self.input_chars, from, to));
                }
                return true;
            }
            KeyCode::Esc => {
                self.input_chars.splice(k.from..k.to, k.was.chars());
                self.input_cursor = k.from + k.was.chars().count();
                return true;
            }
            _ => return false,
        }
        let text = k.text();
        self.input_chars.splice(k.from..k.to, text.chars());
        k.to = k.from + text.chars().count();
        self.input_cursor = k.to;
        self.knob = Some(k);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(line: &str, cursor: usize) -> Option<Knob> {
        Knob::at(&line.chars().collect::<Vec<_>>(), cursor)
    }

    #[test]
    fn the_numbers_that_can_be_moved() {
        let of = |s: &str| {
            let c: Vec<char> = s.chars().collect();
            numbers(&c).into_iter().map(|(a, b)| c[a..b].iter().collect::<String>()).collect::<Vec<_>>()
        };
        assert_eq!(of("ffmpeg -crf 23 -ss 1.5 --q=80 make -j4 head -10 sleep 5s"), ["23", "1.5", "80", "4", "10", "5"]);
        for no in ["v1.2.3", "10.0.0.1", "2026-12-22", "a1b2", "file2.txt", "utf8", "12:30"] {
            assert_eq!(of(no), Vec::<String>::new(), "{no}");
        }
    }

    #[test]
    fn each_knows_its_option_and_its_limits() {
        let k = at("ffmpeg -i a -crf 23 -b:v 2500k", 18).unwrap();
        assert_eq!((k.name.as_str(), k.value, k.low, k.high, k.known), ("-crf", 23.0, 0.0, 51.0, true));
        let k = at("make -j4", 0).unwrap();
        assert_eq!((k.name.as_str(), k.low), ("-j", 1.0));
        // more than there are processors is still that option
        let k = at("make -j4000", 0).unwrap();
        assert_eq!((k.high, k.known), (4000.0, true));
        let k = at("make -j1", 0).unwrap();
        assert!((0.0..=1.0).contains(&k.place()));
        let k = at("convert --opacity=0.50 x", 20).unwrap();
        assert_eq!((k.name.as_str(), k.high, k.text().as_str()), ("--opacity", 1.0, "0.50"));
        let k = at("sleep 30", 8).unwrap();
        assert_eq!((k.name.as_str(), k.high, k.known), ("", 60.0, false));
        assert!(at("ls -l", 2).is_none());
        // out of what is known, it is something else
        assert!(!at("x --quality 5000", 14).unwrap().known);
    }

    #[test]
    fn it_moves_within_them() {
        let mut k = at("x -crf 50", 9).unwrap();
        k.go(10.0);
        assert_eq!((k.text().as_str(), k.place()), ("51", 1.0));
        let mut k = at("x -v 0.9", 8).unwrap();
        k.go(2.0);
        assert_eq!(k.text(), "1.1");
        k.go(-100.0);
        assert_eq!(k.text(), "0.0");
        let mut k = at("sleep 5", 7).unwrap();
        k.go(100.0);
        assert!(k.value == 105.0 && k.high >= 105.0);
    }
}

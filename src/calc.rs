//! Sums on the line (`= 1920*0.75`, `= 3GB / 12MB/s`, `= 0xff`): the result is shown as you write, and `Enter` prints it.

use crate::extras::Extras;

/// Bytes, seconds, metres, kilograms: what a value is made of, each to its power.
type Dim = [i8; 4];
const PLAIN: Dim = [0; 4];
const BYTES: Dim = [1, 0, 0, 0];
const TIME: Dim = [0, 1, 0, 0];
const LENGTH: Dim = [0, 0, 1, 0];
const MASS: Dim = [0, 0, 0, 1];

#[derive(Debug, Clone, Copy, PartialEq)]
struct Value {
    n: f64,
    dim: Dim,
    /// `10%`: of what it is added to or taken from
    percent: bool,
}

fn plain(n: f64) -> Value {
    Value { n, dim: PLAIN, percent: false }
}

/// The size of a unit in bytes, seconds, metres or kilograms.
fn unit(name: &str, kb: f64) -> Option<(f64, Dim)> {
    let time = |s: f64| Some((s, TIME));
    match name {
        "ns" => return time(1e-9),
        "us" | "µs" => return time(1e-6),
        "ms" => return time(1e-3),
        "s" | "sec" | "secs" | "second" | "seconds" => return time(1.0),
        "min" | "mins" | "minute" | "minutes" => return time(60.0),
        "h" | "hour" | "hours" => return time(3600.0),
        "d" | "day" | "days" => return time(86400.0),
        "week" | "weeks" => return time(604_800.0),
        "year" | "years" => return time(31_557_600.0),
        "mm" => return Some((1e-3, LENGTH)),
        "cm" => return Some((1e-2, LENGTH)),
        "m" => return Some((1.0, LENGTH)),
        "km" => return Some((1e3, LENGTH)),
        "in" | "inch" | "inches" => return Some((0.0254, LENGTH)),
        "ft" => return Some((0.3048, LENGTH)),
        "yd" => return Some((0.9144, LENGTH)),
        "mi" | "mile" | "miles" => return Some((1609.344, LENGTH)),
        "g" => return Some((1e-3, MASS)),
        "kg" => return Some((1.0, MASS)),
        "oz" => return Some((0.028_349_523_125, MASS)),
        "lb" | "lbs" => return Some((0.453_592_37, MASS)),
        "B" | "byte" | "bytes" => return Some((1.0, BYTES)),
        "b" | "bit" | "bits" => return Some((0.125, BYTES)),
        _ => {}
    }
    // KB, KiB, kbit, Mb...
    let first = name.chars().next()?;
    let power = "kmgtp".find(first.to_ascii_lowercase())? as i32 + 1;
    let (base, size) = match &name[first.len_utf8()..] {
        "" if first.is_ascii_uppercase() => (kb, 1.0),
        "B" => (kb, 1.0),
        "iB" | "i" => (1024.0, 1.0),
        "b" | "bit" | "bits" => (1000.0, 0.125),
        "bps" => return Some((1000f64.powi(power) * 0.125, [1, -1, 0, 0])),
        "ib" | "ibit" => (1024.0, 0.125),
        _ => return None,
    };
    Some((base.powi(power) * size, BYTES))
}

struct Reader<'a> {
    s: &'a [char],
    at: usize,
    kb: f64,
    ans: Option<Value>,
    depth: usize,
}

type Read = Result<Value, String>;

impl Reader<'_> {
    fn blank(&mut self) {
        while self.s.get(self.at).is_some_and(|c| c.is_whitespace()) {
            self.at += 1;
        }
    }

    fn eat(&mut self, what: &str) -> bool {
        self.blank();
        let n = what.chars().count();
        let is = self.s.len() >= self.at + n && self.s[self.at..self.at + n].iter().copied().eq(what.chars());
        if is {
            self.at += n;
        }
        is
    }

    fn word(&mut self) -> String {
        let from = self.at;
        while self.s.get(self.at).is_some_and(|c| c.is_alphabetic()) {
            self.at += 1;
        }
        self.s[from..self.at].iter().collect()
    }

    fn sum(&mut self) -> Read {
        self.depth += 1;
        if self.depth > 60 {
            return Err("too many parentheses".into());
        }
        let mut a = self.product()?;
        loop {
            let sign = if self.eat("+") { 1.0 } else if self.eat("-") || self.eat("−") { -1.0 } else { break };
            let b = self.product()?;
            if b.percent && !a.percent {
                a.n += sign * a.n * b.n;
            } else if a.dim != b.dim {
                return Err(format!("{} and {} cannot be added", what(a.dim), what(b.dim)));
            } else {
                a.n += sign * b.n;
            }
        }
        self.depth -= 1;
        Ok(a)
    }

    fn product(&mut self) -> Read {
        let mut a = self.power()?;
        loop {
            self.blank();
            let mul = if self.s[self.at.min(self.s.len())..].starts_with(&['*', '*']) {
                break;
            } else if self.eat("*") || self.eat("×") || self.eat("·") {
                true
            } else if self.eat("//") {
                let b = self.divisor()?;
                a = self.divided(a, b)?;
                a.n = a.n.floor();
                continue;
            } else if self.eat("/") || self.eat("÷") {
                false
            } else if self.eat("mod ") {
                let b = self.divisor()?;
                a.n = a.n.rem_euclid(b.n);
                continue;
            } else {
                break;
            };
            let b = if mul { self.power()? } else { self.divisor()? };
            a = if mul {
                let mut dim = a.dim;
                dim.iter_mut().zip(b.dim).for_each(|(x, y)| *x += y);
                Value { n: a.n * b.n, dim, percent: false }
            } else {
                self.divided(a, b)?
            };
        }
        Ok(a)
    }

    fn divisor(&mut self) -> Read {
        let b = self.power()?;
        if b.n == 0.0 { Err("that divides by zero".into()) } else { Ok(b) }
    }

    fn divided(&self, a: Value, b: Value) -> Read {
        let mut dim = a.dim;
        dim.iter_mut().zip(b.dim).for_each(|(x, y)| *x -= y);
        Ok(Value { n: a.n / b.n, dim, percent: false })
    }

    fn power(&mut self) -> Read {
        // (-2^2 is -4)
        if self.eat("-") || self.eat("−") {
            let v = self.power()?;
            return Ok(Value { n: -v.n, ..v });
        }
        if self.eat("+") {
            return self.power();
        }
        let a = self.value()?;
        if self.eat("**") || self.eat("^") {
            let b = self.power()?;
            if b.dim != PLAIN || (a.dim != PLAIN && (b.n.fract() != 0.0 || b.n.abs() > 9.0)) {
                return Err("that power makes no sense".into());
            }
            return Ok(Value { n: a.n.powf(b.n), dim: a.dim.map(|d| d.saturating_mul(b.n as i8)), percent: false });
        }
        Ok(a)
    }

    fn value(&mut self) -> Read {
        self.blank();
        let Some(&c) = self.s.get(self.at) else { return Err("something is missing at the end".into()) };
        if self.eat("(") {
            let v = self.sum()?;
            // (it may still be being written)
            self.blank();
            if self.at < self.s.len() && !self.eat(")") {
                return Err("a ) is missing".into());
            }
            return Ok(v);
        }
        if c.is_ascii_digit() || c == '.' {
            let n = self.number()?;
            return self.with_unit(plain(n));
        }
        if c.is_alphabetic() {
            let name = self.word();
            let known = match name.as_str() {
                "pi" | "π" => Some(std::f64::consts::PI),
                "e" => Some(std::f64::consts::E),
                "ans" => return self.ans.ok_or_else(|| "there is no result yet for ans".into()),
                _ => None,
            };
            if let Some(n) = known {
                return Ok(plain(n));
            }
            if self.eat("(") {
                let mut args = vec![self.sum()?];
                while self.eat(",") {
                    args.push(self.sum()?);
                }
                self.eat(")");
                return function(&name, &args);
            }
            return Err(format!("{name}?"));
        }
        Err(format!("{c}?"))
    }

    fn number(&mut self) -> Result<f64, String> {
        let rest = &self.s[self.at..];
        for (mark, base) in [('x', 16), ('b', 2), ('o', 8)] {
            if rest.len() > 2 && rest[0] == '0' && rest[1] == mark && rest[2].is_digit(base) {
                let digits: String = rest[2..].iter().take_while(|c| c.is_digit(base) || **c == '_').filter(|c| **c != '_').collect();
                self.at += 2 + rest[2..].iter().take_while(|c| c.is_digit(base) || **c == '_').count();
                return u64::from_str_radix(&digits, base).map(|n| n as f64).map_err(|_| "that number is too big".into());
            }
        }
        let mut n = rest.iter().take_while(|c| c.is_ascii_digit() || matches!(c, '.' | '_')).count();
        // 1e6, but not 2e (a unit or a mistake)
        if rest.get(n).is_some_and(|c| matches!(c, 'e' | 'E')) {
            let sign = usize::from(rest.get(n + 1).is_some_and(|c| matches!(c, '+' | '-')));
            let digits = rest[(n + 1 + sign).min(rest.len())..].iter().take_while(|c| c.is_ascii_digit()).count();
            if digits > 0 {
                n += 1 + sign + digits;
            }
        }
        let text: String = rest[..n].iter().filter(|c| **c != '_').collect();
        self.at += n;
        text.parse().map_err(|_| format!("{text} is not a number"))
    }

    /// `3GB`, `12 MB/s`, `15%`. (`12MB/s` is one thing, so `3GB / 12MB/s` is a time.)
    fn with_unit(&mut self, v: Value) -> Read {
        let from = self.at;
        if self.s.get(self.at) == Some(&'%') {
            self.at += 1;
            return Ok(Value { n: v.n / 100.0, percent: true, ..v });
        }
        self.blank();
        let name = self.word();
        let Some((size, mut dim)) = unit(&name, self.kb).filter(|_| !name.is_empty() && !(name == "in" && self.names_a_unit())) else {
            self.at = from;
            return Ok(v);
        };
        let mut n = v.n * size;
        if self.s.get(self.at) == Some(&'/') {
            let before = self.at;
            self.at += 1;
            let per = self.word();
            match unit(&per, self.kb) {
                Some((s, d)) => {
                    n /= s;
                    dim.iter_mut().zip(d).for_each(|(x, y)| *x -= y);
                }
                None => self.at = before,
            }
        }
        // 1h 30min
        if dim == TIME {
            let before = self.at;
            self.blank();
            if self.s.get(self.at).is_some_and(char::is_ascii_digit) {
                let more = self.number()?;
                let name = self.word();
                if let Some((s, TIME)) = unit(&name, self.kb) {
                    return Ok(Value { n: n + more * s, dim, percent: false });
                }
            }
            self.at = before;
        }
        Ok(Value { n, dim, percent: false })
    }

    /// Is what comes a unit (`10 km in mi`: that `in` is not inches)?
    fn names_a_unit(&mut self) -> bool {
        let from = self.at;
        self.blank();
        let word = self.word();
        self.at = from;
        unit(&word, self.kb).is_some() || matches!(word.as_str(), "hex" | "bin" | "oct")
    }
}

fn function(name: &str, a: &[Value]) -> Read {
    let v = a[0];
    let number = |f: fn(f64) -> f64| if v.dim == PLAIN { Ok(plain(f(v.n))) } else { Err(format!("{name} is of plain numbers")) };
    let same = |f: fn(f64) -> f64| Ok(Value { n: f(v.n), ..v });
    match name {
        "sqrt" if v.n < 0.0 => Err("the root of a negative number".into()),
        "sqrt" if v.dim.iter().all(|d| d % 2 == 0) => Ok(Value { n: v.n.sqrt(), dim: v.dim.map(|d| d / 2), percent: false }),
        "abs" => same(f64::abs),
        "round" => same(f64::round),
        "floor" => same(f64::floor),
        "ceil" => same(f64::ceil),
        "sin" => number(f64::sin),
        "cos" => number(f64::cos),
        "tan" => number(f64::tan),
        "ln" => number(f64::ln),
        "log" => number(f64::log10),
        // (`log2(` is read as `log`, 2: this is its name here)
        "lb" => number(f64::log2),
        "exp" => number(f64::exp),
        "min" | "max" | "sum" | "avg" => {
            if a.iter().any(|x| x.dim != v.dim) {
                return Err(format!("{name} of different things"));
            }
            let all = a.iter().map(|x| x.n);
            let n = match name {
                "min" => all.fold(f64::INFINITY, f64::min),
                "max" => all.fold(f64::NEG_INFINITY, f64::max),
                "sum" => all.sum(),
                _ => all.sum::<f64>() / a.len() as f64,
            };
            Ok(Value { n, ..v })
        }
        _ => Err(format!("{name}(…)?")),
    }
}

fn what(d: Dim) -> &'static str {
    match d {
        PLAIN => "a number",
        BYTES => "a size",
        TIME => "a time",
        LENGTH => "a length",
        MASS => "a weight",
        [1, -1, 0, 0] => "a speed of data",
        _ => "that",
    }
}

/// A number with at most `decimals`, without zeros at the end, and a thin mark every three figures of a long one.
fn number(n: f64, decimals: usize) -> String {
    if !n.is_finite() {
        return if n.is_nan() { "not a number".into() } else { "∞".into() };
    }
    if n != 0.0 && (n.abs() >= 1e15 || n.abs() < 0.5 * 10f64.powi(-(decimals as i32))) {
        return format!("{n:.*e}", decimals.min(6));
    }
    let mut s = format!("{n:.decimals$}");
    if s.contains('.') {
        s = s.trim_end_matches('0').trim_end_matches('.').to_string();
    }
    if s == "-0" { "0".into() } else { s }
}

fn duration(s: f64, decimals: usize) -> String {
    let a = s.abs();
    if a < 1.0 {
        return if a >= 1e-3 || a == 0.0 { format!("{} ms", number(s * 1e3, decimals)) } else { format!("{} µs", number(s * 1e6, decimals)) };
    }
    if a < 60.0 {
        return format!("{} s", number(s, decimals.min(3)));
    }
    let whole = a.round() as u64;
    let parts = [(whole / 86400, "d"), (whole % 86400 / 3600, "h"), (whole % 3600 / 60, "min"), (whole % 60, "s")];
    let text: Vec<String> = parts.iter().filter(|p| p.0 > 0).map(|p| format!("{} {}", p.0, p.1)).collect();
    format!("{}{}", if s < 0.0 { "-" } else { "" }, text.join(" "))
}

fn size(n: f64, kb: f64, decimals: usize) -> String {
    let mut n = n;
    let mut i = 0;
    while n.abs() >= kb && i < 5 {
        n /= kb;
        i += 1;
    }
    format!("{} {}", number(n, decimals.min(3)), ["B", "KB", "MB", "GB", "TB", "PB"][i])
}

fn shown(v: Value, kb: f64, decimals: usize) -> String {
    match v.dim {
        PLAIN if v.percent => format!("{}%", number(v.n * 100.0, decimals)),
        PLAIN => number(v.n, decimals),
        BYTES => size(v.n, kb, decimals),
        TIME => duration(v.n, decimals),
        [1, -1, 0, 0] => format!("{}/s", size(v.n, kb, decimals)),
        LENGTH if v.n.abs() >= 1000.0 => format!("{} km", number(v.n / 1000.0, decimals)),
        LENGTH if v.n.abs() < 1.0 && v.n != 0.0 => format!("{} cm", number(v.n * 100.0, decimals)),
        LENGTH => format!("{} m", number(v.n, decimals)),
        MASS if v.n.abs() < 1.0 && v.n != 0.0 => format!("{} g", number(v.n * 1000.0, decimals)),
        MASS => format!("{} kg", number(v.n, decimals)),
        [0, -1, 1, 0] => format!("{} m/s ({} km/h)", number(v.n, decimals), number(v.n * 3.6, decimals)),
        d => {
            let names = ["B", "s", "m", "kg"];
            let units: Vec<String> = d.iter().zip(names).filter(|(p, _)| **p != 0).map(|(p, n)| if *p == 1 { n.to_string() } else { format!("{n}^{p}") }).collect();
            format!("{} {}", number(v.n, decimals), units.join("·"))
        }
    }
}

/// A result: what is shown, and the value for `ans`.
#[derive(Debug, Clone, PartialEq)]
pub struct Done {
    pub text: String,
    value: Value,
}

/// What `line` asks to work out, if it is a sum (it begins with the prefix, and then not with the name of a command).
pub fn asked<'a>(line: &'a str, o: &Extras) -> Option<&'a str> {
    if !o.calc || line.contains('\n') {
        return None;
    }
    let rest = line.trim_start().strip_prefix(o.calc_prefix.as_str())?;
    // (`=ls` is something else in zsh)
    let first = rest.chars().next()?;
    (first.is_whitespace() || first.is_ascii_digit() || "(.-".contains(first)).then(|| rest.trim()).filter(|r| !r.is_empty())
}

pub fn work_out(text: &str, o: &Extras, ans: Option<&Done>) -> Result<Done, String> {
    let kb = f64::from(o.calc_kb);
    // `... to mi`, `... in hex`
    let (sum, to) = match [" to ", " in ", " -> "].iter().filter_map(|w| text.rfind(w).map(|i| (i, w.len()))).max() {
        Some((i, n)) => (&text[..i], Some(text[i + n..].trim())),
        None => (text, None),
    };
    // (while a sum is being written it may end in a sign)
    let s: Vec<char> = sum.chars().collect();
    let mut r = Reader { s: &s, at: 0, kb, ans: ans.map(|a| a.value), depth: 0 };
    let v = r.sum()?;
    r.blank();
    if r.at < s.len() {
        return Err(format!("{}?", s[r.at..].iter().take(12).collect::<String>()));
    }
    let Some(to) = to.filter(|t| !t.is_empty()) else {
        return Ok(Done { text: shown(v, kb, o.calc_decimals), value: v });
    };
    let whole = |radix: &str| -> Result<String, String> {
        if v.dim != PLAIN || v.n.fract() != 0.0 || v.n.abs() > 9e15 {
            return Err(format!("{radix} is of whole numbers"));
        }
        let (sign, n) = (if v.n < 0.0 { "-" } else { "" }, v.n.abs() as u64);
        Ok(match radix {
            "hex" => format!("{sign}{n:#x}"),
            "bin" => format!("{sign}{n:#b}"),
            _ => format!("{sign}{n:#o}"),
        })
    };
    if matches!(to, "hex" | "bin" | "oct") {
        return Ok(Done { text: whole(to)?, value: v });
    }
    let (a, b) = to.split_once('/').map_or((to, None), |(a, b)| (a, Some(b)));
    let unknown = || format!("{to}? (a unit, or hex, bin, oct)");
    let (mut size, mut dim) = unit(a, kb).ok_or_else(unknown)?;
    if let Some(b) = b {
        let (s, d) = unit(b, kb).ok_or_else(unknown)?;
        size /= s;
        dim.iter_mut().zip(d).for_each(|(x, y)| *x -= y);
    }
    if dim != v.dim {
        return Err(format!("{} cannot be said in {to}", what(v.dim)));
    }
    Ok(Done { text: format!("{} {to}", number(v.n / size, o.calc_decimals)), value: v })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is(sum: &str) -> String {
        work_out(sum, &Extras::default(), None).map_or_else(|e| format!("! {e}"), |d| d.text)
    }

    #[test]
    fn sums() {
        for (sum, result) in [
            ("1920*0.75", "1440"),
            ("1 + 2 * 3", "7"),
            ("(1 + 2) * 3", "9"),
            ("2 ^ 3 ^ 2", "512"),
            ("2**10", "1024"),
            ("-2^2", "-4"),
            ("10 - 3 - 2", "5"),
            ("7 // 2", "3"),
            ("17 mod 5", "2"),
            ("0.1 + 0.2", "0.3"),
            ("1/3", "0.3333"),
            ("1_000_000 / 7", "142857.1429"),
            ("0xff", "255"),
            ("0b101 + 0o17", "20"),
            ("255 to hex", "0xff"),
            ("10 in bin", "0b1010"),
            ("200 + 10%", "220"),
            ("200 - 10%", "180"),
            ("15% * 80", "12"),
            ("sqrt(16) + max(1, 5, 3)", "9"),
            ("round(2.6)", "3"),
            ("2 * pi", "6.2832"),
            ("1e3 + 1", "1001"),
            ("(1 + 2", "3"),
        ] {
            assert_eq!(is(sum), result, "{sum}");
        }
    }

    #[test]
    fn sizes_times_and_the_rest() {
        for (sum, result) in [
            ("3GB / 12MB/s", "4 min 10 s"),
            ("3 GB / 12 MB/s", "4 min 10 s"),
            ("100 Mbit/s * 1h", "45 GB"),
            ("100Mbps to MB/s", "12.5 MB/s"),
            ("1GiB to MB", "1073.7418 MB"),
            ("1h 30min + 45min", "2 h 15 min"),
            ("90 min to h", "1.5 h"),
            ("2.5h", "2 h 30 min"),
            ("250ms * 4", "1 s"),
            ("10 km in mi", "6.2137 mi"),
            ("10 in to cm", "25.4 cm"),
            ("100 km / 2h", "13.8889 m/s (50 km/h)"),
            ("5 lb to kg", "2.268 kg"),
            ("1.5TB", "1.5 TB"),
        ] {
            assert_eq!(is(sum), result, "{sum}");
        }
        let mut o = Extras::default();
        o.set("calc_kb", "1024").unwrap();
        assert_eq!(work_out("2048 KB", &o, None).unwrap().text, "2 MB");
        o.set("calc_decimals", "1").unwrap();
        assert_eq!(work_out("2/3", &o, None).unwrap().text, "0.7");
    }

    #[test]
    fn what_is_wrong_is_said_and_nothing_breaks() {
        for bad in ["1/0", "3GB + 2s", "foo", "2 +", "3 $ 4", "sqrt(-1)", "10 to km", "3GB to km", "()", "2 ** (1GB)", &"(".repeat(500), "1.2.3", "0xfffffffffffffffffff"] {
            assert!(is(bad).starts_with("! "), "{bad}: {}", is(bad));
        }
        let first = work_out("6*7", &Extras::default(), None).unwrap();
        assert_eq!(work_out("ans / 2", &Extras::default(), Some(&first)).unwrap().text, "21");
    }

    #[test]
    fn it_is_only_a_sum_with_its_sign() {
        let o = Extras::default();
        assert_eq!(asked("= 1+1", &o), Some("1+1"));
        assert_eq!(asked("=1+1", &o), Some("1+1"));
        assert_eq!(asked("= sqrt(4)", &o), Some("sqrt(4)"));
        for no in ["=ls", "ls = 1", "=", "= ", "==1", "= 1\n2"] {
            assert_eq!(asked(no, &o), None, "{no:?}");
        }
        assert_eq!(asked("= 1", &Extras { calc: false, ..Extras::default() }), None);
    }
}

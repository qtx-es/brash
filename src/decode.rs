//! What a word of the output says when it is written in another way: a timestamp, base64, a JWT or
//! `%20` escapes (`Ctrl`+click on it, `brash-decode`).

/// The bytes of base64, the usual one or the one of addresses, with or without the `=` at the end.
pub fn base64(s: &str) -> Option<Vec<u8>> {
    let s = s.trim_end_matches('=');
    if s.len() % 4 == 1 {
        return None;
    }
    let (mut out, mut held, mut bits) = (Vec::new(), 0u32, 0);
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        };
        held = (held << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((held >> bits) as u8);
        }
    }
    Some(out)
}

/// As text, if it reads as such.
fn text(bytes: Vec<u8>) -> Option<String> {
    String::from_utf8(bytes).ok().filter(|s| !s.is_empty() && s.chars().all(|c| !c.is_control() || "\n\r\t".contains(c)))
}

/// JSON laid out to be read.
fn laid_out(json: &str) -> Vec<String> {
    let (mut out, mut line, mut depth, mut quoted, mut escaped) = (Vec::new(), String::new(), 0usize, false, false);
    for c in json.chars() {
        if quoted {
            line.push(c);
            quoted = escaped || c != '"';
            escaped = !escaped && c == '\\';
            continue;
        }
        match c {
            '{' | '[' => {
                line.push(c);
                depth += 1;
                out.push(std::mem::replace(&mut line, "  ".repeat(depth)));
            }
            '}' | ']' => {
                depth = depth.saturating_sub(1);
                out.push(std::mem::replace(&mut line, "  ".repeat(depth)));
                line.push(c);
            }
            ',' => {
                line.push(c);
                out.push(std::mem::replace(&mut line, "  ".repeat(depth)));
            }
            ':' => line.push_str(": "),
            c if c.is_whitespace() => {}
            c => {
                quoted = c == '"';
                line.push(c);
            }
        }
    }
    out.push(line);
    out.retain(|l| !l.trim().is_empty());
    out
}

/// `2026-12-09 03:40:00`, in your time or in UTC.
fn date(seconds: i64, local: bool) -> String {
    let t = seconds as libc::time_t;
    // SAFETY: both only read `t` and fill `tm`, which is plain numbers (and a pointer left alone)
    let tm = unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        if local {
            libc::localtime_r(&t, &mut tm);
        } else {
            libc::gmtime_r(&t, &mut tm);
        }
        tm
    };
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", tm.tm_year + 1900, tm.tm_mon + 1, tm.tm_mday, tm.tm_hour, tm.tm_min, tm.tm_sec)
}

/// `2026-12-09`, in UTC.
pub fn day(seconds: i64) -> String {
    date(seconds, false).chars().take(10).collect()
}

fn ago(seconds: i64, now: i64) -> String {
    let d = (now - seconds).unsigned_abs();
    let n = match d {
        0..=119 => format!("{d} seconds"),
        120..=7199 => format!("{} minutes", d / 60),
        7200..=172_799 => format!("{} hours", d / 3600),
        172_800..=63_071_999 => format!("{} days", d / 86_400),
        _ => format!("{} years", d / 31_536_000),
    };
    if seconds <= now { format!("{n} ago") } else { format!("in {n}") }
}

/// Seconds (or milliseconds) since 1970, between 2001 and 2100.
fn timestamp(s: &str) -> Option<i64> {
    if !matches!(s.len(), 10 | 13) || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let n: i64 = s.parse().ok()?;
    let n = if s.len() == 13 { n / 1000 } else { n };
    (1_000_000_000..4_102_444_800).contains(&n).then_some(n)
}

fn when(n: i64, now: i64) -> Vec<String> {
    vec![format!("{}  (your time)", date(n, true)), format!("{}  (UTC)", date(n, false)), ago(n, now)]
}

fn jwt(s: &str, now: i64) -> Option<Vec<String>> {
    let mut parts = s.split('.');
    let (head, body, _signature) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() || !head.starts_with("eyJ") {
        return None;
    }
    let (head, body) = (text(base64(head)?)?, text(base64(body)?)?);
    let mut out = vec!["JWT (the signature is not checked)".to_string()];
    out.extend(laid_out(&head));
    out.extend(laid_out(&body));
    for (name, said) in [("iat", "issued"), ("nbf", "valid from"), ("exp", "expires")] {
        let at = body.split(&format!("\"{name}\":")).nth(1);
        let digits: String = at.map(|a| a.trim_start().chars().take_while(char::is_ascii_digit).collect()).unwrap_or_default();
        if let Some(n) = timestamp(&digits) {
            out.push(format!("{said}: {}, {}", date(n, true), ago(n, now)));
        }
    }
    Some(out)
}

fn percent(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let hex = |i: usize| b.get(i).and_then(|&c| (c as char).to_digit(16));
    let (mut out, mut i, mut any) = (Vec::new(), 0, false);
    while i < b.len() {
        match (b[i], hex(i + 1), hex(i + 2)) {
            (b'%', Some(h), Some(l)) => {
                out.push((h * 16 + l) as u8);
                any = true;
                i += 3;
            }
            (c, _, _) => {
                out.push(c);
                i += 1;
            }
        }
    }
    any.then(|| text(out)).flatten()
}

fn one(s: &str, now: i64) -> Option<Vec<String>> {
    if let Some(n) = timestamp(s) {
        return Some(when(n, now));
    }
    if let Some(found) = jwt(s, now) {
        return Some(found);
    }
    if let Some(plain) = percent(s) {
        return Some(plain.lines().map(String::from).collect());
    }
    // (a plain word is base64 of nothing readable, or too short to say)
    if s.len() >= 8 && (s.len().is_multiple_of(4) || s.ends_with('=')) {
        let plain = text(base64(s)?)?;
        return Some(match crate::json::parse(&plain) {
            Some(_) => laid_out(&plain),
            None => plain.lines().map(String::from).collect(),
        });
    }
    None
}

/// What `word` says, if it is written in one of these ways. `now`: seconds since 1970.
pub fn decode(word: &str, now: u64) -> Option<Vec<String>> {
    let word = word.trim_matches(|c: char| "\"'`()[]{}<>,;:".contains(c));
    let now = now as i64;
    // `token=...`, `"exp":...`
    let value = || {
        let (_, v) = word.split_once(['=', ':'])?;
        let v = v.trim_matches(|c: char| "\"'".contains(c));
        (!v.trim_matches('=').is_empty()).then(|| one(v, now)).flatten()
    };
    one(word, now).or_else(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_written_another_way() {
        let now = 1_700_000_100;
        let t = decode("1700000000,", now).unwrap();
        assert_eq!((t[1].as_str(), t[2].as_str()), ("2023-11-14 22:13:20  (UTC)", "100 seconds ago"));
        assert_eq!(decode("ts=1700000000000", now).unwrap()[1], t[1]);
        assert_eq!(decode("aG9sYSBtdW5kbw==", now).unwrap(), ["hola mundo"]);
        assert_eq!(decode("data=aG9sYSBtdW5kbw==", now).unwrap(), ["hola mundo"]);
        assert_eq!(decode("a%20b%C3%B1", now).unwrap(), ["a bñ"]);
        // {"alg":"none"} . {"sub":"ana","exp":1700000000}
        let token = "eyJhbGciOiJub25lIn0.eyJzdWIiOiJhbmEiLCJleHAiOjE3MDAwMDAwMDB9.x";
        let said = decode(token, now).unwrap();
        assert!(said.contains(&"  \"sub\": \"ana\",".to_string()) && said.last().unwrap().starts_with("expires: "), "{said:?}");
        for plain in ["password", "hello", "src/main.rs", "12345", "9999999999999", "100%"] {
            assert_eq!(decode(plain, now), None, "{plain}");
        }
    }
}

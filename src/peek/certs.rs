//! Certificates and keys: whose they are and until when. Of what is private only its kind is ever said.

use super::*;

pub fn is(name: &str, head: &[u8]) -> bool {
    let has = |what: &[u8]| head.windows(what.len()).any(|w| w == what);
    let ext = extension(name);
    // (a key is a key whatever its file is called)
    (is_text(&head[..head.len().min(8192)]) && has(b"-----BEGIN ") && (has(b" PRIVATE KEY-----") || matches!(ext.as_str(), "pem" | "crt" | "cer" | "cert" | "key" | "pub" | "csr" | "asc" | "gpg" | "chain" | "ca-bundle" | "bundle") || head.trim_ascii_start().starts_with(b"-----BEGIN ")))
        || (matches!(ext.as_str(), "crt" | "cer" | "der") && head.first() == Some(&0x30))
        || (ext == "pub" && (head.starts_with(b"ssh-") || head.starts_with(b"ecdsa-") || head.starts_with(b"sk-")))
}

/// A piece of DER: what it is, what is in it, and what comes after.
fn piece(b: &[u8]) -> Option<(u8, &[u8], &[u8])> {
    let (tag, first) = (*b.first()?, *b.get(1)?);
    let (len, from) = if first < 0x80 {
        (usize::from(first), 2)
    } else {
        let n = usize::from(first & 0x7f);
        if n == 0 || n > 4 {
            return None;
        }
        (be(b.get(2..2 + n)?) as usize, 2 + n)
    };
    let end = from.checked_add(len)?;
    Some((tag, b.get(from..end)?, &b[end..]))
}

fn pieces(mut b: &[u8]) -> Vec<(u8, &[u8])> {
    let mut out = Vec::new();
    while let Some((t, inside, rest)) = piece(b) {
        out.push((t, inside));
        b = rest;
        if out.len() > 500 {
            break;
        }
    }
    out
}

/// The name in a list of names: the common one, or that of the organization.
fn name(b: &[u8]) -> String {
    let (mut common, mut org) = (None, None);
    for (_, set) in pieces(b) {
        for (_, pair) in pieces(set) {
            let p = pieces(pair);
            if let [(6, id), (_, value), ..] = p[..] {
                match id {
                    [0x55, 4, 3] => common = Some(decoded(value)),
                    [0x55, 4, 10] => org = Some(decoded(value)),
                    _ => {}
                }
            }
        }
    }
    match (common, org) {
        (Some(c), Some(o)) if c != o => format!("{c} ({o})"),
        (Some(n), _) | (None, Some(n)) => n,
        _ => "(no name)".into(),
    }
}

/// The seconds since 1970 of `YYMMDDhhmmssZ` or `YYYYMMDDhhmmssZ`.
fn moment(tag: u8, b: &[u8]) -> Option<i64> {
    let s = std::str::from_utf8(b).ok()?;
    if !s.is_ascii() {
        return None;
    }
    let (year, rest) = if tag == 0x17 {
        let y: i64 = s.get(..2)?.parse().ok()?;
        (if y < 50 { 2000 + y } else { 1900 + y }, s.get(2..)?)
    } else {
        (s.get(..4)?.parse().ok()?, s.get(4..)?)
    };
    let two = |i: usize| rest.get(i..i + 2)?.parse::<i64>().ok();
    let (m, d) = (two(0)?, two(2)?);
    if !(1..=12).contains(&m) {
        return None;
    }
    // days from the first of March of the year 0, as the calendar repeats every 400 years
    let y = if m <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let of = y.rem_euclid(400);
    let day = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    let days = era * 146_097 + of * 365 + of / 4 - of / 100 + day - 719_468;
    Some(days * 86_400 + two(4)? * 3600 + two(6)? * 60 + two(8).unwrap_or(0))
}

struct Cert {
    of: String,
    by: String,
    from: i64,
    until: i64,
    key: String,
    names: Vec<String>,
}

fn read(der: &[u8]) -> Option<Cert> {
    let (0x30, whole, _) = piece(der)? else { return None };
    let (0x30, tbs, _) = piece(whole)? else { return None };
    let mut p = pieces(tbs);
    if p.first()?.0 == 0xa0 {
        p.remove(0); // its version
    }
    let [_, _, by, dates, of, key, rest @ ..] = &p[..] else { return None };
    let d = pieces(dates.1);
    let [from, until] = d[..] else { return None };
    let mut names = Vec::new();
    if let Some(all) = rest.iter().find(|r| r.0 == 0xa3).and_then(|r| piece(r.1)) {
        for (_, e) in pieces(all.1) {
            let e = pieces(e);
            if e.first().is_some_and(|i| i.1 == [0x55, 0x1d, 0x11]) {
                if let Some((_, list, _)) = e.last().and_then(|v| piece(v.1)) {
                    names = pieces(list)
                        .into_iter()
                        .filter_map(|(t, v)| match (t, v) {
                            (0x82 | 0x81, v) => Some(decoded(v)),
                            (0x87, [a, b, c, d]) => Some(format!("{a}.{b}.{c}.{d}")),
                            _ => None,
                        })
                        .collect();
                }
            }
        }
    }
    Some(Cert { of: name(of.1), by: name(by.1), from: moment(from.0, from.1)?, until: moment(until.0, until.1)?, key: key_kind(key.1), names })
}

/// The kind of a public key, and its size.
fn key_kind(b: &[u8]) -> String {
    let p = pieces(b);
    let ids: Vec<&[u8]> = p.first().map(|a| pieces(a.1).into_iter().map(|x| x.1).collect()).unwrap_or_default();
    match ids.first() {
        Some([0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 1, 1, _]) => {
            // (the first number of what is in its bits)
            let bits = p.get(1).and_then(|k| piece(k.1.get(1..)?)).and_then(|k| piece(k.1)).map_or(0, |n| n.1.iter().skip_while(|x| **x == 0).count() * 8);
            format!("RSA {bits}")
        }
        Some([0x2a, 0x86, 0x48, 0xce, 0x3d, 2, 1]) => match ids.get(1) {
            Some([0x2a, 0x86, 0x48, 0xce, 0x3d, 3, 1, 7]) => "EC P-256".into(),
            Some([0x2b, 0x81, 4, 0, 0x22]) => "EC P-384".into(),
            Some([0x2b, 0x81, 4, 0, 0x23]) => "EC P-521".into(),
            _ => "EC".into(),
        },
        Some([0x2b, 0x65, 0x70]) => "Ed25519".into(),
        Some([0x2b, 0x65, 0x71]) => "Ed448".into(),
        _ => "another kind of key".into(),
    }
}

fn told(c: &Cert, now: i64) -> Vec<Line<'static>> {
    let days = (c.until - now).div_euclid(86_400);
    let (style, how) = match days {
        _ if now < c.from => (careful(), format!("not valid until {}", crate::decode::day(c.from))),
        d if c.until < now => (bad(), format!("it expired {}", if d >= -1 { "a day ago or less".to_string() } else { format!("{} days ago", count((-d) as usize)) })),
        0 => (bad(), "less than a day left".into()),
        d if d < 30 => (careful(), format!("{} left", many(d as usize, "day"))),
        d => (good(), format!("{} left", many(d as usize, "day"))),
    };
    let mut lines = vec![
        Line::from(Span::styled(clean(&c.of), accent().add_modifier(Modifier::BOLD))),
        Line::from(vec![Span::styled(format!("{:<9} ", "until"), faint()), Span::raw(crate::decode::day(c.until)), Span::styled(format!("  {how}"), style)]),
        fact("since", crate::decode::day(c.from)),
        fact("given by", if c.by == c.of { "itself".into() } else { c.by.clone() }),
        fact("key", c.key.clone()),
    ];
    let others: Vec<String> = c.names.iter().filter(|n| **n != c.of && !c.of.starts_with(&format!("{n} ("))).cloned().collect();
    if !others.is_empty() {
        lines.push(fact("also for", others.join(", ")));
    }
    lines
}

pub fn about(ask: &Ask, head: &[u8], whole: u64) -> Found {
    let size = crate::impact::bytes(whole);
    let now = crate::recall::now() as i64;
    if head.first() == Some(&0x30) {
        return match read(head) {
            Some(c) => Found::lines(told(&c, now), format!("certificate · {size}")),
            None => Found::lines(vec![Line::from("DER, and not a certificate")], size),
        };
    }
    let text = decoded(head);
    if text.starts_with("ssh-") || text.starts_with("ecdsa-") || text.starts_with("sk-") {
        let mut w = text.split_whitespace();
        let kind = w.next().unwrap_or("").to_string();
        let _ = w.next();
        return Found::lines(vec![fact("kind", kind), fact("of", w.collect::<Vec<_>>().join(" "))], format!("public key of ssh · {size}"));
    }
    let mut lines: Vec<Line<'static>> = Vec::new();
    let (mut certs, mut private) = (0, false);
    let mut rest = text.as_str();
    while let Some(i) = rest.find("-----BEGIN ") {
        rest = &rest[i + 11..];
        let Some((label, after)) = rest.split_once("-----") else { break };
        let end = after.find("-----END ").unwrap_or(after.len());
        let body = &after[..end];
        rest = &after[end..];
        if !lines.is_empty() {
            lines.push(Line::default());
        }
        match label {
            "CERTIFICATE" | "TRUSTED CERTIFICATE" => {
                certs += 1;
                let joined: String = body.split_whitespace().collect();
                match crate::decode::base64(&joined).as_deref().and_then(read) {
                    Some(c) => lines.extend(told(&c, now)),
                    None => lines.push(Line::from(Span::styled("a certificate that cannot be read", careful()))),
                }
            }
            l if l.contains("PRIVATE KEY") => {
                private = true;
                let locked = l.contains("ENCRYPTED") || body.contains("ENCRYPTED") || (l.starts_with("OPENSSH") && crate::decode::base64(&body.split_whitespace().collect::<String>()).is_some_and(|b| b.get(15..19).is_some() && !b[15..].starts_with(b"\0\0\0\x04none")));
                let kind = l.trim_end_matches("PRIVATE KEY").replace("ENCRYPTED", "");
                lines.push(Line::from(Span::styled(format!("private key{}", if kind.trim().is_empty() { String::new() } else { format!(" ({})", clean(kind.trim())) }), careful().add_modifier(Modifier::BOLD))));
                lines.push(if locked { Line::from(Span::styled("it has a password", good())) } else { Line::from(Span::styled("without a password: whoever reads it can use it", faint())) });
            }
            l => lines.push(Line::from(clean(&l.to_lowercase()))),
        }
        if lines.len() > if ask.full { MOST_LINES } else { ask.rows } {
            break;
        }
    }
    // others of the machine can read it
    if private {
        use std::os::unix::fs::PermissionsExt;
        if std::fs::metadata(ask.path).is_ok_and(|m| m.permissions().mode() & 0o044 != 0) {
            lines.push(Line::from(Span::styled("⚠ other users can read this file (chmod 600)", bad())));
        }
    }
    let what = match (certs, private) {
        (0, true) => "private key".to_string(),
        (0, false) => "PEM".into(),
        (1, false) => "certificate".into(),
        (n, p) => format!("{}{}", many(n, "certificate"), if p { " and a key" } else { "" }),
    };
    Found::lines(lines, format!("{what} · {size}"))
}

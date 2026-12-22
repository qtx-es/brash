//! Programs, libraries, and files that are not text: what they are for, or their first bytes.

use super::*;

pub fn about(ask: &Ask, file: &std::fs::File, head: &[u8], whole: u64) -> Found {
    let size = crate::impact::bytes(whole);
    let known = match head {
        [0x7f, b'E', b'L', b'F', ..] => elf(file, head),
        [b'M', b'Z', ..] => pe(head),
        [0xcf | 0xce, 0xfa, 0xed, 0xfe, ..] | [0xca, 0xfe, 0xba, 0xbe, ..] => mach(head),
        _ => None,
    };
    match known {
        Some((name, lines)) => Found::lines(lines, format!("{name} · {size}")),
        None => {
            let name = magic(head);
            Found::lines(dump(ask, head), if name.is_empty() { size } else { format!("{name} · {size}") })
        }
    }
}

fn magic(head: &[u8]) -> &'static str {
    const KNOWN: [(&[u8], &str); 14] = [
        (b"SQLite format 3\0", "SQLite database"),
        (b"\0asm", "WebAssembly"),
        (b"\xca\xfe\xba\xbe", "Java class"),
        (b"MThd", "MIDI"),
        (b"\x89HDF", "HDF5"),
        (b"PAR1", "Parquet"),
        (b"\xd0\xcf\x11\xe0", "old Office document"),
        (b"!<arch>\n", "library (ar)"),
        (b"\x00\x00\x01\x00", "icon"),
        (b"8BPS", "Photoshop"),
        (b"II*\0", "TIFF"),
        (b"MM\0*", "TIFF"),
        (b"GGUF", "GGUF model"),
        (b"\x93NUMPY", "NumPy array"),
    ];
    if head.get(4..8) == Some(b"ftyp") {
        return "picture (HEIF, AVIF)";
    }
    KNOWN.iter().find(|k| head.starts_with(k.0)).map_or("", |k| k.1)
}

/// The bytes, as numbers and as letters.
fn dump(ask: &Ask, head: &[u8]) -> Vec<Line<'static>> {
    let per = if ask.cols >= 74 { 16 } else { 8 };
    head.chunks(per)
        .take(if ask.full { MOST_LINES } else { ask.rows })
        .enumerate()
        .map(|(i, row)| {
            let mut spans = vec![Span::styled(format!("{:06x}  ", i * per), faint())];
            let mut letters = Vec::new();
            for k in 0..per {
                let gap = if k % 8 == 7 { "  " } else { " " };
                match row.get(k) {
                    Some(b) => {
                        let style = if *b == 0 { faint() } else if b.is_ascii_graphic() || *b == b' ' { good() } else { Style::default() };
                        spans.push(Span::styled(format!("{b:02x}{gap}"), style));
                        letters.push(Span::styled(if b.is_ascii_graphic() || *b == b' ' { (*b as char).to_string() } else { "·".into() }, style));
                    }
                    None => spans.push(Span::raw(format!("  {gap}"))),
                }
            }
            spans.extend(letters);
            Line::from(spans)
        })
        .collect()
}

/// A program or a library of Linux and the like.
fn elf(file: &std::fs::File, h: &[u8]) -> Option<(String, Vec<Line<'static>>)> {
    // (its first part is of 64 bytes at most: a shorter file is not one)
    let h = h.get(..64)?;
    let wide = h[4] == 2;
    let big = h.get(5)? == &2;
    let n = |b: &[u8]| if big { be(b) } else { le(b) };
    let word = |b: &[u8], i: usize| if wide { b.get(i * 8..i * 8 + 8).map(n) } else { b.get(i * 4..i * 4 + 4).map(n) };
    let two = |i: usize| h.get(i..i + 2).map(n);
    let machine = match two(18)? {
        3 => "x86, 32 bits".to_string(),
        62 => "x86-64".into(),
        40 => "ARM, 32 bits".into(),
        183 => "ARM64".into(),
        243 => "RISC-V".into(),
        20 => "PowerPC".into(),
        21 => "PowerPC 64".into(),
        22 => "s390x".into(),
        8 => "MIPS".into(),
        258 => "LoongArch".into(),
        247 => "eBPF".into(),
        m => format!("machine {m}"),
    };
    // where the lists of its parts are
    let (segments, sections, base) = if wide { (word(&h[32..], 0)?, word(&h[40..], 0)?, 54) } else { (word(&h[28..], 0)?, word(&h[32..], 0)?, 42) };
    let (seg_size, seg_n, sec_size, sec_n, names) = (two(base)?, two(base + 2)?, two(base + 4)?, two(base + 6)?, two(base + 8)?);
    if (seg_n > 0 && seg_size < 32) || (sec_n > 0 && sec_size < 40) {
        return None;
    }
    let table = at(file, segments, (seg_size * seg_n).min(1 << 20) as usize);
    let mut loads = Vec::new();
    let (mut loader, mut dynamic) = (None, None);
    for p in table.chunks_exact(seg_size.max(1) as usize) {
        let kind = n(&p[..4]);
        let (off, addr, len) = if wide { (n(&p[8..16]), n(&p[16..24]), n(&p[32..40])) } else { (n(&p[4..8]), n(&p[8..12]), n(&p[16..20])) };
        match kind {
            1 => loads.push((addr, off, len)),
            2 => dynamic = Some((off, len)),
            3 => loader = Some(decoded(at(file, off, len.min(300) as usize).split(|b| *b == 0).next().unwrap_or(&[]))),
            _ => {}
        }
    }
    let place = |addr: u64| loads.iter().find(|l| addr >= l.0 && addr - l.0 < l.2).map(|l| addr - l.0 + l.1);
    let mut needs = Vec::new();
    let mut own = None;
    if let Some((off, len)) = dynamic {
        let d = at(file, off, len.min(1 << 16) as usize);
        let step = if wide { 16 } else { 8 };
        let tags: Vec<(u64, u64)> = d.chunks_exact(step).map_while(|c| Some((word(c, 0)?, word(c, 1)?))).take_while(|t| t.0 != 0).collect();
        if let Some(texts) = tags.iter().find(|t| t.0 == 5).and_then(|t| place(t.1)) {
            let name = |i: u64| decoded(at(file, texts.saturating_add(i), 200).split(|b| *b == 0).next().unwrap_or(&[]));
            needs = tags.iter().filter(|t| t.0 == 1).take(200).map(|t| name(t.1)).collect();
            own = tags.iter().find(|t| t.0 == 14).map(|t| name(t.1));
        }
    }
    // its parts, by name: whether it says where it failed, and who built it
    let list = at(file, sections, (sec_size * sec_n).min(1 << 20) as usize);
    let part = |s: &[u8]| if wide { (n(&s[..4]), n(&s[24..32]), n(&s[32..40])) } else { (n(&s[..4]), n(&s[16..20]), n(&s[20..24])) };
    let parts: Vec<(u64, u64, u64)> = list.chunks_exact(sec_size.max(1) as usize).map(part).collect();
    let texts = parts.get(names as usize).map(|p| at(file, p.1, p.2.min(1 << 20) as usize)).unwrap_or_default();
    let find = |want: &str| parts.iter().find(|p| texts.get(p.0 as usize..).is_some_and(|t| t.split(|b| *b == 0).next() == Some(want.as_bytes())));
    let what = match two(16)? {
        1 => "object",
        4 => "core dump",
        3 if loader.is_none() && own.is_some() => "library",
        3 if loader.is_none() && !needs.is_empty() => "library",
        _ => "program",
    };
    let mut lines = vec![fact("for", machine.clone())];
    if matches!(what, "program" | "library") {
        lines.push(match (&loader, needs.is_empty()) {
            (None, true) if what == "program" => Line::from(vec![Span::styled(format!("{:<9} ", "linked"), faint()), Span::styled("static", good()), Span::styled(": it needs nothing else", faint())]),
            _ => fact("linked", format!("dynamic{}", loader.as_ref().map_or(String::new(), |l| format!(", with {l}")))),
        });
    }
    if let Some(name) = own {
        lines.push(fact("name", name));
    }
    if !needs.is_empty() {
        lines.push(fact("needs", needs.join(", ")));
    }
    if let Some(c) = find(".comment") {
        let b = at(file, c.1, c.2.min(4096) as usize);
        let mut by: Vec<String> = b.split(|x| *x == 0).filter(|t| !t.is_empty()).map(decoded).collect();
        by.dedup();
        if !by.is_empty() {
            lines.push(fact("built by", by.iter().take(3).cloned().collect::<Vec<_>>().join(" · ")));
        }
    }
    if what != "core dump" {
        let debug = if find(".debug_info").is_some() { "with debug information" } else if find(".symtab").is_some() { "with its names" } else { "stripped" };
        lines.push(fact("symbols", debug));
    }
    Some((format!("ELF {what} · {machine}"), lines))
}

/// A program of Windows.
fn pe(h: &[u8]) -> Option<(String, Vec<Line<'static>>)> {
    let i = le(h.get(0x3c..0x40)?) as usize;
    let p = h.get(i..i.checked_add(120)?)?;
    if !p.starts_with(b"PE\0\0") {
        return None;
    }
    let machine = match le(&p[4..6]) {
        0x8664 => "x86-64",
        0x14c => "x86, 32 bits",
        0xaa64 => "ARM64",
        _ => "another machine",
    };
    let library = le(&p[22..24]) & 0x2000 != 0;
    let window = le(&p[92..94]) == 2;
    let what = if library { "library" } else { "program" };
    let built = le(&p[8..12]);
    let mut lines = vec![fact("for", format!("Windows, {machine}"))];
    if !library {
        lines.push(fact("opens", if window { "a window" } else { "in the terminal" }));
    }
    // (many write something else there, so that two builds are the same)
    if (946_684_800..crate::recall::now()).contains(&built) {
        lines.push(fact("built", crate::decode::day(built as i64)));
    }
    Some((format!("Windows {what} · {machine}"), lines))
}

/// A program of macOS, for one machine or for several.
fn mach(h: &[u8]) -> Option<(String, Vec<Line<'static>>)> {
    let cpu = |n: u64| match n {
        0x0100_0007 => "x86-64",
        0x0100_000c => "ARM64",
        7 => "x86, 32 bits",
        12 => "ARM, 32 bits",
        _ => "another machine",
    };
    let (all, kind) = if h.starts_with(&[0xca, 0xfe, 0xba, 0xbe]) {
        let n = be(h.get(4..8)?);
        // (a class of Java begins the same)
        if n == 0 || n > 20 {
            return None;
        }
        let all: Vec<&str> = (0..n as usize).filter_map(|i| Some(cpu(be(h.get(8 + i * 20..12 + i * 20)?)))).collect();
        (all, 2)
    } else {
        (vec![cpu(le(h.get(4..8)?))], le(h.get(12..16)?))
    };
    let what = match kind {
        6 => "library",
        1 => "object",
        8 => "bundle",
        _ => "program",
    };
    Some((format!("macOS {what}"), vec![fact("for", format!("macOS, {}", all.join(" and ")))]))
}

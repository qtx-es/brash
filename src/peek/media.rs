//! What is drawn: a page of a PDF, a SVG, a moment of a video, the cover of a song, how a font looks.

use super::*;
use std::ffi::OsStr;

const PATIENCE: Duration = Duration::from_secs(8);

fn picture(png: &[u8]) -> Option<DynamicImage> {
    let mut r = image::ImageReader::new(std::io::Cursor::new(png)).with_guessed_format().ok()?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(256 << 20);
    r.limits(limits);
    r.decode().ok()
}

/// A program that is not there: what would be seen with it.
fn missing(program: &str, what: &str) -> Line<'static> {
    Line::from(Span::styled(format!("with {program} installed, {what} is shown here"), faint()))
}

// ── PDF ─────────────────────────────────────────────────────────────────────

pub fn pdf(ask: &Ask, whole: u64) -> Result<Found, String> {
    let size = crate::impact::bytes(whole);
    let path = ask.path.as_os_str();
    let info = asked("pdfinfo", &[path], PATIENCE, ask.stop);
    if let Some((false, _, e)) = &info {
        if e.contains("password") {
            return Ok(Found::lines(vec![Line::from(Span::styled("it is locked with a password", careful()))], format!("PDF · {size}")));
        }
    }
    let info = info.map(|i| decoded(&i.1)).unwrap_or_default();
    let of = |k: &str| info.lines().find_map(|l| l.strip_prefix(k)).map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    let about = [Some("PDF".to_string()), of("Pages:").and_then(|n| n.parse().ok()).map(|n| many(n, "page")), Some(size)].into_iter().flatten().collect::<Vec<_>>().join(" · ");
    let title = of("Title:").map(|t| Line::from(Span::styled(clean(&t), accent().add_modifier(Modifier::BOLD))));
    // (in blocks of color its letters could not be read)
    if ask.sharp && ask.pictures {
        let most = ask.pixels.1.clamp(100, 4000).to_string();
        let args: [&OsStr; 9] = ["-png".as_ref(), "-singlefile".as_ref(), "-f".as_ref(), "1".as_ref(), "-l".as_ref(), "1".as_ref(), "-scale-to".as_ref(), most.as_ref(), path];
        if let Some(img) = asked("pdftoppm", &args, PATIENCE, ask.stop).filter(|a| a.0).and_then(|a| picture(&a.1)) {
            return Ok(Found { image: Some(img), lines: title.into_iter().collect(), about });
        }
    }
    let pages = if ask.full { "50" } else { "1" };
    let text = asked("pdftotext", &["-l".as_ref(), pages.as_ref(), "-layout".as_ref(), "-enc".as_ref(), "UTF-8".as_ref(), path, "-".as_ref()], PATIENCE, ask.stop).filter(|a| a.0);
    let mut lines: Vec<Line<'static>> = title.into_iter().collect();
    match text {
        None => lines.push(missing("poppler (pdftotext)", "its first page")),
        Some((_, out, _)) => {
            let all = decoded(&out);
            let words: Vec<&str> = all.lines().map(|l| l.trim_end_matches(['\x0c', ' ']).trim_start_matches('\x0c')).collect();
            // what all of it is moved to the right is the margin
            let margin = words.iter().filter(|l| !l.trim().is_empty()).map(|l| l.len() - l.trim_start().len()).min().unwrap_or(0);
            let mut blank = true;
            for l in words {
                let empty = l.trim().is_empty();
                if !(empty && blank) {
                    lines.push(Line::from(clean(l.get(margin..).unwrap_or(""))));
                }
                blank = empty;
                if lines.len() > MOST_LINES {
                    break;
                }
            }
            if lines.iter().all(|l| l.width() == 0) {
                lines = vec![Line::from(Span::styled("its first page has no text: it is a picture", faint()))];
                // (what it looks like is better than nothing)
                if ask.pictures {
                    let most = ask.pixels.1.clamp(100, 4000).to_string();
                    let args: [&OsStr; 9] = ["-png".as_ref(), "-singlefile".as_ref(), "-f".as_ref(), "1".as_ref(), "-l".as_ref(), "1".as_ref(), "-scale-to".as_ref(), most.as_ref(), path];
                    if let Some(img) = asked("pdftoppm", &args, PATIENCE, ask.stop).filter(|a| a.0).and_then(|a| picture(&a.1)) {
                        return Ok(Found { image: Some(img), lines: Vec::new(), about });
                    }
                }
            }
        }
    }
    Ok(Found::lines(lines, about))
}

// ── SVG ─────────────────────────────────────────────────────────────────────

pub fn svg(ask: &Ask, file: &std::fs::File, head: &[u8], whole: u64) -> Found {
    if ask.pictures {
        let (w, h) = (ask.pixels.0.clamp(64, 4000).to_string(), ask.pixels.1.clamp(64, 4000).to_string());
        let args: [&OsStr; 8] = ["--keep-aspect-ratio".as_ref(), "-w".as_ref(), w.as_ref(), "-h".as_ref(), h.as_ref(), "-f".as_ref(), "png".as_ref(), ask.path.as_os_str()];
        let drawn = asked("rsvg-convert", &args, PATIENCE, ask.stop).filter(|a| a.0).and_then(|a| picture(&a.1));
        let drawn = drawn.or_else(|| asked("resvg", &["-w".as_ref(), w.as_ref(), ask.path.as_os_str(), "-c".as_ref()], PATIENCE, ask.stop).filter(|a| a.0).and_then(|a| picture(&a.1)));
        if let Some(img) = drawn {
            return Found { image: Some(img), lines: Vec::new(), about: format!("SVG · {}", crate::impact::bytes(whole)) };
        }
    }
    if !is_text(&head[..head.len().min(8192)]) {
        return Found::lines(vec![missing("rsvg-convert", "the drawing")], format!("SVG · {}", crate::impact::bytes(whole)));
    }
    let mut f = text::plain(ask, file, head, whole);
    f.about = f.about.replacen("HTML", "SVG", 1);
    f
}

// ── video ───────────────────────────────────────────────────────────────────

pub fn video(ask: &Ask, file: &std::fs::File, whole: u64) -> Result<Found, String> {
    let size = crate::impact::bytes(whole);
    // (`file:` so that a strange name is no address, and nothing is asked to the network)
    let mut input = std::ffi::OsString::from("file:");
    input.push(ask.path);
    let scale = format!("scale='min({},iw)':-2", ask.pixels.0.clamp(64, 4000));
    let frame = |from: &str| {
        let args: [&OsStr; 20] = [
            "-nostdin".as_ref(), "-hide_banner".as_ref(), "-protocol_whitelist".as_ref(), "file".as_ref(), "-ss".as_ref(), from.as_ref(), "-i".as_ref(), &input, "-map".as_ref(), "0:v:0".as_ref(), "-frames:v".as_ref(), "1".as_ref(), "-vf".as_ref(), scale.as_ref(), "-f".as_ref(),
            "image2pipe".as_ref(), "-c:v".as_ref(), "png".as_ref(), "-an".as_ref(), "-".as_ref(),
        ];
        asked("ffmpeg", &args, PATIENCE, ask.stop)
    };
    // (the first moment is black as a rule; a short one has nothing further on)
    let first = frame("5");
    let Some((_, out, said)) = first else {
        let mut lines = Vec::new();
        if let Some(s) = mp4_seconds(file, whole) {
            lines.push(fact("lasts", clock(s)));
        }
        if crate::completion::on_path("ffmpeg") {
            return Err(format!("ffmpeg does not end with it · {size}"));
        }
        lines.push(missing("ffmpeg", "a moment of it"));
        return Ok(Found::lines(lines, format!("video · {size}")));
    };
    let img = picture(&out).or_else(|| picture(&frame("0")?.1));
    let (about, _) = streams(&said);
    if img.is_none() && about.is_empty() {
        return Err(format!("not a video that can be read · {size}"));
    }
    let about = about.into_iter().chain([size]).collect::<Vec<_>>().join(" · ");
    let image = img.filter(|_| ask.pictures);
    let lines = if image.is_some() { Vec::new() } else { vec![Line::from(clean(&about))] };
    Ok(Found { image, lines, about })
}

/// What ffmpeg says of a video: its size, how long it lasts and how it is written; and of its sound.
fn streams(said: &str) -> (Vec<String>, Option<String>) {
    let mut about = Vec::new();
    let after = |l: &str, w: &str| l.split_once(w).map(|x| x.1.trim().to_string());
    let video = said.lines().find(|l| l.contains("Stream #") && l.contains("Video:")).and_then(|l| after(l, "Video:"));
    if let Some(v) = &video {
        let size = v.split([' ', ',']).find(|w| w.split_once('x').is_some_and(|(a, b)| a.len() > 1 && b.len() > 1 && a.chars().chain(b.chars()).all(|c| c.is_ascii_digit())));
        about.extend(size.map(|s| s.replace('x', "×")));
    }
    let lasts = said.lines().find_map(|l| l.trim().strip_prefix("Duration: ")).and_then(|l| {
        let mut p = l.split(',').next()?.split(':');
        Some(p.next()?.parse::<f64>().ok()? * 3600.0 + p.next()?.parse::<f64>().ok()? * 60.0 + p.next()?.parse::<f64>().ok()?)
    });
    about.extend(lasts.map(clock));
    let codec = |v: &str| v.split([' ', ',']).next().unwrap_or("").to_string();
    about.extend(video.as_deref().map(codec));
    (about, said.lines().find(|l| l.contains("Stream #") && l.contains("Audio:")).and_then(|l| after(l, "Audio:")).map(|a| codec(&a)))
}

// ── the boxes of .mp4 and .m4a ──────────────────────────────────────────────

/// The boxes in a piece of memory: (name, what is in it).
fn boxes(mut b: &[u8]) -> Vec<(&[u8], &[u8])> {
    let mut out = Vec::new();
    while b.len() >= 8 && out.len() < 1000 {
        let n = be(&b[..4]) as usize;
        let n = if n == 0 { b.len() } else { n };
        if n < 8 || n > b.len() {
            break;
        }
        out.push((&b[4..8], &b[8..n]));
        b = &b[n..];
    }
    out
}

fn inside<'a>(b: &'a [u8], name: &[u8]) -> Option<&'a [u8]> {
    boxes(b).into_iter().find(|x| x.0 == name).map(|x| x.1)
}

/// What the file says of itself (`moov`), wherever it is.
fn moov(file: &std::fs::File, whole: u64) -> Option<Vec<u8>> {
    let mut from = 0;
    for _ in 0..100 {
        let h = at(file, from, 16);
        if h.len() < 16 || from >= whole {
            return None;
        }
        let (n, skip) = match be(&h[..4]) {
            1 => (be(&h[8..16]), 16),
            0 => (whole - from, 8),
            n => (n, 8),
        };
        if n < skip {
            return None;
        }
        if &h[4..8] == b"moov" {
            return Some(at(file, from + skip, (n - skip).min(32 << 20) as usize));
        }
        from = from.checked_add(n)?;
    }
    None
}

fn seconds_of(moov: &[u8]) -> Option<f64> {
    let h = inside(moov, b"mvhd")?;
    let (scale, len) = if h.first()? == &1 { (be(h.get(20..24)?), be(h.get(24..32)?)) } else { (be(h.get(12..16)?), be(h.get(16..20)?)) };
    (scale > 0 && len > 0).then_some(len as f64 / scale as f64)
}

fn mp4_seconds(file: &std::fs::File, whole: u64) -> Option<f64> {
    seconds_of(&moov(file, whole)?)
}

// ── sound ───────────────────────────────────────────────────────────────────

#[derive(Default)]
struct Song {
    kind: &'static str,
    title: Option<String>,
    artist: Option<String>,
    album: Option<String>,
    year: Option<String>,
    cover: Option<Vec<u8>>,
    seconds: Option<f64>,
}

impl Song {
    fn tag(&mut self, name: &str, value: String) {
        let value = value.trim_matches(['\0', ' ']).replace('\0', " / ");
        if value.is_empty() {
            return;
        }
        let at = match name.to_ascii_uppercase().as_str() {
            "TITLE" | "TIT2" | "TT2" | "\u{a9}NAM" => &mut self.title,
            "ARTIST" | "TPE1" | "TP1" | "\u{a9}ART" => &mut self.artist,
            "ALBUM" | "TALB" | "TAL" | "\u{a9}ALB" => &mut self.album,
            "DATE" | "TDRC" | "TYER" | "TYE" | "\u{a9}DAY" => &mut self.year,
            _ => return,
        };
        at.get_or_insert(value);
    }
}

/// The tags at the beginning of a .mp3. Returns where the sound begins.
fn id3(file: &std::fs::File, h: &[u8], song: &mut Song) -> u64 {
    if !h.starts_with(b"ID3") || h.len() < 10 {
        return 0;
    }
    let safe = |b: &[u8]| b.iter().fold(0u64, |n, x| n << 7 | u64::from(x & 0x7f));
    let (version, size) = (h[3], safe(&h[6..10]));
    let b = at(file, 10, size.min(20 << 20) as usize);
    let (id, head) = if version == 2 { (3, 6) } else { (4, 10) };
    let mut i = 0;
    while let Some(f) = b.get(i..i + head).filter(|f| f[0] != 0) {
        let n = match version {
            2 => be(&f[3..6]),
            4 => safe(&f[4..8]),
            _ => be(&f[4..8]),
        } as usize;
        let Some(v) = b.get(i + head..(i + head).saturating_add(n)).filter(|v| !v.is_empty()) else { break };
        let name = String::from_utf8_lossy(&f[..id]).into_owned();
        let text = |v: &[u8]| match v[0] {
            1 => decoded(&v[1..]),
            2 => decoded(&[&[0xfe, 0xff], &v[1..]].concat()),
            3 => String::from_utf8_lossy(&v[1..]).into_owned(),
            _ => v[1..].iter().map(|c| *c as char).collect(),
        };
        if name.starts_with('T') {
            song.tag(&name, text(v));
        } else if matches!(name.as_str(), "APIC" | "PIC") && song.cover.is_none() {
            // (its picture begins where a picture begins: how what goes before is written changes)
            let from = v.windows(4).take(600).position(|w| w.starts_with(&[0xff, 0xd8, 0xff]) || w == b"\x89PNG");
            song.cover = from.map(|k| v[k..].to_vec());
        }
        i += head + n;
    }
    10 + size
}

fn mp3(file: &std::fs::File, h: &[u8], whole: u64, song: &mut Song) {
    let from = id3(file, h, song);
    let b = at(file, from, 64 << 10);
    let good = |b: &[u8]| b[0] == 0xff && b[1] & 0xe0 == 0xe0 && b[1] & 0x18 != 8 && b[1] & 6 == 2 && b[2] >> 4 != 0 && b[2] >> 4 != 15 && b[2] >> 2 & 3 != 3;
    let Some(i) = b.windows(4).position(good) else { return };
    let f = &b[i..];
    let (first, version) = (f[1] >> 3 & 3 == 3, f[1] >> 3 & 3);
    let rate = [44100.0, 48000.0, 32000.0][(f[2] >> 2 & 3) as usize] / [4.0, 1.0, 2.0, 1.0][version as usize];
    let kbits: u32 = if first { [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320][(f[2] >> 4) as usize] } else { [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160][(f[2] >> 4) as usize] };
    let samples = if first { 1152.0 } else { 576.0 };
    // one of many speeds says at its beginning how many pieces it has
    let mark = f.get(..200).and_then(|f| f.windows(4).position(|w| w == b"Xing" || w == b"Info"));
    let pieces = mark.and_then(|k| f.get(k + 4..k + 12)).filter(|x| x[3] & 1 == 1).map(|x| be(&x[4..8]));
    song.seconds = Some(match pieces {
        Some(n) => n as f64 * samples / rate,
        None => (whole - from) as f64 * 8.0 / (f64::from(kbits) * 1000.0),
    });
}

/// The tags of .flac, .ogg and .opus: `NAME=value`.
fn comments(b: &[u8], song: &mut Song) {
    let Some(vendor) = b.get(..4).map(le) else { return };
    let mut i = 4 + vendor as usize;
    let Some(n) = b.get(i..i.saturating_add(4)).map(le) else { return };
    i += 4;
    for _ in 0..n.min(500) {
        let Some(len) = b.get(i..i + 4).map(le) else { return };
        let Some(v) = b.get(i + 4..(i + 4).saturating_add(len as usize)) else { return };
        if let Some((k, v)) = String::from_utf8_lossy(v).split_once('=') {
            song.tag(k, v.to_string());
        }
        i += 4 + len as usize;
    }
}

fn flac(file: &std::fs::File, song: &mut Song) {
    let mut from = 4;
    for _ in 0..100 {
        let h = at(file, from, 4);
        if h.len() < 4 {
            return;
        }
        let n = be(&h[1..4]);
        let b = at(file, from + 4, n as usize);
        match h[0] & 0x7f {
            0 if b.len() >= 18 => {
                let bits = be(&b[10..18]);
                let (rate, samples) = (bits >> 44, bits & 0xf_ffff_ffff);
                song.seconds = (rate > 0 && samples > 0).then_some(samples as f64 / rate as f64);
            }
            4 => comments(&b, song),
            6 if song.cover.is_none() => {
                song.cover = (|| {
                    let mime = be(b.get(4..8)?) as usize;
                    let about = be(b.get(8 + mime..12 + mime)?) as usize;
                    Some(b.get(12 + mime + about + 20..)?.to_vec())
                })();
            }
            _ => {}
        }
        if h[0] & 0x80 != 0 {
            return;
        }
        from += 4 + n;
    }
}

fn ogg(file: &std::fs::File, h: &[u8], whole: u64, song: &mut Song) {
    let find = |what: &[u8]| h.windows(what.len()).position(|w| w == what).map(|i| i + what.len());
    let opus = find(b"OpusHead").is_some();
    song.kind = if opus { "Opus" } else { "Ogg" };
    let rate = if opus { 48000.0 } else { find(b"\x01vorbis").and_then(|i| h.get(i + 5..i + 9)).map_or(0.0, |b| le(b) as f64) };
    if let Some(i) = find(if opus { b"OpusTags" } else { b"\x03vorbis" }) {
        comments(&h[i..], song);
    }
    let end = at(file, whole.saturating_sub(70_000), 70_000);
    let last = (0..end.len().saturating_sub(14)).rev().find(|&i| end[i..].starts_with(b"OggS")).map(|i| le(&end[i + 6..i + 14]));
    song.seconds = last.filter(|n| *n > 0 && *n < u64::MAX / 2 && rate > 0.0).map(|n| n as f64 / rate);
}

fn m4a(file: &std::fs::File, whole: u64, song: &mut Song) {
    let Some(m) = moov(file, whole) else { return };
    song.seconds = seconds_of(&m);
    let list = inside(&m, b"udta").and_then(|u| inside(u, b"meta")).and_then(|x| inside(x.get(4..)?, b"ilst"));
    for (name, b) in list.map(boxes).unwrap_or_default() {
        let Some(v) = inside(b, b"data").and_then(|d| d.get(8..)) else { continue };
        if name == b"covr" {
            song.cover.get_or_insert(v.to_vec());
        } else {
            song.tag(&name.iter().map(|c| *c as char).collect::<String>(), String::from_utf8_lossy(v).into_owned());
        }
    }
}

fn wav(h: &[u8], whole: u64, song: &mut Song) {
    let mut i = 12;
    let mut speed = 0;
    while let Some(c) = h.get(i..i + 8) {
        let n = le(&c[4..8]) as usize;
        match &c[..4] {
            b"fmt " => speed = h.get(i + 16..i + 20).map_or(0, le),
            b"data" => {
                // (one that was being written says nothing, or too much)
                let n = (n as u64).min(whole - i as u64);
                song.seconds = (speed > 0).then_some(n as f64 / speed as f64);
                return;
            }
            _ => {}
        }
        i += 8 + n + n % 2;
    }
}

pub fn audio(ask: &Ask, file: &std::fs::File, h: &[u8], whole: u64) -> Found {
    let mut song = Song { kind: "sound", ..Default::default() };
    if h.starts_with(b"fLaC") {
        song.kind = "FLAC";
        flac(file, &mut song);
    } else if h.starts_with(b"OggS") {
        ogg(file, h, whole, &mut song);
    } else if h.starts_with(b"RIFF") {
        song.kind = "WAV";
        wav(h, whole, &mut song);
    } else if h.get(4..8) == Some(b"ftyp") {
        song.kind = "M4A";
        m4a(file, whole, &mut song);
    } else if h.starts_with(b"ID3") || (h[0] == 0xff && h.get(1).is_some_and(|b| b & 0xe6 == 0xe2)) {
        song.kind = "MP3";
        mp3(file, h, whole, &mut song);
    }
    let mut lines = Vec::new();
    if let Some(t) = &song.title {
        lines.push(Line::from(Span::styled(clean(t), accent().add_modifier(Modifier::BOLD))));
    }
    lines.extend(song.artist.as_ref().map(|a| Line::from(clean(a))));
    let album: Vec<String> = [song.album.clone(), song.year.as_ref().map(|y| y.chars().take(4).collect())].into_iter().flatten().collect();
    if !album.is_empty() {
        lines.push(Line::from(Span::styled(clean(&album.join(" · ")), faint())));
    }
    let mut about = vec![song.kind.to_string()];
    if let Some(s) = song.seconds.filter(|s| s.is_finite() && *s < 1e7) {
        about.push(clock(s));
        if s > 1.0 {
            about.push(format!("{} kb/s", (whole as f64 * 8.0 / s / 1000.0).round()));
        }
    }
    about.push(crate::impact::bytes(whole));
    if lines.is_empty() {
        lines.push(Line::from(Span::styled("it does not say its name", faint())));
    }
    let image = song.cover.filter(|_| ask.pictures).and_then(|c| picture(&c));
    Found { image, lines, about: about.join(" · ") }
}

// ── fonts ───────────────────────────────────────────────────────────────────

/// The names a font gives itself: the family, and the style.
fn font_names(b: &[u8], index: usize) -> Option<(String, String)> {
    let start = if b.starts_with(b"ttcf") { be(b.get(12 + index * 4..16 + index * 4)?) as usize } else { 0 };
    let n = be(b.get(start + 4..start + 6)?) as usize;
    let table = (0..n).filter_map(|i| b.get(start + 12 + i * 16..start + 28 + i * 16)).find(|t| t.starts_with(b"name"))?;
    let t = b.get(be(&table[8..12]) as usize..)?;
    let texts = be(t.get(4..6)?) as usize;
    let mut out = [None, None];
    for i in 0..be(t.get(2..4)?) as usize {
        let r = t.get(6 + i * 12..18 + i * 12)?;
        let (platform, lang, id, len, from) = (be(&r[..2]), be(&r[4..6]), be(&r[6..8]), be(&r[8..10]) as usize, be(&r[10..12]) as usize);
        let slot = match id {
            1 => 0,
            2 => 1,
            _ => continue,
        };
        let Some(v) = t.get(texts + from..texts + from + len) else { continue };
        let text = if platform == 1 { v.iter().map(|c| *c as char).collect() } else { decoded(&[&[0xfe, 0xff], v].concat()) };
        // (in English if it is in several languages)
        if out[slot].is_none() || (platform == 3 && lang == 0x409) {
            out[slot] = Some(text);
        }
    }
    let [family, style] = out;
    Some((family?, style.unwrap_or_default()))
}

pub fn font(ask: &Ask, whole: u64) -> Result<Found, String> {
    use ab_glyph::{point, Font, FontVec, PxScale, ScaleFont};
    let size = crate::impact::bytes(whole);
    let kind = extension(&ask.path.to_string_lossy()).to_uppercase();
    if whole > 64 << 20 {
        return Err(format!("too big to show · {size}"));
    }
    let data = std::fs::read(ask.path).map_err(|_| "it cannot be read")?;
    if data.starts_with(b"wOF") {
        return Ok(Found::lines(vec![Line::from(Span::styled("a font for web pages: it is packed", faint()))], format!("{kind} · {size}")));
    }
    let names = font_names(&data, 0);
    let font = FontVec::try_from_vec_and_index(data, 0).map_err(|_| format!("not a font that can be read · {size}"))?;
    let (family, style) = names.unwrap_or_default();
    let mut lines = Vec::new();
    if !family.is_empty() {
        lines.push(Line::from(vec![Span::styled(clean(&family), accent().add_modifier(Modifier::BOLD)), Span::raw(format!("  {}", clean(&style)))]));
    }
    let about = format!("{kind} · {} · {size}", many(font.glyph_count(), "sign"));
    if !ask.pictures {
        return Ok(Found { image: None, lines, about });
    }
    // (in blocks of color only big letters are read)
    let (w, h) = (ask.pixels.0.clamp(100, 2400), ask.pixels.1.clamp(60, 1600));
    let texts: &[(&str, f32)] = if ask.sharp {
        &[("The quick brown fox jumps over the lazy dog", 0.17), ("ABCDEFGHIJKLMNOPQRSTUVWXYZ", 0.13), ("abcdefghijklmnopqrstuvwxyz áéñüç", 0.13), ("0123456789  !?&@#%  (){}[]  => != <=", 0.13), ("Il1 O0o  “quotes”  €$£", 0.13)]
    } else {
        &[("AaBbGg", 0.46), ("Rr 0123", 0.46)]
    };
    // (one with no letters: its own signs)
    let has = |t: &str| t.chars().filter(|c| !c.is_whitespace()).any(|c| font.glyph_id(c).0 != 0);
    let own: String = if has("Aag") { String::new() } else { font.codepoint_ids().map(|c| c.1).filter(|c| !c.is_whitespace() && !c.is_control()).take(24).collect() };
    let own_lines: Vec<String> = own.chars().collect::<Vec<_>>().chunks(8).map(|c| c.iter().collect()).collect();
    let texts: Vec<(String, f32)> = if own.is_empty() { texts.iter().map(|t| (t.0.to_string(), t.1)).collect() } else { own_lines.into_iter().map(|l| (l, 0.3)).collect() };
    let (back, ink) = ([250u8, 250, 247], [28u8, 28, 32]);
    let mut img = image::RgbaImage::from_pixel(w, h, image::Rgba([back[0], back[1], back[2], 255]));
    let edge = w as f32 * 0.03;
    let mut y = h as f32 * 0.03;
    let mut widest = 0f32;
    for (text, tall) in &texts {
        // as wide as there is room for
        let mut scale = PxScale::from(h as f32 * tall);
        let long = |s: PxScale| text.chars().map(|c| font.as_scaled(s).h_advance(font.glyph_id(c))).sum::<f32>();
        let most = w as f32 - edge * 2.0;
        let now = long(scale);
        if now > most {
            scale = PxScale::from(scale.y * most / now);
        }
        let f = font.as_scaled(scale);
        let mut x = edge;
        let base = y + f.ascent();
        let mut before = None;
        for c in text.chars() {
            let id = font.glyph_id(c);
            if let Some(b) = before {
                x += f.kern(b, id);
            }
            if let Some(o) = font.outline_glyph(id.with_scale_and_position(scale, point(x, base))) {
                let r = o.px_bounds();
                o.draw(|dx, dy, v| {
                    let (px, py) = (r.min.x as i64 + i64::from(dx), r.min.y as i64 + i64::from(dy));
                    if px >= 0 && py >= 0 && px < i64::from(w) && py < i64::from(h) {
                        let p = img.get_pixel_mut(px as u32, py as u32);
                        let v = v.clamp(0.0, 1.0);
                        for k in 0..3 {
                            p.0[k] = (f32::from(p.0[k]) * (1.0 - v) + f32::from(ink[k]) * v) as u8;
                        }
                    }
                });
            }
            x += f.h_advance(id);
            before = Some(id);
        }
        widest = widest.max(x);
        y += f.height().max(1.0) + h as f32 * 0.02;
        if y > h as f32 {
            break;
        }
    }
    // (what is under the last line, and at its right, is not needed)
    let wide = ((widest + edge).ceil() as u32).clamp(20, w);
    let used = (y.ceil() as u32).clamp(20, h);
    let img = image::imageops::crop_imm(&img, 0, 0, wide, used).to_image();
    Ok(Found { image: Some(DynamicImage::ImageRgba8(img)), lines, about })
}

#[cfg(test)]
pub mod tests {
    use super::*;

    #[test]
    fn what_ffmpeg_says_is_read() {
        let said = "Input #0, mov,mp4, from 'x':\n  Duration: 00:03:07.21, start: 0.000000, bitrate: 1205 kb/s\n  Stream #0:0[0x1](und): Video: h264 (High) (avc1 / 0x31637661), yuv420p(tv, bt709), 1920x1080 [SAR 1:1 DAR 16:9], 1000 kb/s, 25 fps\n  Stream #0:1: Audio: aac (LC), 44100 Hz\n";
        let (about, sound) = streams(said);
        assert_eq!(about, ["1920×1080", "3:07", "h264"]);
        assert_eq!(sound.as_deref(), Some("aac"));
    }

    fn frame(id: &str, v: &[u8]) -> Vec<u8> {
        [id.as_bytes(), &(v.len() as u32).to_be_bytes(), &[0, 0], v].concat()
    }

    /// A .mp3 with its tags, a cover and `n` pieces of sound.
    pub fn song(cover: &[u8], n: usize) -> Vec<u8> {
        let tags = [frame("TIT2", b"\x03Blue sky"), frame("TPE1", b"\x01\xff\xfeA\0n\0a\0"), frame("TALB", b"\0Days"), frame("TYER", b"\x002021"), frame("APIC", &[b"\0image/png\0\x03\0".as_slice(), cover].concat())].concat();
        let n7 = |n: usize| [(n >> 21 & 127) as u8, (n >> 14 & 127) as u8, (n >> 7 & 127) as u8, (n & 127) as u8];
        // MPEG 1, layer 3, 128 kb/s, 44100 Hz: 417 bytes each
        let piece = [&[0xff, 0xfb, 0x90, 0][..], &[0; 413]].concat();
        [b"ID3\x03\0\0".as_slice(), &n7(tags.len()), &tags, &piece.repeat(n)].concat()
    }
}

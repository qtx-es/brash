//! What is in a .zip, a .tar.gz and the like. Only the names are read: nothing is written anywhere.

use super::*;

/// The most that is unpacked (in memory, and thrown away) to go through the names of a .tar.gz.
const MOST_READ: u64 = 4 << 30;
const PATIENCE: Duration = Duration::from_millis(2500);

const ZIPS: [&str; 16] = ["zip", "jar", "war", "ear", "whl", "apk", "ipa", "xpi", "epub", "cbz", "docx", "xlsx", "pptx", "odt", "ods", "odp"];

/// How it is packed: the program that unpacks it to its output, or nothing if brash does.
fn squeezed(head: &[u8]) -> Option<&'static str> {
    match head {
        [0x1f, 0x8b, ..] => Some("gzip"),
        [0xfd, b'7', b'z', b'X', b'Z', 0, ..] => Some("xz"),
        [b'B', b'Z', b'h', b'1'..=b'9', ..] => Some("bzip2"),
        [0x28, 0xb5, 0x2f, 0xfd, ..] => Some("zstd"),
        _ => None,
    }
}

fn is_tar(head: &[u8]) -> bool {
    head.get(257..262) == Some(b"ustar")
}

pub fn is(name: &str, head: &[u8]) -> bool {
    (head.starts_with(b"PK\x03\x04") || head.starts_with(b"PK\x05\x06"))
        || is_tar(head)
        || (squeezed(head).is_some() && extension(name) != "svgz")
        || head.starts_with(b"7z\xbc\xaf\x27\x1c")
        || head.starts_with(b"Rar!\x1a\x07")
}

#[derive(Default)]
struct Contents {
    /// (name, bytes): a folder ends in `/`
    all: Vec<(String, u64)>,
    /// how many there are, also those that are not kept
    files: usize,
    bytes: u64,
    /// it could not be read to the end
    more: bool,
    /// what goes in the folder where it is unpacked: its first names
    tops: std::collections::BTreeSet<String>,
    /// some name leaves that folder
    escapes: bool,
}

impl Contents {
    fn put(&mut self, name: String, bytes: u64) {
        let name = name.strip_prefix("./").map(str::to_string).unwrap_or(name);
        if name.is_empty() || name == "." {
            return;
        }
        self.escapes |= name.starts_with('/') || name.split('/').any(|p| p == "..");
        if self.tops.len() < 1000 {
            let top = name.split('/').next().unwrap_or("");
            // (one alone with nothing in it is no folder)
            self.tops.insert(if name.contains('/') { format!("{top}/") } else { top.to_string() });
        }
        if !name.ends_with('/') {
            self.files += 1;
            self.bytes += bytes;
        }
        if self.all.len() < MOST_LINES {
            self.all.push((name, bytes));
        }
    }
}

/// The names of a .zip, from the list at its end.
fn zip(file: &std::fs::File, whole: u64) -> Result<Contents, String> {
    let broken = || "a .zip that cannot be read".to_string();
    let from = whole.saturating_sub(66_000);
    let tail = at(file, from, 66_000);
    let end = (0..tail.len().saturating_sub(21)).rev().find(|&i| tail[i..].starts_with(b"PK\x05\x06")).ok_or_else(broken)?;
    let (mut n, mut size, mut start) = (le(&tail[end + 10..end + 12]), le(&tail[end + 12..end + 16]), le(&tail[end + 16..end + 20]));
    // a big one has the real numbers in another place
    if (n == 0xffff || size == 0xffff_ffff || start == 0xffff_ffff) && end >= 20 && tail[end - 20..].starts_with(b"PK\x06\x07") {
        let b = at(file, le(&tail[end - 12..end - 4]), 56);
        if b.len() == 56 && b.starts_with(b"PK\x06\x06") {
            (n, size, start) = (le(&b[32..40]), le(&b[40..48]), le(&b[48..56]));
        }
    }
    let list = at(file, start, size.min(64 << 20) as usize);
    let mut c = Contents { more: size > 64 << 20, ..Default::default() };
    let mut i = 0;
    for _ in 0..n {
        let Some(h) = list.get(i..i + 46).filter(|h| h.starts_with(b"PK\x01\x02")) else {
            c.more = true;
            break;
        };
        let (name, extra, note) = (le(&h[28..30]) as usize, le(&h[30..32]) as usize, le(&h[32..34]) as usize);
        let Some(text) = list.get(i + 46..i + 46 + name) else { break };
        c.put(decoded(text), le(&h[24..28]));
        i += 46 + name + extra + note;
    }
    Ok(c)
}

/// The names of a .tar, that comes from `from`.
fn tar(mut from: impl Read, stop: &dyn Fn() -> bool) -> Contents {
    let start = Instant::now();
    let mut c = Contents::default();
    let mut long: Option<String> = None;
    let mut read = 0u64;
    let mut h = [0u8; 512];
    loop {
        if from.read_exact(&mut h).is_err() || h.iter().all(|b| *b == 0) {
            return c;
        }
        if !is_tar(&h) && c.all.is_empty() && h[0] == 0 {
            return c;
        }
        let text = |a: usize, b: usize| decoded(h[a..b].split(|x| *x == 0).next().unwrap_or(&[]));
        // (in octal, or in binary if it is too big for that)
        let size = if h[124] & 0x80 != 0 { be(&h[128..136]) } else { u64::from_str_radix(text(124, 136).trim(), 8).unwrap_or(0) };
        let padded = size.div_ceil(512).saturating_mul(512);
        let kind = h[156];
        if matches!(kind, b'L' | b'x') && size < 1 << 20 {
            let mut b = vec![0; padded as usize];
            if from.read_exact(&mut b).is_err() {
                c.more = true;
                return c;
            }
            b.truncate(size as usize);
            if kind == b'L' {
                long = Some(decoded(b.split(|x| *x == 0).next().unwrap_or(&[])));
            } else if let Some(p) = decoded(&b).lines().find_map(|l| l.split_once(' ')?.1.strip_prefix("path=").map(str::to_string)) {
                long = Some(p);
            }
            continue;
        }
        if kind != b'g' && kind != b'K' {
            let prefix = if h[257..263] == *b"ustar\0" { text(345, 500) } else { String::new() };
            let mut name = long.take().unwrap_or_else(|| if prefix.is_empty() { text(0, 100) } else { format!("{prefix}/{}", text(0, 100)) });
            if kind == b'5' && !name.ends_with('/') {
                name.push('/');
            }
            c.put(name, if kind == b'5' { 0 } else { size });
        }
        read = read.saturating_add(padded);
        if read > MOST_READ || start.elapsed() > PATIENCE || stop() || std::io::copy(&mut (&mut from).take(padded), &mut std::io::sink()).map_or(true, |n| n < padded) {
            c.more = true;
            return c;
        }
    }
}

/// What `program -dc` unpacks. It is stopped when nobody reads more.
struct Unpacked(std::process::Child);

impl Read for Unpacked {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.0.stdout.as_mut().map_or(Ok(0), |o| o.read(buf))
    }
}

impl Drop for Unpacked {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn unpack(ask: &Ask, program: &str) -> Option<Box<dyn Read>> {
    let file = std::fs::File::open(ask.path).ok()?;
    if program == "gzip" {
        return Some(Box::new(flate2::read::MultiGzDecoder::new(std::io::BufReader::new(file))));
    }
    if !crate::completion::on_path(program) {
        return None;
    }
    let mut c = std::process::Command::new(program);
    c.arg("-dc").current_dir("/").stdin(file).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null());
    Some(Box::new(Unpacked(crate::executor::detach_from_tty(&mut c).spawn().ok()?)))
}

pub fn list(ask: &Ask, file: &std::fs::File, head: &[u8], whole: u64) -> Result<Found, String> {
    let size = crate::impact::bytes(whole);
    let name = ask.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let (kind, c) = if head.starts_with(b"PK") {
        let ext = extension(&name);
        (if ZIPS.contains(&ext.as_str()) { ext.to_uppercase() } else { "ZIP".into() }, zip(file, whole)?)
    } else if is_tar(head) {
        ("TAR".to_string(), tar(std::io::BufReader::with_capacity(1 << 16, std::fs::File::open(ask.path).map_err(|_| "it cannot be read")?), ask.stop))
    } else if let Some(program) = squeezed(head) {
        let short = match program {
            "gzip" => "gz",
            "bzip2" => "bz2",
            "zstd" => "zst",
            p => p,
        };
        let Some(mut inside) = unpack(ask, program) else { return Err(format!("{} · {program} is needed to see what is in it", crate::impact::bytes(whole))) };
        let mut first = vec![0; 512];
        let mut got = 0;
        while got < 512 {
            match inside.read(&mut first[got..]) {
                Ok(0) | Err(_) => break,
                Ok(n) => got += n,
            }
        }
        first.truncate(got);
        if is_tar(&first) {
            (format!("TAR.{}", short.to_uppercase()), tar(std::io::Cursor::new(first).chain(inside), ask.stop))
        } else {
            // one file alone: its beginning
            let _ = inside.take(HEAD as u64).read_to_end(&mut first);
            let stem = name.rsplit_once('.').map_or(name.as_str(), |n| n.0).to_string();
            let lines: Vec<Line<'static>> = if is_text(&first[..first.len().min(8192)]) && !first.is_empty() {
                let mut hider = crate::secrets::Hider::new(!ask.secrets);
                decoded(&first).lines().take(if ask.full { MOST_LINES } else { ask.rows }).map(|l| Line::from(clean(&hider.text(l)))).collect()
            } else {
                vec![Line::from(format!("{}{}", crate::look::icon(&stem, false), clean(&stem)))]
            };
            return Ok(Found::lines(lines, format!("{} · {size}", short.to_uppercase())));
        }
    } else {
        // 7z and rar: whoever knows them says it
        let kind = if head.starts_with(b"7z") { "7Z" } else { "RAR" };
        let said = asked("bsdtar", &["-tf".as_ref(), ask.path.as_os_str()], PATIENCE, ask.stop).filter(|a| a.0).ok_or_else(|| format!("{kind} · {size} · bsdtar says what is in it"))?;
        let mut c = Contents::default();
        for l in decoded(&said.1).lines() {
            c.put(l.to_string(), 0);
        }
        (kind.to_string(), c)
    };
    Ok(told(ask, &kind, c, &size))
}

fn told(ask: &Ask, kind: &str, c: Contents, size: &str) -> Found {
    let mut lines = Vec::new();
    // (a document is not unpacked: where its things go says nothing)
    let packed = !matches!(kind, "DOCX" | "XLSX" | "PPTX" | "ODT" | "ODS" | "ODP" | "EPUB" | "APK" | "JAR" | "WAR" | "EAR" | "WHL" | "IPA" | "XPI" | "CBZ");
    if c.escapes {
        lines.push(Line::from(Span::styled("⚠ it has names that leave the folder", bad())));
    }
    if packed && !c.all.is_empty() {
        lines.push(match (c.tops.len(), c.tops.first()) {
            (1, Some(top)) if top.ends_with('/') => Line::from(vec![Span::styled("✓ ", good()), Span::styled("all of it in ", faint()), Span::styled(clean(top), Style::default().fg(crate::theme::colors().path))]),
            (1, Some(_)) => Line::from(Span::styled("one file", faint())),
            (n, _) => Line::from(Span::styled(format!("⚠ {} loose things: make a folder for them", if n >= 1000 { "1,000+".to_string() } else { count(n) }), careful())),
        });
    }
    if c.all.is_empty() {
        lines.push(Line::from(Span::styled("empty", faint())));
    }
    let room = if ask.full { MOST_LINES } else { ask.rows.saturating_sub(lines.len()).max(1) };
    let known: Vec<&(String, u64)> = c.all.iter().filter(|a| ask.full || !a.0.ends_with('/')).collect();
    let left = (c.files + c.all.iter().filter(|a| ask.full && a.0.ends_with('/')).count()).max(known.len());
    let shown = if left > room { room - 1 } else { known.len() };
    let sizes = known.iter().any(|k| k.1 > 0);
    for (name, bytes) in known.iter().take(shown) {
        let right = if sizes && !name.ends_with('/') { crate::impact::bytes(*bytes) } else { String::new() };
        let most = ask.cols.min(70).saturating_sub(12).max(8);
        // the end of a long name says more than its beginning
        let name = clean(name);
        let name = if width(&name) > most { format!("…{}", name.chars().skip(name.chars().count().saturating_sub(most - 1)).collect::<String>()) } else { name };
        let style = if name.ends_with('/') { Style::default().fg(crate::theme::colors().path) } else { Style::default() };
        lines.push(if right.is_empty() { Line::from(Span::styled(name, style)) } else { Line::from(vec![Span::styled(format!("{right:>9}  "), faint()), Span::styled(name, style)]) });
    }
    if left > shown {
        lines.push(Line::from(Span::styled(format!("… {}{} more", count(left - shown), if c.more { "+" } else { "" }), faint())));
    }
    let more = if c.more { "+" } else { "" };
    let mut about = format!("{kind} · {}{more} file{}", count(c.files), if c.files == 1 { "" } else { "s" });
    if c.bytes > 0 {
        about.push_str(&format!(" · {}{more} in {size}", crate::impact::bytes(c.bytes)));
    } else {
        about.push_str(&format!(" · {size}"));
    }
    Found::lines(lines, about)
}

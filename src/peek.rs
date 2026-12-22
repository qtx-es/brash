//! What is inside a file, in a few lines or in a picture, without opening it: next to the list of `Tab`, and on a screen
//! of its own (`brash-peek`, `Alt+I`). Nothing here runs or unpacks what it looks at; the programs that draw a PDF, a SVG
//! or a video are asked only if they are installed.

use std::io::Read;
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use image::DynamicImage;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

mod archive;
mod binary;
mod certs;
mod media;
mod text;
pub mod view;

/// The kinds of files there are, as `previews` names them.
pub const KINDS: [&str; 14] = ["text", "dirs", "archives", "tables", "data", "markdown", "logs", "binaries", "certs", "pdf", "svg", "video", "audio", "fonts"];

/// How much of a file is read to show its beginning.
const HEAD: usize = 256 << 10;
/// The most lines on the screen of its own.
pub const MOST_LINES: usize = 5000;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Text,
    Dir,
    Archive,
    Table,
    Data,
    Markdown,
    Log,
    Binary,
    Cert,
    Pdf,
    Svg,
    Video,
    Audio,
    Font,
}

impl Kind {
    fn bit(self) -> u16 {
        1 << self as u16
    }
}

/// `previews`: the names of the kinds, `all`, or `0`.
pub fn parse_kinds(value: &str) -> Result<u16, String> {
    match value.trim() {
        "all" | "1" => return Ok((1 << KINDS.len()) - 1),
        "0" | "none" | "off" => return Ok(0),
        _ => {}
    }
    let mut bits = 0;
    for w in value.split([' ', ',']).filter(|w| !w.is_empty()) {
        let i = KINDS.iter().position(|k| *k == w).ok_or_else(|| format!("previews knows all, 0, {}, not \"{w}\"", KINDS.join(", ")))?;
        bits |= 1 << i;
    }
    Ok(bits)
}

pub fn kinds_text(bits: u16) -> String {
    match bits {
        0 => "0".into(),
        b if b == (1 << KINDS.len()) - 1 => "all".into(),
        b => KINDS.iter().enumerate().filter(|(i, _)| b & (1 << i) != 0).map(|(_, k)| *k).collect::<Vec<_>>().join(" "),
    }
}

/// What is wanted of a file.
pub struct Ask<'a> {
    pub path: &'a Path,
    /// the columns and rows for text
    pub cols: usize,
    pub rows: usize,
    /// on a screen of its own: all of it, and not a taste
    pub full: bool,
    pub kinds: u16,
    /// show also the files that keep passwords
    pub secrets: bool,
    /// the terminal shows pictures as they are, so that what is written in them can be read
    pub sharp: bool,
    /// there may be pictures at all
    pub pictures: bool,
    /// the pixels there are for one
    pub pixels: (u32, u32),
    /// nobody waits for it any more
    pub stop: &'a dyn Fn() -> bool,
}

pub struct Found {
    pub image: Option<DynamicImage>,
    pub lines: Vec<Line<'static>>,
    pub about: String,
}

impl Found {
    fn lines(lines: Vec<Line<'static>>, about: String) -> Found {
        Found { image: None, lines, about }
    }
}

// ── styles ──────────────────────────────────────────────────────────────────

/// A text in Markdown, as it is meant to look.
pub fn markdown_lines(source: &str, cols: usize) -> Vec<Line<'static>> {
    let lines: Vec<String> = source.lines().map(str::to_string).collect();
    text::marked(&lines, crate::secrets::Hider::new(false), cols, 20_000)
}

fn accent() -> Style {
    Style::default().fg(crate::theme::colors().accent)
}

fn faint() -> Style {
    Style::default().add_modifier(Modifier::DIM)
}

fn good() -> Style {
    Style::default().fg(crate::theme::colors().success)
}

fn careful() -> Style {
    Style::default().fg(crate::theme::colors().warn)
}

fn bad() -> Style {
    Style::default().fg(crate::theme::colors().error)
}

/// `name   value`, for what is known of a file.
fn fact(name: &str, value: impl Into<String>) -> Line<'static> {
    Line::from(vec![Span::styled(format!("{name:<9} "), faint()), Span::raw(clean(&value.into()))])
}

/// Text for the screen: tabs as spaces, and nothing that a terminal would obey.
pub fn clean(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut col = 0;
    for c in s.chars() {
        match c {
            '\t' => {
                let n = 4 - col % 4;
                out.extend(std::iter::repeat_n(' ', n));
                col += n;
            }
            // (also those that turn the direction of the text: a name could look like another)
            c if c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{200b}'..='\u{200f}' | '\u{feff}' | '\u{10eeee}') => {
                out.push('·');
                col += 1;
            }
            c => {
                out.push(c);
                col += 1;
            }
        }
    }
    out
}

fn width(s: &str) -> usize {
    Span::raw(s).width()
}

/// `s` in at most `room` columns.
pub fn cut(s: &str, room: usize) -> String {
    if s.len() <= room || width(s) <= room {
        return s.to_string();
    }
    let (mut out, mut used) = (String::new(), 0);
    for c in s.chars() {
        let w = width(c.encode_utf8(&mut [0; 4]));
        if used + w + 1 > room {
            break;
        }
        used += w;
        out.push(c);
    }
    if room > 0 {
        out.push('…');
    }
    out
}

/// A line in at most `room` columns, its colors as they were.
fn cut_line(line: Line<'static>, room: usize) -> Line<'static> {
    if line.width() <= room {
        return line;
    }
    let mut left = room;
    let mut out = Vec::new();
    for s in line.spans {
        let w = width(&s.content);
        // (one column stays for the sign that says there is more)
        if w < left {
            left -= w;
            out.push(s);
            continue;
        }
        let text = cut(&format!("{} ", s.content), left);
        out.push(Span::styled(text, s.style));
        break;
    }
    Line::from(out).style(line.style)
}

/// `1234567` as `1,234,567`.
fn count(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn many(n: usize, one: &str) -> String {
    format!("{} {one}{}", count(n), if n == 1 { "" } else { "s" })
}

/// `3:07`, `1:02:45`.
fn clock(seconds: f64) -> String {
    let s = seconds.round() as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

// ── reading ─────────────────────────────────────────────────────────────────

/// `n` bytes at `from` (fewer at the end of the file).
fn at(f: &std::fs::File, from: u64, n: usize) -> Vec<u8> {
    let mut buf = vec![0; n];
    let mut got = 0;
    while got < n {
        match f.read_at(&mut buf[got..], from + got as u64) {
            Ok(0) => break,
            Ok(k) => got += k,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => break,
        }
    }
    buf.truncate(got);
    buf
}

fn be(b: &[u8]) -> u64 {
    b.iter().take(8).fold(0, |n, x| n << 8 | u64::from(*x))
}

fn le(b: &[u8]) -> u64 {
    b.iter().take(8).rev().fold(0, |n, x| n << 8 | u64::from(*x))
}

/// The bytes as text: UTF-8, UTF-16 with its mark, or Latin-1 if it is neither.
fn decoded(b: &[u8]) -> String {
    let wide = |b: &[u8], big: bool| {
        let units: Vec<u16> = b.chunks(2).filter(|c| c.len() == 2).map(|c| if big { be(c) } else { le(c) } as u16).collect();
        String::from_utf16_lossy(&units)
    };
    match b {
        [0xff, 0xfe, rest @ ..] => return wide(rest, false),
        [0xfe, 0xff, rest @ ..] => return wide(rest, true),
        _ => {}
    }
    let b = b.strip_prefix(b"\xef\xbb\xbf").unwrap_or(b);
    match std::str::from_utf8(b) {
        Ok(s) => s.to_string(),
        // (a letter cut at the end is no reason to think it is something else)
        Err(e) if e.error_len().is_none() => String::from_utf8_lossy(&b[..e.valid_up_to()]).into_owned(),
        Err(_) => b.iter().map(|c| *c as char).collect(),
    }
}

fn is_text(head: &[u8]) -> bool {
    head.starts_with(&[0xff, 0xfe]) || head.starts_with(&[0xfe, 0xff]) || {
        let odd = head.iter().filter(|b| matches!(b, 0..=6 | 14..=26 | 28..=31 | 127)).count();
        !head.contains(&0) && odd * 20 <= head.len()
    }
}

/// What a program says about a file: how it ended, its output and its errors. It is stopped after `patience`, or when
/// nobody waits for it.
fn asked(program: &str, args: &[&std::ffi::OsStr], patience: Duration, stop: &dyn Fn() -> bool) -> Option<(bool, Vec<u8>, String)> {
    use std::process::{Command, Stdio};
    if !crate::completion::on_path(program) {
        return None;
    }
    let mut c = Command::new(program);
    c.args(args).current_dir("/").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = crate::executor::detach_from_tty(&mut c).spawn().ok()?;
    let read = |from: Option<Box<dyn Read + Send>>| {
        std::thread::spawn(move || {
            let mut out = Vec::new();
            if let Some(f) = from {
                let _ = f.take(64 << 20).read_to_end(&mut out);
            }
            out
        })
    };
    let out = read(child.stdout.take().map(|f| Box::new(f) as _));
    let err = read(child.stderr.take().map(|f| Box::new(f) as _));
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s.success(),
            Ok(None) if start.elapsed() < patience && !stop() => std::thread::sleep(Duration::from_millis(5)),
            _ => {
                // (its own group: also what it may have started)
                // SAFETY: a signal to the group of a child that has not been waited for
                unsafe { libc::kill(-(child.id() as i32), libc::SIGKILL) };
                let _ = child.wait();
                return None;
            }
        }
    };
    Some((status, out.join().ok()?, String::from_utf8_lossy(&err.join().ok()?).into_owned()))
}

// ── what each file is ───────────────────────────────────────────────────────

fn extension(name: &str) -> String {
    name.rsplit_once('.').filter(|(n, _)| !n.is_empty()).map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default()
}

/// Files that keep passwords: what is in them is not shown unless it is asked for.
pub fn is_secret(path: &Path) -> bool {
    let name = path.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    let dir = path.parent().and_then(Path::file_name).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    // (`.env.example` is made to be read)
    let sample = [".example", ".sample", ".template", ".dist"].iter().any(|e| name.ends_with(e));
    !sample
        && (name == ".env"
            || name.starts_with(".env.")
            || name.ends_with(".env")
            || matches!(
                name.as_str(),
                ".netrc" | "_netrc" | ".pgpass" | ".my.cnf" | ".git-credentials" | "credentials" | "credentials.json" | ".htpasswd" | ".pypirc" | ".npmrc" | ".vault-token" | "shadow" | "gshadow" | "kubeconfig" | "secrets" | "htpasswd" | "client_secret.json" | "service-account.json"
            )
            || name.starts_with("secrets.")
            || matches!(extension(&name).as_str(), "tfvars" | "tfstate" | "kdbx" | "kdb" | "keychain" | "p12" | "pfx" | "jks" | "keystore" | "ovpn")
            || (dir == ".kube" && name == "config")
            || (dir == ".docker" && name == "config.json")
            || (dir == ".cargo" && name.starts_with("credentials")))
}

fn kind_of(path: &Path, dir: bool, head: &[u8]) -> Kind {
    if dir {
        return Kind::Dir;
    }
    let name = path.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    let ext = extension(&name);
    if certs::is(&name, head) {
        return Kind::Cert;
    }
    if head.starts_with(b"%PDF-") {
        return Kind::Pdf;
    }
    if archive::is(&name, head) {
        return Kind::Archive;
    }
    match ext.as_str() {
        "svg" | "svgz" => return Kind::Svg,
        "ttf" | "otf" | "ttc" | "otc" | "woff" | "woff2" => return Kind::Font,
        _ => {}
    }
    if !is_text(&head[..head.len().min(8192)]) {
        return match ext.as_str() {
            "mp4" | "m4v" | "mkv" | "webm" | "mov" | "avi" | "mpg" | "mpeg" | "wmv" | "flv" | "ogv" | "3gp" | "mts" | "m2ts" | "ts" | "vob" => Kind::Video,
            "mp3" | "flac" | "ogg" | "oga" | "opus" | "m4a" | "m4b" | "aac" | "wav" | "wma" | "aiff" | "aif" => Kind::Audio,
            _ if head.starts_with(b"ID3") || head.starts_with(b"fLaC") => Kind::Audio,
            _ => Kind::Binary,
        };
    }
    match ext.as_str() {
        "csv" | "tsv" => Kind::Table,
        "json" | "jsonl" | "ndjson" | "geojson" | "webmanifest" | "ipynb" | "yaml" | "yml" | "toml" => Kind::Data,
        "md" | "markdown" | "mdown" | "mkd" => Kind::Markdown,
        "log" => Kind::Log,
        _ if name.contains(".log.") || (path.starts_with("/var/log") && !name.contains('.')) || name == "syslog" => Kind::Log,
        _ => Kind::Text,
    }
}

/// What is to be shown of a file. `Ok(None)`: of its kind nothing is.
pub fn look(ask: &Ask) -> Result<Option<Found>, String> {
    let meta = std::fs::metadata(ask.path).map_err(|_| "it is not there".to_string())?;
    if !meta.is_file() && !meta.is_dir() {
        // (a pipe or a device would never end)
        return Ok(None);
    }
    let size = crate::impact::bytes(meta.len());
    if meta.is_dir() {
        return if ask.kinds & Kind::Dir.bit() != 0 { Ok(Some(folder(ask))) } else { Ok(None) };
    }
    let file = std::fs::File::open(ask.path).map_err(|e| if e.kind() == std::io::ErrorKind::PermissionDenied { "it cannot be read: it is of another user".to_string() } else { "it cannot be read".to_string() })?;
    let head = at(&file, 0, HEAD);
    let kind = kind_of(ask.path, false, &head);
    if ask.kinds & kind.bit() == 0 {
        return Ok(None);
    }
    if head.is_empty() {
        return Ok(Some(Found::lines(vec![Line::from(Span::styled("empty", faint()))], "0 B".into())));
    }
    // (a certificate never shows what is private)
    if kind != Kind::Cert && !ask.secrets && is_secret(ask.path) {
        let names = decoded(&head).lines().filter(|l| l.contains('=') && !l.trim_start().starts_with('#')).count();
        let mut lines = vec![Line::from(Span::styled("it keeps secrets: not shown", careful()))];
        if names > 0 && kind == Kind::Text {
            lines.push(Line::from(Span::styled(many(names, "value"), faint())));
        }
        return Ok(Some(Found::lines(lines, size)));
    }
    let whole = meta.len();
    let mut found = match kind {
        Kind::Text => text::plain(ask, &file, &head, whole),
        Kind::Dir => folder(ask),
        Kind::Archive => archive::list(ask, &file, &head, whole)?,
        Kind::Table => text::table(ask, &file, &head, whole),
        Kind::Data => text::data(ask, &file, &head, whole),
        Kind::Markdown => text::markdown(ask, &head, whole),
        Kind::Log => text::log(ask, &file, whole),
        Kind::Binary => binary::about(ask, &file, &head, whole),
        Kind::Cert => certs::about(ask, &head, whole),
        Kind::Pdf => media::pdf(ask, whole)?,
        Kind::Svg => media::svg(ask, &file, &head, whole),
        Kind::Video => media::video(ask, &file, whole)?,
        Kind::Audio => media::audio(ask, &file, &head, whole),
        Kind::Font => media::font(ask, whole)?,
    };
    if !ask.full {
        found.lines.truncate(ask.rows);
    }
    // (on its own screen, what does not fit is seen moving to the right)
    let room = if ask.full { 2000 } else { ask.cols };
    found.lines = found.lines.into_iter().map(|l| cut_line(l, room)).collect();
    Ok(Some(found))
}

// ── a folder ────────────────────────────────────────────────────────────────

fn folder(ask: &Ask) -> Found {
    let Ok(entries) = std::fs::read_dir(ask.path) else { return Found::lines(vec![Line::from(Span::styled("it cannot be read", careful()))], String::new()) };
    let (mut dirs, mut files) = (Vec::new(), Vec::new());
    for e in entries.flatten().take(20_000) {
        let name = e.file_name().to_string_lossy().into_owned();
        // (a link to a folder is a folder)
        if e.file_type().is_ok_and(|t| t.is_dir() || (t.is_symlink() && e.path().is_dir())) { dirs.push(name) } else { files.push(name) }
    }
    let is_repo = dirs.iter().chain(&files).any(|n| n == ".git");
    // the hidden ones last
    let order = |v: &mut Vec<String>| v.sort_by_key(|n| (n.starts_with('.'), n.to_lowercase()));
    order(&mut dirs);
    order(&mut files);
    let mut lines = Vec::new();
    if is_repo {
        if let Some(branch) = crate::git::get_git_branch(&ask.path.to_string_lossy()) {
            lines.push(Line::from(vec![Span::styled("git ", faint()), Span::styled(clean(&branch), Style::default().fg(crate::theme::colors().branch))]));
        }
    }
    let path = Style::default().fg(crate::theme::colors().path);
    let all: Vec<(String, Style)> = dirs
        .iter()
        .map(|n| (format!("{}{}/", crate::look::icon(n, true), clean(n)), path))
        .chain(files.iter().map(|n| (format!("{}{}", crate::look::icon(n, false), clean(n)), Style::default())))
        .map(|(n, s)| if n.trim_start_matches(|c: char| !c.is_ascii()).trim_start().starts_with('.') { (n, s.add_modifier(Modifier::DIM)) } else { (n, s) })
        .collect();
    let room = if ask.full { usize::MAX } else { ask.rows.saturating_sub(lines.len()).max(1) };
    lines.extend(columns(&all, ask.cols, room, ask.full));
    if all.is_empty() {
        lines.push(Line::from(Span::styled("empty", faint())));
    }
    let (n, bytes, whole) = crate::impact::weight(ask.path, Duration::from_millis(400));
    let more = if whole { "" } else { "+" };
    let mut about: Vec<String> = Vec::new();
    if !dirs.is_empty() {
        about.push(many(dirs.len(), "folder"));
    }
    if !files.is_empty() {
        about.push(many(files.len(), "file"));
    }
    if n > files.len() {
        about.push(format!("{}{more} in all", count(n)));
    }
    about.push(format!("{}{more}", crate::impact::bytes(bytes)));
    Found::lines(lines, about.join(" · "))
}

/// Names side by side, down each column, as `ls` does. The last says how many are left.
fn columns(all: &[(String, Style)], cols: usize, rows: usize, full: bool) -> Vec<Line<'static>> {
    if all.is_empty() {
        return Vec::new();
    }
    let names: Vec<(String, Style)> = all.iter().map(|(n, s)| (cut(n, if full { 60 } else { 32 }.min(cols)), *s)).collect();
    // the fewest rows in which they fit
    let widths = |tall: usize| -> Vec<usize> { names.chunks(tall).map(|c| c.iter().map(|n| width(&n.0)).max().unwrap_or(0) + 2).collect() };
    let fits = |tall: usize| widths(tall).iter().sum::<usize>() <= cols + 2;
    let mut tall = 1;
    while tall < names.len() && !fits(tall) {
        tall += if tall > 200 { tall / 20 } else { 1 };
    }
    // (a few names are read better one under the other)
    if names.len() <= rows.min(10) {
        tall = names.len();
    }
    let (tall, shown) = if tall <= rows {
        (tall, names.len())
    } else {
        // the columns that fit, of all the rows there are; the last row says how many are left
        let tall = rows.saturating_sub(1).max(1);
        let mut used = 0;
        let n = widths(tall).iter().take_while(|w| { used += **w; used <= cols + 2 }).count().max(1);
        (tall, (n * tall).min(names.len()))
    };
    let w = widths(tall);
    let mut lines: Vec<Line<'static>> = (0..tall)
        .map(|y| {
            Line::from(
                (0..).map(|x| (x, x * tall + y)).take_while(|(x, _)| x * tall < shown).filter_map(|(x, i)| {
                    let (n, s) = names[..shown].get(i)?;
                    Some(Span::styled(format!("{n}{}", " ".repeat(w[x].saturating_sub(width(n)))), *s))
                }).collect::<Vec<_>>(),
            )
        })
        .collect();
    if shown < names.len() {
        lines.push(Line::from(Span::styled(format!("… {} more", count(names.len() - shown)), faint())));
    }
    lines
}

/// The file or folder a word of the line names, if it is there.
pub fn path_of(word: &str, cwd: &str) -> Option<PathBuf> {
    let there = |w: &str| crate::impact::one_path(w).filter(|p| !p.is_empty()).map(|p| Path::new(cwd).join(p)).filter(|p| p.exists());
    // (`--file=name`)
    there(word).or_else(|| there(word.rsplit_once('=')?.1))
}

#[cfg(test)]
mod tests;

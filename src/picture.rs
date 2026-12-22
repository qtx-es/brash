//! What is in the file that is chosen in the list of `Tab`, next to the list: the picture of an image, or what `peek` finds
//! in it. Where the terminal can show
//! pictures (kitty and Ghostty, WezTerm and iTerm2, also through tmux) it is the picture; elsewhere, blocks of color.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use image::{DynamicImage, ImageDecoder, ImageReader, Rgba, RgbaImage};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::Line;

use crate::extras::Pictures;

/// Files bigger than this are not opened.
const MOST_BYTES: u64 = 64 << 20;
/// Pictures kept, to go back to them at once.
const KEPT: usize = 12;

/// How a picture gets to the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    /// kitty and Ghostty: the picture is sent once, and shown wherever some special characters are written
    Kitty { tmux: bool },
    /// iTerm2 and WezTerm: the picture is written over the cells
    Iterm,
    Blocks,
}

/// What the terminal does, as its variables tell. `outside`: inside tmux, the name of the terminal around it, if tmux
/// lets things through to it.
fn way_of(env: &dyn Fn(&str) -> String, in_tmux: bool, outside: Option<&str>) -> Way {
    let is_kitty = |t: &str| t.contains("kitty") || t.contains("ghostty");
    if in_tmux {
        return if outside.is_some_and(is_kitty) { Way::Kitty { tmux: true } } else { Way::Blocks };
    }
    let program = env("TERM_PROGRAM");
    if is_kitty(&env("TERM")) || program == "ghostty" || !env("KITTY_WINDOW_ID").is_empty() && env("TERM").contains("kitty") {
        Way::Kitty { tmux: false }
    } else if program == "WezTerm" || program == "iTerm.app" || !env("WEZTERM_PANE").is_empty() || env("LC_TERMINAL") == "iTerm2" {
        Way::Iterm
    } else {
        Way::Blocks
    }
}

/// The way of this terminal. (Inside tmux it asks tmux, once: not to be called from the bar.)
fn way(setting: Pictures) -> Way {
    static FOUND: OnceLock<Way> = OnceLock::new();
    let in_tmux = std::env::var_os("TMUX").is_some_and(|v| !v.is_empty());
    match setting {
        Pictures::Kitty => Way::Kitty { tmux: in_tmux },
        Pictures::Iterm => Way::Iterm,
        Pictures::Blocks | Pictures::Off => Way::Blocks,
        Pictures::Auto => *FOUND.get_or_init(|| {
            let outside = in_tmux.then(|| {
                let mut c = std::process::Command::new("tmux");
                c.args(["display-message", "-p", "#{allow-passthrough} #{client_termname}"]).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null());
                let (_, out) = crate::executor::output_within(&mut c, std::time::Duration::from_secs(1))?;
                let out = String::from_utf8_lossy(&out).trim().to_string();
                let (lets, name) = out.split_once(' ')?;
                matches!(lets, "on" | "all" | "1" | "2").then(|| name.to_string())
            });
            way_of(&|k| std::env::var(k).unwrap_or_default(), in_tmux, outside.flatten().as_deref())
        }),
    }
}

/// What is to be shown: the file, the cells there are for it, and how many pixels a cell has.
#[derive(Debug, Clone, PartialEq)]
pub struct Want {
    pub path: PathBuf,
    pub cols: u16,
    pub rows: u16,
    pub cell: (u16, u16),
    pub setting: Pictures,
    /// the columns and rows there are for text
    pub text: (u16, u16),
    /// the kinds of files that are looked into (`previews`), and whether also those that keep passwords
    pub kinds: u16,
    pub secrets: bool,
    /// on a screen of its own: all of it
    pub full: bool,
    /// when it was written, and its size: it is looked at again if it changes
    pub stamp: Option<(std::time::SystemTime, u64)>,
}

impl Want {
    pub fn stamp_of(path: &Path) -> Option<(std::time::SystemTime, u64)> {
        let m = std::fs::metadata(path).ok()?;
        Some((m.modified().ok()?, m.len()))
    }
}

#[derive(Debug)]
pub struct Picture {
    pub want: Want,
    /// its number in the terminal
    pub id: u32,
    /// `1920×1080 · PNG · 1.2 MB`, or why there is none
    pub about: String,
    /// the cells it takes
    pub cols: u16,
    pub rows: u16,
    way: Way,
    /// what is sent to the terminal
    png: Vec<u8>,
    /// for the blocks: a color for each quarter of a cell
    dots: Option<RgbaImage>,
    /// what is written, under the picture if there is one
    pub lines: Vec<Line<'static>>,
    /// there is something to show (and not only what is known of it)
    pub ready: bool,
}

#[derive(Default)]
struct State {
    busy: bool,
    wanted: Option<Want>,
    /// what is being looked at now
    doing: Option<Want>,
    kept: Vec<Arc<Picture>>,
}

#[derive(Default, Clone)]
pub struct Viewer {
    state: Arc<Mutex<State>>,
}

/// Is it the name of an image?
pub fn is_image(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, e)| matches!(e.to_ascii_lowercase().as_str(), "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp"))
}

/// The cells a picture of `w`x`h` takes, in at most `cols`x`rows`, as big as it is or smaller (a tiny one, bigger),
/// and its size in pixels there.
fn fit(w: u32, h: u32, cols: u16, rows: u16, cell: (u16, u16)) -> (u16, u16, u32, u32) {
    let (cw, ch) = (f64::from(cell.0.max(1)), f64::from(cell.1.max(1)));
    let (w, h) = (f64::from(w.max(1)), f64::from(h.max(1)));
    let room = (f64::from(cols) * cw / w).min(f64::from(rows) * ch / h);
    // (an icon of 16 pixels is not seen: whole times bigger, so that it stays sharp)
    let scale = if room >= 2.0 { room.floor().min((96.0 / w.max(h)).floor().max(1.0)) } else { room.min(1.0) };
    let (pw, ph) = ((w * scale).round().max(1.0), (h * scale).round().max(1.0));
    let cells = |p: f64, c: f64, most: u16| ((p / c).ceil() as u16).clamp(1, most.max(1));
    (cells(pw, cw, cols), cells(ph, ch, rows), pw as u32, ph as u32)
}

impl Viewer {
    /// The picture asked for, or what is known of it. Looks for it in the background if it is not here.
    pub fn get(&self, want: &Want) -> Option<Arc<Picture>> {
        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(p) = st.kept.iter().find(|p| p.want == *want) {
            if p.ready {
                return Some(p.clone());
            }
        }
        // (what is asked for already is not asked for again: that would stop it)
        st.wanted = (st.doing.as_ref() != Some(want)).then(|| want.clone());
        if !st.busy {
            st.busy = true;
            let state = self.state.clone();
            std::thread::spawn(move || work(&state));
        }
        st.kept.iter().find(|p| p.want == *want).cloned()
    }

    #[cfg(test)]
    fn wait(&self, want: &Want) -> Arc<Picture> {
        for _ in 0..500 {
            match self.get(want) {
                Some(p) if p.ready => return p,
                _ => std::thread::sleep(std::time::Duration::from_millis(10)),
            }
        }
        panic!("no picture")
    }
}

/// Make the pictures that are asked for, the last one always first, until there are no more.
fn work(state: &Mutex<State>) {
    loop {
        let want = {
            let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
            match st.wanted.take() {
                Some(w) => {
                    st.doing = Some(w.clone());
                    w
                }
                None => {
                    st.busy = false;
                    st.doing = None;
                    return;
                }
            }
        };
        let put = |p: Picture| {
            let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
            st.kept.retain(|k| k.want != p.want);
            st.kept.push(Arc::new(p));
            if st.kept.len() > KEPT {
                st.kept.remove(0);
            }
            drop(st);
            crate::wake::wake();
        };
        // (a broken file must not take the thread with it)
        let stopped = std::cell::Cell::new(false);
        let stop = || {
            stopped.set(stopped.get() || state.lock().unwrap_or_else(|e| e.into_inner()).wanted.is_some());
            stopped.get()
        };
        let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| make(&want, &put, &stop))).unwrap_or_else(|_| Err("it cannot be read".into()));
        // (left half-way: it says nothing of the file)
        if stopped.get() {
            continue;
        }
        put(made.unwrap_or_else(|about| Picture { want, id: 0, about, cols: 0, rows: 0, way: Way::Blocks, png: Vec::new(), dots: None, lines: Vec::new(), ready: true }));
    }
}

fn next_id() -> u32 {
    use std::sync::atomic::{AtomicU32, Ordering};
    static NEXT: AtomicU32 = AtomicU32::new(0);
    // (three bytes, the color of the characters; other programs of the same terminal have their own)
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    ((std::process::id() & 0xfff) << 12 | (n & 0xfff)).max(1)
}

fn make(want: &Want, early: &dyn Fn(Picture), stop: &dyn Fn() -> bool) -> Result<Picture, String> {
    let is_picture = is_image(&want.path.to_string_lossy());
    if is_picture && want.setting != Pictures::Off {
        return image_file(want, early);
    }
    let way = way(want.setting);
    let cell = (u32::from(want.cell.0.max(1)), u32::from(want.cell.1.max(1)));
    // (what is written under a picture has its room)
    let rows = want.rows.saturating_sub(3).max(4);
    let ask = crate::peek::Ask {
        path: &want.path,
        cols: usize::from(want.text.0),
        rows: usize::from(want.text.1),
        full: want.full,
        // (its pictures are off: nothing is shown of it)
        kinds: if is_picture { 0 } else { want.kinds },
        secrets: want.secrets,
        sharp: way != Way::Blocks,
        pictures: want.setting != Pictures::Off,
        pixels: (u32::from(want.cols) * cell.0, u32::from(rows) * cell.1),
        stop,
    };
    let Some(found) = crate::peek::look(&ask)? else { return Err(String::new()) };
    match found.image {
        Some(img) => placed(&Want { rows, ..want.clone() }, img, found.about, found.lines).map(|p| Picture { want: want.clone(), ..p }),
        None => Ok(Picture { want: want.clone(), id: next_id(), about: found.about, cols: 0, rows: 0, way: Way::Blocks, png: Vec::new(), dots: None, lines: found.lines, ready: true }),
    }
}

/// An image, that says its size before it is read.
fn image_file(want: &Want, early: &dyn Fn(Picture)) -> Result<Picture, String> {
    let meta = std::fs::metadata(&want.path).map_err(|_| "it is not there".to_string())?;
    if !meta.is_file() {
        return Err("not a file".into());
    }
    let size = crate::impact::bytes(meta.len());
    if meta.len() > MOST_BYTES {
        return Err(format!("too big to show · {size}"));
    }
    let bad = |_| "not an image that can be read".to_string();
    let mut reader = ImageReader::open(&want.path).map_err(|_| "cannot be read".to_string())?.with_guessed_format().map_err(|_| "cannot be read".to_string())?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(512 << 20);
    reader.limits(limits);
    let kind = reader.format().map(|f| format!("{f:?}").to_uppercase()).unwrap_or_default();
    let mut decoder = reader.into_decoder().map_err(bad)?;
    let turned = decoder.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    let (mut w, mut h) = decoder.dimensions();
    use image::metadata::Orientation as O;
    if matches!(turned, O::Rotate90 | O::Rotate270 | O::Rotate90FlipH | O::Rotate270FlipH) {
        std::mem::swap(&mut w, &mut h);
    }
    let about = format!("{w}×{h} · {kind} · {size}");
    let (cols, rows, ..) = fit(w, h, want.cols, want.rows, want.cell);
    // its place and its size are known at once: a big one takes a moment more
    early(Picture { want: want.clone(), id: next_id(), about: about.clone(), cols, rows, way: way(want.setting), png: Vec::new(), dots: None, lines: Vec::new(), ready: false });
    let mut img = DynamicImage::from_decoder(decoder).map_err(bad)?;
    img.apply_orientation(turned);
    placed(want, img, about, Vec::new())
}

/// The picture in its cells, ready for the terminal.
fn placed(want: &Want, img: DynamicImage, about: String, lines: Vec<Line<'static>>) -> Result<Picture, String> {
    let (w, h) = (img.width(), img.height());
    let (cols, rows, pw, ph) = fit(w, h, want.cols, want.rows, want.cell);
    let way = way(want.setting);
    let of = |ready: bool, png: Vec<u8>, dots: Option<RgbaImage>| Picture { want: want.clone(), id: next_id(), about, cols, rows, way, png, dots, lines, ready };
    let (cw, ch) = (u32::from(want.cell.0.max(1)), u32::from(want.cell.1.max(1)));
    let (box_w, box_h) = (u32::from(cols) * cw, u32::from(rows) * ch);
    // in the middle of its cells, with its own proportions
    let small = if pw >= w { img.resize_exact(pw, ph, image::imageops::FilterType::Nearest) } else { shrink(&img, pw, ph) }.to_rgba8();
    let mut canvas = RgbaImage::new(box_w, box_h);
    let (left, top) = ((box_w - pw.min(box_w)) / 2, (box_h - ph.min(box_h)) / 2);
    let square = (ch / 3).max(3);
    for (x, y, p) in small.enumerate_pixels() {
        if x + left < box_w && y + top < box_h {
            canvas.put_pixel(x + left, y + top, on_squares(*p, x / square + y / square));
        }
    }
    if way == Way::Blocks {
        // (its own edges fall on whole quarters of a cell: mixed with the nothing around them they would be dark)
        let (all_w, all_h) = (u32::from(cols) * 2, u32::from(rows) * 2);
        let quarters = |p: u32, cell: u32, most: u32| ((f64::from(p) * 2.0 / f64::from(cell)).round() as u32).clamp(1, most);
        let (dw, dh) = (quarters(pw, cw, all_w), quarters(ph, ch, all_h));
        let own = image::imageops::crop_imm(&canvas, left, top, pw.min(box_w), ph.min(box_h)).to_image();
        let mut dots = RgbaImage::new(all_w, all_h);
        image::imageops::replace(&mut dots, &image::imageops::resize(&own, dw, dh, image::imageops::FilterType::Triangle), i64::from((all_w - dw) / 2), i64::from((all_h - dh) / 2));
        return Ok(of(true, Vec::new(), Some(dots)));
    }
    let mut png = Vec::new();
    DynamicImage::ImageRgba8(canvas).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).map_err(|_| "it cannot be drawn".to_string())?;
    Ok(of(true, png, None))
}

/// A lot smaller first the quick way, and then well.
fn shrink(img: &DynamicImage, w: u32, h: u32) -> DynamicImage {
    let near = if img.width() > w * 4 && img.height() > h * 4 { Some(img.thumbnail_exact(w * 2, h * 2)) } else { None };
    near.as_ref().unwrap_or(img).resize_exact(w, h, image::imageops::FilterType::CatmullRom)
}

/// What can be seen through is over grey squares, so that a dark drawing is seen on a dark terminal.
fn on_squares(p: Rgba<u8>, square: u32) -> Rgba<u8> {
    let a = u32::from(p[3]);
    if a == 255 {
        return p;
    }
    let under = if square.is_multiple_of(2) { 118 } else { 142 };
    let mix = |c: u8| ((u32::from(c) * a + under * (255 - a)) / 255) as u8;
    Rgba([mix(p[0]), mix(p[1]), mix(p[2]), 255])
}

/// The marks that say which row and column of the picture a cell is (`rowcolumn-diacritics.txt` of kitty).
const MARKS: [char; 100] = [
    '\u{0305}', '\u{030d}', '\u{030e}', '\u{0310}', '\u{0312}', '\u{033d}', '\u{033e}', '\u{033f}', '\u{0346}', '\u{034a}',
    '\u{034b}', '\u{034c}', '\u{0350}', '\u{0351}', '\u{0352}', '\u{0357}', '\u{035b}', '\u{0363}', '\u{0364}', '\u{0365}',
    '\u{0366}', '\u{0367}', '\u{0368}', '\u{0369}', '\u{036a}', '\u{036b}', '\u{036c}', '\u{036d}', '\u{036e}', '\u{036f}',
    '\u{0483}', '\u{0484}', '\u{0485}', '\u{0486}', '\u{0487}', '\u{0592}', '\u{0593}', '\u{0594}', '\u{0595}', '\u{0597}',
    '\u{0598}', '\u{0599}', '\u{059c}', '\u{059d}', '\u{059e}', '\u{059f}', '\u{05a0}', '\u{05a1}', '\u{05a8}', '\u{05a9}',
    '\u{05ab}', '\u{05ac}', '\u{05af}', '\u{05c4}', '\u{0610}', '\u{0611}', '\u{0612}', '\u{0613}', '\u{0614}', '\u{0615}',
    '\u{0616}', '\u{0617}', '\u{0657}', '\u{0658}', '\u{0659}', '\u{065a}', '\u{065b}', '\u{065d}', '\u{065e}', '\u{06d6}',
    '\u{06d7}', '\u{06d8}', '\u{06d9}', '\u{06da}', '\u{06db}', '\u{06dc}', '\u{06df}', '\u{06e0}', '\u{06e1}', '\u{06e2}',
    '\u{06e4}', '\u{06e7}', '\u{06e8}', '\u{06eb}', '\u{06ec}', '\u{0730}', '\u{0732}', '\u{0733}', '\u{0735}', '\u{0736}',
    '\u{073a}', '\u{073d}', '\u{073f}', '\u{0740}', '\u{0741}', '\u{0743}', '\u{0745}', '\u{0747}', '\u{0749}', '\u{074a}',
];

/// The most columns and rows a picture may take.
pub const MOST: u16 = MARKS.len() as u16;

/// A command for the terminal, through tmux if it is there.
fn command(text: &str, tmux: bool) -> Vec<u8> {
    if tmux { format!("\x1bPtmux;{}\x1b\\", text.replace('\x1b', "\x1b\x1b")).into_bytes() } else { text.as_bytes().to_vec() }
}

/// Take a picture out of the terminal.
pub fn forget(id: u32, tmux: bool) -> Vec<u8> {
    command(&format!("\x1b_Ga=d,d=I,i={id},q=2\x1b\\"), tmux)
}

impl Picture {
    /// The columns of what is written.
    pub fn text_cols(&self) -> u16 {
        self.lines.iter().map(Line::width).max().unwrap_or(0) as u16
    }

    /// Of files like this one nothing is shown.
    pub fn is_nothing(&self) -> bool {
        self.ready && self.cols == 0 && self.lines.is_empty() && self.about.is_empty()
    }

    /// What has to be sent before its characters are written: (what, through tmux).
    pub fn to_send(&self) -> Option<(Vec<u8>, bool)> {
        let Way::Kitty { tmux } = self.way else { return None };
        if !self.ready || self.png.is_empty() {
            return None;
        }
        let data = crate::selection::base64(&self.png);
        let mut out = Vec::with_capacity(data.len() + data.len() / 50 + 100);
        let chunks: Vec<&[u8]> = data.as_bytes().chunks(4096).collect();
        for (i, c) in chunks.iter().enumerate() {
            let more = u8::from(i + 1 < chunks.len());
            let head = if i == 0 { format!("a=T,U=1,f=100,i={},c={},r={},q=2,m={more}", self.id, self.cols, self.rows) } else { format!("q=2,m={more}") };
            out.extend(command(&format!("\x1b_G{head};{}\x1b\\", String::from_utf8_lossy(c)), tmux));
        }
        Some((out, tmux))
    }

    /// What has to be written after the cells, over them.
    pub fn to_write(&self, at: Rect) -> Option<Vec<u8>> {
        if self.way != Way::Iterm || !self.ready || self.png.is_empty() {
            return None;
        }
        let place = format!("\x1b7\x1b[{};{}H", at.y + 1, at.x + 1);
        Some(format!("{place}\x1b]1337;File=inline=1;size={};width={};height={};preserveAspectRatio=0;doNotMoveCursor=1:{}\x07\x1b8", self.png.len(), self.cols, self.rows, crate::selection::base64(&self.png)).into_bytes())
    }

    /// Its cells.
    pub fn draw(&self, at: Rect, buf: &mut Buffer) {
        let at = at.intersection(buf.area);
        for (y, x) in (0..at.height.min(self.rows)).flat_map(|y| (0..at.width.min(self.cols)).map(move |x| (y, x))) {
            let cell = &mut buf[(at.x + x, at.y + y)];
            match (self.way, &self.dots) {
                (_, Some(dots)) => {
                    let of = |dx: u32, dy: u32| dots.get_pixel(u32::from(x) * 2 + dx, u32::from(y) * 2 + dy).0;
                    let (sign, fg, bg) = quarters([of(0, 0), of(1, 0), of(0, 1), of(1, 1)]);
                    cell.set_symbol(sign);
                    let mut style = Style::reset();
                    style.fg = fg.or(style.fg);
                    style.bg = bg.or(style.bg);
                    cell.set_style(style);
                }
                (Way::Kitty { .. }, _) if self.ready && !self.png.is_empty() => {
                    cell.set_symbol(&format!("\u{10eeee}{}{}", MARKS[y as usize], MARKS[x as usize]));
                    let [_, r, g, b] = self.id.to_be_bytes();
                    cell.set_style(Style::reset().fg(Color::Rgb(r, g, b)));
                }
                _ => {}
            }
        }
    }
}

/// Four colors in a cell that has two: the sign that is nearest, and its colors. (What is not of the picture has no color.)
fn quarters(p: [[u8; 4]; 4]) -> (&'static str, Option<Color>, Option<Color>) {
    /// Which quarters the sign fills: upper left, upper right, lower left, lower right.
    const SIGNS: [(&str, [bool; 4]); 8] = [
        ("█", [true; 4]),
        ("▀", [true, true, false, false]),
        ("▌", [true, false, true, false]),
        ("▘", [true, false, false, false]),
        ("▝", [false, true, false, false]),
        ("▖", [false, false, true, false]),
        ("▗", [false, false, false, true]),
        ("▚", [true, false, false, true]),
    ];
    let seen = |c: &[u8; 4]| c[3] >= 128;
    if !p.iter().any(seen) {
        return (" ", None, None);
    }
    // at the edge of the picture: only what is of it
    if !p.iter().all(seen) {
        let on: Vec<bool> = p.iter().map(seen).collect();
        let sign = match on[..] {
            [true, true, false, false] => "▀",
            [false, false, true, true] => "▄",
            [true, false, true, false] => "▌",
            [false, true, false, true] => "▐",
            [true, false, false, false] => "▘",
            [false, true, false, false] => "▝",
            [false, false, true, false] => "▖",
            [false, false, false, true] => "▗",
            _ => "█",
        };
        let own: Vec<[u8; 4]> = p.into_iter().filter(|c| seen(c)).collect();
        return (sign, Some(color(mean(&own))), None);
    }
    let mut best = (f64::MAX, "█", [0.0; 3], [0.0; 3]);
    for (sign, fills) in SIGNS {
        let side = |on: bool| -> Vec<[u8; 4]> { (0..4).filter(|&i| fills[i] == on).map(|i| p[i]).collect() };
        let (front, back) = (side(true), side(false));
        let (f, b) = (mean(&front), if back.is_empty() { [0.0; 3] } else { mean(&back) });
        let off = |of: &[[u8; 4]], m: [f64; 3]| of.iter().map(|c| (0..3).map(|k| (f64::from(c[k]) - m[k]).powi(2)).sum::<f64>()).sum::<f64>();
        let e = off(&front, f) + off(&back, b);
        // (the simple ones unless another is really better: less noise)
        if e + 1.0 < best.0 {
            best = (e, sign, f, b);
        }
    }
    let (_, sign, f, b) = best;
    (sign, Some(color(f)), (sign != "█").then(|| color(b)))
}

fn mean(of: &[[u8; 4]]) -> [f64; 3] {
    let n = of.len().max(1) as f64;
    [0, 1, 2].map(|k| of.iter().map(|c| f64::from(c[k])).sum::<f64>() / n)
}

/// A color of the picture, or the nearest of the 256 where there are no more.
fn color(c: [f64; 3]) -> Color {
    static ALL: OnceLock<bool> = OnceLock::new();
    let [r, g, b] = c.map(|v| v.round().clamp(0.0, 255.0) as u8);
    if *ALL.get_or_init(|| !matches!(std::env::var("TERM").as_deref(), Ok("linux" | "xterm" | "screen")) || std::env::var("COLORTERM").is_ok_and(|v| v == "truecolor" || v == "24bit")) {
        return Color::Rgb(r, g, b);
    }
    let step = |v: u8| if v < 48 { 0u8 } else if v < 115 { 1 } else { (v - 35) / 40 };
    Color::Indexed(16 + 36 * step(r) + 6 * step(g) + step(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_each_terminal_does() {
        let of = |pairs: &'static [(&'static str, &'static str)], tmux: bool, outside: Option<&str>| way_of(&move |k| pairs.iter().find(|p| p.0 == k).map_or(String::new(), |p| p.1.to_string()), tmux, outside);
        assert_eq!(of(&[("TERM", "xterm-kitty")], false, None), Way::Kitty { tmux: false });
        assert_eq!(of(&[("TERM", "xterm-ghostty")], false, None), Way::Kitty { tmux: false });
        assert_eq!(of(&[("TERM_PROGRAM", "WezTerm"), ("TERM", "xterm-256color")], false, None), Way::Iterm);
        assert_eq!(of(&[("TERM", "xterm-256color")], false, None), Way::Blocks);
        assert_eq!(of(&[("TERM", "tmux-256color")], true, Some("xterm-kitty")), Way::Kitty { tmux: true });
        assert_eq!(of(&[("TERM", "tmux-256color"), ("KITTY_WINDOW_ID", "1")], true, None), Way::Blocks);
    }

    #[test]
    fn it_keeps_its_proportions() {
        // a cell of 10x20: 40x14 cells are 400x280 pixels
        assert_eq!(fit(1920, 1080, 40, 14, (10, 20)), (40, 12, 400, 225));
        assert_eq!(fit(1000, 4000, 40, 14, (10, 20)), (7, 14, 70, 280));
        assert_eq!(fit(100, 100, 40, 14, (10, 20)), (10, 5, 100, 100));
        assert_eq!(fit(16, 16, 40, 14, (10, 20)), (10, 5, 96, 96));
        assert_eq!(fit(10000, 1, 40, 14, (10, 20)), (40, 1, 400, 1));
    }

    #[test]
    fn a_file_becomes_a_picture() {
        let dir = std::env::temp_dir().join(format!("brash-picture-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a b.png");
        RgbaImage::from_fn(200, 100, |x, _| if x < 100 { Rgba([255, 0, 0, 255]) } else { Rgba([0, 0, 255, 255]) }).save(&path).unwrap();
        let want = Want { path: path.clone(), cols: 20, rows: 10, cell: (10, 20), setting: Pictures::Blocks, text: (40, 10), kinds: 0, secrets: false, full: false, stamp: None };
        let v = Viewer::default();
        let p = v.wait(&want);
        assert!(p.about.starts_with("200×100 · PNG"), "{}", p.about);
        assert_eq!((p.cols, p.rows), (20, 5));
        let mut buf = Buffer::empty(Rect::new(0, 0, 30, 12));
        p.draw(Rect::new(2, 1, 20, 5), &mut buf);
        assert_eq!(buf[(2, 1)].fg, Color::Rgb(255, 0, 0));
        assert_eq!(buf[(21, 5)].fg, Color::Rgb(0, 0, 255));
        // for kitty it is sent in pieces, and its cells say which part they are
        let p = v.wait(&Want { setting: Pictures::Kitty, ..want.clone() });
        let sent = String::from_utf8(p.to_send().unwrap().0).unwrap();
        assert!(sent.contains(&format!("a=T,U=1,f=100,i={},c=20,r=5,q=2", p.id)), "{}", &sent[..80]);
        p.draw(Rect::new(0, 0, 20, 5), &mut buf);
        assert_eq!(buf[(1, 2)].symbol(), "\u{10eeee}\u{30e}\u{30d}");
        // what is not an image says so
        std::fs::write(dir.join("no.png"), "hello").unwrap();
        let p = v.wait(&Want { path: dir.join("no.png"), ..want });
        assert_eq!((p.cols, p.about.as_str()), (0, "not an image that can be read"));
        assert_eq!(crate::peek::path_of("--in=a\\ b.png", dir.to_str().unwrap()), Some(path));
        assert_eq!(crate::peek::path_of("nowhere.txt", "/"), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn four_colors_in_a_cell() {
        let (r, b, none) = ([255, 0, 0, 255], [0, 0, 255, 255], [0; 4]);
        assert_eq!(quarters([r, r, b, b]), ("▀", Some(Color::Rgb(255, 0, 0)), Some(Color::Rgb(0, 0, 255))));
        assert_eq!(quarters([r, b, b, r]).0, "▚");
        assert_eq!(quarters([r; 4]).0, "█".to_string());
        assert_eq!(quarters([none, none, r, r]), ("▄", Some(Color::Rgb(255, 0, 0)), None));
        assert_eq!(quarters([none; 4]).0, " ");
    }
}

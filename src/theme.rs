//! Color themes for brash's own UI (diamonds, lines, status marks, paths, git branch...).
//!
//! Choose one with `theme = "dracula"` in `[style]`. Besides the built-in themes you can
//! write your own as `NAME.theme` files in the config directory (next to `brash.conf`, or
//! in a `themes/` folder there): see `brash --dump-theme dracula` for a complete example.
//! Colors are stored as RGB; on terminals without true color they are mapped to the
//! nearest color of the 256-color palette.

use ratatui::style::Color;
use std::path::{Path, PathBuf};
use std::sync::{RwLock};

use crate::prompt::GitState;

/// The colors the UI uses, by role.
#[derive(Clone, Copy)]
pub struct Colors {
    pub accent: Color,
    #[allow(dead_code)] // still a theme key: the other path colors follow it
    pub path: Color,
    pub branch: Color,
    pub success: Color,
    pub error: Color,
    pub warn: Color,
    /// horizontal lines
    pub border: Color,
    pub git_clean: Color,
    pub git_modified: Color,
    pub git_staged: Color,
    pub git_both: Color,
    /// colors of the prompt tokens, in `TOKEN_KEYS` order
    pub tok: [Color; TOKEN_KEYS.len()],
    /// colors of the extra keys (`EXT_KEYS` order), already resolved: their own, or the
    /// group's; `None` = the terminal's color
    pub ext: [Option<Color>; EXT_KEYS.len()],
}

impl Colors {
    /// Color of a prompt token's role (`None`: literal text, the terminal's own color).
    ///
    /// The role names the theme key it uses (`Role::theme_color`); the key is either one of
    /// the token colors or one of the extra keys.
    pub fn role(&self, role: crate::prompt::Role) -> Option<Color> {
        if let crate::prompt::Role::Git(s) = role {
            return Some(self.git(s));
        }
        self.by_key(role.theme_color())
    }

    /// The color of a theme key by its name (`None`: the terminal's own).
    pub fn by_key(&self, key: &str) -> Option<Color> {
        if let Some(i) = TOKEN_KEYS.iter().position(|k| *k == key) {
            return Some(self.tok[i]);
        }
        EXT_KEYS.iter().position(|(k, _)| *k == key).and_then(|i| self.ext[i])
    }

    /// These colors, `t` of the way (0 to 1) to `other`: the ones that are exact colors are mixed,
    /// the terminal's own change over at the half.
    pub fn blend(&self, other: &Colors, t: f32) -> Colors {
        let m = |a: Color, b: Color| crate::look::mix(a, b, t);
        let mut out = *self;
        out.accent = m(self.accent, other.accent);
        out.path = m(self.path, other.path);
        out.branch = m(self.branch, other.branch);
        out.success = m(self.success, other.success);
        out.error = m(self.error, other.error);
        out.warn = m(self.warn, other.warn);
        out.border = m(self.border, other.border);
        out.git_clean = m(self.git_clean, other.git_clean);
        out.git_modified = m(self.git_modified, other.git_modified);
        out.git_staged = m(self.git_staged, other.git_staged);
        out.git_both = m(self.git_both, other.git_both);
        for i in 0..out.tok.len() {
            out.tok[i] = m(self.tok[i], other.tok[i]);
        }
        for i in 0..out.ext.len() {
            out.ext[i] = match (self.ext[i], other.ext[i]) {
                (Some(a), Some(b)) => Some(m(a, b)),
                (a, b) => if t < 0.5 { a } else { b },
            };
        }
        out
    }

    /// Color of the git branch for a repository state.
    pub fn git(&self, state: GitState) -> Color {
        match state {
            GitState::Unknown => self.branch,
            GitState::Clean => self.git_clean,
            GitState::Modified => self.git_modified,
            GitState::Staged => self.git_staged,
            GitState::Both => self.git_both,
        }
    }
}

// ── color specs ─────────────────────────────────────────────────────────────

/// A color as written in a theme: `#rrggbb`, a palette number 0-255 or an ANSI name.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Spec {
    Rgb(u32),
    Ansi(Color),
    Index(u8),
}

/// ANSI color names accepted in theme files (the first name of each color is the one
/// `--dump-theme` writes).
const ANSI_NAMES: &[(&str, Color, u32)] = &[
    ("black", Color::Black, 0x000000),
    ("red", Color::Red, 0xcd0000),
    ("green", Color::Green, 0x00cd00),
    ("yellow", Color::Yellow, 0xcdcd00),
    ("blue", Color::Blue, 0x0000ee),
    ("magenta", Color::Magenta, 0xcd00cd),
    ("cyan", Color::Cyan, 0x00cdcd),
    ("gray", Color::Gray, 0xe5e5e5),
    ("dark-gray", Color::DarkGray, 0x7f7f7f),
    ("bright-red", Color::LightRed, 0xff0000),
    ("bright-green", Color::LightGreen, 0x00ff00),
    ("bright-yellow", Color::LightYellow, 0xffff00),
    ("bright-blue", Color::LightBlue, 0x5c5cff),
    ("bright-magenta", Color::LightMagenta, 0xff00ff),
    ("bright-cyan", Color::LightCyan, 0x00ffff),
    ("bright-white", Color::White, 0xffffff),
];

/// Extra spellings of the ANSI names.
const ANSI_ALIASES: &[(&str, &str)] = &[
    ("white", "gray"),
    ("grey", "gray"),
    ("dark-grey", "dark-gray"),
    ("bright-black", "dark-gray"),
    ("light-black", "dark-gray"),
    ("light-red", "bright-red"),
    ("light-green", "bright-green"),
    ("light-yellow", "bright-yellow"),
    ("light-blue", "bright-blue"),
    ("light-magenta", "bright-magenta"),
    ("light-cyan", "bright-cyan"),
    ("light-white", "bright-white"),
];

/// Parse a color: `#rrggbb`, `#rgb`, a palette number `0`..`255`, or an ANSI name.
pub fn parse_color(s: &str) -> Option<Spec> {
    let s = s.trim().to_lowercase();
    if let Some(hex) = s.strip_prefix('#') {
        let v = |t: &str| u32::from_str_radix(t, 16).ok();
        return match hex.len() {
            6 => Some(Spec::Rgb(v(hex)?)),
            3 => {
                let (r, g, b) = (v(&hex[0..1])? * 17, v(&hex[1..2])? * 17, v(&hex[2..3])? * 17);
                Some(Spec::Rgb((r << 16) | (g << 8) | b))
            }
            _ => None,
        };
    }
    if !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) {
        return s.parse::<u8>().ok().map(Spec::Index);
    }
    let name = ANSI_ALIASES.iter().find(|(a, _)| *a == s).map_or(s.as_str(), |(_, n)| *n);
    ANSI_NAMES.iter().find(|(n, _, _)| *n == name).map(|(_, c, _)| Spec::Ansi(*c))
}

fn spec_to_string(s: Spec) -> String {
    match s {
        Spec::Rgb(h) => format!("#{:06x}", h),
        Spec::Index(n) => n.to_string(),
        Spec::Ansi(c) => ANSI_NAMES
            .iter()
            .find(|(_, k, _)| *k == c)
            .map_or("default".to_string(), |(n, _, _)| n.to_string()),
    }
}

/// Approximate RGB of a spec (used to derive the logo's shades).
pub(crate) fn spec_rgb(s: Spec) -> u32 {
    match s {
        Spec::Rgb(h) => h,
        Spec::Ansi(c) => ANSI_NAMES.iter().find(|(_, k, _)| *k == c).map_or(0x808080, |(_, _, rgb)| *rgb),
        Spec::Index(n) if (n as usize) < 16 => ANSI_NAMES.get(n as usize % 16).map_or(0x808080, |t| t.2),
        Spec::Index(n) if n >= 232 => {
            let v = 8 + 10 * (n as u32 - 232);
            (v << 16) | (v << 8) | v
        }
        Spec::Index(n) => {
            let i = n as u32 - 16;
            let lv = |x: u32| if x == 0 { 0 } else { 55 + 40 * x };
            (lv(i / 36) << 16) | (lv((i / 6) % 6) << 8) | lv(i % 6)
        }
    }
}

// ── theme definitions ───────────────────────────────────────────────────────

/// All the colors of a theme.
#[derive(Clone, Debug, PartialEq)]
pub struct Def {
    pub accent: Spec,
    pub path: Spec,
    pub branch: Spec,
    pub success: Spec,
    pub error: Spec,
    pub warn: Spec,
    pub line: Spec,
    pub logo: Spec,
    pub clean: Spec,
    pub modified: Spec,
    pub staged: Spec,
    pub staged_modified: Spec,
    /// colors of the prompt tokens, in `TOKEN_KEYS` order
    pub tok: [Spec; TOKEN_KEYS.len()],
    /// the extra keys (`EXT_KEYS` order): `None` follows the group's color
    pub ext: [Option<Spec>; EXT_KEYS.len()],
}

/// (section, key, what it colors) for every color of a theme file.
pub const KEYS: &[(&str, &str, &str)] = &[
    ("colors", "accent", "the diamond and the arrow before each command, the selected completion"),
    ("colors", "path", "the working directory (the other path colors follow it)"),
    ("colors", "branch", "the git branch while its state is not known yet (see [git] below)"),
    ("colors", "success", "the check mark after a command that worked"),
    ("colors", "error", "\"exit N\" after a failed command"),
    ("colors", "warn", "the spinner while a command runs"),
    ("colors", "line", "the horizontal lines of the command bar"),
    ("colors", "logo", "base color of the built-in logo (its edges and highlights are shades of it)"),
    ("git", "clean", "branch color when the working tree is 100% clean"),
    ("git", "modified", "branch color with changed files that are not staged (new untracked files count too)"),
    ("git", "staged", "branch color with staged files, not committed, and nothing else changed"),
    ("git", "staged_modified", "branch color with staged files AND more changes not staged"),
    ("git", "ahead_behind", "\\b  commits ahead and behind the upstream, `↑2↓1` (follows branch)"),
    ("git", "staged_count", "\\S  how many files are staged, `+3` (follows staged)"),
    ("git", "changed_count", "\\C  how many files are changed and not staged, `~2` (follows modified)"),
    ("git", "untracked_count", "\\U  how many files are untracked, `?1` (follows modified)"),
    ("git", "stash", "\\Z  how many stashes, `≡1` (follows branch)"),
    ("git", "operation", "\\O  the operation in progress: rebase 2/5, merge... (follows error)"),
    ("git", "repo", "\\N  the name of the repository (follows path)"),
    ("git", "repo_path", "\\f  where you are inside the repository (follows dir)"),
    ("git", "tag", "\\L  the nearest tag, `v1.2-3-g5c3d8e2` (follows branch)"),
    ("git", "remote", "\\o  the remote, `github.com/user/repo` (follows dir)"),
    ("prompt", "user", "\\u  the user name"),
    ("prompt", "host", "\\h \\H  the host name"),
    ("prompt", "cwd", "\\w  the current directory, whole path"),
    ("prompt", "dir", "\\W  the current directory, last component"),
    ("prompt", "symbol", "\\$  the $ of a normal user"),
    ("prompt", "root", "\\$  the # when you are root"),
    ("prompt", "shell", "\\s  the shell name"),
    ("prompt", "version", "\\v \\V  the brash version"),
    ("prompt", "jobs", "\\j  the number of jobs"),
    ("prompt", "tty", "\\l  the terminal name"),
    ("prompt", "number", "\\! \\#  the history / command number"),
    ("prompt", "time", "\\t \\T \\@ \\A  the time"),
    ("prompt", "date", "\\d \\D{fmt}  the date"),
    ("prompt", "ip", "\\i  the private IP address"),
    ("prompt", "ip_public", "\\I  the public IP address"),
    ("prompt", "host_full", "\\H  the full host name (follows host)"),
    ("prompt", "version_full", "\\V  the brash version (follows version)"),
    ("prompt", "history", "\\!  the history number (follows number)"),
    ("prompt", "time_12", "\\T  the 12-hour time (follows time)"),
    ("prompt", "time_ampm", "\\@  the 12-hour time with am/pm (follows time)"),
    ("prompt", "time_short", "\\A  the 24-hour time without seconds (follows time)"),
    ("prompt", "date_format", "\\D{fmt}  a date with your own format (follows date)"),
    ("prompt", "variable", "$NAME ${NAME}  the value of an environment variable (\"none\": terminal color)"),
    ("prompt", "text", "the text of a prompt (and of the logo) that is not a token: labels, brackets, spaces (\"none\": terminal color)"),
    ("prompt", "input", "the command you type in the bar (follows text)"),
    ("prompt", "preview", "the faint rest of the command that Tab would complete, unless command_preview = 0 (a gray of the theme)"),
    ("prompt", "sudo", "the text of a command that starts with `sudo`, as you type it and in the line printed when it runs (\"none\": the usual color)"),
    ("prompt", "sudo_bg", "the background of a command that starts with `sudo`, same places (\"none\": no background)"),
    ("prompt", "command", "\\c  the command in the line printed when it runs (\"none\": dim)"),
    ("prompt", "mark", "\\m  the ◆ mark (follows accent)"),
    ("prompt", "arrow", "\\M  the ❯ arrow (follows accent)"),
    ("prompt", "memory", "\\F  memory in use out of the total, `3.2G/15.5G` (follows tty)"),
    ("prompt", "cpus", "\\Q  how many processors the machine has (follows uptime)"),
    ("prompt", "cpu", "\\P  how busy the processors are, `12%` (follows warn)"),
    ("prompt", "load", "\\q  the load average of the last minute, `0.42` (follows cpu)"),
    ("prompt", "temp", "\\J  how hot the machine is, `54°C` (follows cpu)"),
    ("prompt", "net", "\\Y  network traffic per second, `↓1.2M ↑30K` (follows ip)"),
    ("prompt", "graph", "\\X  the small graphs, `▁▂▅▇` (follows cpu)"),
    ("prompt", "result_ok", "\\K  the check mark ✓ in the line printed when a command ends (follows success)"),
    ("prompt", "result_fail", "\\K  the \"✗ exit N\" of a command that failed, in that line (follows error)"),
    ("prompt", "result_time", "\\R  how long the command took, in that line (\"none\": dim)"),
    ("prompt", "exit_ok", "\\?  the exit code of the last command when it worked (follows success)"),
    ("prompt", "exit_fail", "\\?  and \\E  the exit code when it failed (follows error)"),
    ("prompt", "duration", "\\R  how long the last command took (follows warn)"),
    ("prompt", "path_short", "\\p  the directory abbreviated, `~/r/brash` (follows cwd)"),
    ("prompt", "pyenv", "\\y  the active Python environment (follows shell)"),
    ("prompt", "ssh", "\\z  `ssh` inside an SSH session (follows warn)"),
    ("prompt", "battery", "\\B  the battery, `87%` (follows success)"),
    ("prompt", "battery_low", "\\B  the battery when it is low and not charging (follows error)"),
    ("prompt", "uptime", "\\k  how long the machine has been on, `3d4h` (follows version)"),
    ("prompt", "segment", "\\x{name}  the output of a [segments] command (\"none\": terminal color)"),
];

/// Keys that have their own color only if you set one: otherwise they follow the color of
/// their group (the second field; "" = no color, the terminal's own). In a theme file
/// `"none"` or `"inherit"` goes back to that.
pub const EXT_KEYS: [(&str, &str); 46] = [
    ("host_full", "host"),
    ("version_full", "version"),
    ("history", "number"),
    ("time_12", "time"),
    ("time_ampm", "time"),
    ("time_short", "time"),
    ("date_format", "date"),
    ("variable", ""),
    ("text", ""),
    ("command", ""),
    ("mark", "accent"),
    ("arrow", "accent"),
    ("exit_ok", "success"),
    ("exit_fail", "error"),
    ("duration", "warn"),
    ("path_short", "cwd"),
    ("ahead_behind", "branch"),
    ("staged_count", "staged"),
    ("changed_count", "modified"),
    ("untracked_count", "modified"),
    ("stash", "branch"),
    ("operation", "error"),
    ("repo", "path"),
    ("repo_path", "dir"),
    ("tag", "branch"),
    ("remote", "dir"),
    ("pyenv", "shell"),
    ("ssh", "warn"),
    ("battery", "success"),
    ("battery_low", "error"),
    ("uptime", "version"),
    ("segment", ""),
    ("result_ok", "success"),
    ("result_fail", "error"),
    ("result_time", ""),
    ("memory", "tty"),
    ("cpus", "uptime"),
    ("cpu", "warn"),
    ("load", "cpu"),
    ("temp", "cpu"),
    ("net", "ip"),
    ("graph", "cpu"),
    ("input", "text"),
    ("preview", "line"),
    ("sudo", ""),
    ("sudo_bg", ""),
];

/// The `[prompt]` keys: one color per prompt token, in this order.
pub const TOKEN_KEYS: [&str; 15] = [
    "user", "host", "cwd", "dir", "symbol", "root", "shell", "version", "jobs", "tty", "number",
    "time", "date", "ip", "ip_public",
];

impl Def {
    fn slot(&mut self, key: &str) -> Option<&mut Spec> {
        Some(match key {
            "accent" => &mut self.accent,
            "path" => &mut self.path,
            "branch" => &mut self.branch,
            "success" => &mut self.success,
            "error" => &mut self.error,
            "warn" => &mut self.warn,
            "line" => &mut self.line,
            "logo" => &mut self.logo,
            "clean" => &mut self.clean,
            "modified" => &mut self.modified,
            "staged" => &mut self.staged,
            "staged_modified" => &mut self.staged_modified,
            k => {
                let i = TOKEN_KEYS.iter().position(|t| *t == k)?;
                &mut self.tok[i]
            }
        })
    }

    /// The color of a key. For the extra keys, the one that applies: their own or the
    /// group's (`None` when they follow the terminal's color).
    pub fn get(&self, key: &str) -> Option<Spec> {
        if let Some(i) = EXT_KEYS.iter().position(|(k, _)| *k == key) {
            return self.ext[i].or_else(|| self.get(EXT_KEYS[i].1));
        }
        let mut c = self.clone();
        c.slot(key).map(|s| *s)
    }

    /// Only the color written for an extra key (`None` = follows its group).
    pub fn explicit(&self, key: &str) -> Option<Spec> {
        let i = EXT_KEYS.iter().position(|(k, _)| *k == key)?;
        self.ext[i]
    }

    pub fn set(&mut self, key: &str, v: Spec) -> bool {
        if let Some(i) = EXT_KEYS.iter().position(|(k, _)| *k == key) {
            self.ext[i] = Some(v);
            return true;
        }
        match self.slot(key) {
            Some(s) => {
                *s = v;
                true
            }
            None => false,
        }
    }

    /// Make an extra key follow its group again. False if `key` is not an extra key.
    pub fn unset(&mut self, key: &str) -> bool {
        match EXT_KEYS.iter().position(|(k, _)| *k == key) {
            Some(i) => {
                self.ext[i] = None;
                true
            }
            None => false,
        }
    }
}

/// The terminal's own 16 colors (`theme = "terminal"`).
fn terminal_def() -> Def {
    let mut d = Def {
        accent: Spec::Ansi(Color::Cyan),
        path: Spec::Ansi(Color::Cyan),
        branch: Spec::Ansi(Color::Yellow),
        success: Spec::Ansi(Color::Green),
        error: Spec::Ansi(Color::Red),
        warn: Spec::Ansi(Color::Yellow),
        line: Spec::Ansi(Color::DarkGray),
        logo: Spec::Ansi(Color::Cyan),
        clean: Spec::Ansi(Color::Green),
        modified: Spec::Ansi(Color::Yellow),
        staged: Spec::Ansi(Color::Cyan),
        staged_modified: Spec::Ansi(Color::Red),
        tok: [
            Spec::Ansi(Color::Green),        // user
            Spec::Ansi(Color::Magenta),      // host
            Spec::Ansi(Color::Cyan),         // cwd
            Spec::Ansi(Color::LightCyan),    // dir
            Spec::Ansi(Color::LightBlue),    // symbol
            Spec::Ansi(Color::Red),          // root
            Spec::Ansi(Color::LightMagenta), // shell
            Spec::Ansi(Color::Gray),         // version
            Spec::Ansi(Color::LightRed),     // jobs
            Spec::Ansi(Color::DarkGray),     // tty
            Spec::Ansi(Color::LightYellow),  // number
            Spec::Ansi(Color::Yellow),       // time
            Spec::Ansi(Color::LightGreen),   // date
            Spec::Ansi(Color::Blue),         // ip
            Spec::Ansi(Color::White),        // ip_public
        ],
        ext: [None; EXT_KEYS.len()],
    };
    d.set("text", Spec::Ansi(Color::White)); // bright white
    d.set("preview", Spec::Ansi(Color::DarkGray)); // dimmed on top
    d.set("sudo", Spec::Ansi(Color::White)); // bright white on red
    d.set("sudo_bg", Spec::Ansi(Color::Red));
    d
}

/// The default theme: night blues, with magentas close to them. Even the colors that
/// usually mean good/bad/careful stay in that family (cyan-blue, magenta, lavender).
const NIGHT: Palette = [
    0x7aa2f7, // accent: blue
    0x89ddff, // path: light sky blue
    0xbb9af7, // branch: violet
    0x5ccfe6, // success: cyan-blue
    0xf06bd9, // error: magenta
    0xc792ea, // warn: soft purple
    0x3b4261, // muted blue-gray
    0xffffff, // text: bright white
];

fn default_def() -> Def {
    let mut d = def_from_palette(&NIGHT);
    d.tok = night_tokens(&NIGHT).map(Spec::Rgb);
    // `staged` in blue so that it differs from the cyan-blue of a clean tree
    d.staged = Spec::Rgb(NIGHT[0]);
    d
}

/// Prompt token colors for the default theme: every one between blue (205°) and magenta
/// (315°). Those with an obvious meaning keep the theme's colors; the rest are spread along
/// that stretch of hues, varying their brightness a little where hues alone would be too alike.
fn night_tokens(p: &Palette) -> [u32; 15] {
    let [accent, path, branch, success, error, warn, _, _] = *p;
    let own = [accent, path, branch, success, error, warn];
    let target = own.iter().map(|c| luminance(*c)).sum::<f64>() / own.len() as f64;
    let mut chosen = vec![success, accent, path, error, warn];
    let mut generated = |i: usize| {
        let hue = 205.0 + 110.0 * i as f64 / 9.0;
        let mut best = (with_luminance(hue, 0.78, target), -1.0);
        'search: for factor in [1.0, 0.8, 1.22] {
            for dh in [0.0, 7.0, -7.0, 14.0, -14.0, 21.0, -21.0] {
                // never leave the blue-to-magenta stretch, whatever the nudge
                let c = with_luminance((hue + dh).clamp(200.0, 322.0), 0.78, (target * factor).clamp(0.02, 0.95));
                let gap = chosen.iter().map(|x| rgb_distance(*x, c)).fold(f64::MAX, f64::min);
                if gap >= MIN_DISTANCE {
                    best = (c, gap);
                    break 'search;
                }
                if gap > best.1 {
                    best = (c, gap);
                }
            }
        }
        chosen.push(best.0);
        best.0
    };
    let g: Vec<u32> = (0..10).map(&mut generated).collect();
    // dir symbol shell version jobs tty number date ip ip_public, in order of hue
    [success, accent, path, g[0], g[1], error, g[2], g[3], g[4], g[5], g[6], warn, g[7], g[8], g[9]]
}

/// Mix two 0xRRGGBB colors: `a` weighs `pct` percent.
fn mix(a: u32, b: u32, pct: u32) -> u32 {
    let ch = |shift: u32| {
        let (x, y) = ((a >> shift) & 0xff, (b >> shift) & 0xff);
        (x * pct + y * (100 - pct)) / 100
    };
    (ch(16) << 16) | (ch(8) << 8) | ch(0)
}

// ── HSL, to give every prompt token its own hue within the theme's look ─────

fn rgb_to_hsl(c: u32) -> (f64, f64, f64) {
    let (r, g, b) = (((c >> 16) & 0xff) as f64 / 255.0, ((c >> 8) & 0xff) as f64 / 255.0, (c & 0xff) as f64 / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let l = (max + min) / 2.0;
    if (max - min).abs() < 1e-9 {
        return (0.0, 0.0, l);
    }
    let d = max - min;
    let s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
    let h = if max == r {
        ((g - b) / d + if g < b { 6.0 } else { 0.0 }) * 60.0
    } else if max == g {
        ((b - r) / d + 2.0) * 60.0
    } else {
        ((r - g) / d + 4.0) * 60.0
    };
    (h, s, l)
}

fn hsl_to_rgb(h: f64, s: f64, l: f64) -> u32 {
    let h = h.rem_euclid(360.0) / 360.0;
    let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let p = 2.0 * l - q;
    let ch = |t: f64| {
        let t = t.rem_euclid(1.0);
        let v = if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        };
        (v * 255.0).round().clamp(0.0, 255.0) as u32
    };
    (ch(h + 1.0 / 3.0) << 16) | (ch(h) << 8) | ch(h - 1.0 / 3.0)
}

/// Relative luminance (WCAG) of 0xRRGGBB: how bright a color looks.
fn luminance(c: u32) -> f64 {
    let ch = |shift: u32| {
        let v = ((c >> shift) & 0xff) as f64 / 255.0;
        if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * ch(16) + 0.7152 * ch(8) + 0.0722 * ch(0)
}

/// The color of hue `h` and saturation `s` that looks as bright as `target`. (At equal HSL
/// lightness a blue is far darker than a yellow, which made some tokens hard to read.)
fn with_luminance(h: f64, s: f64, target: f64) -> u32 {
    let (mut lo, mut hi) = (0.02, 0.98);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if luminance(hsl_to_rgb(h, s, mid)) < target { lo = mid } else { hi = mid }
    }
    hsl_to_rgb(h, s, (lo + hi) / 2.0)
}

/// Colors of the prompt tokens for a built-in theme, in `TOKEN_KEYS` order.
///
/// Tokens with an obvious meaning take the theme's own color for it (user = success,
/// time = warn, directory = path, root = error, host = accent). The rest get hues spread
/// around the accent's, with the saturation and the apparent brightness the theme's palette
/// has, so they all differ and still look like part of the theme (pastel themes stay
/// pastel, light themes stay dark enough to read).
fn token_colors(p: &Palette) -> [u32; 15] {
    let [accent, path, branch, success, error, warn, _, _] = *p;
    let own = [accent, path, branch, success, error, warn];
    let hsl: Vec<(f64, f64, f64)> = own.iter().map(|c| rgb_to_hsl(*c)).collect();
    let n = hsl.len() as f64;
    // muted palettes (nord...) would give generated colors too alike: keep some saturation
    // ...but not neon: vivid themes (dracula) have a few very saturated colors, and a full
    // circle of those looks harsher than the theme itself
    let s = (hsl.iter().map(|x| x.1).sum::<f64>() / n).clamp(0.45, 0.72);
    let target = own.iter().map(|c| luminance(*c)).sum::<f64>() / n;

    // the tokens that take the theme's own colors, then the generated ones, each moved
    // along the hue circle until it is clearly different from every color already chosen
    let mut chosen = vec![success, accent, path, error, warn];
    let mut generated = |base: u32, shift: f64| {
        let h0 = rgb_to_hsl(base).0 + shift;
        let mut best = (with_luminance(h0, s, target), -1.0);
        // the theme's own brightness first; slightly lighter/darker only if the hue circle
        // has no free spot left
        'search: for factor in [1.0, 0.8, 1.2] {
            for step in 0..24 {
                let c = with_luminance(h0 + 15.0 * step as f64, s, (target * factor).clamp(0.02, 0.95));
                let gap = chosen.iter().map(|x| rgb_distance(*x, c)).fold(f64::MAX, f64::min);
                if gap >= MIN_DISTANCE {
                    best = (c, gap);
                    break 'search;
                }
                if gap > best.1 {
                    best = (c, gap); // nothing is far enough yet: remember the farthest
                }
            }
        }
        chosen.push(best.0);
        best.0
    };
    let dir = generated(path, 28.0);
    let symbol = generated(accent, 36.0);
    let shell = generated(accent, 72.0);
    let version = generated(accent, 108.0);
    let jobs = generated(accent, 144.0);
    let tty = generated(accent, 180.0);
    let number = generated(accent, 216.0);
    let date = generated(warn, 28.0);
    let ip = generated(accent, 252.0);
    let ip_public = generated(accent, 288.0);
    [success, accent, path, dir, symbol, error, shell, version, jobs, tty, number, warn, date, ip, ip_public]
}

/// Generated token colors must be at least this far (in RGB) from every other token color.
const MIN_DISTANCE: f64 = 40.0;

fn rgb_distance(a: u32, b: u32) -> f64 {
    let d = |s: u32| (((a >> s) & 0xff) as f64 - ((b >> s) & 0xff) as f64).powi(2);
    (d(16) + d(8) + d(0)).sqrt()
}

/// Built-in themes only list seven colors; the rest follow from them.
fn def_from_palette(p: &Palette) -> Def {
    let mut d = Def {
        accent: Spec::Rgb(p[0]),
        path: Spec::Rgb(p[1]),
        branch: Spec::Rgb(p[2]),
        success: Spec::Rgb(p[3]),
        error: Spec::Rgb(p[4]),
        warn: Spec::Rgb(p[5]),
        // the lines take the accent, softened with the theme's muted gray; that gray alone
        // looks the same in every theme
        line: Spec::Rgb(mix(p[0], p[6], 75)),
        logo: Spec::Rgb(p[0]),
        // git: green clean, orange unstaged changes, blue staged, red both
        clean: Spec::Rgb(p[3]),
        modified: Spec::Rgb(p[5]),
        staged: Spec::Rgb(p[1]),
        staged_modified: Spec::Rgb(p[4]),
        tok: token_colors(p).map(Spec::Rgb),
        ext: [None; EXT_KEYS.len()],
    };
    // the literal text of prompts, and what you type, in the theme's own text color
    d.set("text", Spec::Rgb(p[7]));
    // the suggestions: the theme's gray, a little toward the text so it reads on any
    // background, and no hue of its own: it must not be taken for the command
    d.set("preview", Spec::Rgb(mix(p[6], p[7], 70)));
    // a command run with sudo: bright white on red, in every theme
    d.set("sudo", Spec::Ansi(Color::White));
    d.set("sudo_bg", Spec::Ansi(Color::Red));
    d
}

/// accent, path, branch, success, error, warn, border
type Palette = [u32; 8];

/// Built-in themes. (`default`, the night blues, and `terminal`, the terminal's own 16
/// colors, are defined apart.)
const THEMES: &[(&str, Palette)] = &[
    //                         accent    path      branch    success   error     warn      border    text
    ("monokai",              [0xae81ff, 0x66d9ef, 0xe6db74, 0xa6e22e, 0xf92672, 0xfd971f, 0x75715e, 0xf8f8f2]),
    ("monokai-pro",          [0xab9df2, 0x78dce8, 0xffd866, 0xa9dc76, 0xff6188, 0xfc9867, 0x5b595c, 0xfcfcfa]),
    ("dracula",              [0xbd93f9, 0x8be9fd, 0xf1fa8c, 0x50fa7b, 0xff5555, 0xffb86c, 0x6272a4, 0xf8f8f2]),
    ("nord",                 [0x88c0d0, 0x81a1c1, 0xebcb8b, 0xa3be8c, 0xbf616a, 0xd08770, 0x4c566a, 0xd8dee9]),
    ("solarized-dark",       [0x268bd2, 0x2aa198, 0xb58900, 0x859900, 0xdc322f, 0xcb4b16, 0x586e75, 0x93a1a1]),
    ("solarized-light",      [0x268bd2, 0x2aa198, 0xb58900, 0x859900, 0xdc322f, 0xcb4b16, 0x93a1a1, 0x586e75]),
    ("gruvbox-dark",         [0x8ec07c, 0x83a598, 0xfabd2f, 0xb8bb26, 0xfb4934, 0xfe8019, 0x665c54, 0xebdbb2]),
    ("gruvbox-light",        [0x427b58, 0x076678, 0xb57614, 0x79740e, 0x9d0006, 0xaf3a03, 0xa89984, 0x3c3836]),
    ("tokyo-night",          [0xbb9af7, 0x7dcfff, 0xe0af68, 0x9ece6a, 0xf7768e, 0xff9e64, 0x3b4261, 0xc0caf5]),
    ("one-dark",             [0xc678dd, 0x56b6c2, 0xe5c07b, 0x98c379, 0xe06c75, 0xd19a66, 0x4b5263, 0xabb2bf]),
    ("one-light",            [0xa626a4, 0x0184bc, 0xc18401, 0x50a14f, 0xe45649, 0x986801, 0xc2c2c3, 0x383a42]),
    ("catppuccin-mocha",     [0xcba6f7, 0x89dceb, 0xf9e2af, 0xa6e3a1, 0xf38ba8, 0xfab387, 0x45475a, 0xcdd6f4]),
    ("catppuccin-macchiato", [0xc6a0f6, 0x91d7e3, 0xeed49f, 0xa6da95, 0xed8796, 0xf5a97f, 0x494d64, 0xcad3f5]),
    ("catppuccin-frappe",    [0xca9ee6, 0x99d1db, 0xe5c890, 0xa6d189, 0xe78284, 0xef9f76, 0x51576d, 0xc6d0f5]),
    ("catppuccin-latte",     [0x8839ef, 0x04a5e5, 0xdf8e1d, 0x40a02b, 0xd20f39, 0xfe640b, 0xbcc0cc, 0x4c4f69]),
    ("github-dark",          [0x58a6ff, 0x79c0ff, 0xd29922, 0x3fb950, 0xf85149, 0xdb6d28, 0x30363d, 0xc9d1d9]),
    ("github-light",         [0x0969da, 0x0550ae, 0x9a6700, 0x1a7f37, 0xcf222e, 0xbc4c00, 0xd0d7de, 0x24292f]),
    ("material-palenight",   [0xc792ea, 0x89ddff, 0xffcb6b, 0xc3e88d, 0xf07178, 0xf78c6c, 0x444267, 0xa6accd]),
    ("material-ocean",       [0xc792ea, 0x89ddff, 0xffcb6b, 0xc3e88d, 0xff5370, 0xf78c6c, 0x1f2233, 0xa6accd]),
    ("ayu-dark",             [0xe6b450, 0x59c2ff, 0xffb454, 0xaad94c, 0xf07178, 0xff8f40, 0x2d3640, 0xbfbdb6]),
    ("ayu-mirage",           [0xffcc66, 0x73d0ff, 0xffd173, 0xd5ff80, 0xf28779, 0xffa759, 0x343f4c, 0xcccac2]),
    ("ayu-light",            [0xff9940, 0x399ee6, 0xf2ae49, 0x86b300, 0xf07171, 0xfa8d3e, 0xd5d8da, 0x5c6166]),
    ("night-owl",            [0xc792ea, 0x7fdbca, 0xecc48d, 0xaddb67, 0xef5350, 0xf78c6c, 0x1d3b53, 0xd6deeb]),
    ("synthwave-84",         [0xff7edb, 0x36f9f6, 0xfede5d, 0x72f1b8, 0xfe4450, 0xf97e72, 0x495495, 0xf4eee4]),
    ("matrix",               [0x00ff41, 0x2de0c0, 0xb6ffb0, 0x7dff5a, 0xff3b3b, 0xd9ff00, 0x0d5c22, 0x8dffa8]),
    ("hacker-green",         [0x33ff33, 0x66e0ff, 0xccff66, 0x99ffaa, 0xff5555, 0xffcc00, 0x1a661a, 0xb3ffb3]),
    ("amber-crt",            [0xffb000, 0xffcc4d, 0xffd980, 0xc9a227, 0xff5e1f, 0xffe066, 0x7a5200, 0xffc233]),
    ("cyberpunk-2077",       [0xfcee0a, 0x00f0ff, 0xff2a6d, 0x05ffa1, 0xff003c, 0xff9d00, 0x4b2e83, 0xe8e6f0]),
    ("tron",                 [0x6ee2ff, 0x00d4ff, 0xdffbff, 0x6effc5, 0xff5a1f, 0xffc857, 0x0a5f7a, 0xcff4ff]),
    ("blade-runner",         [0xff6a3d, 0x4fd1d9, 0xf4b860, 0x7bd88f, 0xe5384f, 0xffa046, 0x3d4a66, 0xd9d4cc]),
    ("outrun",               [0xff2e97, 0x2de2e6, 0xf6df0f, 0x00e676, 0xff1744, 0xff9100, 0x4a2a7c, 0xf0e6ff]),
    ("vaporwave",            [0xff71ce, 0x01cdfe, 0xfffb96, 0x05ffa1, 0xff6b81, 0xb967ff, 0x5a4a8c, 0xf1e9ff]),
    ("tomorrow-night",       [0xb294bb, 0x8abeb7, 0xf0c674, 0xb5bd68, 0xcc6666, 0xde935f, 0x373b41, 0xc5c8c6]),
    ("zenburn",              [0xdc8cc3, 0x8cd0d3, 0xf0dfaf, 0x7f9f7f, 0xcc9393, 0xdfaf8f, 0x5f5f5f, 0xdcdccc]),
    ("rose-pine",            [0xc4a7e7, 0xebbcba, 0xf6c177, 0x9ccfd8, 0xeb6f92, 0xf6c177, 0x403d52, 0xe0def4]),
    ("rose-pine-dawn",       [0x907aa9, 0xd7827e, 0xea9d34, 0x56949f, 0xb4637a, 0xea9d34, 0xdfdad9, 0x575279]),
    ("kanagawa",             [0x957fb8, 0x7fb4ca, 0xdca561, 0x98bb6c, 0xc34043, 0xffa066, 0x54546d, 0xdcd7ba]),
    ("everforest",           [0x83c092, 0x7fbbb3, 0xdbbc7f, 0xa7c080, 0xe67e80, 0xe69875, 0x475258, 0xd3c6aa]),
    ("oceanic-next",         [0xc594c5, 0x5fb3b3, 0xfac863, 0x99c794, 0xec5f67, 0xf99157, 0x343d46, 0xc0c5ce]),
    ("vscode-dark",          [0x569cd6, 0x4ec9b0, 0xdcdcaa, 0xb5cea8, 0xf44747, 0xce9178, 0x3c3c3c, 0xd4d4d4]),
    ("darcula",              [0x9876aa, 0x6897bb, 0xffc66d, 0x6a8759, 0xbc3f3c, 0xcc7832, 0x4e5254, 0xa9b7c6]),
];

/// Alternative spellings (also the common typos).
const ALIASES: &[(&str, &str)] = &[
    ("monkoai", "monokai"),
    ("monokay", "monokai"),
    ("drakula", "dracula"),
    ("solarized", "solarized-dark"),
    ("gruvbox", "gruvbox-dark"),
    ("tokyonight", "tokyo-night"),
    ("tokyo", "tokyo-night"),
    ("onedark", "one-dark"),
    ("atom", "one-dark"),
    ("onelight", "one-light"),
    ("catppuccin", "catppuccin-mocha"),
    ("mocha", "catppuccin-mocha"),
    ("macchiato", "catppuccin-macchiato"),
    ("frappe", "catppuccin-frappe"),
    ("latte", "catppuccin-latte"),
    ("github", "github-dark"),
    ("material", "material-ocean"),
    ("palenight", "material-palenight"),
    ("ayu", "ayu-dark"),
    ("nightowl", "night-owl"),
    ("synthwave", "synthwave-84"),
    ("synthwave84", "synthwave-84"),
    ("tomorrow", "tomorrow-night"),
    ("rosepine", "rose-pine"),
    ("rosepine-dawn", "rose-pine-dawn"),
    ("oceanic", "oceanic-next"),
    ("vscode", "vscode-dark"),
    ("vs-dark", "vscode-dark"),
    ("jetbrains", "darcula"),
    ("monokaipro", "monokai-pro"),
];


pub(crate) fn builtin_names() -> Vec<&'static str> {
    let mut v = vec!["default", "terminal"];
    v.extend(THEMES.iter().map(|(n, _)| *n));
    v
}

/// The six main colors of a built-in theme (accent, path, branch, success, error, warn), to show as a swatch;
/// `None` for one of yours (it is read from a file).
pub fn swatch(name: &str) -> Option<[Color; 6]> {
    let d = builtin_def(name)?;
    let t = truecolor();
    Some([d.accent, d.path, d.branch, d.success, d.error, d.warn].map(|s| to_color(s, t)))
}

/// Is the theme for a light background (`Some(true)`), a dark one (`Some(false)`), or does it take the
/// terminal's own colors or is it yours, so that it is not known (`None`)? The built-in ones say it by
/// their text color: dark on a light background.
pub fn for_light_background(name: &str) -> Option<bool> {
    match normalize(name).as_str() {
        "default" | "night" => return Some(false),
        "terminal" | "ansi" => return None,
        _ => {}
    }
    let text = find(name)?[7];
    let (r, g, b) = ((text >> 16) & 0xff, (text >> 8) & 0xff, text & 0xff);
    Some((0.2126 * r as f32 + 0.7152 * g as f32 + 0.0722 * b as f32) < 128.0)
}

fn normalize(name: &str) -> String {
    name.trim().to_lowercase().replace([' ', '_'], "-")
}

fn find(name: &str) -> Option<&'static Palette> {
    let n = normalize(name);
    let n = ALIASES.iter().find(|(a, _)| *a == n).map_or(n.as_str(), |(_, t)| *t);
    THEMES.iter().find(|(t, _)| *t == n).map(|(_, p)| p)
}

fn builtin_def(name: &str) -> Option<Def> {
    match normalize(name).as_str() {
        "default" | "night" => return Some(default_def()),
        "terminal" | "ansi" => return Some(terminal_def()),
        _ => {}
    }
    find(name).map(def_from_palette)
}

fn truecolor() -> bool {
    let ct = std::env::var("COLORTERM").unwrap_or_default().to_lowercase();
    ct.contains("truecolor") || ct.contains("24bit")
}

/// Nearest xterm-256 color (6x6x6 cube or grayscale ramp) to an RGB value.
fn to_256(r: u8, g: u8, b: u8) -> u8 {
    const LEVELS: [i32; 6] = [0, 95, 135, 175, 215, 255];
    let (r, g, b) = (r as i32, g as i32, b as i32);
    let near = |v: i32| (0..6usize).min_by_key(|&i| (LEVELS[i] - v).abs()).unwrap();
    let (ri, gi, bi) = (near(r), near(g), near(b));
    let dist = |cr: i32, cg: i32, cb: i32| (cr - r).pow(2) + (cg - g).pow(2) + (cb - b).pow(2);
    let cube_d = dist(LEVELS[ri], LEVELS[gi], LEVELS[bi]);
    // grayscale ramp: colors 232..=255 are 8 + 10*i
    let gray_i = (((r + g + b) / 3 - 8 + 5) / 10).clamp(0, 23);
    let gv = 8 + 10 * gray_i;
    if dist(gv, gv, gv) < cube_d {
        (232 + gray_i) as u8
    } else {
        (16 + 36 * ri + 6 * gi + bi) as u8
    }
}

fn color(hex: u32, true_color: bool) -> Color {
    let (r, g, b) = ((hex >> 16) as u8, (hex >> 8) as u8, hex as u8);
    if true_color { Color::Rgb(r, g, b) } else { Color::Indexed(to_256(r, g, b)) }
}

fn to_color(s: Spec, true_color: bool) -> Color {
    match s {
        Spec::Rgb(h) => color(h, true_color),
        Spec::Ansi(c) => c,
        Spec::Index(n) => Color::Indexed(n),
    }
}

fn resolve(d: &Def, t: bool) -> Colors {
    Colors {
        accent: to_color(d.accent, t),
        path: to_color(d.path, t),
        branch: to_color(d.branch, t),
        success: to_color(d.success, t),
        error: to_color(d.error, t),
        warn: to_color(d.warn, t),
        border: to_color(d.line, t),
        git_clean: to_color(d.clean, t),
        git_modified: to_color(d.modified, t),
        git_staged: to_color(d.staged, t),
        git_both: to_color(d.staged_modified, t),
        tok: d.tok.map(|s| to_color(s, t)),
        ext: std::array::from_fn(|i| d.get(EXT_KEYS[i].0).map(|s| to_color(s, t))),
    }
}

// ── the built-in logo ───────────────────────────────────────────────────────

/// Shades of the theme's logo color, used to recolor the built-in logo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shades {
    pub base: Color,
    pub light: Color,
    pub dark: Color,
    pub white: Color,
}

fn shades_from(accent: u32, true_color: bool) -> Shades {
    Shades {
        base: color(accent, true_color),
        light: color(mix(0xffffff, accent, 35), true_color), // highlights
        dark: color(mix(0x000000, accent, 40), true_color),  // edges and shadows
        white: color(mix(0xffffff, accent, 85), true_color),
    }
}

static LOGO: RwLock<Option<u32>> = RwLock::new(None);

/// Shades for the built-in logo; `None` with no theme (the logo keeps its own colors).
pub fn logo_shades() -> Option<Shades> {
    LOGO.read().unwrap_or_else(|e| e.into_inner()).map(|a| shades_from(a, truecolor()))
}

// ── theme files ─────────────────────────────────────────────────────────────

/// Read a `.theme` file: `base = "name"` (optional) starts from another theme, then every
/// `key = color` of `[colors]` / `[git]` / `[prompt]` overrides it. Problems are returned as warnings
/// and the offending line is skipped.
pub fn parse_theme(
    text: &str,
    file: &str,
    resolve_base: &dyn Fn(&str) -> Option<Def>,
) -> (Def, Vec<String>) {
    let mut warnings = Vec::new();
    let lines: Vec<(usize, String, String)> = text
        .lines()
        .enumerate()
        .filter_map(|(i, raw)| {
            let line = crate::config::strip_comment(raw).trim();
            let (k, v) = line.split_once('=')?;
            Some((i + 1, k.trim().to_lowercase(), crate::config::unquote(v)))
        })
        .collect();

    // the base first, wherever it is written in the file
    let mut def = default_def();
    if let Some((n, _, v)) = lines.iter().find(|(_, k, _)| k == "base") {
        match resolve_base(v) {
            Some(b) => def = b,
            None => warnings.push(format!("{}: line {}: unknown base theme \"{}\"", file, n, v)),
        }
    }
    for (n, key, value) in &lines {
        if matches!(key.as_str(), "base" | "name") {
            continue;
        }
        if let Err(msg) = apply_color(&mut def, key, value) {
            warnings.push(format!("{}: line {}: {}", file, n, msg));
        }
    }
    (def, warnings)
}

/// Set one `key = value` of a theme (a `.theme` file, or the color sections of `brash.conf`).
/// `none` / `inherit` send an extra key back to following its group.
fn apply_color(def: &mut Def, key: &str, value: &str) -> Result<(), String> {
    if matches!(value.trim().to_lowercase().as_str(), "none" | "inherit") {
        return if def.unset(key) { Ok(()) } else { Err(format!("\"{}\" cannot be \"none\"", key)) };
    }
    match parse_color(value) {
        Some(spec) if def.set(key, spec) => Ok(()),
        Some(_) => Err(format!("unknown color \"{}\"", key)),
        None => Err(format!("invalid color \"{}\" for {}", value, key)),
    }
}

/// The section (`colors`, `git` or `prompt`) where a color key is written, if it exists.
pub fn key_section(key: &str) -> Option<&'static str> {
    KEYS.iter().find(|(_, k, _)| *k == key).map(|(s, _, _)| *s)
}

fn theme_file(dir: &Path, name: &str) -> Option<PathBuf> {
    let n = normalize(name);
    for base in [dir.to_path_buf(), dir.join("themes")] {
        for stem in [name.trim(), n.as_str()] {
            let p = base.join(format!("{}.theme", stem));
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

fn expand_home(p: &str) -> String {
    match (p.strip_prefix("~/"), dirs::home_dir()) {
        (Some(rest), Some(h)) => h.join(rest).to_string_lossy().to_string(),
        _ => p.to_string(),
    }
}

/// Find a theme by name: a path, a `NAME.theme` file in the config directory, or a
/// built-in one (in that order). `themed` is false only for `terminal`: the logo keeps its colors.
fn load_def(name: &str, dir: Option<&Path>, depth: u8, warnings: &mut Vec<String>) -> Option<(Def, bool)> {
    let path: Option<PathBuf> = if name.contains('/') || name.ends_with(".theme") {
        Some(PathBuf::from(expand_home(name.trim())))
    } else {
        dir.and_then(|d| theme_file(d, name))
    };
    if let Some(p) = path {
        let text = match std::fs::read_to_string(&p) {
            Ok(t) => t,
            Err(e) => {
                warnings.push(format!("brash: cannot read theme {}: {}", p.display(), e));
                return None;
            }
        };
        if depth >= 5 {
            warnings.push(format!("{}: themes include each other too deeply", p.display()));
            return None;
        }
        let file = p.file_name().map_or(name.to_string(), |f| f.to_string_lossy().to_string());
        let inner = std::cell::RefCell::new(Vec::new());
        let (def, w) = parse_theme(&text, &file, &|b| {
            load_def(b, dir, depth + 1, &mut inner.borrow_mut()).map(|(d, _)| d)
        });
        warnings.extend(inner.into_inner());
        warnings.extend(w);
        return Some((def, true));
    }
    // only `terminal` leaves the built-in logo with its own colors
    builtin_def(name).map(|d| (d, !matches!(normalize(name).as_str(), "terminal" | "ansi")))
}

static CURRENT: RwLock<Option<Colors>> = RwLock::new(None);

/// Select the theme. Returns warnings (unknown theme, bad lines in a theme file); the
/// default theme's colors are used for whatever could not be loaded.
/// `overrides` are the colors written in `brash.conf` (line, key, value): they win over the theme.
pub fn init(name: Option<&str>, overrides: &[(usize, String, String)]) -> Vec<String> {
    // the first time counts
    let chosen = CURRENT.read().unwrap_or_else(|e| e.into_inner()).is_some();
    let (def, themed, warnings) = prepare(name, overrides);
    if !chosen {
        set(&def, themed);
    }
    warnings
}

/// Change to theme `name` (for `brash --themes`, which shows one after another).
pub fn use_theme(name: &str, overrides: &[(usize, String, String)]) {
    let (def, themed, _) = prepare(Some(name), overrides);
    set(&def, themed);
}

/// Show these colors for now (a step of a change of theme); the theme itself is not changed.
pub fn show(colors: Colors) {
    *CURRENT.write().unwrap_or_else(|e| e.into_inner()) = Some(colors);
}

fn set(def: &Def, themed: bool) {
    *LOGO.write().unwrap_or_else(|e| e.into_inner()) = themed.then(|| spec_rgb(def.logo));
    *CURRENT.write().unwrap_or_else(|e| e.into_inner()) = Some(resolve(def, truecolor()));
}

fn prepare(name: Option<&str>, overrides: &[(usize, String, String)]) -> (Def, bool, Vec<String>) {
    let dir = crate::config::config_dir();
    let mut warnings = Vec::new();
    let name = name.map(str::trim).filter(|n| !n.is_empty());
    let (mut def, themed) = match name {
        None => (default_def(), true),
        Some(n) => match load_def(n, dir.as_deref(), 0, &mut warnings) {
            Some(r) => r,
            None => {
                if warnings.is_empty() {
                    warnings.push(format!("brash: unknown theme \"{}\" (see: brash --list-themes)", n));
                }
                (default_def(), true)
            }
        },
    };
    for (n, key, value) in overrides {
        match key_section(key) {
            None => warnings.push(format!("brash.conf: line {}: unknown color \"{}\" (brash --dump-theme default lists them)", n, key)),
            Some(_) => {
                if let Err(msg) = apply_color(&mut def, key, value) {
                    warnings.push(format!("brash.conf: line {}: {}", n, msg));
                }
            }
        }
    }
    (def, themed, warnings)
}

static TINT_BORDER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The lines of the bar in the warning color (`ssh_border`), whatever the theme.
pub fn tint_border(on: bool) {
    TINT_BORDER.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// The active colors (the default theme if `init` was never called).
pub fn colors() -> Colors {
    let mut c = untinted();
    if TINT_BORDER.load(std::sync::atomic::Ordering::Relaxed) {
        c.border = c.warn;
    }
    c
}

fn untinted() -> Colors {
    if let Some(c) = *CURRENT.read().unwrap_or_else(|e| e.into_inner()) {
        return c;
    }
    *CURRENT.write().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(|| resolve(&default_def(), false))
}

/// A theme file made from eight colors: accent, path, branch, success, error, warn, muted, text.
pub fn file_from_palette(palette: &[u32; 8], from: &str) -> String {
    render_file(&def_from_palette(palette), from)
}

/// Names for `--list-themes`: built-in themes, then the user's `.theme` files.
pub fn list() -> Vec<String> {
    let mut out: Vec<String> = builtin_names().iter().map(|s| s.to_string()).collect();
    if let Some(dir) = crate::config::config_dir() {
        let mut user = Vec::new();
        for d in [dir.clone(), dir.join("themes")] {
            if let Ok(rd) = std::fs::read_dir(&d) {
                for e in rd.flatten() {
                    let p = e.path();
                    if p.extension().is_some_and(|x| x == "theme") {
                        if let Some(stem) = p.file_stem() {
                            user.push(format!("{}  (user: {})", stem.to_string_lossy(), p.display()));
                        }
                    }
                }
            }
        }
        user.sort();
        out.extend(user);
    }
    out
}

/// A complete, commented theme file with the colors of theme `name` (what
/// `brash --dump-theme NAME` prints): a starting point for your own.
pub fn dump(name: &str) -> Option<String> {
    let mut w = Vec::new();
    let (def, _) = load_def(name, crate::config::config_dir().as_deref(), 0, &mut w)?;
    Some(render_file(&def, name))
}

// ── preview (`brash --preview-theme`) ───────────────────────────────────────

/// SGR parameters for a foreground color.
fn sgr_fg(c: Color) -> String {
    match c {
        Color::Rgb(r, g, b) => format!("38;2;{};{};{}", r, g, b),
        Color::Indexed(n) => format!("38;5;{}", n),
        Color::Black => "30".into(),
        Color::Red => "31".into(),
        Color::Green => "32".into(),
        Color::Yellow => "33".into(),
        Color::Blue => "34".into(),
        Color::Magenta => "35".into(),
        Color::Cyan => "36".into(),
        Color::Gray => "37".into(),
        Color::DarkGray => "90".into(),
        Color::LightRed => "91".into(),
        Color::LightGreen => "92".into(),
        Color::LightYellow => "93".into(),
        Color::LightBlue => "94".into(),
        Color::LightMagenta => "95".into(),
        Color::LightCyan => "96".into(),
        Color::White => "97".into(),
        _ => "39".into(),
    }
}

/// SGR parameters for a background color.
fn sgr_bg(c: Color) -> String {
    let fg = sgr_fg(c);
    match c {
        Color::Rgb(..) | Color::Indexed(_) => fg.replacen("38", "48", 1),
        _ => match fg.parse::<u32>() {
            Ok(n) if (30..=37).contains(&n) => (n + 10).to_string(),
            Ok(n) if (90..=97).contains(&n) => (n + 10).to_string(),
            _ => "49".into(),
        },
    }
}

/// Text in a color (or dim / bold), or as it is when colors are off.
struct Paint {
    on: bool,
}

impl Paint {
    /// Text on a background (and in a foreground color), or as it is when colors are off.
    fn on_bg(&self, text: &str, fg: Option<Color>, bg: Option<Color>) -> String {
        let mut codes = Vec::new();
        if let Some(c) = fg {
            codes.push(sgr_fg(c));
        }
        if let Some(c) = bg {
            codes.push(sgr_bg(c));
        }
        if self.on && !codes.is_empty() {
            format!("\x1b[{}m{}\x1b[0m", codes.join(";"), text)
        } else {
            text.to_string()
        }
    }

    fn fg(&self, text: &str, c: Option<Color>) -> String {
        match (self.on, c) {
            (true, Some(c)) => format!("\x1b[{}m{}\x1b[0m", sgr_fg(c), text),
            _ => text.to_string(),
        }
    }

    fn dim(&self, text: &str) -> String {
        if self.on { format!("\x1b[2m{}\x1b[0m", text) } else { text.to_string() }
    }

    fn bold(&self, text: &str) -> String {
        if self.on { format!("\x1b[1m{}\x1b[0m", text) } else { text.to_string() }
    }
}

/// What each color of the `[prompt]` section looks like: (key, role, sample text).
const SAMPLES: &[(&str, crate::prompt::Role, &str)] = {
    use crate::prompt::Role::*;
    &[
        ("user", User, "brue"),
        ("host", Host, "dev"),
        ("host_full", HostFull, "dev.local"),
        ("cwd", Cwd, "~/repos/brash"),
        ("dir", Dir, "brash"),
        ("symbol", Symbol, "$"),
        ("root", RootSymbol, "#"),
        ("shell", Shell, "brash"),
        ("version", Version, "0.1.0"),
        ("version_full", VersionFull, "0.1.0"),
        ("jobs", Jobs, "0"),
        ("tty", Tty, "pts/1"),
        ("number", Number, "42"),
        ("history", History, "42"),
        ("time", Time, "13:05:09"),
        ("time_12", Time12, "01:05:09"),
        ("time_ampm", TimeAmPm, "01:05 PM"),
        ("time_short", TimeShort, "13:05"),
        ("date", Date, "Sat Dec 05"),
        ("date_format", DateFormat, "2026-12-05"),
        ("ip", Ip, "192.168.1.20"),
        ("ip_public", IpPublic, "203.0.113.7"),
        ("variable", Variable, "/home/brue"),
        ("text", Plain, "literal text"),
        ("input", Input, "ls -la"),
        ("preview", Preview, "README.md"),
        ("sudo", Sudo, "sudo ls"),
        ("sudo_bg", SudoBg, "sudo ls"),
        ("command", Command, "ls -la"),
        ("mark", Mark, "◆"),
        ("arrow", Arrow, "❯"),
        ("exit_ok", Exit(true), "0"),
        ("exit_fail", Exit(false), "✗ 127"),
        ("duration", Duration, "1.2s"),
        ("path_short", PathShort, "~/r/brash"),
        ("ahead_behind", GitSync, "↑2↓1"),
        ("staged_count", StagedCount, "+3"),
        ("changed_count", ChangedCount, "~2"),
        ("untracked_count", UntrackedCount, "?1"),
        ("stash", Stash, "≡1"),
        ("operation", Operation, "rebase 2/5"),
        ("repo", Repo, "brash"),
        ("repo_path", RepoPath, "src/ui"),
        ("tag", Tag, "v0.1-3-g5c3d8e2"),
        ("remote", Remote, "github.com/me/brash"),
        ("pyenv", PyEnv, "api"),
        ("ssh", Ssh, "ssh"),
        ("battery", Battery(false), "87%"),
        ("battery_low", Battery(true), "12%"),
        ("uptime", Uptime, "3d4h"),
        ("segment", Segment(false), "prod-cluster"),
        ("memory", Memory, "3.2G/15.5G"),
        ("cpus", Cpus, "8"),
        ("cpu", CpuUsage, "12%"),
        ("load", Load, "0.42"),
        ("temp", Temp, "54°C"),
        ("net", Net, "↓1.2M ↑30K"),
        ("graph", Graph, "▁▂▅▇"),
        ("result_ok", Result(true), "✓"),
        ("result_fail", Result(false), "✗ exit 1"),
        ("result_time", ResultTime, "50ms"),
    ]
};

/// Lay out `items` (already painted, with their visible widths) in lines of at most `width`.
fn wrap_items(items: &[(String, usize)], indent: &str, width: usize) -> String {
    let mut out = String::new();
    let mut col = 0;
    for (text, w) in items {
        if col == 0 {
            out.push_str(indent);
            col = indent.chars().count();
        } else if col + 2 + w > width {
            out.push('\n');
            out.push_str(indent);
            col = indent.chars().count();
        } else {
            out.push_str("  ");
            col += 2;
        }
        out.push_str(text);
        col += w;
    }
    out.push('\n');
    out
}

/// A picture of a theme: how the things brash colors look in it, and its colors with their
/// values. `color` false gives the same text without escape sequences.
fn render_preview(def: &Def, name: &str, color: bool, true_color: bool, width: usize) -> String {
    use crate::prompt::{GitState, Role};
    let c = resolve(def, true_color);
    let p = Paint { on: color };
    let mut out = String::new();

    // title and a rule in the color of the bar's lines
    let rule = "─".repeat(width.clamp(20, 72));
    out.push_str(&format!("{}\n{}\n", p.bold(name), p.fg(&rule, Some(c.border))));

    // the line printed when a command runs, and the status marks
    let mark = p.fg("◆", c.role(Role::Mark));
    let arrow = p.fg("❯", c.role(Role::Arrow));
    let path = p.fg("~/repos/brash", c.role(Role::Cwd));
    let branch = p.fg(" (main)", Some(c.git(GitState::Modified)));
    let cmd = match c.role(Role::Command) {
        Some(col) => p.fg("ls -la", Some(col)),
        None => p.dim("ls -la"),
    };
    out.push_str(&format!("  {} {}{} {} {}\n", mark, path, branch, arrow, cmd));
    out.push_str(&format!(
        "    {}   {}   {}\n",
        p.fg("✓ 50ms", Some(c.success)),
        p.fg("✗ exit 1", Some(c.error)),
        p.fg("⠋ running", Some(c.warn)),
    ));

    // the git branch in each state
    let states = [
        (GitState::Clean, "clean"),
        (GitState::Modified, "changed"),
        (GitState::Staged, "staged"),
        (GitState::Both, "staged + changed"),
    ];
    let items: Vec<(String, usize)> = states
        .iter()
        .map(|(s, label)| (format!("{} {}", p.fg("main", Some(c.git(*s))), p.dim(label)), 5 + label.chars().count()))
        .collect();
    out.push_str(&format!("  {}\n", p.dim("git branch")));
    out.push_str(&wrap_items(&items, "    ", width));

    // every prompt token, in its color
    out.push_str(&format!("  {}\n", p.dim("prompt tokens")));
    let items: Vec<(String, usize)> = SAMPLES
        .iter()
        .map(|(key, role, sample)| {
            let shown = match role {
                Role::Sudo => p.on_bg(sample, c.role(*role), c.by_key("sudo_bg")),
                Role::SudoBg => p.on_bg(sample, c.by_key("sudo"), c.role(*role)),
                _ => p.fg(sample, c.role(*role)),
            };
            let text = format!("{} {}", p.dim(key), shown);
            (text, key.chars().count() + 1 + sample.chars().count())
        })
        .collect();
    out.push_str(&wrap_items(&items, "    ", width));

    // the colors with their values
    out.push_str(&format!("  {}\n", p.dim("colors")));
    let named: Vec<(&str, Spec, Color)> = KEYS
        .iter()
        .filter(|(_, key, _)| !EXT_KEYS.iter().any(|(k, _)| k == key))
        .filter_map(|(_, key, _)| def.get(key).map(|s| (*key, s, to_color(s, true_color))))
        .collect();
    let items: Vec<(String, usize)> = named
        .iter()
        .map(|(key, spec, col)| {
            let value = spec_to_string(*spec);
            (format!("{} {} {}", p.fg("██", Some(*col)), key, p.dim(&value)), 3 + key.chars().count() + 1 + value.chars().count())
        })
        .collect();
    out.push_str(&wrap_items(&items, "    ", width));
    out
}

/// Terminal width for the preview (80 if unknown).
fn preview_width() -> usize {
    crossterm::terminal::size().map(|(c, _)| c as usize).unwrap_or(80).clamp(40, 120)
}

/// `brash --preview-theme NAME`: the picture of one theme (a built-in one, one of your
/// `.theme` files, or a path), or `None` if there is no such theme.
pub fn preview(name: &str, color: bool) -> Option<String> {
    let mut w = Vec::new();
    let (def, _) = load_def(name, crate::config::config_dir().as_deref(), 0, &mut w)?;
    let mut out = String::new();
    for warning in w {
        out.push_str(&format!("{}\n", warning));
    }
    out.push_str(&render_preview(&def, name, color, truecolor(), preview_width()));
    Some(out)
}

/// `brash --preview-theme all`: every theme, the built-in ones and yours.
pub fn preview_all(color: bool) -> String {
    let names: Vec<String> = list().iter().map(|n| n.split("  (").next().unwrap_or(n).to_string()).collect();
    let mut out = String::new();
    for name in &names {
        if let Some(p) = preview(name, color) {
            out.push_str(&p);
            out.push('\n');
        }
    }
    if !truecolor() && color {
        out.push_str("(this terminal does not report true color: the colors above are the nearest of the 256-color palette)\n");
    }
    out
}

fn render_file(def: &Def, from: &str) -> String {
    let mut out = format!(
        "# brash theme file (colors of {from}).\n\
         #\n\
         # Save it as NAME.theme in the config directory (~/.config/brash/, next to brash.conf)\n\
         # and select it in brash.conf:\n\
         #\n\
         #     [style]\n\
         #     theme = \"NAME\"\n\
         #\n\
         # A color is \"#rrggbb\" (or \"#rgb\"), a palette number \"0\"-\"255\", or an ANSI name:\n\
         # black red green yellow blue magenta cyan gray dark-gray bright-red bright-green\n\
         # bright-yellow bright-blue bright-magenta bright-cyan bright-white.\n\
         # A # starts a comment. Keys you leave out keep the value of the base theme.\n\
         \n\
         # Start from another theme and only change what you write below (optional):\n\
         # base = \"dracula\"\n"
    );
    let mut section = "";
    for (sec, key, doc) in KEYS {
        if *sec != section {
            out.push_str(&format!("\n[{}]\n", sec));
            section = sec;
            if *sec == "git" {
                out.push_str("# color of the git branch according to the state of the repository\n");
            }
            if *sec == "prompt" {
                out.push_str("# one color for each prompt token (see: brash --list-prompt-tokens)\n");
            }
        }
        if EXT_KEYS.iter().any(|(k, _)| k == key) {
            // extra keys: written only if they have a color of their own; otherwise a
            // commented line shows the color they follow, ready to be uncommented
            match def.explicit(key) {
                Some(s) => out.push_str(&format!("# {}\n{:<16} = \"{}\"\n", doc, key, spec_to_string(s))),
                None => {
                    let follows = def.get(key).map_or("none".to_string(), spec_to_string);
                    out.push_str(&format!("# {}\n# {:<14} = \"{}\"\n", doc, key, follows));
                }
            }
            continue;
        }
        let value = def.get(key).map(spec_to_string).unwrap_or_default();
        out.push_str(&format!("# {}\n{:<16} = \"{}\"\n", doc, key, value));
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn themes_are_told_apart_by_the_background_they_are_for() {
        assert_eq!(for_light_background("solarized-light"), Some(true));
        assert_eq!(for_light_background("rose-pine-dawn"), Some(true));
        assert_eq!(for_light_background("dracula"), Some(false));
        assert_eq!(for_light_background("default"), Some(false));
        assert_eq!(for_light_background("terminal"), None);
        assert_eq!(for_light_background("one of mine"), None);
        // every theme whose name says light is for a light background, and the others are not
        for (name, _) in THEMES {
            let says_light = name.contains("light") || name.contains("dawn") || name.contains("latte") || name.contains("day");
            if says_light {
                assert_eq!(for_light_background(name), Some(true), "{name}");
            }
        }
    }

    use super::*;

    fn tmpdir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("brash-theme-{}-{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn no_base(_: &str) -> Option<Def> {
        None
    }

    #[test]
    fn lookup_and_aliases() {
        assert!(find("monokai").is_some());
        assert!(find("Monokai").is_some());
        assert!(find("  DRACULA ").is_some());
        assert!(find("monkoai").is_some()); // typo alias
        assert!(find("drakula").is_some());
        assert!(find("Tokyo Night").is_some());
        assert!(find("catppuccin_mocha").is_some());
        assert!(find("nope").is_none());
    }

    #[test]
    fn every_alias_points_to_a_real_theme() {
        for (a, t) in ALIASES {
            assert!(THEMES.iter().any(|(n, _)| n == t), "{a} -> {t}");
        }
    }

    #[test]
    fn names_are_unique() {
        let n = builtin_names();
        for (i, a) in n.iter().enumerate() {
            assert!(!n[i + 1..].contains(a), "duplicate theme {a}");
        }
    }

    #[test]
    fn colors_parse() {
        assert_eq!(parse_color("#ff8800"), Some(Spec::Rgb(0xff8800)));
        assert_eq!(parse_color(" #F80 "), Some(Spec::Rgb(0xff8800)));
        assert_eq!(parse_color("208"), Some(Spec::Index(208)));
        assert_eq!(parse_color("256"), None);
        assert_eq!(parse_color("Cyan"), Some(Spec::Ansi(Color::Cyan)));
        assert_eq!(parse_color("bright-red"), Some(Spec::Ansi(Color::LightRed)));
        assert_eq!(parse_color("light-red"), Some(Spec::Ansi(Color::LightRed)));
        assert_eq!(parse_color("white"), Some(Spec::Ansi(Color::Gray)));
        assert_eq!(parse_color("#12"), None);
        assert_eq!(parse_color("#gggggg"), None);
        assert_eq!(parse_color("rosa"), None);
    }

    #[test]
    fn theme_file_overrides_and_reports_problems() {
        let text = "# my theme\n[colors]\naccent = \"#112233\"  # purple-ish\npath = nope\nbogus = red\n[git]\nclean = 46\n";
        let (d, w) = parse_theme(text, "x.theme", &no_base);
        assert_eq!(d.accent, Spec::Rgb(0x112233));
        assert_eq!(d.clean, Spec::Index(46));
        assert_eq!(d.path, default_def().path); // invalid: keeps the base value
        assert_eq!(w.len(), 2, "{w:?}");
        assert!(w[0].contains("line 4") && w[0].contains("invalid color"));
        assert!(w[1].contains("line 5") && w[1].contains("unknown color"));
    }

    #[test]
    fn base_theme_is_the_starting_point() {
        let text = "[git]\nclean = \"#00ff00\"\nbase = \"dracula\"\n"; // base after the keys
        let (d, w) = parse_theme(text, "x", &|n| builtin_def(n));
        assert!(w.is_empty());
        assert_eq!(d.clean, Spec::Rgb(0x00ff00));
        assert_eq!(d.accent, builtin_def("dracula").unwrap().accent);
        let (_, w) = parse_theme("base = \"nada\"", "x", &|n| builtin_def(n));
        assert!(w[0].contains("unknown base"));
    }

    #[test]
    fn every_key_can_be_read_and_written() {
        let mut d = default_def();
        for (_, key, _) in KEYS {
            assert!(d.set(key, Spec::Index(7)));
            assert_eq!(d.get(key), Some(Spec::Index(7)));
        }
        assert!(!d.set("nope", Spec::Index(1)));
    }

    #[test]
    fn dumped_theme_reads_back_identically() {
        for name in builtin_names() {
            let def = builtin_def(name).unwrap();
            let (back, w) = parse_theme(&render_file(&def, name), "dump", &no_base);
            assert!(w.is_empty(), "{name}: {w:?}");
            assert_eq!(back, def, "{name}");
        }
    }

    #[test]
    fn dump_documents_every_key() {
        let text = render_file(&default_def(), "default");
        for (_, key, doc) in KEYS {
            let written = text.contains(&format!("{:<16} =", key)) || text.contains(&format!("# {:<14} =", key));
            assert!(text.contains(doc) && written, "{key}");
        }
        assert!(text.contains("[colors]") && text.contains("[git]"));
    }

    #[test]
    fn user_files_win_over_builtin_and_can_use_a_base() {
        let dir = tmpdir("user");
        std::fs::write(dir.join("mine.theme"), "base = \"nord\"\n[git]\nclean = \"#010203\"\n").unwrap();
        std::fs::write(dir.join("nord.theme"), "[colors]\naccent = \"#aabbcc\"\n").unwrap();
        let mut w = Vec::new();
        let (mine, themed) = load_def("mine", Some(&dir), 0, &mut w).unwrap();
        assert!(themed && w.is_empty(), "{w:?}");
        assert_eq!(mine.clean, Spec::Rgb(0x010203));
        // `base = nord` finds the user's nord.theme before the built-in one
        assert_eq!(mine.accent, Spec::Rgb(0xaabbcc));
        // a file in themes/ and a path
        std::fs::create_dir_all(dir.join("themes")).unwrap();
        std::fs::write(dir.join("themes/deep.theme"), "[colors]\nwarn = red\n").unwrap();
        assert!(load_def("deep", Some(&dir), 0, &mut w).is_some());
        assert!(load_def(dir.join("mine.theme").to_str().unwrap(), None, 0, &mut w).is_some());
        // built-in still reachable, unknown is None
        assert!(load_def("dracula", Some(&dir), 0, &mut w).is_some());
        assert!(load_def("zzz", Some(&dir), 0, &mut Vec::new()).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn themes_that_include_themselves_do_not_loop() {
        let dir = tmpdir("loop");
        std::fs::write(dir.join("a.theme"), "base = \"b\"\n").unwrap();
        std::fs::write(dir.join("b.theme"), "base = \"a\"\n").unwrap();
        let mut w = Vec::new();
        assert!(load_def("a", Some(&dir), 0, &mut w).is_some());
        assert!(w.iter().any(|m| m.contains("too deeply")), "{w:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn git_colors_follow_the_state() {
        let c = resolve(&builtin_def("dracula").unwrap(), true);
        assert_eq!(c.git(GitState::Clean), c.git_clean);
        assert_eq!(c.git(GitState::Modified), c.git_modified);
        assert_eq!(c.git(GitState::Staged), c.git_staged);
        assert_eq!(c.git(GitState::Both), c.git_both);
        assert_eq!(c.git(GitState::Unknown), c.branch);
        let all = [c.git_clean, c.git_modified, c.git_staged, c.git_both];
        for (i, a) in all.iter().enumerate() {
            assert!(!all[i + 1..].contains(a), "git states need different colors");
        }
    }

    #[test]
    fn logo_shades_follow_the_accent() {
        let s = shades_from(0xbd93f9, true);
        assert_eq!(s.base, Color::Rgb(0xbd, 0x93, 0xf9));
        let (Color::Rgb(lr, lg, lb), Color::Rgb(dr, dg, db)) = (s.light, s.dark) else { panic!() };
        assert!(lr > 0xbd && lg > 0x93 && lb > 0xf9 - 1);
        assert!(dr < 0xbd && dg < 0x93 && db < 0xf9);
        assert_ne!(shades_from(0xbd93f9, true), shades_from(0x50fa7b, true));
        assert!(matches!(shades_from(0xbd93f9, false).base, Color::Indexed(_)));
    }

    #[test]
    fn rgb_of_specs() {
        assert_eq!(spec_rgb(Spec::Rgb(0x123456)), 0x123456);
        assert_eq!(spec_rgb(Spec::Ansi(Color::Red)), 0xcd0000);
        assert_eq!(spec_rgb(Spec::Index(196)), 0xff0000);
        assert_eq!(spec_rgb(Spec::Index(16)), 0x000000);
        assert_eq!(spec_rgb(Spec::Index(232)), 0x080808);
    }

    fn lum(h: u32) -> f64 {
        luminance(h)
    }

    fn tok_rgb(d: &Def) -> Vec<u32> {
        d.tok.iter().map(|s| spec_rgb(*s)).collect()
    }

    #[test]
    fn every_token_has_its_own_color_in_every_theme() {
        for (name, p) in THEMES {
            let t = tok_rgb(&def_from_palette(p));
            for (i, a) in t.iter().enumerate() {
                for (j, b) in t.iter().enumerate().skip(i + 1) {
                    assert_ne!(a, b, "{name}: {} and {} have the same color", TOKEN_KEYS[i], TOKEN_KEYS[j]);
                }
            }
        }
        // generated colors are clearly different from the rest, not just unequal
        for (name, p) in THEMES {
            let t = tok_rgb(&def_from_palette(p));
            let anchored = [0usize, 1, 2, 5, 11]; // user host cwd root time
            for (i, a) in t.iter().enumerate().filter(|(i, _)| !anchored.contains(i)) {
                for (j, b) in t.iter().enumerate().filter(|(j, _)| *j != i) {
                    assert!(rgb_distance(*a, *b) >= 25.0, "{name}: {} is too close to {}", TOKEN_KEYS[i], TOKEN_KEYS[j]);
                }
            }
        }
        // the terminal's own 16 colors too
        let d = terminal_def();
        let all: Vec<_> = d.tok.iter().map(|s| spec_to_string(*s)).collect();
        for (i, a) in all.iter().enumerate() {
            assert!(!all[i + 1..].contains(a), "terminal theme repeats {a}");
        }
    }

    #[test]
    fn the_default_theme_is_night_blues_and_nearby_magentas() {
        let d = default_def();
        let mut all: Vec<(String, u32)> = Vec::new();
        for (_, key, _) in KEYS {
            if let Some(s) = d.get(key) {
                all.push((key.to_string(), spec_rgb(s)));
            }
        }
        assert!(all.len() >= 27, "{} colors", all.len());
        for (key, rgb) in &all {
            if matches!(key.as_str(), "sudo" | "sudo_bg") {
                continue; // bright white on red, outside the night palette on purpose
            }
            if key == "preview" {
                continue; // a gray: no hue of the night blues
            }
            if matches!(key.as_str(), "text" | "input") {
                assert_eq!(*rgb, 0xffffff, "{key} is bright white in the default theme");
                continue;
            }
            let (h, s, l) = rgb_to_hsl(*rgb);
            // blue (~200) through violet to magenta (~330): nothing green, yellow or red
            assert!((185.0..=335.0).contains(&h), "{key} #{rgb:06x} has hue {h:.0}");
            assert!(s > 0.25 && (0.3..0.9).contains(&l), "{key} #{rgb:06x} is washed out or too dark/light");
        }
        // the generated prompt colors run from blue to magenta, in the order of the keys
        let hue = |k: &str| rgb_to_hsl(spec_rgb(d.get(k).unwrap())).0;
        assert!(hue("dir") < hue("ip_public"), "dir {:.0} / ip_public {:.0}", hue("dir"), hue("ip_public"));
        // and all of them can be told apart
        let toks = tok_rgb(&d);
        for (i, a) in toks.iter().enumerate() {
            for (j, b) in toks.iter().enumerate().skip(i + 1) {
                assert_ne!(a, b, "{} and {} are the same", TOKEN_KEYS[i], TOKEN_KEYS[j]);
            }
        }
        let git = [d.clean, d.modified, d.staged, d.staged_modified].map(spec_rgb);
        for (i, a) in git.iter().enumerate() {
            for b in &git[i + 1..] {
                assert!(rgb_distance(*a, *b) >= 30.0, "git states look alike");
            }
        }
    }

    #[test]
    fn default_is_night_and_terminal_keeps_the_16_colors() {
        let mut w = Vec::new();
        let (d, themed) = load_def("default", None, 0, &mut w).unwrap();
        assert!(themed, "the default theme recolors the logo too");
        assert_eq!(d, default_def());
        assert_eq!(load_def("Night", None, 0, &mut w).unwrap().0, default_def());
        let (t, themed) = load_def("terminal", None, 0, &mut w).unwrap();
        assert!(!themed, "only `terminal` leaves the logo with its own colors");
        assert_eq!(t, terminal_def());
        assert_eq!(load_def("ansi", None, 0, &mut w).unwrap().0, terminal_def());
        assert!(matches!(t.accent, Spec::Ansi(_)) && matches!(d.accent, Spec::Rgb(_)));
        // both are listed, and a theme file that names no base starts from the default
        assert!(builtin_names().starts_with(&["default", "terminal"]));
        let (f, _) = parse_theme("[colors]\nwarn = red\n", "x", &no_base);
        assert_eq!(f.accent, default_def().accent);
        assert_eq!(f.warn, Spec::Ansi(Color::Red));
    }

    #[test]
    fn token_colors_follow_each_theme() {
        let names: Vec<&str> = THEMES.iter().map(|(n, _)| *n).collect();
        // different themes give a token different colors (a theme-specific look)
        for (k, key) in TOKEN_KEYS.iter().enumerate() {
            let mut seen = std::collections::HashSet::new();
            for (_, p) in THEMES {
                seen.insert(tok_rgb(&def_from_palette(p))[k]);
            }
            assert!(seen.len() >= names.len() - 6, "{} is too alike across themes ({} values)", key, seen.len());
        }
        // the tokens with an obvious meaning use the theme's own colors
        for (name, p) in THEMES {
            let d = def_from_palette(p);
            assert_eq!(d.get("user"), Some(Spec::Rgb(p[3])), "{name}");
            assert_eq!(d.get("host"), Some(Spec::Rgb(p[0])), "{name}");
            assert_eq!(d.get("cwd"), Some(Spec::Rgb(p[1])), "{name}");
            assert_eq!(d.get("root"), Some(Spec::Rgb(p[4])), "{name}");
            assert_eq!(d.get("time"), Some(Spec::Rgb(p[5])), "{name}");
        }
    }

    #[test]
    fn token_colors_read_well_on_the_theme_they_belong_to() {
        // light themes need dark text, dark themes light text: the generated colors must stay
        // within the lightness range of the theme's own palette (plus a margin)
        for (name, p) in THEMES {
            let own: Vec<f64> = p[..6].iter().map(|c| lum(*c)).collect();
            let (lo, hi) = (own.iter().cloned().fold(1.0, f64::min), own.iter().cloned().fold(0.0, f64::max));
            for (k, c) in tok_rgb(&def_from_palette(p)).iter().enumerate() {
                let l = lum(*c);
                assert!(l >= lo * 0.5 - 0.02 && l <= hi * 1.6 + 0.05,
                    "{name}: {} has luminance {l:.2}, palette goes {lo:.2}..{hi:.2}", TOKEN_KEYS[k]);
            }
        }
    }

    #[test]
    fn extra_keys_follow_their_group_until_set() {
        let mut d = builtin_def("dracula").unwrap();
        for (key, group) in EXT_KEYS {
            if matches!(key, "sudo" | "sudo_bg") {
                // bright white on red in every theme
                assert_eq!(d.explicit(key), Some(Spec::Ansi(if key == "sudo" { Color::White } else { Color::Red })), "{key}");
                continue;
            }
            if key == "text" {
                // every theme has its own text color
                assert_eq!(d.explicit(key), Some(Spec::Rgb(0xf8f8f2)), "dracula's text");
                continue;
            }
            if key == "preview" {
                // the suggestions: the theme's muted gray toward its text color
                assert_eq!(d.explicit(key), Some(Spec::Rgb(mix(0x6272a4, 0xf8f8f2, 70))), "dracula's suggestions");
                continue;
            }
            assert_eq!(d.explicit(key), None, "{key}");
            // follows the group (the terminal's color for variable/segment/command...)
            assert_eq!(d.get(key), if group.is_empty() { None } else { d.get(group) }, "{key}");
        }
        assert_eq!(d.get("input"), d.get("text")); // what you type has the text color unless set
        assert_eq!(d.get("time_12"), d.get("time"));
        d.set("time_12", Spec::Rgb(0x123456));
        assert_eq!(d.get("time_12"), Some(Spec::Rgb(0x123456)));
        assert_eq!(d.get("time"), builtin_def("dracula").unwrap().get("time")); // the group is untouched
        assert_eq!(d.get("time_short"), d.get("time")); // its siblings too
        // changing the group moves everything that follows it, but not what has its own color
        d.set("time", Spec::Index(1));
        assert_eq!(d.get("time_ampm"), Some(Spec::Index(1)));
        assert_eq!(d.get("time_12"), Some(Spec::Rgb(0x123456)));
        assert!(d.unset("time_12"));
        assert_eq!(d.get("time_12"), Some(Spec::Index(1)));
        assert!(!d.unset("time")); // a core key cannot be unset
    }

    #[test]
    fn theme_files_color_every_token_separately() {
        let text = "[prompt]\nhost = \"#111111\"\nhost_full = \"#222222\"\ntime = red\ntime_12 = \"#333333\"\n\
                    variable = \"#444444\"\ntext = \"#555555\"\nversion_full = none\n";
        let (d, w) = parse_theme(text, "x", &|n| builtin_def(n));
        assert!(w.is_empty(), "{w:?}");
        let c = resolve(&d, true);
        use crate::prompt::Role;
        let rgb = |h: u32| Some(Color::Rgb((h >> 16) as u8, (h >> 8) as u8, h as u8));
        assert_eq!(c.role(Role::Host), rgb(0x111111));
        assert_eq!(c.role(Role::HostFull), rgb(0x222222)); // \H apart from \h
        assert_eq!(c.role(Role::Time12), rgb(0x333333)); // \T apart from \t
        assert_eq!(c.role(Role::Time), Some(Color::Red));
        assert_eq!(c.role(Role::TimeAmPm), Some(Color::Red)); // still follows time
        assert_eq!(c.role(Role::Variable), rgb(0x444444));
        assert_eq!(c.role(Role::Plain), rgb(0x555555));
        assert_eq!(c.role(Role::VersionFull), c.role(Role::Version)); // `none` = follow the group
        // by default, literal text and variables use the terminal's color
        let plain = resolve(&builtin_def("dracula").unwrap(), true);
        assert_eq!(plain.role(Role::Plain), Some(Color::Rgb(0xf8, 0xf8, 0xf2))); // dracula's text
        assert_eq!(plain.role(Role::Variable), None);
        // and `none` on a key that cannot be none is reported
        let (_, w) = parse_theme("[prompt]\nuser = none\n", "x", &no_base);
        assert!(w[0].contains("cannot be"), "{w:?}");
    }

    #[test]
    fn the_command_history_marks_are_themable_like_everything_else() {
        use crate::prompt::Role;
        // in every built-in theme the ◆ and ❯ follow the accent, and the command is dim
        for name in builtin_names() {
            let d = builtin_def(name).unwrap();
            assert_eq!(d.get("mark"), Some(d.accent), "{name}");
            assert_eq!(d.get("arrow"), Some(d.accent), "{name}");
            assert_eq!(d.get("command"), None, "{name}");
            let c = resolve(&d, true);
            assert_eq!(c.role(Role::Mark), c.role(Role::Arrow));
            assert_eq!(c.role(Role::Command), None);
            // \G is the branch, colored by git state like \g
            assert_eq!(c.role(Role::Git(GitState::Clean)), Some(c.git_clean));
        }
        // a theme file sets each of them on its own
        let (d, w) = parse_theme("base = \"dracula\"\n[prompt]\nmark = \"#ff0000\"\narrow = 46\ncommand = red\n", "x", &|n| builtin_def(n));
        assert!(w.is_empty(), "{w:?}");
        let c = resolve(&d, true);
        assert_eq!(c.role(Role::Mark), Some(Color::Rgb(255, 0, 0)));
        assert_eq!(c.role(Role::Arrow), Some(Color::Indexed(46)));
        assert_eq!(c.role(Role::Command), Some(Color::Red));
        // setting the accent moves the marks that have no color of their own
        let (d, _) = parse_theme("base = \"dracula\"\n[colors]\naccent = \"#010203\"\n[prompt]\narrow = \"#0000ff\"\n", "x", &|n| builtin_def(n));
        let c = resolve(&d, true);
        assert_eq!(c.role(Role::Mark), Some(Color::Rgb(1, 2, 3)));
        assert_eq!(c.role(Role::Arrow), Some(Color::Rgb(0, 0, 255)));
        // "none" gives the command its dim look back
        let (d, _) = parse_theme("base = \"dracula\"\n[prompt]\ncommand = red\n", "x", &|n| builtin_def(n));
        // without a base the theme starts from the default one, where the command is dim already
        let (d2, w) = parse_theme("[prompt]\ncommand = none\n", "x", &|_| None);
        assert!(w.is_empty());
        assert_eq!(d2.get("command"), None);
        // with a base that colors it, `none` takes the color away
        let (d3, _) = parse_theme("base = \"x\"\n[prompt]\ncommand = none\n", "x", &|_| Some(d.clone()));
        assert_eq!(d3.get("command"), None);
        // and the dump of a theme lists the three, with a way to set them
        let dump = render_file(&builtin_def("nord").unwrap(), "nord");
        for key in ["command", "mark", "arrow"] {
            assert!(dump.contains(&format!("# {:<14} =", key)), "{key}");
        }
    }

    #[test]
    fn the_preview_shows_every_color_with_its_value() {
        let d = builtin_def("dracula").unwrap();
        let text = render_preview(&d, "dracula", false, true, 80);
        assert!(!text.contains('\x1b'), "plain text must have no escape sequences");
        assert!(text.starts_with("dracula\n"));
        // the sample header, the marks and the four git states
        assert!(text.contains("◆ ~/repos/brash (main) ❯ ls -la"), "{text}");
        for s in ["✓ 50ms", "✗ exit 1", "⠋ running", "clean", "changed", "staged", "staged + changed"] {
            assert!(text.contains(s), "{s}");
        }
        // every key of the prompt section has its sample, and the colors list gives the values
        for (_, key, _) in KEYS.iter().filter(|(s, ..)| *s == "prompt") {
            assert!(text.contains(&format!("{} ", key)), "no sample for {key}");
        }
        for key in ["accent", "path", "success", "error", "warn", "line", "logo", "clean", "modified", "staged_modified"] {
            assert!(text.contains(&format!(" {} ", key)) || text.contains(&format!(" {} #", key)), "{key} not listed");
        }
        assert!(text.contains("#bd93f9") && text.contains("#50fa7b")); // dracula's accent and green
    }

    #[test]
    fn the_preview_is_painted_with_the_theme_colors() {
        let d = builtin_def("dracula").unwrap();
        let text = render_preview(&d, "dracula", true, true, 80);
        for sgr in ["38;2;189;147;249", "38;2;80;250;123", "38;2;255;85;85", "38;2;255;184;108"] {
            assert!(text.contains(sgr), "missing {sgr}");
        }
        // 256-color terminals get the nearest palette color, not a true-color sequence
        let low = render_preview(&d, "dracula", true, false, 80);
        assert!(low.contains("38;5;") && !low.contains("38;2;"));
        // the terminal's own colors are used by name
        let def = render_preview(&terminal_def(), "terminal", true, true, 80);
        assert!(def.contains("\x1b[36m") && def.contains("\x1b[32m"));
        // and a theme's picture never leaves a color on (every paint is closed)
        assert!(text.matches("\x1b[0m").count() >= text.matches("\x1b[3").count());
    }

    #[test]
    fn the_preview_wraps_to_the_width() {
        let d = builtin_def("nord").unwrap();
        for width in [40usize, 60, 100] {
            let text = render_preview(&d, "nord", false, true, width);
            for line in text.lines() {
                assert!(line.chars().count() <= width.max(72), "{width}: {line:?}");
            }
        }
    }

    #[test]
    fn every_documented_token_points_at_a_real_color_key() {
        use crate::prompt::{Role, PROMPT_TOKENS};
        let known = |name: &str| {
            TOKEN_KEYS.contains(&name) || EXT_KEYS.iter().any(|(k, _)| *k == name)
        };
        let colors = resolve(&default_def(), true);
        for (_, tok, role, _) in PROMPT_TOKENS {
            if matches!(role, Role::Git(_)) {
                continue; // the four git colors
            }
            let name = role.theme_color();
            assert!(known(name), "{tok} uses the color key {name}, which no theme file can set");
            // and every theme gives it a color, except the ones that follow the terminal's
            let none_ok = matches!(name, "text" | "variable" | "command" | "segment" | "result_time");
            assert!(colors.role(*role).is_some() || none_ok, "{tok} ({name}) has no color in the default theme");
        }
        // both outcomes of \? and both states of \B have a key
        for r in [Role::Exit(true), Role::Exit(false), Role::Battery(true), Role::Battery(false), Role::Result(true), Role::Result(false), Role::ResultTime] {
            assert!(known(r.theme_color()), "{r:?}");
        }
    }

    #[test]
    fn new_colors_follow_the_group_they_belong_to() {
        let d = builtin_def("nord").unwrap();
        for (key, parent) in [
            ("exit_ok", "success"), ("exit_fail", "error"), ("duration", "warn"), ("path_short", "cwd"),
            ("ahead_behind", "branch"), ("staged_count", "staged"), ("changed_count", "modified"),
            ("untracked_count", "modified"), ("stash", "branch"), ("operation", "error"), ("repo", "path"),
            ("repo_path", "dir"), ("tag", "branch"), ("remote", "dir"), ("pyenv", "shell"), ("ssh", "warn"),
            ("battery", "success"), ("battery_low", "error"), ("uptime", "version"),
            ("result_ok", "success"), ("result_fail", "error"), ("memory", "tty"), ("cpus", "uptime"), ("cpu", "warn"), ("load", "cpu"), ("temp", "cpu"), ("net", "ip"), ("graph", "cpu"),
        ] {
            assert_eq!(d.get(key), d.get(parent), "{key} should follow {parent}");
            assert!(d.explicit(key).is_none(), "{key}");
        }
        assert_eq!(d.get("segment"), None); // the terminal's own color
        assert_eq!(d.get("result_time"), None); // dim
        // and each can be set on its own, in a theme file
        let (d, w) = parse_theme("[git]\nahead_behind = \"#112233\"\n[prompt]\nbattery_low = red\nduration = 99\n", "x", &|n| builtin_def(n));
        assert!(w.is_empty(), "{w:?}");
        let c = resolve(&d, true);
        use crate::prompt::Role;
        assert_eq!(c.role(Role::GitSync), Some(Color::Rgb(0x11, 0x22, 0x33)));
        assert_eq!(c.role(Role::Battery(true)), Some(Color::Red));
        assert_eq!(c.role(Role::Duration), Some(Color::Indexed(99)));
        // the siblings are untouched
        assert_eq!(c.role(Role::Stash), resolve(&builtin_def("default").unwrap(), true).role(Role::Stash));
    }

    #[test]
    fn the_preview_shows_the_new_tokens_too() {
        let text = render_preview(&default_def(), "default", false, true, 100);
        for (key, _, sample) in SAMPLES {
            assert!(text.contains(&format!("{} {}", key, sample)), "no sample for {key}");
        }
        for key in ["ahead_behind", "staged_count", "remote", "exit_fail", "battery_low", "uptime", "segment"] {
            assert!(text.contains(key), "{key}");
        }
    }

    #[test]
    fn samples_cover_every_prompt_key() {
        for key in TOKEN_KEYS.iter().copied().chain(EXT_KEYS.iter().map(|(k, _)| *k)) {
            assert!(SAMPLES.iter().any(|(k, _, _)| *k == key), "{key} has no sample");
        }
        for (_, key, _) in KEYS.iter().filter(|(s, ..)| *s == "prompt") {
            assert!(SAMPLES.iter().any(|(k, _, _)| k == key), "{key} has no sample");
        }
    }

    #[test]
    fn previewing_a_theme_by_name() {
        assert!(preview("dracula", false).unwrap().contains("dracula"));
        assert!(preview("Tokyo Night", false).is_some());
        assert!(preview("no-such-theme", false).is_none());
        let all = preview_all(false);
        for n in builtin_names() {
            assert!(all.contains(&format!("{}\n", n)), "{n}");
        }
    }

    #[test]
    fn every_theme_has_a_text_color_that_suits_it() {
        let light = |n: &str| n.contains("light") || n == "catppuccin-latte" || n == "rose-pine-dawn";
        for (name, p) in THEMES {
            let d = builtin_def(name).unwrap();
            assert_eq!(d.explicit("text"), Some(Spec::Rgb(p[7])), "{name}");
            // what you type follows the text color until it is set
            assert_eq!(d.get("input"), d.get("text"), "{name}");
            // light text on dark themes, dark text on light ones
            let l = luminance(p[7]);
            if light(name) {
                assert!(l < 0.35, "{name}: its text is too light ({l:.2})");
            } else {
                assert!(l > 0.25, "{name}: its text is too dark ({l:.2})");
            }
        }
        // the default theme: bright white; the terminal's own colors: its brightest white
        assert_eq!(default_def().explicit("text"), Some(Spec::Rgb(0xffffff)));
        assert_eq!(default_def().get("input"), Some(Spec::Rgb(0xffffff)));
        assert_eq!(terminal_def().explicit("text"), Some(Spec::Ansi(Color::White)));
        assert_eq!(parse_color("bright-white"), Some(Spec::Ansi(Color::White)));
    }

    #[test]
    fn text_and_input_are_set_apart_in_a_theme_file() {
        use crate::prompt::Role;
        let (d, w) = parse_theme("base = \"nord\"\n[prompt]\ntext = \"#111111\"\ninput = \"#222222\"\n", "x", &|n| builtin_def(n));
        assert!(w.is_empty(), "{w:?}");
        let c = resolve(&d, true);
        assert_eq!(c.role(Role::Plain), Some(Color::Rgb(0x11, 0x11, 0x11)));
        assert_eq!(c.by_key("input"), Some(Color::Rgb(0x22, 0x22, 0x22)));
        // only `text`: what you type follows it
        let (d, _) = parse_theme("base = \"nord\"\n[prompt]\ntext = \"#111111\"\n", "x", &|n| builtin_def(n));
        assert_eq!(resolve(&d, true).by_key("input"), Some(Color::Rgb(0x11, 0x11, 0x11)));
        // `none` on `input` goes back to following the text; on `text` it is the terminal's color
        let (d, _) = parse_theme("base = \"nord\"\n[prompt]\ninput = \"#222222\"\ninput = none\n", "x", &|n| builtin_def(n));
        assert_eq!(d.explicit("input"), None);
        let (d, w) = parse_theme("base = \"nord\"\n[prompt]\ntext = none\n", "x", &|n| builtin_def(n));
        assert!(w.is_empty());
        let c = resolve(&d, true);
        assert_eq!((c.role(Role::Plain), c.by_key("input")), (None, None));
        // the dump shows both
        let dump = render_file(&builtin_def("dracula").unwrap(), "dracula");
        assert!(dump.contains("text             = \"#f8f8f2\"") && dump.contains("# input"), "{dump}");
    }

    #[test]
    fn extra_keys_survive_a_dump() {
        let mut d = builtin_def("nord").unwrap();
        d.set("host_full", Spec::Rgb(0xabcdef));
        d.set("text", Spec::Index(250));
        let (back, w) = parse_theme(&render_file(&d, "x"), "dump", &no_base);
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(back, d);
        assert_eq!(back.explicit("host_full"), Some(Spec::Rgb(0xabcdef)));
        assert_eq!(back.explicit("time_12"), None);
        // the keys that follow their group show up commented out, with the color they follow
        let text = render_file(&d, "x");
        assert!(text.contains("# time_12"), "{text}");
    }

    #[test]
    fn prompt_keys_are_in_theme_files() {
        let (d, w) = parse_theme("[prompt]\nuser = \"#010203\"\nip_public = 99\ntime = red\n", "x", &no_base);
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(d.get("user"), Some(Spec::Rgb(0x010203)));
        assert_eq!(d.get("ip_public"), Some(Spec::Index(99)));
        assert_eq!(d.get("time"), Some(Spec::Ansi(Color::Red)));
        let text = render_file(&default_def(), "default");
        assert!(text.contains("[prompt]"));
        for key in TOKEN_KEYS {
            assert!(text.contains(&format!("{:<16} =", key)), "{key}");
        }
        // every prompt color of the resolved theme is addressable by role
        let c = resolve(&builtin_def("dracula").unwrap(), true);
        for r in [crate::prompt::Role::User, crate::prompt::Role::Ip, crate::prompt::Role::IpPublic, crate::prompt::Role::RootSymbol] {
            assert!(c.role(r).is_some());
        }
        assert!(c.role(crate::prompt::Role::Plain).is_some()); // the text has the theme's color
    }

    #[test]
    fn mixing() {
        assert_eq!(mix(0xff0000, 0x000000, 100), 0xff0000);
        assert_eq!(mix(0xff0000, 0x0000ff, 50), 0x7f007f);
        assert_eq!(mix(0x102030, 0x102030, 75), 0x102030);
    }

    #[test]
    fn palette_mapping() {
        assert_eq!(to_256(0, 0, 0), 16);
        assert_eq!(to_256(255, 255, 255), 231);
        assert_eq!(to_256(255, 0, 0), 196);
        assert_eq!(to_256(0xff, 0x79, 0xc6), 212); // dracula pink -> 256-color pink
        assert!((232..=255).contains(&to_256(128, 128, 128)));
    }
}

//! `brash-config`: the settings that are easy to choose, in groups, each with an example that changes as
//! you change it. Everything is written to `brash.conf` at once, when you leave with `Enter`: the line of
//! the setting is changed where it is, or the commented one is switched on, or a new one is added.
//! Also `brash-config export NAME`, `import NAME` and `doctor`.

use std::cell::Cell;
use std::io;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Paragraph, Widget, Wrap};

use crate::config::Config;

/// One setting: where it goes in `brash.conf`, what it is, and the values it can have.
struct Row {
    group: &'static str,
    key: &'static str,
    /// the section of `brash.conf` (empty: it is not written: the profile)
    section: &'static str,
    /// written between quotes
    quote: bool,
    title: &'static str,
    about: &'static str,
    /// (what is written in the file, what it is called)
    options: Vec<(String, String)>,
    at: usize,
    was: usize,
    /// the value it has when the file says nothing
    default: &'static str,
    /// `0` was pressed: the line is commented out, not changed
    reset: bool,
}

const ON_OFF: &[(&str, &str)] = &[("1", "on"), ("0", "off")];

fn opts(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter().map(|(v, l)| (v.to_string(), l.to_string())).collect()
}

/// The setting with `current` chosen; a value that is not among the options is kept as one more.
#[allow(clippy::too_many_arguments)]
fn row(group: &'static str, key: &'static str, section: &'static str, quote: bool, title: &'static str, about: &'static str, default: &'static str, list: &[(&str, &str)], current: &str) -> Row {
    with_options(group, key, section, quote, title, about, default, opts(list), current)
}

#[allow(clippy::too_many_arguments)]
fn with_options(group: &'static str, key: &'static str, section: &'static str, quote: bool, title: &'static str, about: &'static str, default: &'static str, mut options: Vec<(String, String)>, current: &str) -> Row {
    let at = match options.iter().position(|(v, _)| v == current) {
        Some(i) => i,
        None => {
            options.insert(0, (current.to_string(), "yours".to_string()));
            0
        }
    };
    Row { group, key, section, quote, title, about, options, at, was: at, default, reset: false }
}

fn gradient_text(look: &crate::look::Look) -> String {
    match look.gradient {
        None if look.gradient_theme => "theme".to_string(),
        None => "0".to_string(),
        Some(((r1, g1, b1), (r2, g2, b2))) => format!("#{r1:02x}{g1:02x}{b1:02x}, #{r2:02x}{g2:02x}{b2:02x}"),
    }
}

/// Is there a program called `name` in the PATH?
fn in_path(name: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(name).is_file()))
}

/// The editors that can be chosen: those in the PATH, your aliases that run one, and what `$VISUAL` and
/// `$EDITOR` say (which is what is used when `editor` says nothing).
fn editors(current: &str) -> Vec<(String, String)> {
    const KNOWN: &[(&str, &str)] = &[("nvim", "nvim"), ("vim", "vim"), ("vi", "vi"), ("nano", "nano"), ("hx", "helix"), ("micro", "micro"), ("emacs", "emacs"), ("code -w", "VS Code"), ("subl -w", "Sublime Text"), ("kak", "kakoune")];
    let from_env = ["VISUAL", "EDITOR"].iter().find_map(|v| std::env::var(v).ok().filter(|e| !e.trim().is_empty()));
    let mut list = vec![(String::new(), from_env.map_or("$VISUAL / $EDITOR".to_string(), |e| format!("env: {e}")))];
    for (cmd, label) in KNOWN {
        if in_path(cmd.split_whitespace().next().unwrap_or(cmd)) {
            list.push((cmd.to_string(), label.to_string()));
        }
    }
    // an alias of yours that runs one of them: the shell that runs the editor reads it
    for (name, command) in crate::aliases::all() {
        let program = command.split_whitespace().find(|w| !w.contains('=') && *w != "sudo" && *w != "env").unwrap_or("");
        let program = program.rsplit('/').next().unwrap_or(program);
        if KNOWN.iter().any(|(k, _)| k.split_whitespace().next() == Some(program)) && !list.iter().any(|(v, _)| *v == name) {
            list.push((name.clone(), format!("{name} (alias)")));
        }
    }
    if !current.is_empty() && !list.iter().any(|(v, _)| v == current) {
        list.push((current.to_string(), "yours".to_string()));
    }
    list
}

/// What `notify_command` is written as in the file: quoted, so that its own quotes are left alone.
fn command_text(c: &str) -> String {
    if c.contains('\'') {
        format!("\"{c}\"")
    } else {
        format!("'{c}'")
    }
}

/// The groups, in the order they are shown.
const PROFILE: &str = "Profile";
const LOOK: &str = "Look";
const EFFECTS: &str = "Effects";
const LOGO: &str = "Logo";
const TYPING: &str = "While you type";
const RUNNING: &str = "While it runs";
const HISTORY: &str = "History";
const OUTPUT: &str = "Output";
const PROJECTS: &str = "Projects";
const GIT: &str = "Git";
const AI: &str = "AI agents";
const TMUX: &str = "tmux";
const NOTIFY: &str = "Notifications";
const SAFETY: &str = "Care";
const EDITOR: &str = "Editor";
const KEYS: &str = "Keys";
const BAR: &str = "Bar";
const SYSTEM: &str = "System";

/// A few settings together: (name, what it is, the settings).
/// (a name, what it is, and the settings it gives: key and value)
type Preset = (&'static str, &'static str, &'static [(&'static str, &'static str)]);
const PRESETS: &[Preset] = &[
    ("minimal", "nothing that moves or decorates", &[("icons", "none"), ("border", "plain"), ("gradient", "0"), ("block_gap", "blank"), ("block_time", "0"), ("animations", "0"), ("breathe", "0"), ("run_timer", "0"), ("show_banner", "0"), ("minimap", "0"), ("mark_copyable", "0")]),
    ("developer", "icons, a gradient, the time of each command and every help on", &[("icons", "nerd"), ("border", "rounded"), ("gradient", "#ff5f87, #5f87ff"), ("block_gap", "rule"), ("block_time", "1"), ("animations", "1"), ("breathe", "1"), ("run_timer", "1"), ("show_banner", "1"), ("minimap", "1"), ("project_file", "1"), ("link_menu", "1"), ("mark_copyable", "1"), ("command_preview", "1")]),
    ("quiet", "decorated, but nothing moves", &[("icons", "nerd"), ("border", "rounded"), ("gradient", "0"), ("block_gap", "blank"), ("animations", "0"), ("breathe", "0"), ("run_timer", "1"), ("show_banner", "0")]),
];

/// The folder of the settings that you keep with a name.
fn kept_dir() -> Option<PathBuf> {
    Some(crate::config::config_dir()?.join("settings"))
}

/// The names of the settings you kept (`brash-config export NAME`).
fn kept() -> Vec<String> {
    let Some(dir) = kept_dir() else { return Vec::new() };
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "conf"))
        .filter_map(|e| e.path().file_stem().map(|s| s.to_string_lossy().to_string()))
        .collect();
    names.sort();
    names
}

/// `key = value` lines of a settings file, by section.
fn read_pairs(text: &str) -> Vec<(String, String, String)> {
    let mut section = String::new();
    let mut out = Vec::new();
    for line in text.lines() {
        let code = crate::config::strip_comment(line).trim();
        if let Some(name) = code.strip_prefix('[').and_then(|c| c.strip_suffix(']')) {
            section = name.trim().to_lowercase();
        } else if let Some((k, v)) = code.split_once('=') {
            out.push((section.clone(), k.trim().to_string(), v.trim().to_string()));
        }
    }
    out
}

/// `text` without the quotes that go around it in the file.
fn plain(text: &str) -> String {
    crate::config::unquote(text)
}

fn rows(config: &Config) -> Vec<Row> {
    let look = config.look;
    let icons = match look.icons {
        crate::look::Icons::None => "none",
        crate::look::Icons::Nerd => "nerd",
        crate::look::Icons::Emoji => "emoji",
    };
    let border = match look.border {
        BorderType::Rounded => "rounded",
        BorderType::Double => "double",
        BorderType::Thick => "thick",
        _ => "plain",
    };
    let b = |v: bool| if v { "1" } else { "0" };
    let cursor_style = match look.cursor {
        crate::look::CursorStyle::Block => "block",
        crate::look::CursorStyle::Underline => "underline",
        crate::look::CursorStyle::Soft => "soft",
    };
    let cursor_blink = match look.cursor_blink {
        crate::look::Blink::Still => "0",
        crate::look::Blink::Blinking => "blink",
        crate::look::Blink::Breathing => "breathe",
    };
    let idle_fx = look.idle_fx.text();
    let idle_color = match look.idle_color {
        crate::look::IdleColor::Theme => "theme".to_string(),
        crate::look::IdleColor::Green => "green".to_string(),
        crate::look::IdleColor::Rgb(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"),
    };
    let idle_density = match look.idle_density {
        crate::look::Density::Low => "low",
        crate::look::Density::Medium => "medium",
        crate::look::Density::High => "high",
    };
    let zebra = match look.zebra {
        None => "0",
        Some(ratatui::style::Color::Indexed(254)) => "light",
        Some(_) => "dark",
    };
    let mode = match config.mode {
        crate::config::Mode::Full => "full",
        crate::config::Mode::Simple => "simple",
        crate::config::Mode::Minimal => "minimal",
        crate::config::Mode::Empty => "minimal",
    };
    let notify = match config.notify {
        crate::notify::How::Off => "0",
        crate::notify::How::Bell => "bell",
        crate::notify::How::Osc => "osc",
        crate::notify::How::Command => "command",
    };
    let themes: Vec<(String, String)> = crate::gallery::names().into_iter().map(|n| (n.clone(), n)).collect();
    let theme = config.theme.clone().unwrap_or_else(|| "default".to_string());
    let command = config.notify_command.as_deref().map_or("\"\"".to_string(), command_text);
    let fx = config.logo_fx.clone().unwrap_or_else(|| "none".to_string());
    let mut fx_options = vec![("none".to_string(), "none".to_string())];
    fx_options.extend(crate::fx::names().into_iter().filter(|n| *n != "none").map(|n| (n.to_string(), n.to_string())));
    let mut profiles = vec![(String::new(), "choose one".to_string())];
    profiles.extend(PRESETS.iter().map(|(n, _, _)| (n.to_string(), n.to_string())));
    profiles.extend(kept().into_iter().map(|n| (format!("file:{n}"), format!("yours: {n}"))));
    let key = |name: &'static str, title: &'static str, about: &'static str, default: &'static str, extra: &[(&str, &str)]| {
        let mut list: Vec<(&str, &str)> = vec![(default, "default")];
        list.extend(extra.iter().copied());
        list.push(("none", "none"));
        row(KEYS, name, "keys", true, title, about, default, &list, &config.keymap.text_of(name))
    };
    let extra = |group: &'static str, name: &'static str, quoted: bool, title: &'static str, about: &'static str, options: &[(&str, &str)]| {
        row(group, name, "style", quoted, title, about, crate::extras::default_text(name), options, &config.extras.text(name))
    };
    let tmux = |name: &'static str, quoted: bool, title: &'static str, about: &'static str, default: &'static str, options: &[(&str, &str)]| {
        row(TMUX, name, "style", quoted, title, about, default, options, &config.tmux.text(name))
    };
    vec![
        with_options(PROFILE, "profile", "", true, "Profile", "Several settings at once: choose one and the ones it sets change below (you can still change each one). Nothing is written until you save. The ones you keep with brash-config export NAME are here too.", "", profiles, ""),
        row(LOOK, "icons", "style", true, "Icons", "Icons before files in the Tab lists, and before each kind of command in the history. Nerd needs a Nerd Font in your terminal: if you see squares or blanks in the example, it has none, and emoji is the one to choose.", "none", &[("none", "off"), ("nerd", "Nerd Font"), ("emoji", "emoji")], icons),
        with_options(LOOK, "theme", "style", true, "Theme", "The colors of the bar, the prompt and the lists. Move through them and the example takes them at once (brash-themes shows each on your own bar).", "default", themes, &theme),
        row(LOOK, "border", "style", true, "Border", "The lines of the boxes (the tour, the lists, panels) and of the bar.", "plain", &[("plain", "plain"), ("rounded", "rounded"), ("double", "double"), ("thick", "thick")], border),
        row(LOOK, "gradient", "style", true, "Gradient", "The lines of the bar go from one color to another: by default those of the theme (its accent to its path color), or two you choose.", "theme", &[("theme", "from the theme"), ("0", "off"), ("#ff5f87, #5f87ff", "pink → blue"), ("#f5a97f, #c6a0f6", "peach → violet"), ("#7dcfff, #bb9af7", "cyan → purple"), ("#a6e3a1, #89b4fa", "green → blue"), ("#f9e2af, #f38ba8", "yellow → rose")], &gradient_text(&look)),
        extra(LOOK, "bar_shape", true, "Shape of the bar", "What is written around the bar goes in blocks of color: arrows (Powerline), rounded, slanted, flames, faded or plain blocks. The first four need a Nerd Font (or one with the Powerline signs).", &[("none", "text alone"), ("arrow", "arrows"), ("round", "rounded"), ("slant", "slanted"), ("flame", "flames"), ("fade", "faded"), ("block", "blocks")]),
        extra(LOOK, "bar_shape_fill", true, "…filled with", "The colors of the blocks: whole, a dark shade with the text in the color, or from one color to another like the lines of the bar.", &[("solid", "the color"), ("soft", "a dark shade"), ("gradient", "a gradient")]),
        extra(LOOK, "bar_shape_rows", true, "…in", "The rows above and under the bar, what is written on its lines, or both.", &[("around", "its rows"), ("lines", "on the lines"), ("all", "both")]),
        extra(LOOK, "bar_shape_gap", false, "…set apart", "A space between the blocks, each with its own ends.", ON_OFF),
        row(LOOK, "block_gap", "style", true, "Between commands", "What goes before each command: an empty line, or a fine line.", "blank", &[("blank", "empty line"), ("rule", "fine line")], if look.gap == crate::look::Gap::Rule { "rule" } else { "blank" }),
        row(LOOK, "result_right", "style", false, "Result at the right", "How a command went (✓ 3ms) at the right end of its own line, instead of in a line of its own below the output. If the line has gone off the screen by the time it ends, it goes below as always.", "0", ON_OFF, b(look.result_right)),
        row(LOOK, "block_time", "style", false, "Time of each command", "The time of day it ended, faint, at the end of the line that says how it went.", "0", ON_OFF, b(look.block_time)),
        row(LOOK, "cursor_style", "style", true, "Cursor", "How the cursor of the line looks: a block, an underline, or the letter in the accent color.", "block", &[("block", "block"), ("underline", "underline"), ("soft", "soft color")], cursor_style),
        row(LOOK, "cursor_blink", "style", true, "Cursor moves", "After half a second without typing the cursor blinks, or breathes (its color rises and falls). Animations off leaves it still.", "0", &[("0", "still"), ("blink", "blink"), ("breathe", "breathe")], cursor_blink),
        row(LOOK, "block_bar", "style", false, "Stripe on each command", "A stripe before the command and its result, green if it worked and red if not.", "0", ON_OFF, b(look.block_bar)),
        row(LOOK, "syntax_colors", "style", false, "Colors in diffs and JSON", "The + and - of a diff and the keys of JSON in the output have color.", "1", ON_OFF, b(look.syntax)),
        row(LOOK, "log_colors", "style", false, "Colors in logs", "ERROR, WARN, INFO and DEBUG in logs have their color.", "1", ON_OFF, b(look.log_colors)),
        row(LOOK, "indent_guides", "style", false, "Indentation guides", "Faint vertical guides in the indentation of the output (JSON, trees). A copy of the output has them too.", "0", ON_OFF, b(look.indent_guides)),
        row(LOOK, "zebra", "style", true, "Zebra stripes", "A faint background on every other line of output. It paints cells, so it does not suit a transparent terminal.", "0", &[("0", "off"), ("dark", "for dark"), ("light", "for light")], zebra),
        row(EFFECTS, "idle_fx", "style", true, "Screen when idle", "After a while without touching anything something fills the empty part of the screen. Any key ends it. Several can be written in brash.conf (idle_fx = \"matrix, hex\") and they take turns. It needs fixed_bar and animations.", "0", &[("0", "off"), ("matrix", "matrix rain"), ("binary", "zeros and ones"), ("hex", "hexadecimal"), ("rain", "rain"), ("fire", "fire"), ("all", "all, in turn")], &idle_fx),
        row(EFFECTS, "idle_after", "style", false, "It begins after", "Seconds without touching anything before the screen when idle begins.", "120", &[("30", "30 s"), ("60", "1 min"), ("120", "2 min"), ("300", "5 min"), ("600", "10 min")], &look.idle_after.to_string()),
        row(EFFECTS, "idle_color", "style", true, "Color of it", "The accent and colors of the theme (the fire has its own), or the green of the films.", "theme", &[("theme", "from the theme"), ("green", "green")], &idle_color),
        row(EFFECTS, "idle_density", "style", true, "How much of it", "How many columns or rows have something: few, some or many.", "medium", &[("low", "little"), ("medium", "some"), ("high", "a lot")], idle_density),
        row(EFFECTS, "idle_lock", "style", false, "Lock", "The screen stays locked until you type the password of your user (a key or the mouse asks for it; five seconds without input and the effect comes back). It is checked as your system does, in /etc/shadow.", "0", ON_OFF, b(look.idle_lock)),
        row(EFFECTS, "error_glitch", "style", false, "Glitch on failure", "The command that failed glitches on the bar, where it was shown, for half a second.", "0", ON_OFF, b(look.glitch)),
        row(EFFECTS, "cd_sweep", "style", false, "Light on cd", "A light runs along the top line of the bar when the directory changes.", "0", ON_OFF, b(look.sweep)),
        row(BAR, "mode", "style", true, "Bar", "How much of the bar is drawn: all of it, the top line and the row above, or only the lines you type.", "full", &[("full", "full"), ("simple", "simple"), ("minimal", "minimal")], mode),
        extra(BAR, "bar_mood", false, "Mood of the bar", "The lines of the bar lean to a color, very slowly, with how busy the machine is, the hour, or a command that has just failed.", &[("0", "off"), ("load", "how busy it is"), ("hour", "the hour"), ("result", "a failure"), ("all", "all")]),
        extra(BAR, "frame", true, "Frame", "A line above and below, or a frame all around the terminal. A program that takes the screen has all of it. It needs the fixed bar, and room (see below).", &[("0", "off"), ("lines", "above and below"), ("full", "all around")]),
        extra(BAR, "frame_progress", false, "…shows the progress", "It fills up as the command advances, with the clock.", ON_OFF),
        extra(BAR, "frame_state", false, "…says how it goes", "Red for a moment when a command fails, and always if you are root; in the warning color over ssh.", ON_OFF),
        extra(BAR, "frame_top_left", true, "…above, left", "What is written on it, with the tokens of the prompts. There are six places: frame_top_ and frame_bottom_, left, center and right, in brash.conf.", &[("", "nothing"), ("\\w", "the directory"), ("\\u@\\h", "user and host")]),
        extra(BAR, "frame_bottom_right", true, "…below, right", "What is written on it, with the tokens of the prompts.", &[("", "nothing"), ("\\t", "the time"), ("\\g", "the branch")]),
        extra(BAR, "frame_below", false, "…needs", "In a terminal with fewer columns there is no frame.", &[("0", "any width"), ("60", "60 columns"), ("80", "80 columns"), ("120", "120 columns")]),
        extra(BAR, "frame_tmux", false, "…in tmux too", "The panes of tmux have borders of their own: off, there is no frame inside them.", ON_OFF),
        row(LOGO, "show_banner", "style", false, "Logo at the start", "The logo that is printed when brash starts.", "1", ON_OFF, b(config.show_banner)),
        with_options(LOGO, "logo_fx", "style", true, "Effect of the logo", "How the logo comes in (brash --list-logo-fx tells each). Animations off leaves it still.", "none", fx_options, &fx),
        row(TYPING, "command_preview", "style", false, "Suggestion as you type", "What brash would complete, faint after what you wrote; → takes it.", "1", ON_OFF, b(config.preview)),
        row(TYPING, "highlight", "style", false, "Colors as you type", "The line you type in colors: a command that does not exist, a path, a string.", "1", ON_OFF, b(config.highlight)),
        row(TYPING, "history_expand", "style", false, "!! and !$", "!!, !$, !git and ^old^new are written out when you press Enter, and a second Enter runs them.", "1", ON_OFF, b(config.history_expand)),
        row(TYPING, "completion_anywhere", "style", false, "Tab by the middle", "If no name begins with the word, Tab offers those that have it anywhere in the name.", "0", ON_OFF, b(config.completion_anywhere)),
        row(TYPING, "completion_keep", "style", false, "fish stays for Tab", "The fish that Tab asks for options and subcommands stays open, so it answers sooner the first time too. Read when brash starts.", "1", ON_OFF, b(config.completion_keep)),
        extra(TYPING, "images", true, "Pictures", "An image chosen in the list of Tab is shown next to it: as it is in kitty, Ghostty, WezTerm and iTerm2 (inside tmux, with allow-passthrough on), and in blocks of color in the others.", &[("auto", "as the terminal can"), ("blocks", "always blocks"), ("kitty", "kitty's way"), ("iterm", "iTerm2's way"), ("0", "off")]),
        extra(TYPING, "image_rows", false, "…rows at most", "How tall a picture may be.", &[("8", "8"), ("14", "14"), ("20", "20"), ("30", "30")]),
        extra(TYPING, "previews", true, "What is in the files", "Next to the list of Tab, what is in the file or the folder chosen: text, tables, what a .zip would leave, a page of a PDF, until when a certificate is good... Alt+I shows it on a screen of its own.", &[("all", "all"), ("dirs archives tables data logs certs", "all but text and drawings"), ("dirs", "only folders"), ("0", "off")]),
        extra(TYPING, "preview_rows", false, "…rows at most", "How many rows of text the box may take.", &[("8", "8"), ("14", "14"), ("20", "20"), ("30", "30")]),
        extra(TYPING, "preview_secrets", false, "…also passwords", "Show what is in files like .env, .netrc or a kubeconfig. A private key is never shown.", ON_OFF),
        extra(TYPING, "impact", true, "See before running", "While you write rm, mv, cp, chmod and the like, how many files it touches, how big they are and which. Nothing is run to know it.", &[("panel", "the files, in a box"), ("line", "a few words"), ("0", "off")]),
        extra(TYPING, "impact_rows", false, "…files shown", "How many files the box shows at most: what would be overwritten and the biggest go first.", &[("4", "4"), ("8", "8"), ("16", "16")]),
        extra(TYPING, "impact_commands", true, "…of", "The commands it looks at.", &[("rm rmdir mv cp chmod chown chgrp shred truncate unlink git", "all"), ("rm rmdir shred truncate unlink git", "those that delete"), ("rm mv cp", "rm, mv and cp")]),
        extra(TYPING, "impact_confirm", false, "…Enter twice from", "If it would take away this many files or more, Enter has to be pressed twice.", &[("0", "never"), ("1", "1 file"), ("10", "10 files"), ("100", "100 files")]),
        extra(TYPING, "pipe_view", false, "See the pipes", "While you write a line with |, how many lines go through each part and the first that come out. Only what does nothing but read is run to know it.", ON_OFF),
        extra(TYPING, "pipe_rows", false, "…lines shown", "How many of the lines that come out are shown.", &[("0", "none"), ("3", "3"), ("6", "6"), ("12", "12")]),
        extra(TYPING, "calc", false, "Sums on the line", "A line that begins with = is a sum: the result shows as you write. Sizes, times, speeds, lengths, hex and percentages too.", ON_OFF),
        extra(TYPING, "calc_prefix", true, "…it begins with", "The sign that makes a line a sum.", &[("=", "="), (":", ":"), (":=", ":="), ("=?", "=?")]),
        extra(TYPING, "calc_decimals", false, "…decimals", "At most how many.", &[("2", "2"), ("4", "4"), ("8", "8")]),
        extra(TYPING, "calc_kb", false, "…a KB is", "1000 bytes (as disks and networks count) or 1024. A KiB is always 1024.", &[("1000", "1000 bytes"), ("1024", "1024 bytes")]),
        extra(TYPING, "calc_copy", false, "…copy the result", "Enter puts the result in the clipboard too.", ON_OFF),
        extra(TYPING, "clip_history", false, "Copies kept", "What you copy from brash is kept until it ends, to paste it again (brash-clips, or its key).", &[("0", "none"), ("20", "20"), ("50", "50"), ("200", "200")]),
        row(RUNNING, "animations", "style", false, "Animations", "The spinner, the effect of the logo and the fades. Off leaves everything still (a slow connection, or you prefer it so).", "1", ON_OFF, b(config.animations)),
        row(RUNNING, "breathe", "style", false, "Glow while it runs", "The lines of the bar glow slowly while a command runs for more than two seconds.", "1", ON_OFF, b(look.breathe)),
        row(RUNNING, "run_timer", "style", false, "Time running", "How long the command has been running, at the right of the bar's top line.", "1", ON_OFF, b(look.run_timer)),
        row(RUNNING, "progress", "style", false, "Progress", "The percentage a running command prints (pacman, git, curl, cargo) fills the top line of the bar.", "1", ON_OFF, b(config.progress)),
        row(RUNNING, "ask_bar", "style", false, "Questions on the bar", "A question a running command asks ([Y/n], a password) is shown on the bar, with its answers.", "1", ON_OFF, b(config.ask_bar)),
        row(RUNNING, "long_run_mark", "style", false, "Mark of a long command", "A command that took this long or longer gets a line that says when it ended and how long it took.", "120", &[("0", "never"), ("30", "30 s"), ("120", "2 min"), ("300", "5 min"), ("900", "15 min")], &look.long_run.to_string()),
        row(RUNNING, "fast_output", "style", false, "Fast output", "A flood of lines (many screens at once) shows only its end, and keeps all of it to scroll to or search.", "1", ON_OFF, b(config.fast_output)),
        row(RUNNING, "minimap", "style", false, "Map of errors", "Scrolled back in a long output, marks at the right edge show where its errors and warnings are; a click goes to one.", "1", ON_OFF, b(config.minimap)),
        extra(RUNNING, "slow_note", false, "Slower than usual", "A command that takes this many times what it usually takes says so next to its result.", &[("0", "never"), ("1.5", "1.5 times"), ("2", "twice"), ("3", "3 times")]),
        row(HISTORY, "history_live", "style", false, "Shared history", "What another brash window ran shows up in this history within a second.", "0", ON_OFF, b(config.history_live)),
        row(HISTORY, "history_scope", "style", true, "↑ and Ctrl+R begin", "In this repository or directory (what was run there first), or in everything.", "auto", &[("auto", "in this project"), ("all", "everywhere")], if config.history_local { "auto" } else { "all" }),
        row(HISTORY, "scrollback_lines", "system", false, "Lines kept", "The lines of output brash keeps to scroll back and search (more takes more memory). The least is 20000.", "20000", &[("20000", "20 000"), ("50000", "50 000"), ("100000", "100 000"), ("200000", "200 000")], &config.scrollback_lines.to_string()),
        row(OUTPUT, "mark_copyable", "style", false, "Mark copyable", "Paths, addresses, IPs and hashes in the output have the color of the theme's path key.", "1", ON_OFF, b(config.mark_copyable)),
        row(OUTPUT, "link_menu", "style", false, "Right-click menu", "A right click on a path, an address, an IP or a hash shows what can be done with it.", "1", ON_OFF, b(config.link_menu)),
        extra(OUTPUT, "remember_output", false, "What is not as before", "When a command runs again in the same directory, what is not as the last time is lit, and it says how much. It is kept in memory only.", ON_OFF),
        extra(OUTPUT, "build_colors", false, "Colors in builds", "What make, cmake, gcc, clang, the linker and other compilers print: where, errors, warnings, the source, the commands and how far. What they color themselves stays.", ON_OFF),
        extra(OUTPUT, "heat", false, "Heat of the numbers", "Sizes, times and percentages without a color of their own go from faint to red with how much they are.", ON_OFF),
        extra(OUTPUT, "origins", false, "Where files come from", "Keep in a private file which command made each file, for brash-origin. Passwords are taken out, and a command with a space before it is not kept.", ON_OFF),
        row(PROJECTS, "project_file", "style", false, ".brash of each project", "A .brash file in a directory gives it its own aliases and segments, after you trust it (brash-trust).", "1", ON_OFF, b(config.project_file)),
        extra(GIT, "git_message", true, "Commit message", "Where the message of a commit is written in brash-git: in a box with the changes under it, or in your editor.", &[("box", "in a box"), ("editor", "in your editor")]),
        extra(GIT, "git_recent", false, "Recent commits", "How many commits brash-git shows on its first screen.", &[("0", "none"), ("5", "5"), ("10", "10"), ("25", "25")]),
        extra(GIT, "git_refresh", false, "Look again every", "brash-git sees what changes outside of it. Seconds between two looks.", &[("0", "only with g"), ("1", "1 s"), ("3", "3 s"), ("10", "10 s")]),
        extra(GIT, "git_confirm", false, "Ask before discarding", "x asks before it discards a change (Z brings it back). Deleting a file git does not know is always asked.", ON_OFF),
        extra(GIT, "git_words", false, "Mark what changed", "In a line that changed, the part that is different stands out.", ON_OFF),
        extra(GIT, "repos", true, "Your repositories", "Where brash-repos looks for them. By itself: those of the directories you work in, and the ones beside them.", &[("auto", "by itself"), ("~/repos", "~/repos"), ("~/code", "~/code"), ("~/src ~/work", "~/src and ~/work")]),
        extra(AI, "ai", true, "Who is asked", "The agent that answers in brash: the one that is installed, run as you run it. brash has no key and talks to no service.", &[("auto", "the first installed"), ("claude", "claude"), ("qwen", "qwen"), ("agy", "agy"), ("codex", "codex"), ("gemini", "gemini"), ("opencode2", "opencode2"), ("0", "nobody")]),
        extra(AI, "ai_model", true, "With which model", "The name of a model, as that agent calls it. A small one answers sooner.", &[("", "its own"), ("haiku", "haiku (claude)"), ("sonnet", "sonnet (claude)"), ("opus", "opus (claude)")]),
        extra(AI, "ai_prefix", true, "Before the words", "What a line begins with (and a space) to ask for a command.", &[("?", "?"), ("??", "??"), (",", ",")]),
        extra(AI, "ai_confirm", false, "See what is sent", "Before an output or some changes go to it, they are shown, with how many passwords were taken out.", ON_OFF),
        extra(AI, "ai_timeout", false, "Wait for it", "After these seconds without an answer it is stopped.", &[("30", "30 s"), ("60", "1 min"), ("120", "2 min"), ("300", "5 min")]),
        extra(AI, "agent_changes", false, "Say what it changed", "When an agent ends, which files it changed. brash-touched shows them and takes back what you do not want.", ON_OFF),
        extra(AI, "agent_notify", false, "Say that one waits", "When an agent, in any pane, waits for your answer or ends.", ON_OFF),
        row(TMUX, "tmux_title", "style", false, "Name of the window", "Inside tmux, the window has the name of the program brash is running.", "1", ON_OFF, b(config.tmux_title)),
        row(TMUX, "tmux_mark", "style", true, "…its mark", "What goes before that name, to tell that the window is in brash.", "◆", &[("◆", "◆"), ("❯", "❯"), ("", "nothing")], &config.tmux_mark),
        row(TMUX, "tmux_done", "style", false, "…how it went", "A long command that ends while its window is out of sight puts ✓ or ✗ in the name, until you are back.", "1", ON_OFF, b(config.tmux_done)),
        tmux("tmux_windows", true, "Windows on the bar", "The windows of the session, the current one highlighted, with those that run something or have failed. It is the place of the bar where they go.", "0", &[("0", "off"), ("above_left", "above, left"), ("above_center", "above, center"), ("above_right", "above, right"), ("under_left", "under, left"), ("under_center", "under, center"), ("under_right", "under, right"), ("top_center", "top line"), ("bottom_center", "bottom line")]),
        tmux("tmux_windows_format", true, "…each as", "How each window is written: {index}, {name} and {state}.", "{index} {name} {state}", &[("{index} {name} {state}", "number, name and state"), ("{index} {state}", "number and state"), ("{name} {state}", "name and state")]),
        tmux("tmux_windows_separator", true, "…between them", "What goes between two windows.", " · ", &[(" · ", "·"), (" │ ", "│"), ("  ", "spaces")]),
        tmux("tmux_windows_states", true, "…their states", "What says that a window runs something, that it ended well while you were away, and that it failed.", "⏳ ✓ ✗", &[("⏳ ✓ ✗", "⏳ ✓ ✗"), ("… ✓ ✗", "… ✓ ✗"), ("* + !", "* + !"), ("- - ✗", "only ✗")]),
        tmux("tmux_windows_max", false, "…at most", "How many are written, around the current one.", "9", &[("5", "5"), ("9", "9"), ("0", "all")]),
        tmux("tmux_windows_every", false, "…looked at every", "Seconds between two looks at them.", "2", &[("1", "1 s"), ("2", "2 s"), ("5", "5 s"), ("15", "15 s")]),
        tmux("tmux_windows_click", false, "…go with a click", "A click on one goes to it.", "1", ON_OFF),
        tmux("tmux_windows_keys", true, "Go to a window with", "What is held with a number to go to the window of that number.", "alt", &[("alt", "Alt"), ("ctrl+alt", "Ctrl+Alt"), ("none", "nothing")]),
        tmux("tmux_state", false, "Tell the other panes", "Each brash says in its pane what it runs and how it went: the windows on the bar and brash-panes are made of it. Read when brash starts.", "1", ON_OFF),
        tmux("tmux_panes_all", false, "Panes without brash", "brash-panes has the panes without brash too.", "0", ON_OFF),
        tmux("tmux_beside", true, "Run beside", "Where a line that is run beside goes (brash-beside, or its key).", "right", &[("right", "right"), ("left", "left"), ("below", "below"), ("above", "above"), ("window", "a window")]),
        tmux("tmux_beside_size", true, "…its size", "How much of the pane it takes: a percentage, or columns or rows.", "40%", &[("30%", "30%"), ("40%", "40%"), ("50%", "50%"), ("15", "15 cells")]),
        tmux("tmux_beside_keep", true, "…it stays", "When its pane stays open after the command, until Enter.", "failed", &[("failed", "if it failed"), ("always", "always"), ("never", "never")]),
        tmux("tmux_beside_tell", true, "…it is told", "Where you are told how it went: on the bar, with the output, or in both.", "bar", &[("bar", "on the bar"), ("output", "with the output"), ("both", "in both")]),
        tmux("tmux_grab_lines", false, "Lines of other panes", "How many lines above the screen brash-grab brings of a pane without brash (of one with brash, all the output of its last command).", "200", &[("0", "the screen"), ("200", "200"), ("2000", "2000")]),
        row(NOTIFY, "notify", "system", true, "Tell me when it ends", "A command that takes long and ends while the terminal is not in front: the bell, or a desktop notification (kitty, WezTerm, iTerm2, Ghostty...).", "bell", &[("bell", "bell"), ("osc", "desktop"), ("command", "my command"), ("0", "off")], notify),
        row(NOTIFY, "notify_after", "system", false, "…after how long", "The seconds that make a command long enough to be told.", "30", &[("10", "10 s"), ("30", "30 s"), ("60", "1 min"), ("120", "2 min"), ("0", "never")], &config.notify_after.to_string()),
        row(NOTIFY, "notify_when", "system", true, "…when", "Only if the terminal is not the window in front, or always.", "away", &[("away", "when away"), ("always", "always")], if config.notify_always { "always" } else { "away" }),
        row(NOTIFY, "notify_command", "system", false, "…my command", "What notify = command runs, with BRASH_TITLE, BRASH_BODY, BRASH_CODE and BRASH_COMMAND in its environment.", "\"\"", &[("\"\"", "not set"), ("'notify-send \"$BRASH_TITLE\" \"$BRASH_BODY\"'", "notify-send"), ("'terminal-notifier -title \"$BRASH_TITLE\" -message \"$BRASH_BODY\"'", "terminal-notifier")], &command),
        row(SAFETY, "danger_confirm", "style", false, "Careful in prod", "When the bar says prod (in red), a command that changes something needs Enter twice.", "1", ON_OFF, b(config.danger_confirm)),
        row(SAFETY, "suggest", "style", false, "Did you mean…", "After a command that failed, the empty line offers what you may have meant (a typo, or the same with sudo): → takes it.", "1", ON_OFF, b(config.suggest)),
        row(SAFETY, "paste_check", "style", false, "Careful with pastes", "A paste with something dangerous (rm -rf, curl | sh, sudo...) says so and needs Enter twice.", "1", ON_OFF, b(config.paste_check)),
        row(SYSTEM, "persistent_shell", "system", false, "One shell for all", "One bash or zsh runs every command, so variables, functions and virtualenvs stay from one to the next. Read when brash starts.", "1", ON_OFF, b(config.persistent_shell)),
        row(SYSTEM, "shell_ready", "system", false, "A shell ready", "With a shell for each command (One shell for all off, or fish), the next one is opened while you type, so the command starts at once. Read when brash starts.", "1", ON_OFF, b(config.shell_ready)),
        row(SYSTEM, "fixed_bar", "system", false, "Fixed bar", "The mouse wheel scrolls the output by itself, and the bar stays where it is. Read when brash starts.", "1", ON_OFF, b(config.fixed_bar)),
        with_options(EDITOR, "editor", "system", true, "Editor", "What Ctrl+X Ctrl+E, Alt+E and e on a block open. It is run by your shell, so an alias of yours works too.", "", editors(config.editor.as_deref().unwrap_or("")), config.editor.as_deref().unwrap_or("")),
        key("cd_back", "Back a directory", "The directory before this one, on an empty line.", "alt+left", &[("ctrl+alt+left", "Ctrl+Alt+←"), ("alt+[", "Alt+[")]),
        key("cd_forward", "Forward a directory", "The directory after, if you came back.", "alt+right", &[("ctrl+alt+right", "Ctrl+Alt+→"), ("alt+]", "Alt+]")]),
        key("variables", "Variables", "An environment variable on the line.", "alt+v", &[("ctrl+alt+v", "Ctrl+Alt+V"), ("f4", "F4")]),
        key("panes", "tmux panes", "The panes of tmux with brash, to go to one (brash-panes).", "alt+w", &[("ctrl+alt+w", "Ctrl+Alt+W"), ("f7", "F7")]),
        key("beside", "Run beside", "The line runs in a tmux pane beside this one (brash-beside).", "alt+x", &[("ctrl+alt+x", "Ctrl+Alt+X"), ("f8", "F8")]),
        key("recipes", "Recipes", "The recipes you keep (recipe add NAME command with {{holes}}), to choose one and fill it in.", "alt+r", &[("ctrl+alt+r", "Ctrl+Alt+R"), ("f6", "F6")]),
        key("why", "Why did it fail", "Your AI explains the last output, and proposes what to run (brash-why).", "alt+a", &[("ctrl+alt+a", "Ctrl+Alt+A"), ("f8", "F8")]),
        key("agents", "Agents", "The AI agents that are open: which work, and which wait for you (brash-agents).", "alt+m", &[("ctrl+alt+m", "Ctrl+Alt+M"), ("f7", "F7")]),
        key("rehearse", "Rehearse", "Run the line in a copy of the folder, and see what it would change before it does (brash-rehearse).", "alt+z", &[("ctrl+alt+z", "Ctrl+Alt+Z"), ("f8", "F8")]),
        key("knob", "Move a number", "The number under the cursor moves with the arrows, like a slider.", "alt++", &[("alt+=", "Alt+="), ("f9", "F9")]),
        key("git", "Git", "The repository on a screen of its own: stage, commit, branches, log... (brash-git).", "alt+g", &[("ctrl+alt+g", "Ctrl+Alt+G"), ("f9", "F9")]),
        key("clips", "Copied before", "What was copied from brash, to paste it again (brash-clips).", "alt+k", &[("ctrl+alt+k", "Ctrl+Alt+K"), ("f10", "F10")]),
        key("ports", "Ports", "Which program has each port (brash-ports).", "alt+n", &[("ctrl+alt+n", "Ctrl+Alt+N"), ("f11", "F11")]),
        key("peek", "What is in a file", "The file chosen in the list, or the one the cursor is on, on a screen of its own (brash-peek).", "alt+i", &[("ctrl+alt+i", "Ctrl+Alt+I"), ("f8", "F8")]),
        key("sudo", "Sudo", "sudo before what is written, or taken off if it is there; on an empty line, the last command with sudo, to see before it runs.", "alt+s", &[("ctrl+alt+s", "Ctrl+Alt+S"), ("f3", "F3")]),
        key("jobs", "Jobs", "The jobs in the background: bring one back, send it behind, end it.", "alt+j", &[("ctrl+alt+j", "Ctrl+Alt+J"), ("f2", "F2")]),
        key("history_up", "History up by prefix", "↑ through the commands that begin like what is written (up: the arrow alone).", "alt+up", &[("up", "↑ alone"), ("ctrl+alt+up", "Ctrl+Alt+↑")]),
        key("history_down", "History down by prefix", "↓ through the commands that begin like what is written.", "alt+down", &[("down", "↓ alone"), ("ctrl+alt+down", "Ctrl+Alt+↓")]),
    ]
}

/// What `Tab` offers after `brash-config`: the settings it can begin at (with their title), the groups, and the other things
/// it does.
pub fn completions() -> Vec<(String, String)> {
    let rows = rows(&Config::default());
    let mut found: Vec<(String, String)> = Vec::new();
    for r in &rows {
        if !found.iter().any(|f| f.0 == r.group.to_lowercase()) {
            found.push((r.group.to_lowercase(), "group of settings".to_string()));
        }
    }
    found.extend(rows.iter().map(|r| (r.key.to_string(), r.title.to_string())));
    found.extend([
        ("export".to_string(), "keep your settings with a name".to_string()),
        ("import".to_string(), "use settings kept with export".to_string()),
        ("doctor".to_string(), "look for problems in brash.conf".to_string()),
    ]);
    found
}

/// A change that is asked for.
#[derive(Debug, Clone, PartialEq)]
pub struct Edit {
    pub section: &'static str,
    pub key: &'static str,
    /// what goes in the file (`None`: the line is commented out)
    pub value: Option<String>,
    /// what it is, without quotes (what is in force, if the line goes)
    pub plain: String,
}

/// What the screen asks to be done when it is left.
pub enum Outcome {
    /// nothing is written
    Cancel,
    Saved(Vec<Edit>),
    /// these are written, and then `brash.conf` is opened in the editor
    Editor(Vec<Edit>),
}

pub struct Screen {
    rows: Vec<Row>,
    sel: usize,
    /// where the list starts, so that it moves only when the choice leaves it
    scroll: Cell<usize>,
    start: Instant,
    /// how it was, to give it back if the screen is left without saving
    look: crate::look::Look,
    theme: String,
    colors: Vec<(usize, String, String)>,
    path: String,
    animations: bool,
    /// leaving with changes not saved: asking what to do with them
    asking: bool,
    /// `p`: what saving would change in the file, line by line
    preview: Option<Vec<String>>,
}

impl Screen {
    /// `ask`: the setting (or the group) to begin at, if one was asked for.
    pub fn new(config: &Config, ask: &str) -> Screen {
        let rows = rows(config);
        let ask = ask.trim().to_lowercase();
        let sel = (!ask.is_empty()).then(|| rows.iter().position(|r| r.key == ask || r.title.to_lowercase().contains(&ask) || r.group.to_lowercase() == ask)).flatten().unwrap_or(0);
        let path = crate::config::config_path().map_or("brash.conf".to_string(), |p| {
            let text = p.to_string_lossy().to_string();
            match dirs::home_dir() {
                Some(h) => text.replacen(&h.to_string_lossy().to_string(), "~", 1),
                None => text,
            }
        });
        Screen { rows, sel, scroll: Cell::new(0), start: Instant::now(), look: config.look, theme: config.theme.clone().unwrap_or_else(|| "default".into()), colors: config.colors.clone(), path, animations: config.animations, asking: false, preview: None }
    }

    fn value(&self, key: &str) -> &str {
        self.rows.iter().find(|r| r.key == key).map_or("", |r| r.options[r.at].0.as_str())
    }

    /// The row has a change to write.
    fn changed(r: &Row) -> bool {
        if r.section.is_empty() {
            return false;
        }
        if r.reset {
            return r.options.iter().position(|(v, _)| v == r.default) != Some(r.was);
        }
        r.at != r.was
    }

    fn change(&mut self, by: isize) {
        let r = &mut self.rows[self.sel];
        r.at = (r.at as isize + by).rem_euclid(r.options.len() as isize) as usize;
        r.reset = false;
        if r.key == "profile" {
            self.preset();
        }
        self.apply();
    }

    /// The settings of the profile that is chosen are put in their rows.
    fn preset(&mut self) {
        let value = self.value("profile").to_string();
        let pairs: Vec<(String, String)> = if let Some(name) = value.strip_prefix("file:") {
            let text = kept_dir().and_then(|d| std::fs::read_to_string(d.join(format!("{name}.conf"))).ok()).unwrap_or_default();
            read_pairs(&text).into_iter().map(|(_, k, v)| (k, plain(&v))).collect()
        } else {
            PRESETS.iter().find(|(n, _, _)| *n == value).map(|(_, _, p)| p.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()).unwrap_or_default()
        };
        for (key, v) in pairs {
            if let Some(r) = self.rows.iter_mut().find(|r| r.key == key && !r.section.is_empty()) {
                if let Some(at) = r.options.iter().position(|(o, _)| *o == v || plain(o) == v) {
                    r.at = at;
                    r.reset = false;
                }
            }
        }
    }

    /// What was chosen shows now: the looks and the theme are global, and the example reads them.
    fn apply(&mut self) {
        let mut look = self.look;
        for r in &self.rows {
            let v = r.options[r.at].0.as_str();
            match r.key {
                "icons" => look.icons = crate::look::parse_icons(v).unwrap_or(look.icons),
                "border" => look.border = crate::look::parse_border(v).unwrap_or(look.border),
                "gradient" => (look.gradient, look.gradient_theme) = match v {
                    "0" => (None, false),
                    "theme" => (None, true),
                    custom => (crate::look::parse_gradient(custom), false),
                },
                "block_gap" => look.gap = crate::look::parse_gap(v).unwrap_or(look.gap),
                "block_time" => look.block_time = v == "1",
                "breathe" => look.breathe = v == "1",
                "run_timer" => look.run_timer = v == "1",
                "cursor_style" => look.cursor = crate::look::parse_cursor(v).unwrap_or(look.cursor),
                "cursor_blink" => look.cursor_blink = crate::look::parse_blink(v).unwrap_or(look.cursor_blink),
                "block_bar" => look.block_bar = v == "1",
                "syntax_colors" => look.syntax = v == "1",
                "log_colors" => look.log_colors = v == "1",
                "indent_guides" => look.indent_guides = v == "1",
                "zebra" => look.zebra = crate::look::parse_zebra(v).unwrap_or(look.zebra),
                "long_run_mark" => look.long_run = v.parse().unwrap_or(look.long_run),
                "idle_fx" => look.idle_fx = crate::look::parse_idle(v).unwrap_or(look.idle_fx),
                "idle_color" => look.idle_color = crate::look::parse_idle_color(v).unwrap_or(look.idle_color),
                "idle_density" => look.idle_density = crate::look::parse_density(v).unwrap_or(look.idle_density),
                "idle_lock" => look.idle_lock = v == "1",
                "idle_after" => look.idle_after = v.parse().unwrap_or(look.idle_after),
                "error_glitch" => look.glitch = v == "1",
                "cd_sweep" => look.sweep = v == "1",
                _ => {}
            }
        }
        crate::look::set(look);
        self.animations = self.value("animations") == "1";
        crate::theme::use_theme(self.value("theme"), &self.colors);
    }

    /// Give back what the screen changed, as it was.
    fn restore(&self) {
        crate::look::set(self.look);
        crate::theme::use_theme(&self.theme, &self.colors);
    }

    /// `0`: the value the setting has when the file says nothing (its line is commented out when it is saved);
    /// `D`: all of them.
    fn reset(&mut self, all: bool) {
        let range = if all { 0..self.rows.len() } else { self.sel..self.sel + 1 };
        for i in range {
            let r = &mut self.rows[i];
            if r.section.is_empty() {
                continue;
            }
            if let Some(at) = r.options.iter().position(|(v, _)| v == r.default) {
                r.at = at;
                r.reset = true;
            }
        }
        self.apply();
    }

    fn changes(&self) -> Vec<Edit> {
        self.rows
            .iter()
            .filter(|r| Self::changed(r))
            .map(|r| {
                let v = &r.options[r.at].0;
                let value = if r.reset {
                    None
                } else if r.quote {
                    Some(format!("\"{v}\""))
                } else {
                    Some(v.clone())
                };
                Edit { section: r.section, key: r.key, value, plain: plain(v) }
            })
            .collect()
    }

    /// Two actions with the same key: the title of the other, if the key of row `i` is also its.
    fn clash(&self, i: usize) -> Option<&'static str> {
        let r = &self.rows[i];
        let v = r.options[r.at].0.as_str();
        if r.section != "keys" || v == "none" {
            return None;
        }
        self.rows.iter().enumerate().find(|(j, o)| *j != i && o.section == "keys" && o.options[o.at].0 == v).map(|(_, o)| o.title)
    }

    pub fn show(mut self) -> io::Result<Outcome> {
        use crossterm::terminal::{EnterAlternateScreen, LeaveAlternateScreen};
        crossterm::execute!(io::stdout(), EnterAlternateScreen)?;
        let result = self.run();
        crossterm::execute!(io::stdout(), LeaveAlternateScreen)?;
        let outcome = result?;
        if matches!(outcome, Outcome::Cancel) {
            self.restore();
        }
        Ok(outcome)
    }

    fn run(&mut self) -> io::Result<Outcome> {
        let mut terminal = ratatui::Terminal::new(ratatui::backend::CrosstermBackend::new(io::stdout()))?;
        terminal.clear()?;
        self.apply();
        loop {
            let elapsed = self.start.elapsed().as_millis() as u64;
            terminal.draw(|f| {
                let area = f.area();
                self.draw(area, f.buffer_mut(), elapsed);
            })?;
            if !event::poll(Duration::from_millis(60))? {
                continue;
            }
            let Event::Key(k) = event::read()? else { continue };
            if k.kind == KeyEventKind::Release {
                continue;
            }
            let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
            // what saving would write: any key closes it
            if self.preview.is_some() {
                self.preview = None;
                continue;
            }
            // changes that were not saved: save them, drop them, or go on choosing
            if self.asking {
                match k.code {
                    KeyCode::Char('y' | 's') | KeyCode::Enter => return Ok(Outcome::Saved(self.changes())),
                    KeyCode::Char('n' | 'd') => return Ok(Outcome::Cancel),
                    KeyCode::Char('c' | 'g') if ctrl => return Ok(Outcome::Cancel),
                    _ => self.asking = false,
                }
                continue;
            }
            let leave = matches!(k.code, KeyCode::Esc | KeyCode::Char('q')) || (ctrl && matches!(k.code, KeyCode::Char('c' | 'g' | 'd')));
            if leave {
                if self.changes().is_empty() {
                    return Ok(Outcome::Cancel);
                }
                self.asking = true;
                continue;
            }
            match k.code {
                KeyCode::Enter => return Ok(Outcome::Saved(self.changes())),
                KeyCode::Char('e') => return Ok(Outcome::Editor(self.changes())),
                KeyCode::Char('p') => self.preview = Some(preview(&self.changes())),
                KeyCode::Down | KeyCode::Char('j') => self.sel = (self.sel + 1).min(self.rows.len() - 1),
                KeyCode::Up | KeyCode::Char('k') => self.sel = self.sel.saturating_sub(1),
                KeyCode::PageDown => self.sel = (self.sel + 8).min(self.rows.len() - 1),
                KeyCode::PageUp => self.sel = self.sel.saturating_sub(8),
                KeyCode::Home => self.sel = 0,
                KeyCode::End => self.sel = self.rows.len() - 1,
                KeyCode::Right | KeyCode::Char('l' | ' ') | KeyCode::Tab => self.change(1),
                KeyCode::Left | KeyCode::Char('h') | KeyCode::BackTab => self.change(-1),
                // as it was
                KeyCode::Char('r') => {
                    let r = &mut self.rows[self.sel];
                    (r.at, r.reset) = (r.was, false);
                    if r.key == "profile" {
                        self.preset();
                    }
                    self.apply();
                }
                // as brash has it when the file says nothing: this one, or all of them
                KeyCode::Char('D') => self.reset(true),
                KeyCode::Char('0') => self.reset(false),
                _ => {}
            }
        }
    }

    fn draw(&self, area: Rect, buf: &mut Buffer, t: u64) {
        let th = crate::theme::colors();
        let faint = Style::default().add_modifier(Modifier::DIM);
        let bold = Style::default().fg(th.accent).add_modifier(Modifier::BOLD);
        if area.height < 14 || area.width < 40 {
            Paragraph::new(Span::styled("brash-config: more room, please", faint)).render(Rect::new(area.x, area.y, area.width, area.height.min(1)), buf);
            return;
        }
        let width = area.width.saturating_sub(4).min(104);
        let left = area.x + (area.width - width) / 2;
        let bottom = area.bottom() - 1;
        let pane = width >= 76;
        let list_w = if pane { 44 } else { width };

        Paragraph::new(Line::from(vec![Span::styled("brash config", bold), Span::styled("   a few settings, with an example of each", faint)])).render(Rect::new(left, area.y + 1, width, 1), buf);

        // the note about the rest of the settings stays under the list, which scrolls above it
        let note = vec![
            Line::from(Span::styled(format!("There are many more settings in {}, each one explained there.", self.path), faint)),
            Line::from(vec![Span::styled("e", bold), Span::styled(" saves these and opens it in your editor", faint)]),
        ];
        let note_w = list_w.saturating_sub(2).max(10);
        let note_h = Paragraph::new(note.clone()).wrap(Wrap { trim: true }).line_count(note_w) as u16;
        let about_h = if pane { 0 } else { 2 };
        let top = area.y + 3;
        let room = ((bottom - 1).saturating_sub(top + note_h + 1 + about_h)).max(3) as usize;

        // the list: a heading for each group, and the settings under it
        enum Entry {
            Heading(&'static str),
            Row(usize),
        }
        let mut entries: Vec<Entry> = Vec::new();
        for (i, r) in self.rows.iter().enumerate() {
            if i == 0 || self.rows[i - 1].group != r.group {
                entries.push(Entry::Heading(r.group));
            }
            entries.push(Entry::Row(i));
        }
        let at = entries.iter().position(|e| matches!(e, Entry::Row(i) if *i == self.sel)).unwrap_or(0);
        let want = if at > 0 && matches!(entries[at - 1], Entry::Heading(_)) { at - 1 } else { at };
        let mut from = self.scroll.get().min(entries.len().saturating_sub(1));
        if want < from {
            from = want;
        }
        if at >= from + room {
            from = at + 1 - room;
        }
        self.scroll.set(from);
        for (n, e) in entries.iter().skip(from).take(room).enumerate() {
            let at = Rect::new(left, top + n as u16, list_w, 1);
            match e {
                Entry::Heading(g) => {
                    Paragraph::new(Span::styled(format!(" {}", g.to_uppercase()), faint.add_modifier(Modifier::BOLD))).render(at, buf);
                }
                Entry::Row(i) => {
                    let r = &self.rows[*i];
                    let mark = if Self::changed(r) || (r.section.is_empty() && r.at != r.was) { "*" } else { " " };
                    let clash = if self.clash(*i).is_some() { "⚠" } else { " " };
                    let title: String = r.title.chars().take(24).collect();
                    let value = format!("‹ {} ›", r.options[r.at].1.chars().take(14).collect::<String>());
                    let pad = (list_w as usize).saturating_sub(7 + title.chars().count() + value.chars().count());
                    let text = format!("  {} {}{}{}{clash}{mark}", if *i == self.sel { "▸" } else { " " }, title, " ".repeat(pad), value);
                    let style = if *i == self.sel { Style::default().fg(th.accent).add_modifier(Modifier::REVERSED | Modifier::BOLD) } else { Style::default() };
                    Paragraph::new(Span::styled(text, style)).render(at, buf);
                }
            }
        }
        // more above, more below
        if from > 0 {
            Paragraph::new(Span::styled("↑", faint)).render(Rect::new(left + list_w.saturating_sub(1), top, 1, 1), buf);
        }
        if from + room < entries.len() {
            Paragraph::new(Span::styled("↓", faint)).render(Rect::new(left + list_w.saturating_sub(1), top + room as u16 - 1, 1, 1), buf);
        }
        Paragraph::new(note).wrap(Wrap { trim: true }).render(Rect::new(left + 2, top + room as u16 + 1, note_w, note_h), buf);

        let r = &self.rows[self.sel];
        if pane {
            let x = left + list_w + 3;
            let w = width - list_w - 3;
            for y in top..bottom - 1 {
                Paragraph::new(Span::styled("│", faint)).render(Rect::new(left + list_w + 1, y, 1, 1), buf);
            }
            let heading = format!("{} · {}", r.group, r.title);
            Paragraph::new(Span::styled(heading, bold)).render(Rect::new(x, top, w, 1), buf);
            let about = Paragraph::new(r.about).wrap(Wrap { trim: true });
            let rows = about.line_count(w.max(1)) as u16;
            about.render(Rect::new(x, top + 2, w, rows.min((bottom - 2).saturating_sub(top + 2))), buf);
            let y = top + 3 + rows;
            let high = (bottom - 1).saturating_sub(y).min(12);
            if high >= 4 {
                Block::default().borders(Borders::ALL).border_type(BorderType::Rounded).border_style(Style::default().fg(th.border)).render(Rect::new(x, y, w, high), buf);
                self.example(Rect::new(x + 2, y + 1, w.saturating_sub(4), high - 2), buf, t);
            }
        } else {
            Paragraph::new(Span::styled(r.about, faint)).wrap(Wrap { trim: true }).render(Rect::new(left, bottom - 2, width, 2), buf);
        }

        // the keys
        let changed = self.rows.iter().filter(|r| Self::changed(r)).count();
        let count = if changed == 0 { "nothing changed".to_string() } else { format!("{changed} changed") };
        let line = Line::from(vec![
            Span::styled(format!(" {count}  "), Style::default().fg(th.accent)),
            Span::styled("↑↓ choose · ←→ change · r undo · 0 default · p preview · Enter save · Esc leave", faint),
        ]);
        Paragraph::new(line).render(Rect::new(area.x, bottom, area.width, 1), buf);
        if self.asking {
            self.ask_box(area, buf);
        }
        if let Some(lines) = &self.preview {
            self.preview_box(lines, area, buf);
        }
    }

    /// `p`: the lines of `brash.conf` that saving would change: `-` what goes, `+` what comes.
    fn preview_box(&self, lines: &[String], area: Rect, buf: &mut Buffer) {
        let th = crate::theme::colors();
        let w = area.width.saturating_sub(4).clamp(30, 90);
        let shown = lines.len().min(usize::from(area.height).saturating_sub(7)).max(1);
        let h = (shown + 4) as u16;
        let rect = Rect::new(area.x + (area.width.saturating_sub(w)) / 2, area.y + (area.height.saturating_sub(h)) / 2, w.min(area.width), h.min(area.height));
        ratatui::widgets::Clear.render(rect, buf);
        Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(th.accent))
            .title(Span::styled(format!(" {} ", self.path), Style::default().fg(th.accent).add_modifier(Modifier::BOLD)))
            .render(rect, buf);
        let room = rect.width.saturating_sub(4) as usize;
        let mut out: Vec<Line<'static>> = if lines.is_empty() {
            vec![Line::from(Span::styled("nothing would change", Style::default().add_modifier(Modifier::DIM)))]
        } else {
            lines
                .iter()
                .take(shown)
                .map(|l| {
                    let color = if l.starts_with('+') { th.success } else if l.starts_with('-') { th.error } else { th.accent };
                    Line::from(Span::styled(l.chars().take(room).collect::<String>(), Style::default().fg(color)))
                })
                .collect()
        };
        if lines.len() > shown {
            out.push(Line::from(Span::styled(format!("… and {} more", lines.len() - shown), Style::default().add_modifier(Modifier::DIM))));
        }
        out.push(Line::from(Span::styled("any key closes", Style::default().add_modifier(Modifier::DIM))));
        Paragraph::new(out).render(Rect::new(rect.x + 2, rect.y + 1, rect.width.saturating_sub(4), rect.height.saturating_sub(2)), buf);
    }

    /// The question when leaving with changes not saved: a box in the middle of the screen, over everything, with
    /// what would be written.
    fn ask_box(&self, area: Rect, buf: &mut Buffer) {
        let th = crate::theme::colors();
        let changed: Vec<&Row> = self.rows.iter().filter(|r| Self::changed(r)).collect();
        let shown = changed.len().min(6);
        let w = area.width.saturating_sub(4).clamp(30, 64);
        let h = (shown + usize::from(changed.len() > shown) + 6) as u16;
        let h = h.min(area.height);
        let rect = Rect::new(area.x + (area.width.saturating_sub(w)) / 2, area.y + (area.height.saturating_sub(h)) / 2, w.min(area.width), h);
        ratatui::widgets::Clear.render(rect, buf);
        let title = format!(" {} not saved ", if changed.len() == 1 { "1 change".to_string() } else { format!("{} changes", changed.len()) });
        Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(th.warn))
            .title(Span::styled(title, Style::default().fg(th.warn).add_modifier(Modifier::BOLD)))
            .render(rect, buf);
        let key = Style::default().fg(th.accent).add_modifier(Modifier::BOLD);
        let faint = Style::default().add_modifier(Modifier::DIM);
        let room = rect.width.saturating_sub(4) as usize;
        let mut lines: Vec<Line<'static>> = changed
            .iter()
            .take(shown)
            .map(|r| {
                let now = if r.reset { format!("{} (default)", r.options[r.at].1) } else { r.options[r.at].1.clone() };
                let text = format!("{}: {} → {}", r.title, r.options[r.was].1, now);
                Line::from(Span::raw(text.chars().take(room).collect::<String>()))
            })
            .collect();
        if changed.len() > shown {
            lines.push(Line::from(Span::styled(format!("… and {} more", changed.len() - shown), faint)));
        }
        lines.push(Line::from(""));
        lines.push(Line::from(vec![Span::styled("y", key), Span::raw(" save   "), Span::styled("n", key), Span::raw(" discard   "), Span::styled("any other key", key), Span::raw(" keep choosing")]).centered());
        Paragraph::new(lines).render(Rect::new(rect.x + 2, rect.y + 2, rect.width.saturating_sub(4), rect.height.saturating_sub(3)), buf);
    }

    /// What the chosen setting does, as it is with the value chosen.
    /// The newer options, as they are chosen now on the screen.
    fn extras_now(&self) -> crate::extras::Extras {
        let mut o = crate::extras::Extras::default();
        for r in self.rows.iter().filter(|r| crate::extras::Extras::KEYS.contains(&r.key)) {
            let _ = o.set(r.key, &r.options[r.at].0);
        }
        o
    }

    fn example(&self, at: Rect, buf: &mut Buffer, t: u64) {
        let th = crate::theme::colors();
        let look = crate::look::get();
        let faint = Style::default().add_modifier(Modifier::DIM);
        let r = &self.rows[self.sel];
        let v = r.options[r.at].0.as_str();
        let on = v == "1";
        let prompt = || Span::styled("❯ ", Style::default().fg(th.accent).add_modifier(Modifier::BOLD));
        let ok = |s: &str| Line::from(Span::styled(s.to_string(), Style::default().fg(th.success)));
        let said = |on: bool, yes: &str, no: &str| Line::from(Span::styled(if on { yes.to_string() } else { no.to_string() }, faint));
        let warn = |s: &str, bad: bool| Line::from(Span::styled(s.to_string(), Style::default().fg(if bad { th.error } else { th.warn })));
        let mut lines: Vec<Line<'static>> = Vec::new();
        match r.key {
            "profile" => {
                let pairs: Vec<(String, String)> = if let Some(name) = v.strip_prefix("file:") {
                    let body = kept_dir().and_then(|d| std::fs::read_to_string(d.join(format!("{name}.conf"))).ok()).unwrap_or_default();
                    read_pairs(&body).into_iter().map(|(_, k, val)| (k, plain(&val))).collect()
                } else {
                    PRESETS.iter().find(|(n, _, _)| *n == v).map(|(_, _, p)| p.iter().map(|(k, val)| (k.to_string(), val.to_string())).collect()).unwrap_or_default()
                };
                if let Some((_, about, _)) = PRESETS.iter().find(|(n, _, _)| *n == v) {
                    lines.push(Line::from(Span::styled(about.to_string(), faint)));
                } else if v.is_empty() {
                    lines.push(Line::from(Span::styled("Move to one with → to see what it sets.", faint)));
                }
                for chunk in pairs.chunks(2) {
                    lines.push(Line::from(chunk.iter().map(|(k, val)| format!("{k} = {val}")).collect::<Vec<_>>().join("   ")));
                }
            }
            "icons" => {
                lines.push(Line::from(Span::styled("Tab list", faint)));
                for (name, dir) in [("src", true), ("main.rs", false), ("Cargo.toml", false), ("notes.md", false)] {
                    lines.push(Line::from(format!("  {}{}{}", crate::look::icon(name, dir), name, if dir { "/" } else { "" })));
                }
                lines.push(Line::from(Span::styled("History", faint)));
                for c in ["git status", "docker ps", "cargo build"] {
                    lines.push(Line::from(format!("  {}{c}", crate::look::command_icon(c))));
                }
            }
            "theme" => {
                lines.push(Line::from(vec![prompt(), Span::raw("cargo test"), Span::styled("   main", Style::default().fg(th.branch))]));
                lines.push(ok("  ✓  2.1s"));
                lines.push(warn("  ✗  exit 101", true));
                lines.push(warn("  ⚠  something to look at", false));
                // the themes around the chosen one, each with its colors
                let n = r.options.len();
                let room = usize::from(at.height).saturating_sub(lines.len() + 1);
                let before = (room / 2).min(3);
                let from = r.at.saturating_sub(before);
                for i in from..(from + room.min(7)).min(n) {
                    let name = &r.options[i].0;
                    let mut spans = vec![Span::styled(if i == r.at { "▸ " } else { "  " }, Style::default().fg(th.accent))];
                    match crate::theme::swatch(name) {
                        Some(colors) => spans.extend(colors.map(|c| Span::styled("██", Style::default().fg(c)))),
                        None => spans.push(Span::styled("(from a file)", faint)),
                    }
                    spans.push(Span::styled(format!(" {name}"), if i == r.at { Style::default().add_modifier(Modifier::BOLD) } else { faint }));
                    lines.push(Line::from(spans));
                }
            }
            "border" => {
                let w = at.width.min(34);
                let h = at.height.min(5);
                Block::default().borders(Borders::ALL).border_type(look.border).border_style(Style::default().fg(th.border)).render(Rect::new(at.x, at.y, w, h), buf);
                Paragraph::new("  a box, a list, a panel").render(Rect::new(at.x + 1, at.y + 2.min(h.saturating_sub(1)), w.saturating_sub(2), 1), buf);
                return;
            }
            "gradient" => {
                for _ in 0..2 {
                    let n = at.width.min(48) as usize;
                    let spans: Vec<Span<'static>> = (0..n).map(|i| Span::styled("─", Style::default().fg(crate::look::along(i, n).unwrap_or(th.border)))).collect();
                    lines.push(Line::from(spans));
                    lines.push(Line::from(Span::styled("  ❯ the bar's lines", faint)));
                }
            }
            "block_gap" => {
                lines.push(Line::from(vec![prompt(), Span::raw("make")]));
                lines.push(ok("  ✓  3.2s"));
                lines.push(crate::ui::gap_line_in(usize::from(at.width).saturating_sub(2)));
                lines.push(Line::from(vec![prompt(), Span::raw("make test")]));
                lines.push(ok("  ✓  12s"));
            }
            "block_time" => {
                lines.push(Line::from(vec![prompt(), Span::raw("make")]));
                lines.push(Line::from(vec![Span::styled("  ✓  3.2s", Style::default().fg(th.success)), Span::styled(if on { "   14:32" } else { "" }, faint)]));
            }
            "show_banner" => {
                if on {
                    lines.extend(["░▀▓▀▀▓▀░ ░▀▓▀▀▓▀▄  ▀▀▀▀▀▀ ▓▀▓▀▀▀▀▀", "▒█░  ░██ ▒█░  ░██ ░█░▀▀░█ ▀▀▀▀▀███", "▓▄▓░ ░▄▓ ▓▄▓░ ░▄▓ ▓█▓ ░▓█ ▓▄▓░ ░▄▓"].map(|l| Line::from(Span::styled(l, Style::default().fg(th.accent)))));
                } else {
                    lines.push(said(false, "", "(no logo: the bar is the first thing you see)"));
                }
            }
            "logo_fx" => {
                let word = "░▀▓▀▀▓▀░ brash ▓▄▓░ ░▄▓";
                let n = word.chars().count();
                let phase = ((t % 2600) as usize * (n + 6) / 2000).min(n);
                let shown: String = match (v, self.animations) {
                    ("none", _) | (_, false) => word.to_string(),
                    ("scroll", _) => format!("{}{}", " ".repeat(n - phase), word.chars().take(phase).collect::<String>()),
                    ("scroll_right", _) => format!("{}{}", word.chars().skip(n - phase).collect::<String>(), " ".repeat(n - phase)),
                    _ => word.chars().take(phase).collect(),
                };
                lines.push(Line::from(Span::styled(shown, Style::default().fg(th.accent))));
                if !self.animations {
                    lines.push(said(true, "(animations are off: the logo shows still)", ""));
                }
            }
            "command_preview" => {
                lines.push(Line::from(vec![prompt(), Span::raw("git sta"), Span::styled(if on { "tus -sb" } else { "" }, faint)]));
                lines.push(said(on, "→ takes what is faint", "nothing is suggested"));
            }
            "completion_anywhere" => {
                lines.push(Line::from(vec![prompt(), Span::raw("cat mod  Tab")]));
                if on {
                    let accent = Style::default().fg(th.accent);
                    lines.push(Line::from(vec![Span::styled("  ▸ old_", accent), Span::styled("mod", accent.add_modifier(Modifier::BOLD)), Span::styled("ule.rs", accent)]));
                } else {
                    lines.push(said(false, "", "no name begins with mod: nothing is offered"));
                }
            }
            "animations" => {
                let frames = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
                let spin = if on { frames[(t / 80) as usize % frames.len()] } else { "…" };
                lines.push(Line::from(vec![Span::styled(format!("❯ {spin} "), Style::default().fg(th.warn)), Span::raw("cargo build")]));
                lines.push(said(on, "the spinner turns, the logo has its effect, messages fade", "everything stays still"));
            }
            "breathe" => {
                let level = if on { (1.0 - (t as f32 / 2400.0 * std::f32::consts::TAU).cos()) / 2.0 } else { 0.0 };
                let color = crate::look::mix(th.border, th.accent, level);
                let w = at.width.min(40) as usize;
                lines.push(Line::from(Span::styled("─".repeat(w), Style::default().fg(color))));
                lines.push(Line::from(vec![Span::styled("❯ ⠋ ", Style::default().fg(th.warn)), Span::raw("cargo build --release")]));
                lines.push(Line::from(Span::styled("─".repeat(w), Style::default().fg(color))));
                lines.push(said(on, "the lines glow, a breath every 2.4 s", "the lines stay as they are"));
            }
            "run_timer" => {
                let w = at.width.min(44) as usize;
                let bar = if on { format!("{} 1m04 ──", "─".repeat(w.saturating_sub(9))) } else { "─".repeat(w) };
                lines.push(Line::from(Span::styled(bar, Style::default().fg(th.border))));
                lines.push(Line::from(vec![Span::styled("❯ ⠋ ", Style::default().fg(th.warn)), Span::raw("make release")]));
            }
            "fast_output" => {
                lines.push(Line::from(vec![prompt(), Span::raw("seq 1 60000")]));
                if on {
                    lines.push(Line::from("  59 998 59 999 60 000"));
                    lines.push(warn("  ⚠ only its end is shown, 59 960 lines held", false));
                    lines.push(said(true, "scroll up or Alt+/ reach all of them", ""));
                } else {
                    lines.push(said(false, "", "every line is painted: a big flood takes a while"));
                }
            }
            "minimap" => {
                let rows = ["compiling a", "compiling b", "error[E0425]", "compiling c", "compiling d", "warning: unused", "finished"];
                let w = at.width.min(40) as usize;
                for (i, text) in rows.iter().take(at.height.min(7) as usize).enumerate() {
                    let mark = if on && (i == 2 || i == 5) { Span::styled("▌", Style::default().fg(if i == 2 { th.error } else { th.warn })) } else { Span::raw(" ") };
                    lines.push(Line::from(vec![Span::raw(format!("{text:<width$}", width = w - 1)), mark]));
                }
            }
            "history_live" => {
                lines.push(Line::from("window 1: ❯ make test"));
                lines.push(Line::from("window 2: ❯ ↑"));
                lines.push(said(on, "  make test   (it is there, a second after)", "  only what this window ran"));
            }
            "scrollback_lines" => {
                lines.push(Line::from(format!("brash remembers the last {v} lines of output.")));
                lines.push(said(true, "The wheel, Shift+PageUp and Alt+/ reach them.", ""));
            }
            "mark_copyable" => {
                let path = Style::default().fg(th.by_key("path").unwrap_or(th.accent));
                let style = if on { path } else { Style::default() };
                lines.push(Line::from(vec![Span::raw("error in "), Span::styled("src/ui.rs:42", style), Span::raw(" see "), Span::styled("https://example.com", style)]));
                lines.push(said(on, "a click on the colored ones copies them", "a click copies nothing"));
            }
            "link_menu" => {
                lines.push(Line::from("  src/ui.rs:42"));
                lines.push(if on { Line::from(Span::styled("  ╭ copy · open in editor · cat · git log ╮", Style::default().fg(th.accent))) } else { said(false, "", "  a right click does nothing") });
            }
            "project_file" => {
                lines.push(Line::from(vec![prompt(), Span::raw("cd ~/api")]));
                lines.push(said(on, "  .brash found: 1 alias, 1 segment. brash-trust shows it", "  .brash files are ignored"));
            }
            "tmux_title" | "tmux_mark" | "tmux_done" => {
                let mark = if r.key == "tmux_mark" { v } else { "◆" };
                let name = |t: &str| Line::from(vec![Span::raw("  0:zsh  "), Span::styled(format!("1:{t}*"), Style::default().fg(th.success)), Span::raw("  2:logs")]);
                lines.push(match r.key {
                    "tmux_done" => name(if on { "◆ ✓ make" } else { "◆ brash" }),
                    "tmux_title" if !on => name("brash"),
                    _ => name(format!("{mark} make").trim_start()),
                });
                lines.push(said(true, "(the line of tmux)", ""));
            }
            k if k.starts_with("tmux_windows") => {
                let mut o = crate::tmux::Options::default();
                let _ = o.set(k, v);
                lines.push(Line::from(crate::ui::prompt_spans(&crate::tmux::example(&o))));
                lines.push(match k {
                    "tmux_windows" => said(v != "0", &format!("on the bar: {}", v.replace('_', ", ")), "not on the bar (\\F{windows} puts them in a prompt)"),
                    "tmux_windows_keys" => said(v != "none", &format!("{v}+3 goes to the window 3"), "no key goes to a window"),
                    "tmux_windows_click" => said(on, "a click on one goes to it", "a click does nothing"),
                    _ => said(true, "(you are in the window 1)", ""),
                });
            }
            k if k.starts_with("bar_shape") => {
                let mut o = self.extras_now();
                let _ = o.set(k, v);
                // (its other rows say nothing with no shape)
                if k != "bar_shape" && o.shape == crate::extras::Shape::None {
                    o.shape = crate::extras::Shape::Block;
                }
                use crate::prompt::{Role, Seg};
                let seg = |text: &str, role| Seg { text: text.into(), role };
                let p = [seg("you", Role::User), seg(" ", Role::Plain), seg("~/brash", Role::Cwd), seg(" ", Role::Plain), seg("main", Role::Git(crate::git::GitState::Clean)), seg(" ", Role::Plain), seg("12:30", Role::Time)];
                if o.shape == crate::extras::Shape::None {
                    lines.push(Line::from(crate::ui::prompt_spans(&p)));
                } else {
                    lines.push(Line::from(crate::shapes::cut(&p, 0, &o).into_iter().map(|p| Span::styled(p.text, p.style)).collect::<Vec<_>>()));
                }
                lines.push(match k {
                    "bar_shape_rows" => said(true, &format!("  {}", r.options[r.at].1), ""),
                    _ => said(matches!(o.shape, crate::extras::Shape::None | crate::extras::Shape::Block | crate::extras::Shape::Fade), "", "  (squares at the ends: the terminal has no Nerd Font)"),
                });
            }
            "images" | "image_rows" => {
                let faded = |n: usize| Line::from((0..n).map(|i| Span::styled("▀", Style::default().fg(crate::look::mix(th.accent, th.warn, i as f32 / n as f32)).bg(crate::look::mix(th.path, th.error, i as f32 / n as f32)))).collect::<Vec<_>>());
                if v == "0" {
                    lines.push(said(true, "only the names of the files", ""));
                } else {
                    lines.push(faded(22));
                    lines.push(faded(22));
                    lines.push(said(r.key == "images", "  sunset.png · 1920×1080 · PNG", &format!("  up to {v} rows")));
                }
            }
            "previews" | "preview_rows" => {
                let bits = crate::peek::parse_kinds(v).unwrap_or(1);
                if bits == 0 {
                    lines.push(said(true, "only the names of the files", ""));
                } else {
                    lines.push(Line::from(Span::styled("┌ app-1.0.zip ───────────┐", Style::default().fg(th.border))));
                    lines.push(ok("  all of it in app-1.0/"));
                    lines.push(said(true, &if r.key == "previews" { format!("  {}", crate::peek::kinds_text(bits).replace(' ', ", ")) } else { format!("  up to {v} rows") }, ""));
                }
            }
            "preview_secrets" => lines.push(if on { warn("  DB_PASSWORD=hunter2", false) } else { said(true, "  .env: it keeps secrets, not shown", "") }),
            "pipe_view" | "pipe_rows" => {
                lines.push(Line::from(vec![prompt(), Span::raw("cat log | grep error | sort")]));
                if v == "0" && r.key == "pipe_view" {
                    lines.push(said(true, "  nothing is said until it runs", ""));
                } else {
                    for (text, n, bar) in [("cat log     ", "12 480", 18), ("grep error  ", "    37", 7), ("sort        ", "    37", 7)] {
                        lines.push(Line::from(vec![Span::raw(format!("  {text}{n} ")), Span::styled("━".repeat(bar), Style::default().fg(th.accent))]));
                    }
                    if r.key == "pipe_rows" {
                        lines.push(said(true, &format!("  and {v} of the lines that come out"), ""));
                    }
                }
            }
            "remember_output" => {
                lines.push(Line::from("web-1   Running   0"));
                let line = Line::from("web-2   Pending   4");
                lines.push(if on { crate::again::light(line, &crate::again::Look::Part(vec![8..15, 18..19])) } else { line });
                lines.push(Line::from(vec![Span::styled("✓ 80ms", Style::default().fg(th.success)), Span::styled(if on { "  · 1 other than last time" } else { "" }, faint)]));
            }
            "build_colors" => {
                let mut b = crate::build::Build::new("make");
                for text in ["[ 50%] Building C object app.c.o", "cc -O2 -Wall -o app.o -c app.c", "app.c:4:9: warning: unused 'x'", "    4 |     int x;", "      |         ^", "make: *** [app] Error 1"] {
                    let line = Line::from(text);
                    lines.push(if on { b.paint(line).line } else { line });
                }
            }
            "heat" => {
                for text in ["12K    notes.md", "48M    target", "3.2G   disk.img"] {
                    let line = Line::from(text);
                    lines.push(if on { crate::heat::paint(line, crate::heat::paints("du")) } else { line });
                }
            }
            "origins" => {
                lines.push(Line::from(vec![prompt(), Span::raw("brash-origin report.pdf")]));
                lines.push(said(on, "  ✓ python make.py data.csv · 2 d", "  nothing is kept"));
            }
            "bar_mood" => {
                let color = match v {
                    "load" => Some(th.warn),
                    "hour" => Some(ratatui::style::Color::Rgb(255, 120, 90)),
                    "0" => None,
                    _ => Some(th.error),
                };
                let line = color.map_or(th.border, |c| crate::look::mix(crate::look::rgb_of(th.border).unwrap_or(th.border), crate::look::rgb_of(c).unwrap_or(c), 0.6));
                lines.push(Line::from(Span::styled("─".repeat(28), Style::default().fg(line))));
                lines.push(Line::from(vec![prompt()]));
                lines.push(Line::from(Span::styled("─".repeat(28), Style::default().fg(line))));
            }
            k if k.starts_with("frame") => {
                let kind = if k == "frame" { v.to_string() } else { self.value("frame").to_string() };
                let full = kind == "full";
                let (w, set) = (usize::from(at.width).clamp(16, 30), look.border.to_border_set());
                let above = if k == "frame_top_left" { v } else { self.value("frame_top_left") };
                let below = if k == "frame_bottom_right" { v } else { self.value("frame_bottom_right") };
                let said_as = |t: &str| match t {
                    "" => String::new(),
                    "\\w" => " ~/brash ".to_string(),
                    "\\t" => " 12:30:05 ".to_string(),
                    "\\g" => " main ".to_string(),
                    _ => " ana@web ".to_string(),
                };
                let (above, below) = (said_as(above), said_as(below));
                let color = if k == "frame_state" && on { th.error } else { th.border };
                let edge = |text: String| Line::from(Span::styled(text, Style::default().fg(color)));
                if kind == "0" {
                    lines.push(Line::from(vec![prompt(), Span::raw("cargo test")]));
                    lines.push(said(true, "(there is no frame)", ""));
                } else {
                    let ends = |l: &str, r: &str| if full { (l.to_string(), r.to_string()) } else { ("─".to_string(), "─".to_string()) };
                    let filled = k == "frame_progress" && on;
                    let (l, r) = ends(set.top_left, set.top_right);
                    let line = if filled { "━" } else { set.horizontal_top };
                    lines.push(edge(format!("{l}{line}{above}{}{r}", line.repeat(w - 3 - above.chars().count()))));
                    let side = if full { set.vertical_left } else { " " };
                    let right = if filled && full { "┃" } else { side };
                    lines.push(edge(format!("{side}{:<1$}{right}", if filled { "❯ make     50%" } else { "❯ cargo test" }, w - 2)));
                    lines.push(edge(format!("{side}{:<1$}{right}", if k == "frame_state" && on { "✗ exit 1" } else { "" }, w - 2)));
                    let (l, r) = ends(set.bottom_left, set.bottom_right);
                    lines.push(edge(format!("{l}{}{below}{}{r}", set.horizontal_bottom.repeat(w - 3 - below.chars().count()), set.horizontal_bottom)));
                }
            }
            k if k.starts_with("impact") => {
                lines.push(Line::from(vec![prompt(), Span::raw("rm *.log")]));
                lines.push(match (k, v) {
                    ("impact", "0") => said(true, "  nothing is said", ""),
                    ("impact", "line") => warn("  14 files · 315.0 KB", false),
                    ("impact_confirm", "0") => said(true, "  one Enter runs it", ""),
                    ("impact_confirm", n) => warn(&format!("  from {n}: Enter again runs it"), false),
                    ("impact_commands", c) => said(true, &format!("  {c}"), ""),
                    _ => warn("  ┌ rm · 14 files · 315.0 KB ┐", true),
                });
                if k == "impact_rows" {
                    lines.push(said(true, &format!("  and {v} of their names"), ""));
                }
            }
            k if k.starts_with("calc") => {
                let mut o = self.extras_now();
                let _ = o.set(k, v);
                let sum = match k {
                    "calc_kb" => "4096 KB",
                    "calc_decimals" => "2 / 3",
                    _ => "3GB / 12MB/s",
                };
                let done = crate::calc::work_out(sum, &o, None).map(|d| d.text).unwrap_or_default();
                lines.push(Line::from(vec![prompt(), Span::raw(format!("{} {sum}", o.calc_prefix)), Span::styled(if o.calc { format!(" = {done}") } else { String::new() }, Style::default().fg(th.accent).bold())]));
                if k == "calc_copy" {
                    lines.push(said(on, "  Copied the result", "  the result is only written"));
                }
            }
            "clip_history" => lines.push(said(v != "0", &format!("the last {v} things copied (Alt+K)"), "nothing is kept")),
            "slow_note" => {
                let factor = v.parse().unwrap_or(0.0);
                lines.push(Line::from(vec![prompt(), Span::raw("make")]));
                lines.push(Line::from(vec![Span::styled("✓ 40s", Style::default().fg(th.success)), Span::styled(crate::progress::slower(12_000, 40_000, factor).map_or(String::new(), |t| format!("  · {t}")), Style::default().fg(th.warn))]));
            }
            "ai" => match v {
                "0" => lines.push(said(true, "nothing is asked to anybody", "")),
                _ => {
                    lines.push(Line::from(vec![prompt(), Span::raw(format!("{} the biggest files here", self.extras_now().ai_prefix))]));
                    lines.push(said(true, &format!("⠋ {} thinks… 2s", if v == "auto" { "claude" } else { v }), ""));
                    lines.push(Line::from(vec![prompt(), Span::raw("du -ah . | sort -rh | head"), Span::styled("  (you press Enter)", faint)]));
                }
            },
            "ai_model" => lines.push(said(!v.is_empty(), &format!("claude --model {v} -p"), "claude -p")),
            "ai_prefix" => lines.push(Line::from(vec![prompt(), Span::raw(format!("{v} undo the last commit but keep the files"))])),
            "ai_confirm" => lines.push(if on { warn("Send the changes to claude? 84 lines, without 1 that looks like a password  y  n", false) } else { said(true, "it is sent when you press the key", "") }),
            "ai_timeout" => lines.push(said(true, &format!("it did not answer in {v} s"), "")),
            "agent_changes" => lines.push(said(on, "claude changed 3 files +42 −7: app.rs, ui.rs, x.md · brash-touched", "nothing is said (nor kept)")),
            "agent_notify" => lines.push(if on { warn("claude waits for you · ~/repos/api · Alt+M", false) } else { said(true, "nothing is said: brash-agents shows them", "") }),
            "repos" => {
                lines.push(Line::from("~/repos/api    main  ~2 ?1  ↑1"));
                lines.push(Line::from("~/repos/brash  main  ✓"));
                lines.push(said(v != "auto", &format!("(in {v})"), "(brash-repos)"));
            }
            "git_message" => lines.push(said(v == "box", "c c opens a box, ^S commits", "c c opens your editor")),
            "git_recent" => lines.push(said(v != "0", &format!("▾ Recent commits {v}"), "(l l shows the log)")),
            "git_refresh" => lines.push(said(v != "0", &format!("it looks every {v} s"), "g looks again")),
            "git_confirm" => lines.push(if on { warn("Discard this piece of main.rs?  y  n", false) } else { said(true, "discarded · Z brings it back", "") }),
            "git_words" => {
                lines.push(Line::from(vec![Span::styled("-let a = ", Style::default().fg(th.error)), Span::styled("2", if on { Style::default().fg(th.error).add_modifier(Modifier::REVERSED) } else { Style::default().fg(th.error) })]));
                lines.push(Line::from(vec![Span::styled("+let a = ", Style::default().fg(th.success)), Span::styled("40", if on { Style::default().fg(th.success).add_modifier(Modifier::REVERSED) } else { Style::default().fg(th.success) })]));
            }
            "tmux_state" | "tmux_panes_all" => {
                lines.push(Line::from("▸ work:2.1  ⏳ make -j8      ~/api   1m12s"));
                lines.push(Line::from("  work:3.1  ✗ cargo test    ~/brash exit 1 · 9s"));
                if r.key == "tmux_panes_all" && on {
                    lines.push(Line::from("  mail:1.1    mutt          ~       no brash"));
                }
                lines.push(said(r.key != "tmux_state" || on, "(brash-panes)", "nothing is told: brash-panes is empty"));
            }
            k if k.starts_with("tmux_beside") => {
                lines.push(Line::from(vec![prompt(), Span::raw("make test     (Alt+X)")]));
                lines.push(match k {
                    "tmux_beside" => said(true, &format!("  it runs in {}", if v == "window" { "a window behind".to_string() } else { format!("a pane, {v}") }), ""),
                    "tmux_beside_size" => said(true, &format!("  its pane takes {v}"), ""),
                    "tmux_beside_keep" => said(v != "never", &format!("  its pane stays: {v}"), "  its pane is closed when it ends"),
                    _ => ok("  beside: ✓ make test · 12s"),
                });
            }
            "tmux_grab_lines" => {
                lines.push(Line::from(vec![prompt(), Span::raw("brash-grab 2.1")]));
                lines.push(said(true, &format!("  its screen and {v} lines above it"), ""));
            }
            "shell_ready" => {
                lines.push(Line::from(vec![prompt(), Span::raw("ls")]));
                lines.push(said(on, "  the shell was open already: 2 ms", "  a shell is opened for it: 4 ms"));
            }
            "completion_keep" => {
                lines.push(Line::from(vec![prompt(), Span::raw("git chec⇥")]));
                lines.push(said(on, "  the fish that stays answers: 17 ms", "  a fish is started for each Tab: 47 ms"));
            }
            "notify" => {
                lines.push(Line::from(vec![prompt(), Span::raw("make release")]));
                lines.push(ok("  ✓  1m40s   (you are in another window)"));
                let what = match v {
                    "bell" => "the terminal rings: the tab or the window is marked",
                    "osc" => "a desktop notification: make release ended (exit 0)",
                    "command" => "your notify_command runs (see below)",
                    _ => "nothing: you find out when you look",
                };
                lines.push(Line::from(Span::styled(format!("  → {what}"), Style::default().fg(th.accent))));
            }
            "notify_after" => {
                lines.push(Line::from(if v == "0" { "No command is told.".to_string() } else { format!("A command that takes more than {v} s and ends while you are elsewhere is told.") }));
                lines.push(said(true, "(brash-notify COMMAND tells about one command however short it is)", ""));
            }
            "notify_when" => {
                lines.push(said(true, if v == "always" { "Told even with the terminal in front of you." } else { "Told only if the terminal is not the window in front." }, ""));
            }
            "notify_command" => {
                lines.push(Line::from(if v == "\"\"" { "No command: notify = command has nothing to run.".to_string() } else { plain(v) }));
                lines.push(said(true, "It runs when notify says command.", ""));
                if self.value("notify") != "command" {
                    lines.push(warn("⚠ notify is not \"command\": this is not used yet", false));
                }
            }
            "danger_confirm" => {
                lines.push(Line::from(vec![Span::styled("⎈ prod-eu ", Style::default().fg(th.error)), prompt(), Span::raw("kubectl delete pod web-1")]));
                lines.push(if on { warn("  ⚠ prod-eu: Enter again to run it", false) } else { warn("  it runs at once", true) });
            }
            "paste_check" => {
                lines.push(Line::from(vec![prompt(), Span::raw("curl -s https://get.example.sh | sh")]));
                lines.push(if on { warn("  ⚠ pipes a download into a shell: Enter again to run it", false) } else { warn("  it goes on the line: Enter runs it", true) });
            }
            "cursor_style" | "cursor_blink" => {
                // the cursor as the line draws it, with the movement it has after a pause
                let level = match (look.cursor_blink, self.animations) {
                    (crate::look::Blink::Blinking, true) => Some(if (t / 530).is_multiple_of(2) { 1.0 } else { 0.0 }),
                    (crate::look::Blink::Breathing, true) => Some((0.25 + 0.75 * (1.0 - ((t % 1800) as f32 / 1800.0 * std::f32::consts::TAU).cos()) / 2.0).clamp(0.25, 1.0)),
                    _ => None,
                };
                lines.push(Line::from(vec![prompt(), Span::raw("git sta"), Span::styled("t", crate::ui::cursor_style(Style::default(), level)), Span::raw("us")]));
                lines.push(said(true, "(it moves after half a second without typing)", ""));
            }
            "idle_fx" | "idle_after" | "idle_color" | "idle_density" | "idle_lock" => {
                // a small piece of the screen, with the effect over its empty part
                let (w, h) = (at.width.min(46), at.height.saturating_sub(2).clamp(4, 10));
                let mut small = Buffer::empty(Rect::new(0, 0, w, h));
                small.set_string(0, 0, "❯ cargo build", Style::default().fg(th.accent));
                small.set_string(0, 1, "   Compiling brash v0.1", Style::default());
                let kinds = look.idle_fx.kinds();
                if !kinds.is_empty() {
                    // (in turn, if there are several: every few seconds)
                    let kind = kinds[((t / 4000) as usize) % kinds.len()];
                    let view = crate::fx::IdleView { kind, frame: (t / 80) as u32, level: 1.0, colors: crate::fx::palette_of(kind, look.idle_color), density: look.idle_density, locked: look.idle_lock, asks: crate::lock::available(), prompt: (look.idle_lock && t % 6000 > 3000).then(|| ("••••".to_string(), false)) };
                    crate::fx::idle(&mut small, h, &view);
                }
                for y in 0..h {
                    let spans: Vec<Span<'static>> = (0..w).map(|x| {
                        let c = &small[(x, y)];
                        Span::styled(c.symbol().to_string(), Style::default().fg(c.fg).bg(c.bg).add_modifier(c.modifier))
                    }).collect();
                    lines.push(Line::from(spans));
                }
                lines.push(Line::from(Span::styled(
                    if kinds.is_empty() {
                        "(nothing fills the screen)".to_string()
                    } else {
                        format!("after {} s without touching anything{}", look.idle_after, if look.idle_lock { " · then it asks for your password" } else { "" })
                    },
                    faint,
                )));
            }
            "error_glitch" => {
                // a bar that fails, and shakes now and then
                let w = at.width.min(44);
                let phase = t % 2400;
                let level = if on && phase < 420 { 1.0 - phase as f32 / 420.0 } else { 0.0 };
                let mut small = Buffer::empty(Rect::new(0, 0, w, 3));
                small.set_string(0, 0, "─".repeat(w as usize), Style::default().fg(th.border));
                small.set_string(0, 1, "❯ make test        ✗ exit 2", Style::default().fg(th.error));
                small.set_string(0, 2, "─".repeat(w as usize), Style::default().fg(th.border));
                if level > 0.0 {
                    crate::fx::glitch(&mut small, Rect::new(0, 0, w, 3), level, (phase / 45) as u32, th.error);
                }
                for y in 0..3 {
                    let spans: Vec<Span<'static>> = (0..w).map(|x| {
                        let c = &small[(x, y)];
                        Span::styled(c.symbol().to_string(), Style::default().fg(c.fg))
                    }).collect();
                    lines.push(Line::from(spans));
                }
                lines.push(Line::from(Span::styled(if on { "(it shakes when a command fails)" } else { "(the bar stays still)" }, faint)));
            }
            "cd_sweep" => {
                let w = at.width.min(44);
                let phase = t % 2400;
                let mut small = Buffer::empty(Rect::new(0, 0, w, 2));
                small.set_string(0, 0, "─".repeat(w as usize), Style::default().fg(th.border));
                small.set_string(0, 1, "❯ cd ../other", Style::default());
                if on && phase < 450 {
                    crate::fx::sweep(&mut small, Rect::new(0, 0, w, 2), 0, phase as f32 / 450.0, th.accent);
                }
                for y in 0..2 {
                    let spans: Vec<Span<'static>> = (0..w).map(|x| {
                        let c = &small[(x, y)];
                        Span::styled(c.symbol().to_string(), Style::default().fg(c.fg))
                    }).collect();
                    lines.push(Line::from(spans));
                }
                lines.push(Line::from(Span::styled(if on { "(a light runs along the line at each cd)" } else { "(nothing happens)" }, faint)));
            }
            "block_bar" => {
                let stripe = |c| Span::styled("▌ ", Style::default().fg(c));
                let (a, b) = if on { (stripe(th.success), stripe(th.error)) } else { (Span::raw("  "), Span::raw("  ")) };
                lines.push(Line::from(vec![a.clone(), prompt(), Span::raw("make")]));
                lines.push(Line::from(vec![a, Span::styled("✓  3.2s", Style::default().fg(th.success))]));
                lines.push(Line::from(vec![b.clone(), prompt(), Span::raw("make test")]));
                lines.push(Line::from(vec![b, Span::styled("✗  exit 2", Style::default().fg(th.error))]));
            }
            "syntax_colors" => {
                let s = |text: &str, c| Line::from(Span::styled(text.to_string(), if on { Style::default().fg(c) } else { Style::default() }));
                lines.push(s("+ added line", th.success));
                lines.push(s("- removed line", th.error));
                lines.push(s("  \"name\": \"brash\"", th.accent));
            }
            "log_colors" => {
                let s = |text: &str, c| Line::from(Span::styled(text.to_string(), if on { Style::default().fg(c) } else { Style::default() }));
                lines.push(s("ERROR connection refused", th.error));
                lines.push(s("WARN  retrying in 5s", th.warn));
                lines.push(s("INFO  listening on :8080", th.success));
            }
            "indent_guides" => {
                for text in ["{", "  \"a\": {", "    \"b\": 1", "  }", "}"] {
                    let depth = text.chars().take_while(|c| *c == ' ').count() / 2;
                    let mut spans = Vec::new();
                    for _ in 0..depth {
                        spans.push(if on { Span::styled("│ ", faint) } else { Span::raw("  ") });
                    }
                    spans.push(Span::raw(text.trim_start().to_string()));
                    lines.push(Line::from(spans));
                }
            }
            "zebra" => {
                for (i, text) in ["first line of output", "second line of output", "third line of output", "fourth line of output"].iter().enumerate() {
                    let bg = if i % 2 == 1 { crate::look::parse_zebra(v).flatten() } else { None };
                    lines.push(Line::from(Span::styled(format!("{text:<36}"), bg.map_or(Style::default(), |c| Style::default().bg(c)))));
                }
            }
            "mode" => {
                let w = at.width.min(40) as usize;
                let rule = || Line::from(Span::styled("─".repeat(w), Style::default().fg(th.border)));
                lines.push(Line::from(Span::styled("~/repos/brash  main", faint)));
                if v != "minimal" {
                    lines.push(rule());
                }
                lines.push(Line::from(vec![prompt(), Span::raw("git status")]));
                if v == "full" {
                    lines.push(rule());
                    lines.push(Line::from(Span::styled("cpu 3%  mem 459M", faint)));
                }
            }
            "highlight" => {
                let s = |text: &str, c| Span::styled(text.to_string(), if on { Style::default().fg(c) } else { Style::default() });
                lines.push(Line::from(vec![prompt(), s("git", th.success), Span::raw(" "), s("commit", th.accent), Span::raw(" -m "), s("\"fix\"", th.warn)]));
                lines.push(Line::from(vec![prompt(), s("gti", th.error), Span::raw(" status")]));
            }
            "history_expand" => {
                lines.push(Line::from(vec![prompt(), Span::raw("sudo !!")]));
                lines.push(said(on, "Enter → sudo cargo build --release   (a second Enter runs it)", "it is passed to the shell as it is"));
            }
            "history_scope" => {
                lines.push(Line::from(vec![prompt(), Span::raw("↑")]));
                lines.push(said(true, if v == "all" { "everything that was run, the newest first" } else { "what was run in this repository first, then the rest" }, ""));
            }
            "long_run_mark" => {
                lines.push(Line::from(vec![prompt(), Span::raw("make release")]));
                lines.push(ok("  ✓  4m12s"));
                lines.push(if v == "0" { said(false, "", "(no mark)") } else { Line::from(vec![Span::styled("───", Style::default().fg(th.border)), Span::styled(" ended 14:32 · took 4m12s ", Style::default().fg(th.success)), Span::styled("──────────", Style::default().fg(th.border))]) });
            }
            "progress" => {
                lines.push(Line::from(Span::styled(format!("{}{}", if on { "━".repeat(18) } else { String::new() }, "─".repeat(if on { 22 } else { 40 })), Style::default().fg(th.accent))));
                lines.push(Line::from(vec![Span::styled("❯ ⠋ ", Style::default().fg(th.warn)), Span::raw("pacman -Syu   45%")]));
            }
            "ask_bar" => {
                lines.push(Line::from(vec![Span::styled("? ", Style::default().fg(th.warn)), Span::raw("Proceed with installation? [Y/n]")]));
                lines.push(said(on, "on the bar: Y or n, one key, Enter for the default", "it stays in the output: you type the answer there"));
            }
            "suggest" => {
                lines.push(Line::from(vec![prompt(), Span::raw("gti status")]));
                lines.push(warn("  ✗ exit 127", true));
                lines.push(Line::from(vec![prompt(), Span::styled(if on { "git status" } else { "" }, faint)]));
            }
            "persistent_shell" => {
                lines.push(Line::from(vec![prompt(), Span::raw("export X=1; cd src")]));
                lines.push(said(on, "the next command still has X and is in src", "each command starts fresh"));
            }
            "fixed_bar" => lines.push(said(on, "the wheel scrolls the output, the bar stays", "the bar moves with the output")),
            "editor" => {
                let name = if v.is_empty() { std::env::var("VISUAL").or_else(|_| std::env::var("EDITOR")).unwrap_or_else(|_| "vi".to_string()) } else { v.to_string() };
                lines.push(Line::from(vec![prompt(), Span::raw("(Ctrl+X Ctrl+E)")]));
                lines.push(Line::from(Span::styled(format!("  runs: {name} <a temporary file>"), Style::default().fg(th.accent))));
                lines.push(said(true, "Alt+E and e on a block open files and outputs the same way.", ""));
            }
            _ if r.section == "keys" => {
                let key = crate::keymap::Key::parse(v).ok().flatten();
                let label = key.map_or("(no key)".to_string(), |k| k.label());
                lines.push(Line::from(vec![Span::styled(format!("{label}  "), Style::default().fg(th.accent).add_modifier(Modifier::BOLD)), Span::raw(r.about)]));
                if let Some(other) = self.clash(self.sel) {
                    lines.push(warn(&format!("⚠ {other} has this key too: only one of them works"), false));
                }
                if key.is_some_and(|k| k.moves_by_words()) {
                    lines.push(said(true, "(it also moves by words on a line with text)", ""));
                }
            }
            _ => lines.push(Line::from(r.about)),
        }
        Paragraph::new(lines).wrap(Wrap { trim: false }).render(at, buf);
    }
}

/// `text` (a `brash.conf`) with `key = value` in `[section]`: the line that has it, or else the
/// commented one (switched on), or else a new line at the start of the section (the section too,
/// if there is none). What a line says after its value is kept.
pub fn set_key(text: &str, section: &str, key: &str, value: &str) -> String {
    let mut lines: Vec<String> = text.lines().map(String::from).collect();
    let mut in_section = false;
    let (mut active, mut commented, mut header) = (Vec::new(), None, None);
    for (i, line) in lines.iter().enumerate() {
        let code = crate::config::strip_comment(line).trim();
        if code.starts_with('[') {
            in_section = code.trim_end_matches(|c: char| c.is_whitespace()).eq_ignore_ascii_case(&format!("[{section}]"));
            if in_section && header.is_none() {
                header = Some(i);
            }
            continue;
        }
        if !in_section {
            continue;
        }
        if code.split_once('=').is_some_and(|(k, _)| k.trim().eq_ignore_ascii_case(key)) {
            active.push(i);
        } else if commented.is_none() {
            // `# key = value`, and not a sentence that happens to begin like that
            let rest = line.trim_start().strip_prefix('#').map(str::trim_start);
            if let Some(rest) = rest {
                let code = crate::config::strip_comment(rest);
                if code.split_once('=').is_some_and(|(k, v)| k.trim() == key && !v.trim().is_empty()) {
                    commented = Some(i);
                }
            }
        }
    }
    let rebuilt = |line: &str, uncomment: bool| {
        let body = if uncomment { line.trim_start().trim_start_matches('#').trim_start() } else { line };
        let kept = body[crate::config::strip_comment(body).len()..].trim_end();
        if kept.is_empty() {
            format!("{key} = {value}")
        } else {
            format!("{key} = {value}   {kept}")
        }
    };
    if !active.is_empty() {
        for i in active {
            lines[i] = rebuilt(&lines[i], false);
        }
    } else if let Some(i) = commented {
        lines[i] = rebuilt(&lines[i], true);
    } else if let Some(h) = header {
        lines.insert(h + 1, format!("{key} = {value}"));
    } else {
        if lines.last().is_some_and(|l| !l.trim().is_empty()) {
            lines.push(String::new());
        }
        lines.push(format!("[{section}]"));
        lines.push(format!("{key} = {value}"));
    }
    lines.join("\n") + "\n"
}

/// `text` with the line of `key` in `[section]` commented out (so that brash has its own value again).
pub fn unset_key(text: &str, section: &str, key: &str) -> String {
    let mut in_section = false;
    let lines: Vec<String> = text
        .lines()
        .map(|line| {
            let code = crate::config::strip_comment(line).trim();
            if code.starts_with('[') {
                in_section = code.eq_ignore_ascii_case(&format!("[{section}]"));
            } else if in_section && code.split_once('=').is_some_and(|(k, _)| k.trim().eq_ignore_ascii_case(key)) {
                return format!("# {}", line.trim_start());
            }
            line.to_string()
        })
        .collect();
    lines.join("\n") + "\n"
}

fn read_config_text(path: &std::path::Path) -> Result<String, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(format!("cannot read {}: {e}", path.display())),
    }
}

/// Write `text` as `brash.conf`, keeping a copy of what was there.
fn write_config(path: &std::path::Path, text: &str) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("cannot write {}: {e}", dir.display()))?;
    }
    // (a copy of what was there, in case the change is not the one you wanted)
    if path.exists() {
        let _ = std::fs::copy(path, path.with_extension("conf.bak-config"));
    }
    std::fs::write(path, text).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

/// What `save(changes)` would change in the file: `- old line` and `+ new line`.
pub fn preview(changes: &[Edit]) -> Vec<String> {
    let Some(path) = crate::config::config_path() else { return Vec::new() };
    let before = read_config_text(&path).unwrap_or_default();
    let after = apply_edits(&before, changes);
    diff_lines(&before, &after)
}

/// `text` with the changes made (what `save` writes).
fn apply_edits(text: &str, changes: &[Edit]) -> String {
    changes.iter().fold(text.to_string(), |text, e| match &e.value {
        Some(v) => set_key(&text, e.section, e.key, v),
        None => unset_key(&text, e.section, e.key),
    })
}

/// The lines that are in one text and not in the other (the order of the lines is kept).
fn diff_lines(before: &str, after: &str) -> Vec<String> {
    let (a, b): (Vec<&str>, Vec<&str>) = (before.lines().collect(), after.lines().collect());
    let mut out = Vec::new();
    let mut left: Vec<&str> = b.clone();
    for line in &a {
        match left.iter().position(|l| l == line) {
            Some(i) => {
                left.remove(i);
            }
            None => out.push(format!("- {line}")),
        }
    }
    let mut kept: Vec<&str> = a.clone();
    for line in &b {
        match kept.iter().position(|l| l == line) {
            Some(i) => {
                kept.remove(i);
            }
            None => out.push(format!("+ {line}")),
        }
    }
    out
}

/// Write the changes in `brash.conf`; the path, or why not.
pub fn save(changes: &[Edit]) -> Result<PathBuf, String> {
    let path = crate::config::config_path().ok_or("there is no home directory")?;
    let text = apply_edits(&read_config_text(&path)?, changes);
    write_config(&path, &text)?;
    Ok(path)
}

/// What the running brash takes from the changes at once; the rest is read by the next one.
pub fn apply_to(config: &mut Config, changes: &[Edit]) {
    config.look = crate::look::get();
    for e in changes {
        let (v, on) = (e.plain.as_str(), e.plain == "1");
        match e.key {
            "animations" => config.animations = on,
            "danger_confirm" => config.danger_confirm = on,
            "paste_check" => config.paste_check = on,
            "show_banner" => config.show_banner = on,
            "command_preview" => config.preview = on,
            "completion_anywhere" => config.completion_anywhere = on,
            "highlight" => config.highlight = on,
            "history_expand" => config.history_expand = on,
            "history_scope" => config.history_local = v != "all",
            "progress" => config.progress = on,
            "ask_bar" => config.ask_bar = on,
            "suggest" => config.suggest = on,
            "history_live" => config.history_live = on,
            "minimap" => config.minimap = on,
            "project_file" => config.project_file = on,
            "link_menu" => config.link_menu = on,
            "mark_copyable" => config.mark_copyable = on,
            "fast_output" => config.fast_output = on,
            "scrollback_lines" => config.scrollback_lines = v.parse().unwrap_or(config.scrollback_lines),
            "tmux_title" => config.tmux_title = on,
            "tmux_mark" => config.tmux_mark = v.to_string(),
            "tmux_done" => config.tmux_done = on,
            k if crate::tmux::Options::KEYS.contains(&k) => {
                let _ = config.tmux.set(k, v);
            }
            k if crate::extras::Extras::KEYS.contains(&k) => {
                let _ = config.extras.set(k, v);
            }
            "shell_ready" => config.shell_ready = on,
            "completion_keep" => config.completion_keep = on,
            "notify" => config.notify = crate::notify::How::parse(v).unwrap_or(config.notify),
            "notify_after" => config.notify_after = v.parse().unwrap_or(config.notify_after),
            "notify_when" => config.notify_always = v == "always",
            "notify_command" => config.notify_command = Some(v.to_string()).filter(|c| !c.is_empty()),
            "theme" => config.theme = Some(v.to_string()).filter(|t| t != "default"),
            "logo_fx" => config.logo_fx = Some(v.to_string()).filter(|f| f != "none"),
            "editor" => config.editor = Some(v.to_string()).filter(|c| !c.is_empty()),
            _ if e.section == "keys" => {
                let _ = config.keymap.set(e.key, v);
            }
            _ => {}
        }
    }
}

// ── export, import, doctor ──────────────────────────────────────────────────────────────

fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 40 && name.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)) && !name.starts_with('.')
}

/// `brash-config export NAME`: the settings in force, written to a file that you can keep, share, or bring
/// to another machine (`brash-config import`).
pub fn export(config: &Config, name: &str) -> Result<String, String> {
    if !valid_name(name) {
        return Err(format!("\"{name}\" is not a name for it (letters, numbers, - _ .)"));
    }
    let dir = kept_dir().ok_or("there is no home directory")?;
    let path = dir.join(format!("{name}.conf"));
    if path.exists() {
        return Err(format!("{} already exists: take another name, or remove it", path.display()));
    }
    let mut text = String::new();
    for r in rows(config).iter().filter(|r| !r.section.is_empty()) {
        let v = &r.options[r.at].0;
        text = set_key(&text, r.section, r.key, &if r.quote { format!("\"{v}\"") } else { v.clone() });
    }
    let text = format!("# brash settings: brash-config import {name}\n{text}");
    std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&path, text)).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    Ok(format!("{} written: brash-config import {name} brings them back (in another machine too, with the file copied to ~/.config/brash/settings/)", path.display()))
}

/// `brash-config import NAME|FILE`: the settings of a file are written in `brash.conf` (only those that
/// brash-config knows; the rest of the file is not looked at). What was written.
pub fn import(what: &str) -> Result<(String, Vec<Edit>), String> {
    let file = if what.contains('/') || what.ends_with(".conf") { PathBuf::from(what) } else { kept_dir().ok_or("there is no home directory")?.join(format!("{what}.conf")) };
    let text = std::fs::read_to_string(&file).map_err(|e| format!("cannot read {}: {e}", file.display()))?;
    let known = rows(&Config::default());
    let mut changes = Vec::new();
    for (section, key, value) in read_pairs(&text) {
        if let Some(r) = known.iter().find(|r| !r.section.is_empty() && r.section == section && r.key == key) {
            changes.push(Edit { section: r.section, key: r.key, value: Some(value.clone()), plain: plain(&value) });
        }
    }
    if changes.is_empty() {
        return Err(format!("{} has no setting that brash-config knows", file.display()));
    }
    save(&changes)?;
    let n = changes.len();
    Ok((format!("{n} settings written in brash.conf from {}", file.display()), changes))
}

/// Where each key is written more than once in a section: (section and key, the lines).
fn repeated(text: &str) -> Vec<(String, Vec<usize>)> {
    let mut section = String::new();
    let mut seen: Vec<((String, String), Vec<usize>)> = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let code = crate::config::strip_comment(line).trim();
        if let Some(name) = code.strip_prefix('[').and_then(|c| c.strip_suffix(']')) {
            section = name.trim().to_lowercase();
        } else if let Some((k, _)) = code.split_once('=') {
            let id = (section.clone(), k.trim().to_lowercase());
            match seen.iter_mut().find(|(s, _)| *s == id) {
                Some((_, lines)) => lines.push(i + 1),
                None => seen.push((id, vec![i + 1])),
            }
        }
    }
    seen.into_iter().filter(|(_, l)| l.len() > 1).map(|((s, k), l)| (format!("[{s}] {k}"), l)).collect()
}

/// The lines that `doctor fix` comments out: those of the unknown keys, and those that are repeated (all but the last).
fn fixable(text: &str, warnings: &[String]) -> Vec<usize> {
    let mut lines: Vec<usize> = Vec::new();
    for w in warnings.iter().filter(|w| w.contains("unknown key")) {
        if let Some(n) = w.split("line ").nth(1).and_then(|r| r.split(':').next()).and_then(|n| n.trim().parse::<usize>().ok()) {
            lines.push(n);
        }
    }
    for (_, l) in repeated(text) {
        lines.extend(&l[..l.len() - 1]);
    }
    lines.sort_unstable();
    lines.dedup();
    lines
}

/// `brash-config doctor`: what is wrong in `brash.conf`.
pub fn doctor() -> Result<Vec<String>, String> {
    let path = crate::config::config_path().ok_or("there is no home directory")?;
    let text = read_config_text(&path)?;
    let (_, warnings) = crate::config::parse_full(&text);
    let again = repeated(&text);
    let mut out = vec![format!("{}: {} lines", path.display(), text.lines().count())];
    for w in &warnings {
        out.push(format!("  ✗ {w}"));
    }
    for (key, lines) in &again {
        out.push(format!("  ✗ {key} is written on lines {}: the last one wins", lines.iter().map(usize::to_string).collect::<Vec<_>>().join(", ")));
    }
    if warnings.is_empty() && again.is_empty() {
        out.push("  ✓ nothing wrong: every key is known, none is repeated and every value is valid".to_string());
    } else {
        let n = fixable(&text, &warnings).len();
        if n > 0 {
            out.push(format!("  → brash-config doctor fix comments out {n} line{} (the unknown keys, and the repeated ones but the last); a copy is kept", if n == 1 { "" } else { "s" }));
        }
    }
    Ok(out)
}

/// `brash-config doctor fix`.
pub fn doctor_fix() -> Result<String, String> {
    let path = crate::config::config_path().ok_or("there is no home directory")?;
    let text = read_config_text(&path)?;
    let (_, warnings) = crate::config::parse_full(&text);
    let lines = fixable(&text, &warnings);
    if lines.is_empty() {
        return Ok("nothing that can be fixed by itself".to_string());
    }
    let fixed: Vec<String> = text.lines().enumerate().map(|(i, l)| if lines.contains(&(i + 1)) && !l.trim_start().starts_with('#') { format!("# {l}") } else { l.to_string() }).collect();
    write_config(&path, &(fixed.join("\n") + "\n"))?;
    Ok(format!("{} line{} commented out in {}; the copy is {}", lines.len(), if lines.len() == 1 { "" } else { "s" }, path.display(), path.with_extension("conf.bak-config").display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONF: &str = "[system]\n# notify = \"bell\"   # how it is told\nnotify_after = 30\n\n[style]\ntheme = \"nord\"  # my theme\n# icons    = \"nerd\"   # none (default), nerd or emoji\n# icons are shown in lists\n# border = \"rounded\"\n\n[colors]\naccent = red\n";

    #[test]
    fn a_line_is_changed_where_it_is_and_keeps_what_it_says() {
        let t = set_key(CONF, "style", "theme", "\"dracula\"");
        assert!(t.contains("theme = \"dracula\"   # my theme\n"), "{t}");
        assert_eq!(t.matches("theme").count(), CONF.matches("theme").count());
    }

    #[test]
    fn a_commented_line_is_switched_on_and_not_repeated() {
        let t = set_key(CONF, "style", "icons", "\"emoji\"");
        assert!(t.contains("\nicons = \"emoji\"   # none (default), nerd or emoji\n"), "{t}");
        // the sentence about icons is as it was, and nothing was added
        assert!(t.contains("# icons are shown in lists"));
        assert_eq!(t.lines().count(), CONF.lines().count());
        // in the section it belongs to: the one in [system] is not touched
        let n = set_key(CONF, "system", "notify", "\"osc\"");
        assert!(n.contains("\nnotify = \"osc\"   # how it is told\n"), "{n}");
    }

    #[test]
    fn a_new_line_goes_at_the_start_of_its_section_or_in_a_new_one() {
        let t = set_key(CONF, "style", "block_gap", "\"rule\"");
        assert!(t.contains("[style]\nblock_gap = \"rule\"\ntheme"), "{t}");
        let n = set_key("[system]\na = 1\n", "style", "icons", "\"nerd\"");
        assert_eq!(n, "[system]\na = 1\n\n[style]\nicons = \"nerd\"\n");
        assert_eq!(set_key("", "style", "icons", "\"nerd\""), "[style]\nicons = \"nerd\"\n");
        // a key of another section with the same name is left alone
        let same = set_key("[system]\nicons = 1\n[style]\n", "style", "icons", "\"nerd\"");
        assert_eq!(same, "[system]\nicons = 1\n[style]\nicons = \"nerd\"\n");
    }

    #[test]
    fn what_saving_changes_is_told_line_by_line() {
        let after = apply_edits(CONF, &[Edit { section: "style", key: "theme", value: Some("\"dracula\"".into()), plain: "dracula".into() }, Edit { section: "style", key: "icons", value: Some("\"emoji\"".into()), plain: "emoji".into() }]);
        let lines = diff_lines(CONF, &after);
        assert_eq!(lines, vec!["- theme = \"nord\"  # my theme", "- # icons    = \"nerd\"   # none (default), nerd or emoji", "+ theme = \"dracula\"   # my theme", "+ icons = \"emoji\"   # none (default), nerd or emoji"]);
        assert!(diff_lines(CONF, CONF).is_empty());
    }

    #[test]
    fn a_line_goes_back_to_the_default_by_being_commented_out() {
        let t = unset_key(CONF, "style", "theme");
        assert!(t.contains("\n# theme = \"nord\"  # my theme\n"), "{t}");
        // only in its section
        let same = unset_key("[system]\nicons = 1\n[style]\nicons = 2\n", "style", "icons");
        assert_eq!(same, "[system]\nicons = 1\n[style]\n# icons = 2\n");
        // nothing to comment: nothing changes
        assert_eq!(unset_key("[style]\nmode = full\n", "style", "icons"), "[style]\nmode = full\n");
    }

    #[test]
    fn the_settings_are_read_from_the_configuration_and_written_back() {
        let config = Config::default();
        let mut screen = Screen::new(&config, "border");
        assert_eq!(screen.rows[screen.sel].key, "border");
        assert!(screen.changes().is_empty());
        screen.rows[screen.sel].at = 2;
        assert_eq!(screen.changes(), vec![Edit { section: "style", key: "border", value: Some("\"double\"".to_string()), plain: "double".to_string() }]);
        // leaving with it unsaved asks first
        screen.asking = true;
        let mut asked = Buffer::empty(Rect::new(0, 0, 100, 30));
        screen.draw(Rect::new(0, 0, 100, 30), &mut asked, 0);
        let text: String = (0..30).map(|y| (0..100).map(|x| asked[(x, y)].symbol().to_string()).collect::<String>() + "\n").collect();
        assert!(text.contains("1 change not saved") && text.contains("Border: plain → double") && text.contains("discard"), "{text}");
        screen.asking = false;
        // `0`: the line is commented out, not changed
        screen.rows[screen.sel].at = screen.rows[screen.sel].was;
        screen.rows[screen.sel].was = 3;
        screen.reset(false);
        let edit = &screen.changes()[0];
        assert_eq!((edit.key, edit.value.clone(), edit.plain.as_str()), ("border", None, "plain"));
        crate::look::set(config.look);
    }

    #[test]
    fn every_setting_has_an_example_and_the_list_scrolls_in_a_small_screen() {
        let config = Config::default();
        let mut screen = Screen::new(&config, "");
        let n = screen.rows.len();
        assert!(n > 30);
        // every group is in one piece, and every key is unique
        let mut groups: Vec<&str> = Vec::new();
        for r in &screen.rows {
            if groups.last() != Some(&r.group) {
                assert!(!groups.contains(&r.group), "{} is in two places", r.group);
                groups.push(r.group);
            }
        }
        let mut keys: Vec<&str> = screen.rows.iter().map(|r| r.key).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), n);
        for (w, h) in [(100, 34), (100, 24), (100, 16), (60, 24), (50, 14), (40, 14)] {
            for i in 0..n {
                screen.sel = i;
                let mut buf = Buffer::empty(Rect::new(0, 0, w, h));
                screen.draw(Rect::new(0, 0, w, h), &mut buf, 500);
                // the chosen row is in sight
                let text: String = (0..h).map(|y| (0..w).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>() + "\n").collect();
                assert!(text.contains(&format!("▸ {}", screen.rows[i].title.chars().take(12).collect::<String>())), "{} at {w}x{h}: {text}", screen.rows[i].key);
            }
        }
        crate::look::set(config.look);
    }

    #[test]
    fn a_profile_sets_the_others_and_keys_can_clash() {
        let config = Config::default();
        let mut screen = Screen::new(&config, "profile");
        let at = |s: &Screen, k: &str| s.rows.iter().find(|r| r.key == k).map(|r| r.options[r.at].0.clone()).unwrap();
        screen.change(2);
        assert_eq!(screen.value("profile"), "developer");
        assert_eq!((at(&screen, "icons").as_str(), at(&screen, "block_gap").as_str()), ("nerd", "rule"));
        // the profile itself is not written; what it set is
        let keys: Vec<&str> = screen.changes().iter().map(|e| e.key).collect();
        assert!(!keys.contains(&"profile") && keys.contains(&"icons"));
        // two actions on one key
        let (i, j) = (screen.rows.iter().position(|r| r.key == "jobs").unwrap(), screen.rows.iter().position(|r| r.key == "variables").unwrap());
        let value = screen.rows[i].options[screen.rows[i].at].0.clone();
        let at_value = screen.rows[j].options.iter().position(|(v, _)| *v == "alt+v").unwrap();
        assert!(screen.clash(i).is_none());
        screen.rows[j].options[at_value].0 = value;
        assert_eq!(screen.clash(i), Some("Variables"));
        crate::look::set(config.look);
    }

    #[test]
    fn the_file_is_checked_and_settings_are_read() {
        let text = "[style]\nicons = \"nerd\"\nicons = \"emoji\"\nbogus = 1\n";
        assert_eq!(repeated(text), vec![("[style] icons".to_string(), vec![2, 3])]);
        let (_, warnings) = crate::config::parse_full(text);
        // the repeated one but the last, and the unknown key
        assert_eq!(fixable(text, &warnings), vec![2, 4]);
        // what a settings file says, by section
        let pairs = read_pairs("# mine\n[style]\nicons = \"nerd\"   # x\n[system]\nnotify_after = 60\n");
        assert_eq!(pairs, vec![("style".into(), "icons".into(), "\"nerd\"".into()), ("system".into(), "notify_after".into(), "60".into())]);
        assert!(valid_name("work-1") && !valid_name("../x") && !valid_name(""));
    }
}

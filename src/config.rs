//! User configuration: `$XDG_CONFIG_HOME/brash/brash.conf`, falling back to
//! `~/.config/brash/brash.conf`.
//!
//! ```text
//! # comment (from # to end of line, unless inside quotes)
//! [system]
//! shell = "/bin/zsh"           # the shell commands are run with (default: $SHELL); a path or a name
//! cmd   = "fastfetch"          # a command run once at startup, with only its output shown
//! auto_upgrade = 1             # 0: do not look for a new release at startup (brash-update does it on demand)
//!
//! [segments]
//! kube = "kubectl config current-context"   # a command whose output prompts can show: \x{kube}
//! copy = "kube"                             # the segments whose output a click copies (none by default)
//! ttl  = 30                                  # seconds a result is reused (default 30)
//!
//! [style]
//! banner = "/home/me/logo.txt"   # file printed at startup
//! show_banner = 1                # 0 or 1 (default 1)
//! mode = "full"                # full (default), simple (no bottom line or under row) or minimal (only the `above` row and the input line), empty (only the input line), or the name of a [bar.NAME]
//! cycle = "full, work"         # what Shift+Tab goes through; [bar.work] has `mode` and its own bar_* prompts
//! command_preview = 1           # 0: do not show, faintly after the cursor, what Tab would complete
//! history_panel = 1             # 0: Ctrl+R is the incremental search, not the history panel
//! completion_accept = " ./-_"   # which characters, written after a proposal of Tab, take it (default: all
//!                              # but letters and numbers; none: only the arrow does)
//! completion_anywhere = 0       # 1: Tab also finds by the middle of a name, if none begins like that
//! completion_from = auto        # who knows the arguments of programs: auto, fish, bash or none
//! progress = 1                  # 0: the percentage of a running command is not shown on the bar
//! tmux_title = 1                # 0: inside tmux, leave the window's name alone
//! tmux_mark = "◆"               # what goes before the program's name in the tmux window
//! tmux_done = 1                 # 0: a long command that ends in a window out of sight does not mark its name (◆ ✓ make)
//! compact_below = 80            # columns: narrower than that the bar takes compact_mode (0: never, the default)
//! compact_mode = "simple"       # what the bar shows when it is that narrow: simple, minimal or empty
//! ssh_border = 1                # 1: the lines of the bar are in the warning color while brash runs in an SSH session
//! logo_fx = "scroll"            # entrance effect (default scroll); brash --list-logo-fx shows them
//! command_history = "\m \w\G \M \c"  # first line printed when a command runs (the default);
//!                                # brash --list-history-tokens shows what it can contain
//! command_result = "  \K  \R"      # the line printed when it ends (the default): ✓  50ms
//! logo_fx_ms = 700               # how long it lasts (50-5000, default 700); any key skips it
//! bottom_margin = 0              # empty rows left under the bar (0 to 10, default 0)
//! theme = "dracula"             # colors of lines, diamonds, ✓/✗, git branch... (brash --list-themes)
//!                                # or a NAME.theme file in this directory (brash --dump-theme dracula)
//!
//! # prompts use bash PS1 syntax (\u \h \w \t ...)
//! bar_command       = "$> "         # before the command you type (default: $ or # for root)
//! bar_command_right = "\t"          # at the right end of that same line
//!
//! bar_top_left      = "\u@\h"      # on the bar's top line: left / center / right
//! bar_top_center    = ""
//! bar_top_right     = "\t"
//! bar_bottom_left   = "\w"          # on the bar's bottom line
//! bar_bottom_center = ""
//! bar_bottom_right  = ""
//!
//! bar_above_left    = "\w"          # a row just above the bar's top line
//! bar_above_center  = ""
//! bar_above_right   = ""
//! bar_under_left    = ""            # a row just below the bar's bottom line
//! bar_under_center  = ""
//! bar_under_right   = "\t"
//! ```
//!
//! Single colors of the theme can be changed in `brash.conf` itself, with the sections and keys
//! of a `.theme` file (`[colors]`, `[git]`, `[prompt]`); they win over the chosen theme:
//!
//! ```text
//! [colors]
//! accent = "#ff8800"
//! [prompt]
//! input  = "bright-green"
//! ```
//!
//! The banner file may contain any prompt token too (`\u`, `\h`, `\w`, `\g`, `\t`, `${NAME}`...),
//! colored by the theme; its own ANSI colors are kept. `$name`, `$(...)` and backticks stay
//! literal there (ASCII art is full of `$`) and `\\` gives a backslash.
//!
//! Besides the bash escapes, brash has tokens of its own (`brash --list-prompt-tokens` lists
//! them all, with the key of the color each one uses):
//!
//! * git: `\g` the branch (empty outside a repo), `\G` the same as ` (branch)`, `\b` ahead/behind
//!   (`↑2↓1`), `\S` `\C` `\U` staged/changed/untracked files (`+3 ~2 ?1`), `\Z` stashes, `\O` the
//!   operation in progress (`rebase 2/5`), `\N` the repository, `\f` where you are in it, `\L` the
//!   nearest tag, `\o` the remote;
//! * last command: `\?` its exit code, `\E` `✗ 127` only if it failed, `\R` how long it took;
//! * directory: `\p` fish-style `~/r/brash`, `\w{2}` the last two components;
//! * system: `\k` uptime, `\B` battery, `\F` memory (`3.2G/15.5G`), `\Q` how many processors,
//!   `\P` how busy they are (`12%`), `\z` ssh, `\y` Python environment, `\i` the private IP and
//!   `\I` the public one (looked up in the background on first use, only if a prompt or banner
//!   contains it);
//! * `\X{what}`: a graph (`▁▂▅▇`) of `cpu`, `mem`, `net`, `down`, `up` or a segment;
//! * `\x{name}`: the output of a `[segments]` command. It never makes the prompt wait: it runs in
//!   the background (3 s at most), shows its last result, and runs again when that is older than
//!   `ttl` or you change directory.
//!
//! On the bar's top/bottom lines a plain space is see-through (the line shows through);
//! use `\_` for a real, blank space. The `above` and `under` rows are ordinary rows: they
//! exist only if you set one of their three prompts, and the bar grows by that row.
//!
//! Colors are not set in prompts: every token has its own color in the theme, in the `[prompt]`
//! section of a `.theme` file: `user host host_full cwd dir symbol root shell version
//! version_full jobs tty number history time time_12 time_ampm time_short date date_format ip
//! ip_public variable text command mark arrow`, plus the four git colors for `\g` and `\G`.
//! (`command`, `mark` and `arrow` color the line printed when a command runs, see
//! `command_history`; the mark and the arrow follow `accent` until you set them.)
//! The ones that are variants of
//! another token (`host_full` for `\H`, `time_12` for `\T`...) follow its color until you
//! give them their own. The text that is not a token (labels, brackets, spaces; also in the
//! logo) has the color `text`, and what you type in the bar the color `input`, which follows
//! `text` until you set it: every theme has a text color that suits it (bright white in the
//! default one). Escape sequences (`\e[31m`, `\033[..m`) in a prompt are ignored. `brash --list-prompt-tokens` lists
//! every token and the key of its color.

use std::path::PathBuf;

/// What the rows above and below the bar show when `brash.conf` says nothing about them
/// (`bar_above_left = ""` and so on turn one off): host and directory, the git branch, the
/// user, and the processors and memory.
pub const DEFAULT_ABOVE_LEFT: &str = "\\h\\_\\w";
pub const DEFAULT_ABOVE_RIGHT: &str = "\\g";
/// The right of the one row there is (simple and minimal), and of the only line (empty).
/// (The processor and memory tokens read /proc, so elsewhere, macOS, they are left out.)
#[cfg(target_os = "linux")]
const ABOVE_RIGHT_ALONE: &str = "\\g cpu:\\P mem:\\F";
#[cfg(not(target_os = "linux"))]
const ABOVE_RIGHT_ALONE: &str = "\\g";
/// The prompt of the only line in empty mode: user, host and directory, then the usual $ or #.
const EMPTY_COMMAND: &str = "\\u@\\h\\_\\w\\$ ";
pub const DEFAULT_UNDER_LEFT: &str = "\\u";
#[cfg(target_os = "linux")]
pub const DEFAULT_UNDER_RIGHT: &str = "cpu:\\P mem:\\F";
#[cfg(not(target_os = "linux"))]
pub const DEFAULT_UNDER_RIGHT: &str = "";

/// How much of the bar is shown (`mode` in `[style]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum Mode {
    /// everything: the `above` row, both lines of the bar, the `under` row (the default)
    #[default]
    Full,
    /// no bottom line and no `under` row: the `above` row and the bar's top line only
    Simple,
    /// the line where you type and the `above` row: no lines, no `under` row
    Minimal,
    /// only the line where you type (not recommended: nothing else is ever shown)
    Empty,
}

impl Mode {
    pub fn parse(s: &str) -> Option<Mode> {
        match s.trim().to_lowercase().as_str() {
            "full" => Some(Mode::Full),
            "simple" => Some(Mode::Simple),
            "minimal" => Some(Mode::Minimal),
            "empty" => Some(Mode::Empty),
            _ => None,
        }
    }
    /// What the rows above and below the bar show when the file does not say (above left,
    /// above right, under left, under right). The simple mode has no row below, so its
    /// above row carries more.
    pub fn default_rows(self) -> [&'static str; 4] {
        match self {
            Mode::Simple => ["\\u@\\h\\_\\w", ABOVE_RIGHT_ALONE, "", ""],
            Mode::Minimal => [DEFAULT_ABOVE_LEFT, ABOVE_RIGHT_ALONE, "", ""],
            _ => [DEFAULT_ABOVE_LEFT, DEFAULT_ABOVE_RIGHT, DEFAULT_UNDER_LEFT, DEFAULT_UNDER_RIGHT],
        }
    }

    /// The bar's top line, bottom line.
    pub fn lines(self) -> (bool, bool) {
        match self {
            Mode::Full => (true, true),
            Mode::Simple => (true, false),
            Mode::Minimal | Mode::Empty => (false, false),
        }
    }
}

/// `[system] selection`: who selects text with the mouse when `fixed_bar` has taken it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SelectionMode {
    /// brash does, if the terminal is one known to take the copy (see `selection::osc52_supported`).
    Auto,
    On,
    Off,
}

/// The most empty rows `[style] bottom_margin` can leave under the bar.
pub const MAX_BOTTOM_MARGIN: u16 = 10;
/// The fewest lines of output brash keeps for scrolling (and the default).
pub const MIN_SCROLLBACK: usize = 20_000;
/// The most: each line takes memory.
pub const MAX_SCROLLBACK: usize = 1_000_000;

#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    /// `mode` in `[style]`: how much of the bar is shown.
    pub mode: Mode,
    /// `[style] shift_tab_mode` (default 1): `Shift+Tab` goes to the next mode.
    pub shift_tab_mode: bool,
    /// The bars `Shift+Tab` goes through, and the one shown (`set_bar`).
    pub(crate) bars: Bars,
    /// `command_preview = 1`: show, faintly after the cursor, what Tab would complete.
    pub preview: bool,
    /// `[style] history_panel` (default 1): `Ctrl+R` opens the history panel; 0 is the
    /// incremental search of readline.
    pub history_panel: bool,
    /// `[style] progress` (default 1): show on the bar how far along a command says it is.
    /// `[style] highlight` (default 1): the line you type in colors.
    pub highlight: bool,
    /// `[style] suggest` (default 1): offer what a failed command may have meant.
    pub suggest: bool,
    pub progress: bool,
    /// `[style] mark_copyable` (default 1): what a click copies (addresses, paths...) has a color.
    pub mark_copyable: bool,
    /// How things look beyond the colors: `border`, `gradient`, `icons`, `zebra`, `log_colors`,
    /// `block_bar`, `block_time` and `fade` of `[style]` (see `look`).
    pub look: crate::look::Look,
    /// `[style] run_summary` (default 1): next to the result of a command, how many lines it printed
    /// and how many were warnings and errors.
    pub run_summary: bool,
    /// `[style] audit_log` (default 0): every command that runs is added to a record (`brash-log`)
    pub audit_log: bool,
    /// `[style] animations` (default 1): the logo comes in with an effect and the spinner turns.
    /// With 0 neither moves (for accessibility, or a slow connection).
    pub animations: bool,
    /// `[style] ask_bar` (default 1): a question that a running command asks (`[y/N]`, a password)
    /// is shown on the bar, highlighted, with what can be answered.
    pub ask_bar: bool,
    /// `[system] history_live` (default 0): what another window of brash ran is in `↑` and `Ctrl+R` here too.
    pub history_live: bool,
    /// `[system] project_file` (default 1): a `.brash` in the directory (or above) is offered, and loaded once trusted.
    pub project_file: bool,
    /// `[system] fast_output` (default 1): when a command prints many screens at once (a build, `cat` of
    /// a big file), only the end is painted; all of it stays in the history to scroll to.
    pub fast_output: bool,
    /// `[style] minimap` (default 1): scrolled back in a long output, marks at the right edge where its
    /// errors and warnings are; a click goes to one.
    pub minimap: bool,
    /// `[style] link_menu` (default 1): a right click on a path, an address, an IP or a commit of the
    /// output shows what can be done with it.
    pub link_menu: bool,
    /// `[style] chooser_preview` (default 1): in the list of `Tab`, a few lines of the one chosen
    /// (the log of a branch or a container, what a process is, the top of a script).
    pub chooser_preview: bool,
    /// `[style] danger_confirm` (default 1): in a context shown in red (`prod`), a command that changes
    /// something asks for `Enter` twice.
    pub danger_confirm: bool,
    /// `[style] paste_check` (default 1): what you paste is read for what is dangerous in it.
    pub paste_check: bool,
    /// `[keys]`: the keys of brash's own actions.
    pub keymap: crate::keymap::Keymap,
    /// `[opens]`: what each program is for (`evince = "pdf djvu"`), for the order of `Tab`.
    pub opens: Vec<(String, crate::kinds::Kind)>,
    /// `[system] notify`: how a long command that ends is told (`Off`: it is not).
    pub notify: crate::notify::How,
    /// `[system] notify_after`: seconds that make a command long (0: none is).
    pub notify_after: u64,
    /// `[system] notify_when = always`: tell even with the terminal in front.
    pub notify_always: bool,
    /// `[system] notify_command`: what `notify = command` runs.
    pub notify_command: Option<String>,
    /// `[style] completion_accept`: the characters that take the completion proposed on the line
    /// and go after it (the others go after what you had written). `None`: all but letters and numbers.
    pub completion_accept: Option<String>,
    /// `[style] completion_anywhere`: if no name begins with the word, `Tab` offers those that
    /// have it inside.
    pub completion_anywhere: bool,
    /// `[style] history_expand`: `!!`, `!$`, `!git`, `^a^b` are expanded (shown on the line before they run).
    pub history_expand: bool,
    /// `[style] history_scope`: `auto` (`↑` and `Ctrl+R` begin with what was run in this repository or directory) or `all`.
    pub history_local: bool,
    /// `[style] completion_from`: who `Tab` asks for the arguments of programs.
    pub completion_from: crate::external::Source,
    /// `[style] completion_keep` (default 1): the fish that `Tab` asks stays, ready for the next time.
    pub completion_keep: bool,
    /// `[style] tmux_title` (default 1): inside tmux, name the window after the running program.
    pub tmux_title: bool,
    /// `[style] tmux_mark` (default `◆`): what goes before that name.
    pub tmux_mark: String,
    /// `[style] tmux_done` (default 1): inside tmux, a long command that ends while its window is not the one in front marks the name of the window (`◆ ✓ make`)
    /// until you come back to it.
    pub tmux_done: bool,
    /// The newer options of `[style]` (see `extras::Extras`).
    pub extras: crate::extras::Extras,
    /// The rest of what `[style] tmux_...` says (see `tmux::Options`).
    pub tmux: crate::tmux::Options,
    /// `[style] compact_below` (default 0: never): the bar takes the `compact_mode` when the terminal is narrower than this many columns.
    pub compact_below: u16,
    /// `[style] compact_mode` (default `simple`): what the bar shows when it is that narrow (it never shows more than `mode`).
    pub compact_mode: Mode,
    /// `[style] ssh_border` (default 0): the lines of the bar take the warning color while brash runs in an SSH session.
    pub ssh_border: bool,
    /// Path of the banner file; `None` = use the embedded logo.
    pub banner: Option<String>,
    pub show_banner: bool,
    /// `[system] shell`: the shell every command is handed to (default: `$SHELL`).
    pub shell: Option<String>,
    /// `[system] editor`: what opens the line, outputs and files (default: `$VISUAL`, `$EDITOR`).
    pub editor: Option<String>,
    /// `[system] fixed_bar` (default 1): brash scrolls the output with the mouse wheel itself, and the
    /// bar (with the rows above and under it) stays where it is.
    pub fixed_bar: bool,
    /// `[system] persistent_shell` (default 1): one bash or zsh runs every command (see `session`); 0 runs
    /// each one apart.
    pub persistent_shell: bool,
    /// `[system] shell_ready` (default 1): with a shell for each command, the next one is opened while you type (see `ready`).
    pub shell_ready: bool,
    /// `[system] hide_secrets` (default 1): what looks like a password or a token is hidden in
    /// what is made to share.
    pub hide_secrets: bool,
    /// `[style] choosers` (default 1): `Tab` opens a list of branches, processes or containers.
    pub choosers: bool,
    /// `[style] choosers_skip`: programs whose arguments `Tab` does not list (`kubectl, gh`)
    pub choosers_skip: Vec<String>,
    /// `[system] select_hint` (default 1): tell, when the mouse tries to select text and brash does
    /// not, that `Shift` is needed.
    pub select_hint: bool,
    /// `[system] auto_upgrade` (default 1): at startup, look for a new release and install it.
    /// Only for a brash installed from a release by itself (see `upgrade.rs`).
    pub auto_upgrade: bool,
    /// The line of `brash.conf` that asks for it (`auto_upgrade = 1`), if one does.
    pub auto_upgrade_line: Option<usize>,
    /// `[system] update_notice` (default 1): at startup, when a new release is not going to be
    /// installed, say that there is one.
    pub update_notice: bool,
    /// `[system] selection` (default auto): brash selects and copies text itself.
    pub selection: SelectionMode,
    /// `[system] scrollback_lines` (default 20000, never fewer): lines of output kept to scroll.
    pub scrollback_lines: usize,
    /// `[system] history_file`: where the history is kept (default `~/.brash_history`); `Some("")`
    /// keeps none.
    pub history_file: Option<String>,
    /// `[system] history_size`: how many commands are loaded and kept (default 2000).
    pub history_size: Option<usize>,
    /// `[system] cmd`: a command run once when brash starts, with only its output shown.
    pub startup_cmd: Option<String>,
    /// `[segments]`: custom commands whose output prompts can show with `\x{name}`.
    pub segments: Vec<(String, String)>,
    /// `ttl` in `[segments]`: seconds a result is reused.
    pub segment_ttl: Option<u64>,
    /// `copy` in `[segments]`: the segments whose output a click copies.
    pub segment_copy: Vec<String>,
    /// `danger` in `[segments]`: words that, in the output of a segment, show it in red
    /// (default prod, production, live). Empty: never.
    pub segment_danger: Vec<String>,
    /// Entrance effect of the logo (`brash` prints the effect names with a bad value).
    pub logo_fx: Option<String>,
    /// How long the effect takes, in milliseconds.
    pub logo_fx_ms: Option<u64>,
    /// `[style] bottom_margin` (default 0): empty rows left under the bar, and under its `under` row.
    pub bottom_margin: u16,
    /// Format of the first line printed when a command runs (prompt syntax; `\c` is the command).
    pub command_history: Option<String>,
    /// Format of the line printed when a command ends (`\K` is ✓ or ✗ exit N, `\R` how long).
    pub command_result: Option<String>,
    /// Color theme name (`brash --list-themes`); `None` = the terminal's own colors.
    pub theme: Option<String>,
    /// Prompts (bash PS1 syntax). Top/bottom ones sit on the top/bottom border line
    /// of the command bar; `bar_command` is the prompt before the typed command.
    pub bar_top_left: Option<String>,
    pub bar_top_center: Option<String>,
    pub bar_top_right: Option<String>,
    pub bar_command: Option<String>,
    /// At the right end of the line where you type.
    pub bar_command_right: Option<String>,
    pub bar_bottom_left: Option<String>,
    pub bar_bottom_center: Option<String>,
    pub bar_bottom_right: Option<String>,
    /// A row just above the bar's top line, and one just below its bottom line.
    pub bar_above_left: Option<String>,
    pub bar_above_center: Option<String>,
    pub bar_above_right: Option<String>,
    pub bar_under_left: Option<String>,
    pub bar_under_center: Option<String>,
    pub bar_under_right: Option<String>,
    /// Colors from `[colors]`, `[git]` and `[prompt]` (line, key, value): they win over the theme.
    pub colors: Vec<(usize, String, String)>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            mode: Mode::Full,
            shift_tab_mode: true,
            bars: Bars { current: "full".to_string(), ..Bars::default() },
            preview: true,
            history_panel: true,
            highlight: true,
            suggest: true,
            progress: true,
            mark_copyable: true,
            look: crate::look::Look::default(),
            run_summary: true,
            audit_log: false,
            animations: true,
            ask_bar: true,
            history_live: false,
            project_file: true,
            fast_output: true,
            minimap: true,
            link_menu: true,
            chooser_preview: true,
            danger_confirm: true,
            paste_check: true,
            keymap: Default::default(),
            opens: Vec::new(),
            notify: crate::notify::How::Bell,
            notify_after: 30,
            notify_always: false,
            notify_command: None,
            completion_accept: None,
            completion_anywhere: false,
            history_expand: true,
            history_local: true,
            completion_from: Default::default(),
            completion_keep: true,
            extras: Default::default(),
            tmux: Default::default(),
            tmux_title: true,
            tmux_done: true,
            compact_below: 0,
            compact_mode: Mode::Simple,
            ssh_border: false,
            tmux_mark: "◆".to_string(),
            banner: None,
            show_banner: true,
            shell: None,
            editor: None,
            startup_cmd: None,
            fixed_bar: true,
            persistent_shell: true,
            shell_ready: true,
            hide_secrets: true,
            choosers: true,
            choosers_skip: Vec::new(),
            select_hint: true,
            auto_upgrade: true,
            auto_upgrade_line: None,
            update_notice: true,
            selection: SelectionMode::Auto,
            scrollback_lines: MIN_SCROLLBACK,
            history_file: None,
            history_size: None,
            segments: Vec::new(),
            segment_ttl: None,
            segment_copy: Vec::new(),
            segment_danger: ["prod", "production", "live"].map(String::from).to_vec(),
            logo_fx: None,
            logo_fx_ms: None,
            bottom_margin: 0,
            command_history: None,
            command_result: None,
            theme: None,
            bar_top_left: None,
            bar_top_center: None,
            bar_top_right: None,
            bar_command: None,
            bar_command_right: None,
            bar_bottom_left: None,
            bar_bottom_center: None,
            bar_bottom_right: None,
            bar_above_left: Some(DEFAULT_ABOVE_LEFT.to_string()),
            bar_above_center: None,
            bar_above_right: Some(DEFAULT_ABOVE_RIGHT.to_string()),
            bar_under_left: Some(DEFAULT_UNDER_LEFT.to_string()),
            bar_under_center: None,
            bar_under_right: Some(DEFAULT_UNDER_RIGHT.to_string()),
            colors: Vec::new(),
        }
    }
}

/// The directory with `brash.conf` and the user's `.theme` files.
pub fn config_dir() -> Option<PathBuf> {
    config_path()?.parent().map(|p| p.to_path_buf())
}

pub fn config_path() -> Option<PathBuf> {
    let base = match std::env::var_os("XDG_CONFIG_HOME") {
        Some(p) if !p.is_empty() => PathBuf::from(p),
        _ => dirs::home_dir()?.join(".config"),
    };
    Some(base.join("brash").join("brash.conf"))
}

/// Read the configuration, with the problems found in it (the file name is part of each
/// message). A missing file is not a problem: everything has a default.
pub fn load_full() -> (Config, Vec<String>) {
    let Some(path) = config_path() else { return (Config::default(), Vec::new()) };
    match std::fs::read_to_string(&path) {
        Ok(text) => parse_full(&text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (Config::default(), Vec::new()),
        Err(e) => (Config::default(), vec![format!("brash: cannot read {}: {}", path.display(), e)]),
    }
}

/// Remove a `#` comment, ignoring `#` inside single or double quotes.
pub(crate) fn strip_comment(line: &str) -> &str {
    let mut quote: Option<char> = None;
    for (i, c) in line.char_indices() {
        match (quote, c) {
            (None, '"') | (None, '\'') => quote = Some(c),
            (Some(q), c) if c == q => quote = None,
            (None, '#') => return &line[..i],
            _ => {}
        }
    }
    line
}

pub(crate) fn unquote(v: &str) -> String {
    let v = v.trim();
    for q in ['"', '\''] {
        if v.len() >= 2 && v.starts_with(q) && v.ends_with(q) {
            return v[1..v.len() - 1].to_string();
        }
    }
    v.to_string()
}


fn expand_home(p: &str) -> String {
    if p == "~" || p.starts_with("~/") {
        if let Some(h) = dirs::home_dir() {
            return format!("{}{}", h.to_string_lossy(), &p[1..]);
        }
    }
    p.to_string()
}

const FILE: &str = "brash.conf";

/// The keys that hold a prompt format, checked for tokens that do not exist.
const PROMPT_KEYS: [&str; 16] = [
    "command_history",
    "command_result",
    "bar_command",
    "bar_command_right",
    "bar_top_left",
    "bar_top_center",
    "bar_top_right",
    "bar_bottom_left",
    "bar_bottom_center",
    "bar_bottom_right",
    "bar_above_left",
    "bar_above_center",
    "bar_above_right",
    "bar_under_left",
    "bar_under_center",
    "bar_under_right",
];

impl Config {
    /// Does writing `c` after a proposed completion take it? (see `completion_accept`)
    pub fn takes_proposal(&self, c: char) -> bool {
        match &self.completion_accept {
            Some(list) => list.contains(c),
            None => !c.is_alphanumeric(),
        }
    }
}

pub(crate) fn parse_bool_opt(v: &str) -> Option<bool> {
    match v.to_lowercase().as_str() {
        "0" | "false" | "no" | "off" => Some(false),
        "1" | "true" | "yes" | "on" => Some(true),
        _ => None,
    }
}

#[cfg(test)]
pub fn parse(text: &str) -> Config {
    parse_full(text).0
}

/// How many prompts make a bar: those of `PROMPT_KEYS` after the two of the history.
const BAR_PROMPTS: usize = PROMPT_KEYS.len() - 2;

/// The `bar_*` keys, in the order of `Config::bar_fields`.
fn bar_keys() -> &'static [&'static str] {
    &PROMPT_KEYS[2..]
}

/// A `[bar.NAME]` section.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Bar {
    name: String,
    mode: Option<Mode>,
    prompts: [Option<String>; BAR_PROMPTS],
}

/// What is needed to change the bar while brash runs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Bars {
    /// the `bar_*` of `[style]`: every bar has them unless it says otherwise
    base: [Option<String>; BAR_PROMPTS],
    custom: Vec<Bar>,
    /// `[style] cycle`; empty: the four modes, then the other bars of the file
    cycle: Vec<String>,
    current: String,
}

impl Bars {
    fn exists(&self, name: &str) -> bool {
        Mode::parse(name).is_some() || self.custom.iter().any(|b| b.name == name)
    }

    fn cycle(&self) -> Vec<String> {
        if !self.cycle.is_empty() {
            return self.cycle.clone();
        }
        let own = self.custom.iter().map(|b| b.name.as_str()).filter(|n| Mode::parse(n).is_none());
        ["full", "simple", "minimal", "empty"].into_iter().chain(own).map(str::to_string).collect()
    }
}

/// What a prompt shows in `mode` when the file does not say.
fn mode_default(mode: Mode, key: &str) -> Option<&'static str> {
    let [above_left, above_right, under_left, under_right] = mode.default_rows();
    // empty mode has no rows at all: its one line carries the right-hand part instead
    match key {
        "bar_command" => (mode == Mode::Empty).then_some(EMPTY_COMMAND),
        "bar_command_right" => (mode == Mode::Empty).then_some(ABOVE_RIGHT_ALONE),
        "bar_above_left" => Some(above_left),
        "bar_above_right" => Some(above_right),
        "bar_under_left" => Some(under_left),
        "bar_under_right" => Some(under_right),
        _ => None,
    }
}

impl Config {
    fn bar_fields(&mut self) -> [&mut Option<String>; BAR_PROMPTS] {
        // by the names, so that the order is that of `PROMPT_KEYS`
        let Config {
            bar_command, bar_command_right, bar_top_left, bar_top_center, bar_top_right, bar_bottom_left, bar_bottom_center,
            bar_bottom_right, bar_above_left, bar_above_center, bar_above_right, bar_under_left, bar_under_center, bar_under_right, ..
        } = self;
        [bar_command, bar_command_right, bar_top_left, bar_top_center, bar_top_right, bar_bottom_left, bar_bottom_center, bar_bottom_right, bar_above_left, bar_above_center, bar_above_right, bar_under_left, bar_under_center, bar_under_right]
    }

    /// The name of the bar shown: a mode, or that of a `[bar.NAME]`.
    pub fn bar_name(&self) -> &str {
        &self.bars.current
    }

    /// Show bar `name`: each prompt is what its section says, else what `[style]` says, else the
    /// default of its mode.
    pub fn set_bar(&mut self, name: &str) {
        let bar = self.bars.custom.iter().find(|b| b.name == name).cloned().unwrap_or_default();
        let mode = Mode::parse(name).or(bar.mode).unwrap_or_default();
        let base = self.bars.base.clone();
        self.mode = mode;
        self.bars.current = name.to_string();
        for (i, field) in self.bar_fields().into_iter().enumerate() {
            *field = bar.prompts[i].clone().or_else(|| base[i].clone()).or_else(|| mode_default(mode, bar_keys()[i]).map(str::to_string));
        }
    }

    /// Show the bar after this one in the cycle (the first one, if this one is not in it).
    pub fn next_bar(&mut self) {
        let cycle = self.bars.cycle();
        let next = cycle.iter().position(|n| *n == self.bars.current).map_or(0, |i| (i + 1) % cycle.len());
        self.set_bar(&cycle[next].clone());
    }
}

/// Parse `brash.conf`. Besides the settings, every problem comes back as a message with its
/// line: unknown sections and keys, lines that are not `key = value`, values that make no
/// sense, and tokens that do not exist in the prompts. Nothing is dropped silently.
pub fn parse_full(text: &str) -> (Config, Vec<String>) {
    let mut cfg = Config::default();
    // unset until the whole file is read: the defaults of these rows depend on the mode
    (cfg.bar_above_left, cfg.bar_above_right, cfg.bar_under_left, cfg.bar_under_right) = (None, None, None, None);
    let mut warnings: Vec<String> = Vec::new();
    let mut section = String::new();
    let mut known = false; // is the current section one of ours?
    let mut prompt_values: Vec<(usize, String, String)> = Vec::new();
    // names of bars may be defined below what uses them: looked at when the whole file is read
    let (mut start, mut cycle) = (None::<(usize, String)>, None::<(usize, String)>);
    for (idx, raw) in text.lines().enumerate() {
        let n = idx + 1;
        let line = strip_comment(raw).trim();
        if line.is_empty() {
            continue;
        }
        let mut warn = |msg: String| warnings.push(format!("{}: line {}: {}", FILE, n, msg));
        if line.starts_with('[') {
            if !line.ends_with(']') {
                warn(format!("section header \"{}\" is not closed", line));
                section = "?".to_string(); // its keys are not guessed at
                known = false;
                continue;
            }
            section = line[1..line.len() - 1].trim().to_lowercase();
            known = matches!(section.as_str(), "style" | "system" | "segments" | "colors" | "git" | "prompt" | "keys" | "opens");
            if let Some(name) = section.strip_prefix("bar.") {
                known = !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_');
                if !known {
                    warn(format!("\"{}\" is not a name for a bar (letters, numbers, - and _)", name));
                    section = "?".to_string();
                } else if !cfg.bars.custom.iter().any(|b| b.name == name) {
                    cfg.bars.custom.push(Bar { name: name.to_string(), ..Bar::default() });
                }
                continue;
            }
            if !known {
                warn(format!("unknown section [{}] (the sections are [style], [system], [keys], [opens], [segments], [bar.NAME], [colors], [git] and [prompt])", section));
            }
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            warn(format!("\"{}\" is not a `key = value` line", line));
            continue;
        };
        let key = key.trim().to_lowercase();
        let value = unquote(value);
        if section.is_empty() {
            warn(format!("\"{}\" is outside any section (put it under [style] or [system])", key));
            continue;
        }
        if !known {
            continue; // the unknown section was reported once, at its header
        }

        if let Some(name) = section.strip_prefix("bar.") {
            let Some(bar) = cfg.bars.custom.iter_mut().find(|b| b.name == name) else { continue };
            if let Some(i) = bar_keys().iter().position(|k| *k == key) {
                bar.prompts[i] = Some(value.clone());
                prompt_values.push((n, key, value));
            } else if key == "mode" {
                match (Mode::parse(&value), Mode::parse(name)) {
                    (Some(m), Some(own)) if m != own => warn(format!("[bar.{name}] is the {name} mode: its mode cannot be another")),
                    (Some(m), _) => bar.mode = Some(m),
                    (None, _) => warn(format!("unknown mode \"{value}\" (full, simple, minimal or empty)")),
                }
            } else {
                warn(format!("unknown key \"{key}\" in [bar.{name}] (mode and the bar_* prompts)"));
            }
            continue;
        }

        if section == "keys" {
            if let Err(e) = cfg.keymap.set(&key, &value) {
                warn(e);
            }
            continue;
        }

        if section == "opens" {
            if key.is_empty() || key.contains(char::is_whitespace) {
                warn(format!("\"{key}\" is not the name of a program"));
            } else {
                cfg.opens.retain(|(p, _)| *p != key);
                cfg.opens.push((key, crate::kinds::parse(&value)));
            }
            continue;
        }

        if section == "segments" {
            if key == "ttl" {
                match value.trim().parse::<u64>() {
                    Ok(s) if (1..=3600).contains(&s) => cfg.segment_ttl = Some(s),
                    Ok(s) => {
                        cfg.segment_ttl = Some(s.clamp(1, 3600));
                        warn(format!("ttl {} is out of range, it is kept between 1 and 3600 seconds", s));
                    }
                    Err(_) => warn(format!("ttl must be a number of seconds, not \"{}\"", value)),
                }
            } else if key == "danger" {
                cfg.segment_danger = value.split(|c: char| c == ',' || c.is_whitespace()).filter(|n| !n.is_empty()).map(|n| n.to_lowercase()).collect();
            } else if key == "copy" {
                cfg.segment_copy = value.split(|c: char| c == ',' || c.is_whitespace()).filter(|n| !n.is_empty()).map(String::from).collect();
            } else if key.is_empty() || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
                warn(format!("\"{}\" is not a valid segment name (letters, digits, _ and - only)", key));
            } else if value.trim().is_empty() {
                warn(format!("segment \"{}\" has no command", key));
            } else if cfg.segments.iter().any(|(n, _)| *n == key) {
                warn(format!("segment \"{}\" is defined twice; the last one is used", key));
                cfg.segments.retain(|(n, _)| *n != key);
                cfg.segments.push((key, value));
            } else {
                cfg.segments.push((key, value));
            }
            continue;
        }

        if matches!(section.as_str(), "colors" | "git" | "prompt") {
            match crate::theme::key_section(&key) {
                Some(s) if s == section => cfg.colors.push((n, key, value)),
                Some(s) => warn(format!("the color \"{}\" belongs in [{}], not in [{}]", key, s, section)),
                None => warn(format!("unknown color \"{}\" in [{}] (brash --dump-theme default lists them)", key, section)),
            }
            continue;
        }

        if section == "system" {
            match key.as_str() {
                "shell" => {
                    if !value.is_empty() {
                        cfg.shell = Some(expand_home(&value));
                    }
                }
                "notify" => match crate::notify::How::parse(&value) {
                    Some(h) => cfg.notify = h,
                    None => warn(format!("notify must be bell, osc, command or 0, not \"{}\"", value)),
                },
                "notify_after" => match value.trim().parse::<u64>() {
                    Ok(s) => cfg.notify_after = s.min(86_400),
                    Err(_) => warn(format!("notify_after must be a number of seconds (0: never), not \"{}\"", value)),
                },
                "notify_when" => match value.trim().to_ascii_lowercase().as_str() {
                    "away" | "unfocused" => cfg.notify_always = false,
                    "always" => cfg.notify_always = true,
                    _ => warn(format!("notify_when must be away or always, not \"{}\"", value)),
                },
                "notify_command" => cfg.notify_command = Some(value.trim().to_string()).filter(|c| !c.is_empty()),
                "hide_secrets" => match parse_bool_opt(&value) {
                    Some(b) => cfg.hide_secrets = b,
                    None => warn(format!("hide_secrets must be 0 or 1, not \"{}\"", value)),
                },
                "shell_ready" => match parse_bool_opt(&value) {
                    Some(b) => cfg.shell_ready = b,
                    None => warn(format!("shell_ready must be 0 or 1, not \"{}\"", value)),
                },
                "persistent_shell" => match parse_bool_opt(&value) {
                    Some(b) => cfg.persistent_shell = b,
                    None => warn(format!("persistent_shell must be 0 or 1, not \"{}\"", value)),
                },
                "fixed_bar" => match parse_bool_opt(&value) {
                    Some(b) => cfg.fixed_bar = b,
                    None => warn(format!("fixed_bar must be 0 or 1, not \"{}\"", value)),
                },
                "auto_upgrade" => match parse_bool_opt(&value) {
                    Some(b) => {
                        cfg.auto_upgrade = b;
                        cfg.auto_upgrade_line = b.then_some(n);
                    }
                    None => warn(format!("auto_upgrade must be 0 or 1, not \"{}\"", value)),
                },
                "update_notice" => match parse_bool_opt(&value) {
                    Some(b) => cfg.update_notice = b,
                    None => warn(format!("update_notice must be 0 or 1, not \"{}\"", value)),
                },
                "select_hint" => match parse_bool_opt(&value) {
                    Some(b) => cfg.select_hint = b,
                    None => warn(format!("select_hint must be 0 or 1, not \"{}\"", value)),
                },
                "selection" => match value.trim().to_ascii_lowercase().as_str() {
                    "auto" => cfg.selection = SelectionMode::Auto,
                    other => match parse_bool_opt(other) {
                        Some(true) => cfg.selection = SelectionMode::On,
                        Some(false) => cfg.selection = SelectionMode::Off,
                        None => warn(format!("selection must be auto, 1 or 0, not \"{}\"", value)),
                    },
                },
                "scrollback_lines" => match value.trim().parse::<usize>() {
                    Ok(n) if n < MIN_SCROLLBACK => {
                        warn(format!("scrollback_lines cannot be less than {MIN_SCROLLBACK} (it can only be raised): keeping {MIN_SCROLLBACK}"))
                    }
                    Ok(n) if n > MAX_SCROLLBACK => {
                        warn(format!("scrollback_lines cannot be more than {MAX_SCROLLBACK}: using {MAX_SCROLLBACK}"));
                        cfg.scrollback_lines = MAX_SCROLLBACK;
                    }
                    Ok(n) => cfg.scrollback_lines = n,
                    Err(_) => warn(format!("scrollback_lines must be a number, not \"{}\"", value)),
                },
                "editor" => cfg.editor = Some(value.trim().to_string()),
                "history_file" => {
                    // empty: no history at all
                    cfg.history_file = Some(expand_home(value.trim()));
                }
                "history_size" => match value.trim().parse::<usize>() {
                    Ok(n) if n <= 1_000_000 => cfg.history_size = Some(n),
                    _ => warn(format!("history_size must be a number from 0 to 1000000, not \"{}\"", value)),
                },
                "cmd" => {
                    if !value.trim().is_empty() {
                        cfg.startup_cmd = Some(value.trim().to_string());
                    }
                }
                "banner" | "show_banner" | "mode" | "cycle" | "shift_tab_mode" | "command_preview" | "history_panel" | "highlight" | "suggest" | "progress" | "choosers" | "choosers_skip" | "paste_check" | "minimap" | "border" | "gradient" | "icons" | "zebra" | "log_colors" | "block_bar" | "block_time" | "result_right" | "fade" | "breathe" | "run_timer" | "indent_guides" | "syntax_colors" | "block_gap" | "cursor_style" | "cursor_blink" | "long_run_mark" | "idle_fx" | "idle_after" | "idle_color" | "idle_density" | "idle_lock" | "error_glitch" | "cd_sweep" | "audit_log" | "fast_output" | "link_menu" | "chooser_preview" | "history_live" | "project_file" | "danger_confirm" | "mark_copyable" | "run_summary" | "animations" | "ask_bar" | "completion_accept" | "completion_anywhere" | "history_expand" | "history_scope" | "completion_from" | "completion_keep" | "tmux_title" | "tmux_mark" | "tmux_done" | "compact_below" | "compact_mode" | "ssh_border" | "theme" | "logo_fx" | "logo_fx_ms" | "bottom_margin" | "command_history" | "impact" | "impact_commands" | "impact_rows" | "impact_confirm" | "calc" | "calc_prefix" | "calc_decimals" | "calc_kb" | "calc_copy" | "clip_history" | "slow_note" | "bar_shape" | "bar_shape_fill" | "bar_shape_rows" | "bar_shape_gap" | "images" | "image_rows" | "previews" | "preview_rows" | "preview_secrets" | "git_recent" | "git_refresh" | "git_message" | "git_confirm" | "git_words" | "ai" | "ai_model" | "ai_prefix" | "ai_confirm" | "ai_timeout" | "agent_changes" | "agent_notify" | "repos" | "frame" | "frame_progress" | "frame_state" | "frame_below" | "frame_tmux" | "frame_top_left" | "frame_top_center" | "frame_top_right" | "frame_bottom_left" | "frame_bottom_center" | "frame_bottom_right" | "tmux_state" | "tmux_windows" | "tmux_windows_format" | "tmux_windows_separator" | "tmux_windows_states" | "tmux_windows_max" | "tmux_windows_every" | "tmux_windows_click" | "tmux_windows_keys" | "tmux_panes_all" | "tmux_beside" | "tmux_beside_size" | "tmux_beside_keep" | "tmux_beside_tell" | "tmux_grab_lines" => {
                    warn(format!("\"{}\" belongs in [style], not in [system]", key))
                }
                _ => warn(format!("unknown key \"{}\" in [system] (the keys are shell, fixed_bar, select_hint, auto_upgrade, update_notice, selection, scrollback_lines, history_file, history_size, persistent_shell, shell_ready, hide_secrets, notify, notify_after, notify_when, notify_command, editor and cmd)", key)),
            }
            continue;
        }

        match key.as_str() {
            "banner" => {
                if !value.is_empty() {
                    cfg.banner = Some(expand_home(&value));
                }
            }
            "show_banner" => match parse_bool_opt(&value) {
                Some(b) => cfg.show_banner = b,
                None => warn(format!("show_banner must be 0 or 1, not \"{}\"", value)),
            },
            "command_preview" => match parse_bool_opt(&value) {
                Some(b) => cfg.preview = b,
                None => warn(format!("command_preview must be 0 or 1, not \"{}\"", value)),
            },
            "suggest" => match parse_bool_opt(&value) {
                Some(b) => cfg.suggest = b,
                None => warn(format!("suggest must be 0 or 1, not \"{}\"", value)),
            },
            "mark_copyable" => match parse_bool_opt(&value) {
                Some(b) => cfg.mark_copyable = b,
                None => warn(format!("mark_copyable must be 0 or 1, not \"{}\"", value)),
            },
            "border" => match crate::look::parse_border(&value) {
                Some(b) => cfg.look.border = b,
                None => warn(format!("border must be plain, rounded, double or thick, not \"{}\"", value)),
            },
            "gradient" => match value.trim() {
                "" | "theme" | "auto" => (cfg.look.gradient, cfg.look.gradient_theme) = (None, true),
                "0" | "none" | "off" => (cfg.look.gradient, cfg.look.gradient_theme) = (None, false),
                v => match crate::look::parse_gradient(v) {
                    Some(g) => (cfg.look.gradient, cfg.look.gradient_theme) = (Some(g), false),
                    None => warn(format!("gradient is theme (the default), off, or two colors apart by a comma, like \"#ff5f87, #5f87ff\", not \"{}\"", value)),
                },
            },
            "icons" => match crate::look::parse_icons(&value) {
                Some(i) => cfg.look.icons = i,
                None => warn(format!("icons must be none, nerd or emoji, not \"{}\"", value)),
            },
            "zebra" => match crate::look::parse_zebra(&value) {
                Some(z) => cfg.look.zebra = z,
                None => warn(format!("zebra must be dark, light or 0, not \"{}\"", value)),
            },
            "log_colors" => match parse_bool_opt(&value) {
                Some(b) => cfg.look.log_colors = b,
                None => warn(format!("log_colors must be 0 or 1, not \"{}\"", value)),
            },
            "block_bar" => match parse_bool_opt(&value) {
                Some(b) => cfg.look.block_bar = b,
                None => warn(format!("block_bar must be 0 or 1, not \"{}\"", value)),
            },
            "result_right" => match parse_bool_opt(&value) {
                Some(b) => cfg.look.result_right = b,
                None => warn(format!("result_right must be 0 or 1, not \"{}\"", value)),
            },
            "block_time" => match parse_bool_opt(&value) {
                Some(b) => cfg.look.block_time = b,
                None => warn(format!("block_time must be 0 or 1, not \"{}\"", value)),
            },
            "breathe" => match parse_bool_opt(&value) {
                Some(b) => cfg.look.breathe = b,
                None => warn(format!("breathe must be 0 or 1, not \"{}\"", value)),
            },
            "run_timer" => match parse_bool_opt(&value) {
                Some(b) => cfg.look.run_timer = b,
                None => warn(format!("run_timer must be 0 or 1, not \"{}\"", value)),
            },
            "indent_guides" => match parse_bool_opt(&value) {
                Some(b) => cfg.look.indent_guides = b,
                None => warn(format!("indent_guides must be 0 or 1, not \"{}\"", value)),
            },
            "syntax_colors" => match parse_bool_opt(&value) {
                Some(b) => cfg.look.syntax = b,
                None => warn(format!("syntax_colors must be 0 or 1, not \"{}\"", value)),
            },
            "block_gap" => match crate::look::parse_gap(&value) {
                Some(g) => cfg.look.gap = g,
                None => warn(format!("block_gap must be blank or rule, not \"{}\"", value)),
            },
            "cursor_style" => match crate::look::parse_cursor(&value) {
                Some(c) => cfg.look.cursor = c,
                None => warn(format!("cursor_style must be block, underline or soft, not \"{}\"", value)),
            },
            "cursor_blink" => match crate::look::parse_blink(&value) {
                Some(b) => cfg.look.cursor_blink = b,
                None => warn(format!("cursor_blink must be 0, blink or breathe, not \"{}\"", value)),
            },
            "idle_fx" => match crate::look::parse_idle(&value) {
                Some(f) => cfg.look.idle_fx = f,
                None => warn(format!("idle_fx must be 0, all, or some of {} (apart by commas), not \"{}\"", crate::look::IDLE_KINDS.map(|k| k.1).join(", "), value)),
            },
            "idle_color" => match crate::look::parse_idle_color(&value) {
                Some(c) => cfg.look.idle_color = c,
                None => warn(format!("idle_color must be theme, green or a color like \"#00ff41\", not \"{}\"", value)),
            },
            "idle_density" => match crate::look::parse_density(&value) {
                Some(d) => cfg.look.idle_density = d,
                None => warn(format!("idle_density must be low, medium or high, not \"{}\"", value)),
            },
            "idle_lock" => match parse_bool_opt(&value) {
                Some(b) => cfg.look.idle_lock = b,
                None => warn(format!("idle_lock must be 0 or 1, not \"{}\"", value)),
            },
            "idle_after" => match value.trim().parse::<u32>() {
                Ok(n) if n >= 5 => cfg.look.idle_after = n,
                _ => warn(format!("idle_after must be a number of seconds, 5 or more, not \"{}\"", value)),
            },
            "error_glitch" => match parse_bool_opt(&value) {
                Some(b) => cfg.look.glitch = b,
                None => warn(format!("error_glitch must be 0 or 1, not \"{}\"", value)),
            },
            "cd_sweep" => match parse_bool_opt(&value) {
                Some(b) => cfg.look.sweep = b,
                None => warn(format!("cd_sweep must be 0 or 1, not \"{}\"", value)),
            },
            "long_run_mark" => match value.trim().parse::<u32>() {
                Ok(n) => cfg.look.long_run = n,
                Err(_) => warn(format!("long_run_mark must be a number of seconds (0: never), not \"{}\"", value)),
            },
            "fade" => match parse_bool_opt(&value) {
                Some(b) => cfg.look.fade = b,
                None => warn(format!("fade must be 0 or 1, not \"{}\"", value)),
            },
            "audit_log" => match parse_bool_opt(&value) {
                Some(b) => cfg.audit_log = b,
                None => warn(format!("audit_log must be 0 or 1, not \"{}\"", value)),
            },
            "run_summary" => match parse_bool_opt(&value) {
                Some(b) => cfg.run_summary = b,
                None => warn(format!("run_summary must be 0 or 1, not \"{}\"", value)),
            },
            "animations" => match parse_bool_opt(&value) {
                Some(b) => cfg.animations = b,
                None => warn(format!("animations must be 0 or 1, not \"{}\"", value)),
            },
            "ask_bar" => match parse_bool_opt(&value) {
                Some(b) => cfg.ask_bar = b,
                None => warn(format!("ask_bar must be 0 or 1, not \"{}\"", value)),
            },
            "fast_output" => match parse_bool_opt(&value) {
                Some(b) => cfg.fast_output = b,
                None => warn(format!("fast_output must be 0 or 1, not \"{}\"", value)),
            },
            "minimap" => match parse_bool_opt(&value) {
                Some(b) => cfg.minimap = b,
                None => warn(format!("minimap must be 0 or 1, not \"{}\"", value)),
            },
            "link_menu" => match parse_bool_opt(&value) {
                Some(b) => cfg.link_menu = b,
                None => warn(format!("link_menu must be 0 or 1, not \"{}\"", value)),
            },
            "chooser_preview" => match parse_bool_opt(&value) {
                Some(b) => cfg.chooser_preview = b,
                None => warn(format!("chooser_preview must be 0 or 1, not \"{}\"", value)),
            },
            "history_live" => match parse_bool_opt(&value) {
                Some(b) => cfg.history_live = b,
                None => warn(format!("history_live must be 0 or 1, not \"{}\"", value)),
            },
            "project_file" => match parse_bool_opt(&value) {
                Some(b) => cfg.project_file = b,
                None => warn(format!("project_file must be 0 or 1, not \"{}\"", value)),
            },
            "danger_confirm" => match parse_bool_opt(&value) {
                Some(b) => cfg.danger_confirm = b,
                None => warn(format!("danger_confirm must be 0 or 1, not \"{}\"", value)),
            },
            "paste_check" => match parse_bool_opt(&value) {
                Some(b) => cfg.paste_check = b,
                None => warn(format!("paste_check must be 0 or 1, not \"{}\"", value)),
            },
            "choosers_skip" => cfg.choosers_skip = value.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect(),
            "choosers" => match parse_bool_opt(&value) {
                Some(b) => cfg.choosers = b,
                None => warn(format!("choosers must be 0 or 1, not \"{}\"", value)),
            },
            "highlight" => match parse_bool_opt(&value) {
                Some(b) => cfg.highlight = b,
                None => warn(format!("highlight must be 0 or 1, not \"{}\"", value)),
            },
            "progress" => match parse_bool_opt(&value) {
                Some(b) => cfg.progress = b,
                None => warn(format!("progress must be 0 or 1, not \"{}\"", value)),
            },
            "history_panel" => match parse_bool_opt(&value) {
                Some(b) => cfg.history_panel = b,
                None => warn(format!("history_panel must be 0 or 1, not \"{}\"", value)),
            },
            "completion_keep" => match parse_bool_opt(&value) {
                Some(b) => cfg.completion_keep = b,
                None => warn(format!("completion_keep must be 0 or 1, not \"{}\"", value)),
            },
            "tmux_title" => match parse_bool_opt(&value) {
                Some(b) => cfg.tmux_title = b,
                None => warn(format!("tmux_title must be 0 or 1, not \"{}\"", value)),
            },
            "tmux_mark" => cfg.tmux_mark = value.clone(),
            "tmux_done" => match parse_bool_opt(&value) {
                Some(b) => cfg.tmux_done = b,
                None => warn(format!("tmux_done must be 0 or 1, not \"{}\"", value)),
            },
            k if crate::extras::Extras::KEYS.contains(&k) => {
                if let Err(e) = cfg.extras.set(k, &value) {
                    warn(e);
                }
            }
            k if crate::tmux::Options::KEYS.contains(&k) => {
                if let Err(e) = cfg.tmux.set(k, &value) {
                    warn(e);
                }
            }
            "ssh_border" => match parse_bool_opt(&value) {
                Some(b) => cfg.ssh_border = b,
                None => warn(format!("ssh_border must be 0 or 1, not \"{}\"", value)),
            },
            "compact_below" => match value.trim().parse::<u16>() {
                Ok(n) => cfg.compact_below = n,
                Err(_) => warn(format!("compact_below must be a number of columns (0: never), not \"{}\"", value)),
            },
            "compact_mode" => match Mode::parse(&value) {
                Some(m) => cfg.compact_mode = m,
                None => warn(format!("compact_mode must be full, simple, minimal or empty, not \"{}\"", value)),
            },
            "history_scope" => match value.trim().to_ascii_lowercase().as_str() {
                "auto" | "project" | "local" => cfg.history_local = true,
                "all" | "everywhere" => cfg.history_local = false,
                _ => warn(format!("history_scope must be auto or all, not \"{}\"", value)),
            },
            "history_expand" => match parse_bool_opt(&value) {
                Some(b) => cfg.history_expand = b,
                None => warn(format!("history_expand must be 0 or 1, not \"{}\"", value)),
            },
            "completion_anywhere" => match parse_bool_opt(&value) {
                Some(b) => cfg.completion_anywhere = b,
                None => warn(format!("completion_anywhere must be 0 or 1, not \"{}\"", value)),
            },
            "completion_from" => match crate::external::Source::parse(&value) {
                Some(source) => cfg.completion_from = source,
                None => warn(format!("completion_from must be auto, fish, bash or none, not \"{}\"", value)),
            },
            "completion_accept" => {
                cfg.completion_accept = match value.to_lowercase().as_str() {
                    "default" => None,
                    "none" | "0" | "" => Some(String::new()),
                    _ => Some(value.clone()),
                }
            }
            "mode" => {
                if !value.is_empty() {
                    start = Some((n, value.to_lowercase()));
                }
            }
            "cycle" => cycle = Some((n, value.to_lowercase())),
            "shift_tab_mode" => match parse_bool_opt(&value) {
                Some(b) => cfg.shift_tab_mode = b,
                None => warn(format!("shift_tab_mode must be 0 or 1, not \"{}\"", value)),
            },
            "logo_fx" => {
                if !value.is_empty() {
                    if crate::fx::Fx::parse(&value).is_none() {
                        let names = crate::fx::names().join(", ");
                        warn(format!("unknown logo_fx \"{}\" (try: {}); there will be no effect", value, names));
                    }
                    cfg.logo_fx = Some(value.clone());
                }
            }
            "logo_fx_ms" => match value.trim().parse::<u64>() {
                Ok(ms) => {
                    if !(50..=5000).contains(&ms) {
                        warn(format!("logo_fx_ms {} is out of range, it is kept between 50 and 5000", ms));
                    }
                    cfg.logo_fx_ms = Some(ms);
                }
                Err(_) => warn(format!("logo_fx_ms must be a number of milliseconds, not \"{}\"", value)),
            },
            "bottom_margin" => match value.trim().parse::<u16>() {
                Ok(n) => {
                    if n > MAX_BOTTOM_MARGIN {
                        warn(format!("bottom_margin {} is too many, it is kept at {}", n, MAX_BOTTOM_MARGIN));
                    }
                    cfg.bottom_margin = n.min(MAX_BOTTOM_MARGIN);
                }
                Err(_) => warn(format!("bottom_margin must be a number of rows (0 to {}), not \"{}\"", MAX_BOTTOM_MARGIN, value)),
            },
            "command_history" => {
                if !value.is_empty() {
                    cfg.command_history = Some(value.clone());
                }
            }
            "command_result" => {
                if !value.is_empty() {
                    cfg.command_result = Some(value.clone());
                }
            }
            "theme" => {
                if !value.is_empty() {
                    cfg.theme = Some(value.clone());
                }
            }
            // an empty value means "no prompt here" (bar_command: an empty prompt)
            "bar_top_left" => cfg.bar_top_left = Some(value.clone()),
            "bar_top_center" => cfg.bar_top_center = Some(value.clone()),
            "bar_top_right" => cfg.bar_top_right = Some(value.clone()),
            "bar_command" => cfg.bar_command = Some(value.clone()),
            "bar_command_right" => cfg.bar_command_right = Some(value.clone()),
            "bar_bottom_left" => cfg.bar_bottom_left = Some(value.clone()),
            "bar_bottom_center" => cfg.bar_bottom_center = Some(value.clone()),
            "bar_bottom_right" => cfg.bar_bottom_right = Some(value.clone()),
            "bar_above_left" => cfg.bar_above_left = Some(value.clone()),
            "bar_above_center" => cfg.bar_above_center = Some(value.clone()),
            "bar_above_right" => cfg.bar_above_right = Some(value.clone()),
            "bar_under_left" => cfg.bar_under_left = Some(value.clone()),
            "bar_under_center" => cfg.bar_under_center = Some(value.clone()),
            "bar_under_right" => cfg.bar_under_right = Some(value.clone()),
            "shell" => warn("\"shell\" belongs in [system], not in [style]".to_string()),
            _ => warn(format!("unknown key \"{}\" in [style]", key)),
        }

        if PROMPT_KEYS.contains(&key.as_str()) || crate::extras::FRAME_TITLES.contains(&key.as_str()) {
            prompt_values.push((n, key.clone(), value.clone()));
        }
    }
    // the tokens of a prompt format must exist, and `\x{name}` needs its segment; this is done
    // last because a segment may be defined below the prompt that uses it
    let segment_names: Vec<String> = cfg.segments.iter().map(|(n, _)| n.clone()).collect();
    for name in &cfg.segment_copy {
        if !segment_names.contains(name) {
            warnings.push(format!("{}: copy: there is no segment called \"{}\"", FILE, name));
        }
    }
    for (n, key, value) in prompt_values {
        for problem in crate::prompt::check_format(&value, key == "command_history" || key == "command_result", &segment_names) {
            warnings.push(format!("{}: line {}: {}: {}", FILE, n, key, problem));
        }
    }
    for clash in cfg.keymap.clashes() {
        warnings.push(format!("{FILE}: [keys]: {clash}"));
    }
    cfg.bars.base = cfg.bar_fields().map(|f| f.clone());
    if let Some((n, list)) = cycle {
        for name in list.split([',', ' ']).filter(|w| !w.is_empty()) {
            if cfg.bars.exists(name) {
                cfg.bars.cycle.push(name.to_string());
            } else {
                warnings.push(format!("{FILE}: line {n}: cycle: there is no bar called \"{name}\" (full, simple, minimal, empty or a [bar.NAME])"));
            }
        }
    }
    let start = match start {
        Some((_, name)) if cfg.bars.exists(&name) => name,
        Some((n, name)) => {
            warnings.push(format!("{FILE}: line {n}: unknown mode \"{name}\" (full, simple, minimal, empty or a [bar.NAME]); using full"));
            "full".to_string()
        }
        None => "full".to_string(),
    };
    cfg.set_bar(&start);
    if cfg.extras.frame != crate::extras::Around::Off && !cfg.fixed_bar {
        warnings.push(format!("{FILE}: frame needs fixed_bar = 1 in [system]: there is none"));
    }
    warnings.sort_by_key(|w| {
        // keep them in the order of the file (messages start with "brash.conf: line N:")
        w.split("line ").nth(1).and_then(|r| r.split(':').next()).and_then(|n| n.parse::<usize>().ok()).unwrap_or(0)
    });
    (cfg, warnings)
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_shell_stays_unless_told_otherwise() {
        assert!(parse("").persistent_shell);
        assert!(!parse("[system]\npersistent_shell = 0").persistent_shell);
    }

    fn shown(c: &Config) -> [Option<String>; BAR_PROMPTS] {
        c.clone().bar_fields().map(|f| f.clone())
    }

    #[test]
    fn changing_the_bar_gives_what_the_file_would_have_given_starting_with_it() {
        for written in ["", "bar_command = \"> \"\nbar_above_right = \"x\"\nbar_under_left = \"\"\n"] {
            let mut c = parse_full(&format!("[style]\n{written}")).0;
            for name in ["simple", "minimal", "empty", "full", "simple"] {
                c.next_bar();
                assert_eq!(c.bar_name(), name);
                let direct = parse_full(&format!("[style]\nmode = {name}\n{written}")).0;
                assert_eq!((c.mode, shown(&c)), (direct.mode, shown(&direct)), "{name} {written:?}");
            }
        }
        assert!(parse_full("").0.shift_tab_mode && !parse_full("[style]\nshift_tab_mode = 0").0.shift_tab_mode);
    }

    #[test]
    fn bars_with_names_take_their_own_prompts_then_those_of_style() {
        let text = "[style]\nmode = work\nbar_command = \"> \"\nbar_above_left = \"base\"\n\
                    [bar.work]\nmode = simple\nbar_above_right = \"mine\"\n\
                    [bar.Focus]\nmode = empty\nbar_command = \"$ \"\n\
                    [bar.full]\nbar_above_left = \"in full\"\n";
        let (mut c, warnings) = parse_full(text);
        assert_eq!(warnings, Vec::<String>::new());
        let state = |c: &Config| (c.bar_name().to_string(), c.mode, c.bar_command.clone().unwrap(), c.bar_above_left.clone().unwrap());
        let is = |n: &str, m, command: &str, above: &str| (n.to_string(), m, command.to_string(), above.to_string());
        assert_eq!(state(&c), is("work", Mode::Simple, "> ", "base"));
        assert_eq!(c.bar_above_right.as_deref(), Some("mine"));
        // by default: the four modes, then the others in the order of the file
        c.next_bar();
        assert_eq!(state(&c), is("focus", Mode::Empty, "$ ", "base"));
        c.next_bar();
        assert_eq!(state(&c), is("full", Mode::Full, "> ", "in full"));
    }

    #[test]
    fn the_cycle_is_the_one_written_and_unknown_names_are_told() {
        let (mut c, warnings) = parse_full("[style]\ncycle = \"foco, nope, simple\"\n[bar.foco]\nmode = empty\n");
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("line 2") && warnings[0].contains("\"nope\""), "{warnings:?}");
        // full is not in the cycle: from it, the first
        for name in ["foco", "simple", "foco"] {
            c.next_bar();
            assert_eq!(c.bar_name(), name);
        }
        for (text, said) in [
            ("[bar.a b]\n", "not a name"),
            ("[bar.x]\nmode = tiny\n", "unknown mode"),
            ("[bar.x]\ntheme = nord\n", "unknown key"),
            ("[bar.full]\nmode = empty\n", "cannot be another"),
            ("[style]\nmode = nobar\n", "using full"),
            ("[bar.x]\nbar_command = \"\\q\"\n", "bar_command"),
        ] {
            let w = parse_full(text).1;
            assert!(w.len() == 1 && w[0].contains(said), "{text:?}: {w:?}");
        }
    }

    #[test]
    fn copy_names_the_segments_a_click_copies() {
        let (c, warnings) = parse_full("[segments]\nkube = \"echo a\"\nload = \"echo b\"\ncopy = \"kube, load nope\"\n");
        assert_eq!(c.segment_copy, ["kube", "load", "nope"]);
        assert_eq!(c.segments.len(), 2); // copy is not a segment
        assert!(warnings.iter().any(|w| w.contains("no segment called \"nope\"")));
        assert!(parse("[segments]\nkube = \"echo a\"\n").segment_copy.is_empty());
    }

    use super::*;

    #[test]
    fn defaults() {
        assert_eq!(parse(""), Config::default());
    }

    #[test]
    fn parses_style() {
        let c = parse("# top\n[style]\nbanner=\"/a/b c.txt\"  # note\nshow_banner = 0\n");
        assert_eq!(c.banner.as_deref(), Some("/a/b c.txt"));
        assert!(!c.show_banner);
    }

    #[test]
    fn theme_key() {
        assert_eq!(parse("[style]\ntheme = \"monokai\"  # x").theme.as_deref(), Some("monokai"));
        assert_eq!(parse("[style]\ntheme=\"\"").theme, None);
        assert_eq!(parse("").theme, None);
    }

    #[test]
    fn prompts() {
        let c = parse("[style]\nbar_top_left = \"\\u@\\h\"  # who\nbar_command = \"$> \"\nbar_bottom_right=\"\\t\"\nbar_top_center=\"\"\n");
        assert_eq!(c.bar_top_left.as_deref(), Some("\\u@\\h"));
        assert_eq!(c.bar_command.as_deref(), Some("$> "));
        assert_eq!(c.bar_bottom_right.as_deref(), Some("\\t"));
        assert_eq!(c.bar_top_center.as_deref(), Some(""));
        assert_eq!(c.bar_bottom_left, None);
    }

    #[test]
    fn the_bottom_margin_is_zero_unless_asked_and_has_a_limit() {
        assert_eq!(parse("").bottom_margin, 0);
        assert_eq!(parse("[style]\nbottom_margin = 3\n").bottom_margin, 3);
        let w = problems("[style]\nbottom_margin = 99\nbottom_margin = many\n");
        assert!(w[0].contains("bottom_margin 99 is too many"), "{w:?}");
        assert!(w[1].contains("bottom_margin must be a number"), "{w:?}");
        assert_eq!(parse("[style]\nbottom_margin = 99\n").bottom_margin, MAX_BOTTOM_MARGIN);
        // in [system] it is told where it goes
        assert!(problems("[system]\nbottom_margin = 1\n")[0].contains("belongs in [style]"));
    }

    fn problems(text: &str) -> Vec<String> {
        parse_full(text).1
    }

    #[test]
    fn a_valid_configuration_has_no_problems() {
        let ok = "# my config\n[system]\nshell = \"/bin/sh\"\n[style]\nbanner = \"/tmp/x\"\nshow_banner = 1\nlogo_fx = \"scroll\"\n\
                  logo_fx_ms = 700\ntheme = nord\ncommand_history = \"\\m \\w\\G \\M \\c\"\nbar_command = \"\\$ \"\n\
                  bar_top_left = \"\\u@\\h\"\nbar_top_right = \"\\t\"\nbar_under_left = \"\\w \\D{%Y}\"\nbar_above_right = \"\\g\"\n";
        assert_eq!(problems(ok), Vec::<String>::new());
        assert_eq!(problems(""), Vec::<String>::new());
        assert_eq!(problems("# nothing but comments\n\n"), Vec::<String>::new());
    }

    #[test]
    fn every_problem_is_reported_with_its_line() {
        let w = problems("[style]\nbogus = 1\ntheme = nord\n[nope]\nx = 1\n[system]\nfoo = 2\n");
        assert_eq!(w.len(), 3, "{w:?}");
        assert!(w[0].starts_with("brash.conf: line 2:") && w[0].contains("unknown key \"bogus\" in [style]"));
        assert!(w[1].starts_with("brash.conf: line 4:") && w[1].contains("unknown section [nope]"));
        assert!(w[2].starts_with("brash.conf: line 7:") && w[2].contains("unknown key \"foo\" in [system]"));
        // the keys of an unknown section are not reported one by one
        assert!(!w.iter().any(|m| m.contains("\"x\"")));
    }

    #[test]
    fn lines_that_make_no_sense() {
        let w = problems("theme = nord\n[style]\nthis is not a setting\n[style\ntheme = x\n");
        assert!(w.iter().any(|m| m.contains("line 1") && m.contains("outside any section")), "{w:?}");
        assert!(w.iter().any(|m| m.contains("line 3") && m.contains("not a `key = value` line")), "{w:?}");
        assert!(w.iter().any(|m| m.contains("line 4") && m.contains("is not closed")), "{w:?}");
        // after a broken header its keys are not guessed at
        assert_eq!(w.len(), 3, "{w:?}");
    }

    #[test]
    fn values_that_are_wrong() {
        let w = problems("[style]\nshow_banner = maybe\nlogo_fx_ms = fast\nlogo_fx_ms = 9\nlogo_fx_ms = 99999\nlogo_fx = explode\n");
        assert!(w[0].contains("line 2") && w[0].contains("show_banner must be 0 or 1"), "{w:?}");
        assert!(w[1].contains("line 3") && w[1].contains("must be a number of milliseconds"), "{w:?}");
        assert!(w[2].contains("line 4") && w[2].contains("out of range"), "{w:?}");
        assert!(w[3].contains("line 5") && w[3].contains("out of range"), "{w:?}");
        assert!(w[4].contains("line 6") && w[4].contains("unknown logo_fx \"explode\"") && w[4].contains("scroll_right"), "{w:?}");
        assert_eq!(w.len(), 5);
        // the valid spellings are all accepted
        for v in ["0", "1", "true", "False", "yes", "NO", "on", "off"] {
            assert!(problems(&format!("[style]\nshow_banner = {v}\n")).is_empty(), "{v}");
        }
    }

    #[test]
    fn keys_in_the_wrong_section_say_where_they_go() {
        let w = problems("[style]\nshell = zsh\n[system]\ntheme = nord\nshow_banner = 0\n");
        assert!(w[0].contains("\"shell\" belongs in [system]"), "{w:?}");
        assert!(w[1].contains("\"theme\" belongs in [style]"), "{w:?}");
        assert!(w[2].contains("\"show_banner\" belongs in [style]"), "{w:?}");
        // and none of them took effect
        let c = parse("[style]\nshell = zsh\n[system]\ntheme = nord\n");
        assert_eq!((c.shell, c.theme), (None, None));
    }

    #[test]
    fn prompt_formats_are_checked_for_tokens_that_do_not_exist() {
        let w = problems("[style]\nbar_top_left = \"\\u \\q\"\nbar_command = \"\\c> \"\ncommand_history = \"\\c \\e[31m\"\nbar_under_right = \"$(date)\"\n");
        assert!(w.iter().any(|m| m.contains("line 2") && m.contains("bar_top_left") && m.contains("unknown token \\q")), "{w:?}");
        assert!(w.iter().any(|m| m.contains("line 3") && m.contains("bar_command") && m.contains("only means something in command_history")), "{w:?}");
        // \c is fine in command_history, but \e is not
        assert!(!w.iter().any(|m| m.contains("line 4") && m.contains("command_history") && m.contains("only means")), "{w:?}");
        assert!(w.iter().any(|m| m.contains("line 4") && m.contains("\\e is ignored")), "{w:?}");
        assert!(w.iter().any(|m| m.contains("line 5") && m.contains("command substitution")), "{w:?}");
        assert_eq!(w.len(), 4, "{w:?}");
    }

    #[test]
    fn system_section_sets_the_shell() {
        let c = parse("[system]\nshell = \"/bin/zsh\"  # my shell\n[style]\nshell = \"/bin/fish\"\n");
        assert_eq!(c.shell.as_deref(), Some("/bin/zsh")); // only in [system]
        assert_eq!(parse("[system]\nshell = zsh\n").shell.as_deref(), Some("zsh"));
        assert_eq!(parse("[system]\nshell = \"\"\n").shell, None);
        assert_eq!(parse("[style]\nshell = \"zsh\"\n").shell, None);
        assert_eq!(parse("shell = zsh").shell, None);
        // the two sections coexist
        let both = parse("[system]\nshell = \"~/bin/mysh\"\n[style]\ntheme = \"nord\"\n");
        assert_eq!(both.theme.as_deref(), Some("nord"));
        let shell = both.shell.unwrap();
        assert!(shell.ends_with("/bin/mysh") && !shell.starts_with('~'), "{shell}"); // ~ is expanded
    }

    #[test]
    fn command_history_key() {
        let c = parse("[style]\ncommand_history = \"\\t \\c\"  # when it ran\n");
        assert_eq!(c.command_history.as_deref(), Some("\\t \\c"));
        assert_eq!(parse("[style]\ncommand_history = \"\"").command_history, None);
        assert_eq!(parse("").command_history, None);
    }

    #[test]
    fn command_result_key() {
        let c = parse("[style]\ncommand_result = \"  \\K in \\R\"  # how it went\n");
        assert_eq!(c.command_result.as_deref(), Some("  \\K in \\R"));
        assert_eq!(parse("[style]\ncommand_result = \"\"").command_result, None);
        assert_eq!(parse("").command_result, None);
        // its tokens are checked like the other prompts', and \c is allowed (the command that ended)
        let w = problems("[style]\ncommand_result = \"\\K \\c \\q\"\nbar_command = \"\\c\"\n");
        assert!(w.iter().any(|m| m.contains("line 2") && m.contains("command_result") && m.contains("unknown token \\q")), "{w:?}");
        assert!(!w.iter().any(|m| m.contains("line 2") && m.contains("only means")), "{w:?}");
        assert!(w.iter().any(|m| m.contains("line 3") && m.contains("bar_command") && m.contains("only means")), "{w:?}");
        assert!(problems("[style]\ncommand_result = \"  \\K  \\R\"\n").is_empty());
    }

    #[test]
    fn logo_effect_keys() {
        let c = parse("[style]\nlogo_fx = \"scroll\"  # in from the left\nlogo_fx_ms = 450\n");
        assert_eq!(c.logo_fx.as_deref(), Some("scroll"));
        assert_eq!(c.logo_fx_ms, Some(450));
        let d = parse("[style]\nlogo_fx_ms = fast\nlogo_fx = \"\"\n");
        assert_eq!((d.logo_fx, d.logo_fx_ms), (None, None));
    }

    #[test]
    fn above_and_under_prompts() {
        let c = parse("[style]\nbar_above_left = \"\\w\"\nbar_above_center=\"x\"\nbar_above_right = \"\\t\" # t\nbar_under_left=\"a\"\nbar_under_center = \"b\"\nbar_under_right = \"c\"\n");
        assert_eq!(c.bar_above_left.as_deref(), Some("\\w"));
        assert_eq!(c.bar_above_center.as_deref(), Some("x"));
        assert_eq!(c.bar_above_right.as_deref(), Some("\\t"));
        assert_eq!(c.bar_under_left.as_deref(), Some("a"));
        assert_eq!(c.bar_under_center.as_deref(), Some("b"));
        assert_eq!(c.bar_under_right.as_deref(), Some("c"));
        // nothing set: the default rows; an empty value turns one off
        let d = parse("");
        assert_eq!(d.bar_above_left.as_deref(), Some(DEFAULT_ABOVE_LEFT));
        assert_eq!(d.bar_under_right.as_deref(), Some(DEFAULT_UNDER_RIGHT));
        assert_eq!(parse("[style]\nbar_above_left = \"\"").bar_above_left.as_deref(), Some(""));
        assert_eq!(d.bar_above_center, None);
        let simple = parse("[style]\nmode = simple\nbar_above_left = \"x\"");
        assert_eq!(simple.bar_above_left.as_deref(), Some("x"));
        let right = Some(ABOVE_RIGHT_ALONE);
        assert_eq!(parse("[style]\nmode = minimal").bar_above_right.as_deref(), right);
        assert_eq!(parse("[style]\nmode = empty").bar_command_right.as_deref(), right);
        assert_eq!(parse("[style]\nmode = empty\nbar_command_right = \"\"").bar_command_right.as_deref(), Some(""));
        assert_eq!(parse("[style]\nmode = full").bar_command_right, None);
        assert_eq!(parse("[style]\nmode = empty").bar_command.as_deref(), Some("\\u@\\h\\_\\w\\$ "));
        assert_eq!(parse("[style]\nmode = empty\nbar_command = \"> \"").bar_command.as_deref(), Some("> "));
        assert_eq!(parse("[style]\nmode = full").bar_command, None);
        assert_eq!(simple.bar_above_right.as_deref(), Some(ABOVE_RIGHT_ALONE));
    }

    #[test]
    fn hash_in_quotes_and_other_sections() {
        let c = parse("[other]\nbanner=/x\n[style]\nbanner = '/tmp/a#b'\nshow_banner=1 # on\n");
        assert_eq!(c.banner.as_deref(), Some("/tmp/a#b"));
        assert!(c.show_banner);
    }

    /// The file shipped with brash: all commented, and every example in it valid.
    #[test]
    fn the_shipped_conf_is_valid_when_uncommented() {
        let shipped = include_str!("../brash.conf");
        let (cfg, w) = parse_full(shipped);
        assert!(w.is_empty() && cfg.colors.is_empty() && cfg.theme.is_none(), "{w:?}");
        // the colors: every example line, uncommented, is a known key in its own section
        let colors = shipped.split("[colors]").nth(1).expect("colors section");
        let uncommented: String = format!("[colors]{}", colors)
            .lines()
            .map(|l| l.strip_prefix("# ").filter(|r| r.contains(" = \"")).unwrap_or(l).to_string() + "\n")
            .collect();
        let (cfg, w) = parse_full(&uncommented);
        assert!(w.is_empty(), "{w:?}");
        assert!(cfg.colors.len() > 60, "{}", cfg.colors.len());
    }

    #[test]
    fn colors_in_the_conf_are_checked() {
        let w = problems("[colors]\naccent = \"#fff\"\nnope = \"#fff\"\nclean = \"#fff\"\n[prompt]\nuser = \"zzz\"\n");
        assert_eq!(w.len(), 2, "{w:?}"); // `nope` unknown; `clean` belongs in [git]
        let c = parse("[colors]\naccent = \"#fff\"\n[prompt]\nuser = red\n");
        assert_eq!(c.colors.len(), 2);
    }
}

#[cfg(test)]
mod mode_tests {
    use super::*;

    #[test]
    fn what_takes_a_proposed_completion() {
        let takes = |text: &str, c: char| parse(text).takes_proposal(c);
        for c in ['.', ' ', '/', '-', '_', ':', '='] {
            assert!(takes("", c), "{c:?}");
        }
        assert!(!takes("", 'a') && !takes("", '7') && !takes("", 'ñ'));
        assert!(takes("[style]\ncompletion_accept = \" .\"", ' ') && takes("[style]\ncompletion_accept = \" .\"", '.'));
        assert!(!takes("[style]\ncompletion_accept = \" .\"", '-'));
        assert!(takes("[style]\ncompletion_accept = \"#;\"", '#'));
        assert!(!takes("[style]\ncompletion_accept = none", '.'));
        assert!(takes("[style]\ncompletion_accept = default", '.'));
    }

    #[test]
    fn the_keys_of_tmux_the_narrow_bar_and_ssh() {
        let c = parse("");
        assert!(c.tmux_done && c.compact_below == 0 && c.compact_mode == Mode::Simple && !c.ssh_border);
        let c = parse("[style]\ntmux_done = 0\ncompact_below = 80\ncompact_mode = minimal\nssh_border = 1");
        assert!(!c.tmux_done && c.compact_below == 80 && c.compact_mode == Mode::Minimal && c.ssh_border);
        assert_eq!(parse("[style]\ncompact_below = wide").compact_below, 0);
        assert_eq!(parse("[style]\ncompact_mode = tiny").compact_mode, Mode::Simple);
    }

    #[test]
    fn preview_is_a_switch() {
        assert!(parse("").preview);
        assert!(parse("").history_panel && !parse("[style]\nhistory_panel = 0").history_panel);
        assert!(parse("").tmux_title && !parse("[style]\ntmux_title = 0").tmux_title);
        assert_eq!(parse("").tmux_mark, "◆");
        assert_eq!(parse("[style]\ntmux_mark = \"#\"").tmux_mark, "#");
        assert_eq!(parse("[style]\ntmux_mark = \"\"").tmux_mark, "");
        assert!(parse("[style]\ncommand_preview = 1").preview);
        assert!(!parse("[style]\ncommand_preview = 0").preview);
        let (c, w) = parse_full("[style]\ncommand_preview = maybe");
        assert!(c.preview && w.len() == 1);
    }

    #[test]
    fn the_startup_command_is_read() {
        assert_eq!(parse("[system]\ncmd = \"fastfetch --logo none\"").startup_cmd.as_deref(), Some("fastfetch --logo none"));
        assert_eq!(parse("[system]\ncmd = \"\"").startup_cmd, None);
        assert_eq!(parse("").startup_cmd, None);
        // the bar that stays
        assert!(parse("[system]\nfixed_bar = 1").fixed_bar);
        assert!(!parse("[system]\nfixed_bar = 0").fixed_bar);
        assert!(parse("").fixed_bar, "on unless it is turned off");
        let (c, w) = parse_full("[system]\nfixed_bar = maybe");
        assert_eq!((c.fixed_bar, w.len()), (true, 1)); // the default stays, and it is said
        // the hint, the selection and how much is kept
        assert!(parse("").auto_upgrade && !parse("[system]\nauto_upgrade = 0").auto_upgrade);
        assert!(parse("").update_notice && !parse("[system]\nupdate_notice = 0").update_notice);
        assert!(parse("").select_hint && !parse("[system]\nselect_hint = 0").select_hint);
        assert_eq!(parse("").selection, SelectionMode::Auto);
        assert_eq!(parse("[system]\nselection = auto").selection, SelectionMode::Auto);
        assert_eq!(parse("[system]\nselection = 1").selection, SelectionMode::On);
        assert_eq!(parse("[system]\nselection = off").selection, SelectionMode::Off);
        let (c, w) = parse_full("[system]\nselection = sometimes");
        assert_eq!((c.selection, w.len()), (SelectionMode::Auto, 1));
        assert_eq!(parse("").scrollback_lines, 20_000);
        assert_eq!(parse("[system]\nscrollback_lines = 50000").scrollback_lines, 50_000);
        assert_eq!(parse("[system]\nscrollback_lines = 20000").scrollback_lines, 20_000);
        let (c, w) = parse_full("[system]\nscrollback_lines = 100");
        assert_eq!((c.scrollback_lines, w.len()), (20_000, 1), "fewer than the default is refused");
        let (c, w) = parse_full("[system]\nscrollback_lines = 99999999");
        assert_eq!((c.scrollback_lines, w.len()), (1_000_000, 1));
        let (c, w) = parse_full("[system]\nscrollback_lines = lots");
        assert_eq!((c.scrollback_lines, w.len()), (20_000, 1));
        // the history
        let c = parse("[system]\nhistory_file = \"~/.local/share/brash/history\"\nhistory_size = 500");
        assert_eq!(c.history_size, Some(500));
        assert!(c.history_file.as_deref().is_some_and(|f| f.ends_with("/.local/share/brash/history") && !f.starts_with('~')));
        assert_eq!(parse("[system]\nhistory_file = \"\"").history_file.as_deref(), Some(""));
        assert_eq!(parse("").history_file, None);
        let (c, w) = parse_full("[system]\nhistory_size = lots");
        assert_eq!((c.history_size, w.len()), (None, 1));
        let (c, w) = parse_full("[style]\ncmd = \"ls\"\n");
        assert_eq!((c.startup_cmd, w.len()), (None, 1)); // it belongs in [system]
    }

    #[test]
    fn the_mode_is_read_and_checked() {
        assert_eq!(parse("").mode, Mode::Full);
        assert_eq!(parse("[style]\nmode = \"Simple\"").mode, Mode::Simple);
        assert_eq!(parse("[style]\nmode = minimal").mode, Mode::Minimal);
        let (c, w) = parse_full("[style]\nmode = tiny\n");
        assert_eq!((c.mode, w.len()), (Mode::Full, 1));
        assert_eq!(Mode::Empty.lines(), (false, false));
        assert_eq!(parse("[style]\nmode = empty").mode, Mode::Empty);
        assert_eq!(parse("[style]\nbar_command_right = \"\\t\"").bar_command_right.as_deref(), Some("\\t"));
        assert_eq!(Mode::Simple.lines(), (true, false));
        assert_eq!(Mode::Minimal.lines(), (false, false));
    }
}

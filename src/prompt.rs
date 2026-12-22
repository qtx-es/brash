pub fn shorten_path(cwd: &str) -> String {
    let home = dirs::home_dir()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();

    if cwd == home {
        "~".to_string()
    } else if cwd.starts_with(&format!("{}/", home)) {
        format!("~/{}", &cwd[home.len() + 1..])
    } else {
        cwd.to_string()
    }
}

/// The path split into its lead (`~/`, `/` or nothing) and its components.
fn split_path(shortened: &str) -> (&str, Vec<&str>) {
    let (lead, rest) = if let Some(r) = shortened.strip_prefix("~/") {
        ("~/", r)
    } else if let Some(r) = shortened.strip_prefix('/') {
        ("/", r)
    } else {
        ("", shortened)
    };
    (lead, rest.split('/').filter(|c| !c.is_empty()).collect())
}

/// The directory with every component but the last cut to its first letter, fish style:
/// `~/repos/brash` -> `~/r/brash`, `/usr/local/bin` -> `/u/l/bin`.
pub fn fish_path(cwd: &str) -> String {
    let s = shorten_path(cwd);
    let (lead, parts) = split_path(&s);
    if parts.is_empty() {
        return s;
    }
    let last = parts.len() - 1;
    let short: Vec<String> = parts
        .iter()
        .enumerate()
        .map(|(i, c)| {
            if i == last {
                c.to_string()
            } else {
                // a hidden directory keeps its dot: `.config` -> `.c`
                let n = if c.starts_with('.') { 2 } else { 1 };
                c.chars().take(n).collect()
            }
        })
        .collect();
    format!("{}{}", lead, short.join("/"))
}

/// The last `n` components of the directory, with `…/` in front when some are cut:
/// `~/a/b/c/d` with 2 -> `…/c/d`.
pub fn last_components(cwd: &str, n: usize) -> String {
    let s = shorten_path(cwd);
    let (_, parts) = split_path(&s);
    let n = n.max(1);
    if parts.len() <= n {
        return s;
    }
    format!("…/{}", parts[parts.len() - n..].join("/"))
}

pub use crate::git::{get_git_branch, GitInfo, GitState};

pub fn format_duration(ms: u128) -> String {
    if ms < 1_000 {
        format!("{}ms", ms)
    } else if ms < 60_000 {
        format!("{:.1}s", ms as f64 / 1_000.0)
    } else {
        let m = ms / 60_000;
        let s = (ms % 60_000) / 1_000;
        format!("{}m{}s", m, s)
    }
}

/// What a piece of prompt text is; the theme gives each role its color. Colors are not
/// configurable in prompts: every token is painted by the theme.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Role {
    /// literal text and characters: terminal's default color
    Plain,
    /// `\u`
    User,
    /// `\h`
    Host,
    /// `\H`
    HostFull,
    /// `\w`
    Cwd,
    /// `\W`
    Dir,
    /// `\g`: the git branch, colored by the state of the repository
    Git(GitState),
    /// `\$` for a normal user
    Symbol,
    /// `\$` when you are root
    RootSymbol,
    /// `\s`
    Shell,
    /// a window of `\F{windows}`: its id in tmux, and how it is
    Window(u32, crate::tmux::Look),
    /// `\v`
    Version,
    /// `\V`
    VersionFull,
    /// `\j`
    Jobs,
    /// `\l`
    Tty,
    /// `\#`
    Number,
    /// `\!`
    History,
    /// `\t`
    Time,
    /// `\T`
    Time12,
    /// `\@`
    TimeAmPm,
    /// `\A`
    TimeShort,
    /// `\d`
    Date,
    /// `\D{fmt}`
    DateFormat,
    /// the value of `$NAME` / `${NAME}`
    Variable,
    /// the output of a segment that holds a dangerous word (`prod`): in red
    Danger,
    /// `\i`
    Ip,
    /// `\I`
    IpPublic,
    /// `\c`: the command, in the line printed when it runs
    Command,
    /// `\m`: the ◆ mark
    Mark,
    /// `\M`: the ❯ arrow
    Arrow,
    /// `\?` (ok = true) and `\E` (ok = false): the exit code of the last command
    Exit(bool),
    /// `\R`: how long the last command took
    Duration,
    /// `\p`: the directory abbreviated, `~/r/brash`
    PathShort,
    /// `\b`: commits ahead and behind the upstream branch
    GitSync,
    /// `\S` `\C` `\U`: staged, changed and untracked files; `\Z`: stashes
    StagedCount,
    ChangedCount,
    UntrackedCount,
    Stash,
    /// `\O`: rebase, merge... in progress
    Operation,
    /// `\N`: repository name; `\f`: where you are inside it
    Repo,
    RepoPath,
    /// `\L`: nearest tag
    Tag,
    /// `\o`: the remote
    Remote,
    /// `\y`: Python environment
    PyEnv,
    /// `\z`: inside an SSH session
    Ssh,
    /// `\B`: battery (true = low)
    Battery(bool),
    /// `\k`: how long the machine has been on
    Uptime,
    /// `\x{name}`: a custom segment
    /// a `\x{name}` segment; true if a click on it copies its output (`copy` in `[segments]`)
    Segment(bool),
    /// `\F`: memory in use out of the total; `\Q`: how many processors; `\P`: how busy they are
    Memory,
    Cpus,
    CpuUsage,
    /// `\q`: the load average; `\J`: the temperature
    Load,
    Temp,
    Net,
    Graph,
    /// what you type in the bar (not a token)
    Input,
    /// the faint rest of the command that Tab would complete (`preview = 1`)
    Preview,
    /// a command that starts with `sudo`: its text, and its background (not tokens)
    Sudo,
    SudoBg,
    /// `\K`: ✓, or ✗ exit N (true = it worked)
    Result(bool),
    /// `\R` inside `command_result`: how long the command that just ended took
    ResultTime,
}

impl Role {
    /// Name of the theme color the role uses (shown by `--list-prompt-tokens`).
    pub fn theme_color(self) -> &'static str {
        match self {
            Role::Plain => "text",
            Role::User => "user",
            Role::Host => "host",
            Role::HostFull => "host_full",
            Role::Cwd => "cwd",
            Role::Dir => "dir",
            Role::Git(_) => "git_clean/git_modified/git_staged/git_staged_modified",
            Role::Symbol => "symbol",
            Role::RootSymbol => "root",
            Role::Shell => "shell",
            Role::Window(_, crate::tmux::Look::Here) => "shell",
            Role::Window(_, crate::tmux::Look::Running) => "jobs",
            Role::Window(_, crate::tmux::Look::Done) => "exit_ok",
            Role::Window(_, crate::tmux::Look::Failed) => "exit_fail",
            Role::Window(_, crate::tmux::Look::Quiet) => "path_short",
            Role::Version => "version",
            Role::VersionFull => "version_full",
            Role::Jobs => "jobs",
            Role::Tty => "tty",
            Role::Number => "number",
            Role::History => "history",
            Role::Time => "time",
            Role::Time12 => "time_12",
            Role::TimeAmPm => "time_ampm",
            Role::TimeShort => "time_short",
            Role::Date => "date",
            Role::DateFormat => "date_format",
            Role::Variable => "variable",
            Role::Danger => "exit_fail",
            Role::Command => "command",
            Role::Mark => "mark",
            Role::Arrow => "arrow",
            Role::Exit(true) => "exit_ok",
            Role::Exit(false) => "exit_fail",
            Role::Duration => "duration",
            Role::PathShort => "path_short",
            Role::GitSync => "ahead_behind",
            Role::StagedCount => "staged_count",
            Role::ChangedCount => "changed_count",
            Role::UntrackedCount => "untracked_count",
            Role::Stash => "stash",
            Role::Operation => "operation",
            Role::Repo => "repo",
            Role::RepoPath => "repo_path",
            Role::Tag => "tag",
            Role::Remote => "remote",
            Role::PyEnv => "pyenv",
            Role::Ssh => "ssh",
            Role::Battery(false) => "battery",
            Role::Battery(true) => "battery_low",
            Role::Uptime => "uptime",
            Role::Segment(_) => "segment",
            Role::Memory => "memory",
            Role::Cpus => "cpus",
            Role::CpuUsage => "cpu",
            Role::Load => "load",
            Role::Temp => "temp",
            Role::Net => "net",
            Role::Graph => "graph",
            Role::Input => "input",
            Role::Preview => "preview",
            Role::Sudo => "sudo",
            Role::SudoBg => "sudo_bg",
            Role::Result(true) => "result_ok",
            Role::Result(false) => "result_fail",
            Role::ResultTime => "result_time",
            Role::Ip => "ip",
            Role::IpPublic => "ip_public",
        }
    }
}

/// A run of prompt text with one role.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Seg {
    pub text: String,
    pub role: Role,
}

pub type Prompt = Vec<Seg>;

/// The prompt as plain text (for tests and width checks).
pub fn plain(p: &[Seg]) -> String {
    p.iter().map(|s| s.text.as_str()).collect()
}

/// Split into lines at every newline.
pub fn split_lines(p: &[Seg]) -> Vec<Prompt> {
    let mut lines: Vec<Prompt> = vec![Vec::new()];
    for seg in p {
        for (k, part) in seg.text.split('\n').enumerate() {
            if k > 0 {
                lines.push(Vec::new());
            }
            if !part.is_empty() {
                lines.last_mut().unwrap().push(Seg { text: part.to_string(), role: seg.role });
            }
        }
    }
    lines
}

/// Split into (the line above, the last line). Only the last two lines of a longer
/// prompt are kept: the bar has room for one line over the typed command.
pub fn split_last_line(p: &[Seg]) -> (Option<Prompt>, Prompt) {
    let mut lines = split_lines(p);
    let last = lines.pop().unwrap_or_default();
    (lines.pop(), last)
}

/// Every token usable in prompts: (section, token, role, description). Shown by
/// `brash --list-prompt-tokens`; a test checks that each one is really recognized.
pub const PROMPT_TOKENS: &[(&str, &str, Role, &str)] = &[
    ("Information", "\\u", Role::User, "user name"),
    ("Information", "\\h", Role::Host, "host name, up to the first dot"),
    ("Information", "\\H", Role::HostFull, "full host name"),
    ("Information", "\\w", Role::Cwd, "current directory ($HOME shown as ~); \\w{2} keeps the last 2 components: …/dir/sub  [{N}: brash]"),
    ("Information", "\\W", Role::Dir, "last component of the current directory"),
    ("Information", "\\g", Role::Git(GitState::Clean), "current git branch, empty outside a repository; colored by its state (clean, changed, staged...)  [brash]"),
    ("Information", "\\i", Role::Ip, "private IP address: the local address used to reach the internet, empty with no network  [brash]"),
    ("Information", "\\I", Role::IpPublic, "public IP address, asked in the background to api.ipify.org (or icanhazip.com, ifconfig.me) only when used, cached 10 minutes; empty until it arrives or if offline  [brash]"),
    ("Information", "\\$", Role::Symbol, "$ for a normal user, # for root (its own color, root)"),
    ("Information", "\\s", Role::Shell, "shell name (brash)"),
    ("Information", "\\v", Role::Version, "brash version"),
    ("Information", "\\V", Role::VersionFull, "brash version"),
    ("Information", "\\j", Role::Jobs, "number of jobs (always 0)"),
    ("Information", "\\l", Role::Tty, "terminal device name"),
    ("Information", "\\!", Role::History, "history number of this command"),
    ("Information", "\\#", Role::Number, "command number"),
    ("Date and time", "\\t", Role::Time, "time, 24-hour HH:MM:SS"),
    ("Date and time", "\\T", Role::Time12, "time, 12-hour HH:MM:SS"),
    ("Date and time", "\\@", Role::TimeAmPm, "time, 12-hour am/pm"),
    ("Date and time", "\\A", Role::TimeShort, "time, 24-hour HH:MM"),
    ("Date and time", "\\d", Role::Date, "date, \"Tue May 26\""),
    ("Date and time", "\\D{fmt}", Role::DateFormat, "date with a strftime format, e.g. \\D{%Y-%m-%d}"),
    ("Last command", "\\?", Role::Exit(true), "exit code of the last command (0 when it worked); nothing before the first one  [brash]"),
    ("Last command", "\\E", Role::Exit(false), "\"✗ 127\": the exit code, only when the last command failed  [brash]"),
    ("Last command", "\\K", Role::Result(true), "the result as a mark: ✓ when it worked, \"✗ exit 127\" when it failed; the default of command_result  [brash]"),
    ("Last command", "\\R", Role::Duration, "how long the last command took: 50ms, 1.2s, 2m3s (in command_result: the command that just ended)  [brash]"),
    ("Directory", "\\p", Role::PathShort, "the directory with all but the last component cut to a letter: ~/r/brash  [brash]"),
    ("Git", "\\b", Role::GitSync, "commits ahead and behind the upstream branch: ↑2↓1 (nothing if even or no upstream)  [brash]"),
    ("Git", "\\S", Role::StagedCount, "how many files are staged: +3 (nothing if none)  [brash]"),
    ("Git", "\\C", Role::ChangedCount, "how many files are changed and not staged: ~2  [brash]"),
    ("Git", "\\U", Role::UntrackedCount, "how many files are untracked: ?1  [brash]"),
    ("Git", "\\Z", Role::Stash, "how many stashes: ≡1  [brash]"),
    ("Git", "\\O", Role::Operation, "the operation in progress: rebase 2/5, merge, cherry-pick, revert, bisect, am  [brash]"),
    ("Git", "\\N", Role::Repo, "the name of the repository (its top directory)  [brash]"),
    ("Git", "\\f", Role::RepoPath, "where you are inside the repository: src/ui (nothing at its root)  [brash]"),
    ("Git", "\\L", Role::Tag, "the nearest tag, like git describe: v1.2 or v1.2-3-g5c3d8e2  [brash]"),
    ("Git", "\\o", Role::Remote, "the remote: github.com/user/repo  [brash]"),
    ("System", "\\k", Role::Uptime, "how long the machine has been on: 3d4h, 2h15m, 12m  [brash]"),
    ("System", "\\F", Role::Memory, "memory in use out of the total: 3.2G/15.5G (what the system could not give back, like free's \"used\"); \\F{vram}: the same for the video card (AMD, or NVIDIA with nvidia-smi), \\F{swap} for the swap, \\F{disk} for the disk of the current directory, \\F{tmux} for the session and window of tmux (work:2, in the color of the shell name), \\F{windows} for all the windows of the session, each with how it is (a click goes to one); empty where there is none  [{vram}, {swap}, {disk}, {tmux}, {windows}: brash]"),
    ("System", "\\Q", Role::Cpus, "how many processors the machine has: 8  [brash]"),
    ("System", "\\P", Role::CpuUsage, "how busy the processors are right now: 12% (empty for the first second, while it measures)  [brash]"),
    ("System", "\\q", Role::Load, "the load average of the last minute: 0.42  [brash]"),
    ("System", "\\J", Role::Temp, "how hot the machine is, from its hottest sensor: 54°C (empty without sensors)  [brash]"),
    ("System", "\\Y", Role::Net, "network traffic per second, received and sent: ↓1.2M ↑30K (empty for the first second)  [brash]"),
    ("System", "\\X{what}", Role::Graph, "a graph of the last values of cpu, mem, load, temp, net, down, up or a segment: ▁▂▅▇ (\\X{cpu:20} for 20 columns)  [brash]"),
    ("System", "\\B", Role::Battery(false), "the battery: 87%, or 87%+ while charging; nothing without one  [brash]"),
    ("System", "\\z", Role::Ssh, "ssh, inside an SSH session  [brash]"),
    ("System", "\\y", Role::PyEnv, "the active Python environment (virtualenv, venv or conda)  [brash]"),
    ("Custom segments", "\\x{name}", Role::Segment(false), "the first line printed by the command called name in [segments]; run in the background, cached  [brash]"),
    ("Characters", "\\n", Role::Plain, "newline"),
    ("Characters", "\\\\", Role::Plain, "a backslash"),
    ("Characters", "\\nnn", Role::Plain, "character with octal code nnn, e.g. \\101 is A"),
    ("Characters", "\\_", Role::Plain, "a real space (on the bar's top/bottom lines a plain space is see-through)  [brash]"),
    ("Characters", "\\[ \\]", Role::Plain, "ignored (accepted so bash prompts work unchanged)"),
    ("Command line", "\\c", Role::Command, "the command that was run; only means something in command_history and command_result  [brash]"),
    ("Command line", "\\m", Role::Mark, "the ◆ mark  [brash]"),
    ("Command line", "\\M", Role::Arrow, "the ❯ arrow  [brash]"),
    ("Command line", "\\G", Role::Git(GitState::Clean), "the git branch with its parentheses and a space before, \" (main)\"; nothing outside a repository  [brash]"),
    ("Variables", "$NAME ${NAME}", Role::Variable, "value of an environment variable (in a banner file only ${NAME})"),
];

/// Text printed by `brash --list-prompt-tokens`.
/// Format of the line printed when a command runs, if `command_history` is not set:
/// `◆ ~/dir (branch) ❯ command`.
pub const DEFAULT_COMMAND_HISTORY: &str = "\\m \\w\\G \\M \\c";

/// Format of the line printed when a command ends, if `command_result` is not set:
/// `  ✓  50ms`, or `  ✗ exit 1  1.2s`.
pub const DEFAULT_COMMAND_RESULT: &str = "  \\K  \\R";

/// The line printed when a command ends, made from `command_result`. `ctx.last` must be the
/// result of that command (and `ctx.in_result` is set here).
pub fn result_line(fmt: &Option<String>, ctx: &PromptCtx) -> Vec<Prompt> {
    let fmt = fmt.as_deref().filter(|f| !f.trim().is_empty()).unwrap_or(DEFAULT_COMMAND_RESULT);
    let ctx = PromptCtx { in_result: true, ..ctx.clone() };
    split_lines(&expand_prompt(fmt, &ctx))
}

/// The first line printed when a command runs, made from `command_history`.
pub fn history_line(fmt: &Option<String>, ctx: &PromptCtx) -> Vec<Prompt> {
    let fmt = fmt.as_deref().filter(|f| !f.trim().is_empty()).unwrap_or(DEFAULT_COMMAND_HISTORY);
    split_lines(&expand_prompt(fmt, ctx))
}

/// Text printed by `brash --list-history-tokens`: what can go in `command_history`, the format
/// of the first line printed when a command runs.
pub fn history_tokens_help() -> String {
    let mut out = String::from(
        "Tokens for command_history, the first line printed when a command runs, and for\n\
         command_result, the line printed when it ends (set them in the [style] section of\n\
         brash.conf). They use the same syntax as the prompts, plus these four, which only make\n\
         sense here:\n\n",
    );
    let width = PROMPT_TOKENS.iter().map(|(_, t, _, _)| t.chars().count()).max().unwrap_or(0);
    for (_, token, role, desc) in PROMPT_TOKENS.iter().filter(|(s, ..)| *s == "Command line") {
        out.push_str(&format!("  {:<w$}  {}  (color: {})\n", token, desc, role.theme_color(), w = width));
    }
    out.push_str("\nEvery other prompt token works too:\n\n");
    let mut sections: Vec<(&str, Vec<&str>)> = Vec::new();
    for (section, token, _, _) in PROMPT_TOKENS.iter().filter(|(s, ..)| *s != "Command line") {
        match sections.iter_mut().find(|(s, _)| s == section) {
            Some((_, toks)) => toks.push(token),
            None => sections.push((section, vec![token])),
        }
    }
    let name_w = sections.iter().map(|(s, _)| s.len()).max().unwrap_or(0);
    for (section, toks) in &sections {
        out.push_str(&format!("  {:<w$}  {}\n", section, toks.join("  "), w = name_w));
    }
    out.push_str(&format!(
        "\n  (\\! is the number of this command in the history; see brash --list-prompt-tokens for\n  what each token prints and the key of its color in a .theme file)\n\n\
         command_history, when the command starts. Default:\n  command_history = \"{}\"\n\
         \n  command_history = \"\\t \\W\\G \\M \\c\"        # time, directory, branch, arrow, command\n  \
         command_history = \"[\\!] \\c\"               # history number and command\n  \
         command_history = \"\\m \\u@\\h \\w\\n  \\M \\c\"  # two lines\n\
         \ncommand_result, when it ends. There \\K, \\R, \\? and \\E describe the command that just\n\
         ended (anywhere else they describe the previous one) and \\c is that command. Default:\n  command_result = \"{}\"       # ✓  50ms   or   ✗ exit 1  1.2s\n\
         \n  command_result = \"  \\K\"                # only the mark\n  \
         command_result = \"  \\E \\R\"             # just the time when it worked; \"✗ 1 1.2s\" when it failed\n  \
         command_result = \"  \\K in \\R\\n\"       # ✓ in 50ms, then an empty line\n",
        DEFAULT_COMMAND_HISTORY, DEFAULT_COMMAND_RESULT
    ));
    out
}

pub fn prompt_tokens_help() -> String {
    let mut out = String::from(
        "Tokens for bar_command and every bar_top_*, bar_bottom_*, bar_above_* and bar_under_*\n\
         prompt, and for command_history. Same syntax as bash's PS1.\n\
         \n\
         [brash] marks the tokens that bash does not have. All tokens also work inside the banner\n\
         file (banner = ...), where $name, $(...) and backticks stay literal and \\\\ gives a backslash.\n\
         \n\
         Colors are not written in the prompt: each token has its own color in the theme\n\
         (the key shown after \"color:\", set in the [prompt] section of a .theme file; see\n\
         brash --dump-theme). Literal text (labels, brackets, spaces) has the theme's text\n\
         color, and escape sequences (\\e, \\033[..m) are ignored.\n",
    );
    let width = PROMPT_TOKENS.iter().map(|(_, t, _, _)| t.chars().count()).max().unwrap_or(0);
    let mut last = "";
    for (section, token, role, desc) in PROMPT_TOKENS {
        if *section != last {
            out.push_str(&format!("\n{}\n", section));
            last = section;
        }
        let color = if *role == Role::Plain { String::new() } else { format!("  (color: {})", role.theme_color()) };
        out.push_str(&format!("  {:<w$}  {}{}\n", token, desc, color, w = width));
    }
    out.push_str("\nExample:\n  bar_command = \"\\W (\\g) \\$ \"\n");
    out.push_str(
        "\nCustom segments, in brash.conf:\n\
         \x20 [segments]\n\
         \x20 kube = \"kubectl config current-context\"\n\
         \x20 ttl  = 30          # seconds a result is reused (default 30)\n\
         \x20 and then, in any prompt:  bar_top_right = \"\\x{kube}\"\n\
         \x20 A segment never makes the prompt wait: it runs in the background (3 s at most),\n\
         \x20 shows the last result, and runs again when it is older than ttl or you change directory.\n",
    );
    out
}

/// The result of the last command that ran.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct LastRun {
    pub code: i32,
    pub ms: u128,
}

/// Everything a prompt string can refer to.
#[derive(Default, Clone)]
pub struct PromptCtx<'a> {
    pub cwd: &'a str,
    pub history_len: usize,
    /// Current git branch, if `cwd` is inside a repository (cached by the app).
    pub git_branch: Option<&'a str>,
    pub git_state: GitState,
    /// The command, for `\c` (only the first line printed when a command runs has one).
    pub command: Option<&'a str>,
    /// Counts, remote, tag... of the repository (the branch and state above come from here too).
    pub git: GitInfo,
    /// How the last command ended; `None` before the first one.
    pub last: Option<LastRun>,
    /// Expanding `command_result`: `last` is then the command that just ended.
    pub in_result: bool,
}

fn is_root() -> bool {
    unsafe { libc::geteuid() == 0 }
}

/// Used when `bar_command` is not set: `$` for normal users, `#` for root.
pub fn default_prompt() -> Prompt {
    expand_prompt("\\$ ", &PromptCtx::default())
}

/// The prompt before the typed command: `bar_command`, else the default (`$`, or `#` for
/// root). It uses the bash PS1 syntax.
pub fn command_prompt(ctx: &PromptCtx, cfg: &crate::config::Config) -> Prompt {
    let mut p = match &cfg.bar_command {
        Some(fmt) => expand_prompt(fmt, ctx),
        None => default_prompt(),
    };
    for s in &mut p {
        s.text = s.text.replace('\u{a0}', " "); // real spaces are only special on the border lines
    }
    p
}

/// A prompt shown on the bar's top/bottom border line: single line, `None` when empty.
/// Plain spaces are transparent there (the border shows through); `\_` gives a real
/// space, kept as U+00A0 until it is drawn.
pub fn title_prompt(fmt: &Option<String>, ctx: &PromptCtx) -> Option<Prompt> {
    let mut p = expand_prompt(fmt.as_deref()?, ctx);
    for s in &mut p {
        s.text = s.text.replace(['\n', '\r'], " ");
    }
    if plain(&p).trim().is_empty() { None } else { Some(p) }
}

fn username() -> String {
    unsafe {
        let pw = libc::getpwuid(libc::geteuid());
        if !pw.is_null() {
            return std::ffi::CStr::from_ptr((*pw).pw_name).to_string_lossy().to_string();
        }
    }
    std::env::var("USER").unwrap_or_default()
}

pub fn hostname() -> String {
    let mut buf = [0u8; 256];
    unsafe {
        if libc::gethostname(buf.as_mut_ptr() as *mut libc::c_char, buf.len()) == 0 {
            let n = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
            return String::from_utf8_lossy(&buf[..n]).to_string();
        }
    }
    String::new()
}

pub fn strftime(fmt: &str) -> String {
    let Ok(cfmt) = std::ffi::CString::new(fmt) else { return String::new() };
    unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&now, &mut tm);
        let mut buf = [0u8; 256];
        let n = libc::strftime(buf.as_mut_ptr() as *mut libc::c_char, buf.len(), cfmt.as_ptr(), &tm);
        String::from_utf8_lossy(&buf[..n]).to_string()
    }
}

fn tty_name() -> String {
    unsafe {
        let p = libc::ttyname(0);
        if p.is_null() {
            return "tty".to_string();
        }
        let s = std::ffi::CStr::from_ptr(p).to_string_lossy().to_string();
        s.rsplit('/').next().unwrap_or("tty").to_string()
    }
}

/// `{...}` right after a token: its contents and the index after the closing brace.
fn brace_arg(chars: &[char], i: usize) -> Option<(String, usize)> {
    if chars.get(i) != Some(&'{') {
        return None;
    }
    let end = chars[i..].iter().position(|&c| c == '}')?;
    Some((chars[i + 1..i + end].iter().collect(), i + end + 1))
}

/// `+3`, `~2`...: a counter with its symbol, nothing when it is zero.
fn count_text(symbol: char, n: u32) -> String {
    if n == 0 { String::new() } else { format!("{}{}", symbol, n) }
}

struct Builder {
    segs: Prompt,
}

impl Builder {
    fn push(&mut self, text: &str, role: Role) {
        if text.is_empty() {
            return;
        }
        match self.segs.last_mut() {
            Some(last) if last.role == role => last.text.push_str(text),
            _ => self.segs.push(Seg { text: text.to_string(), role }),
        }
    }

    fn plain_char(&mut self, c: char) {
        self.push(c.encode_utf8(&mut [0; 4]), Role::Plain);
    }
}

/// Remove escape sequences and control characters from literal text: colors are the
/// theme's business, not the prompt's.
fn clean_plain(s: &str) -> String {
    crate::ui::strip_ansi(s).chars().filter(|c| !c.is_control() || *c == '\n').collect()
}

/// Problems in a prompt format, as short messages: tokens that do not exist, tokens that
/// are ignored, tokens that mean nothing in that place. `allow_command` says whether `\c`
/// (the command) can be used, which is only so in `command_history`.
pub fn check_format(fmt: &str, allow_command: bool, segments: &[String]) -> Vec<String> {
    let chars: Vec<char> = fmt.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '\\' if i + 1 < chars.len() => {
                let e = chars[i + 1];
                i += 2;
                match e {
                    'u' | 'h' | 'H' | 'W' | 'g' | 'G' | 'i' | 'I' | '$' | 's' | 'v' | 'V' | 'j' | 'l' | '!' | '#'
                    | 't' | 'T' | '@' | 'A' | 'd' | 'n' | '\\' | '_' | '[' | ']' | 'm' | 'M' | '?' | 'E' | 'R'
                    | 'p' | 'b' | 'S' | 'C' | 'U' | 'Z' | 'O' | 'N' | 'f' | 'L' | 'o' | 'y' | 'z' | 'k' | 'B' | 'K' | 'Q' | 'P' | 'Y' => {}
                    'F' => {
                        // \F, or \F{vram} for the video card
                        if chars.get(i) == Some(&'{') {
                            match brace_arg(&chars, i) {
                                Some((arg, next)) if matches!(arg.as_str(), "vram" | "swap" | "disk" | "tmux" | "windows" | "agents" | "ai") => i = next,
                                _ => out.push("\\F{what}: it is vram, swap, disk, tmux, windows, agents or ai".to_string()),
                            }
                        }
                    }
                    'w' => {
                        // \w, or \w{3} for the last three components
                        if chars.get(i) == Some(&'{') {
                            match brace_arg(&chars, i) {
                                Some((arg, next)) if !arg.is_empty() && arg.chars().all(|c| c.is_ascii_digit()) => i = next,
                                _ => out.push("\\w{N} needs a number between the braces, like \\w{2}".to_string()),
                            }
                        }
                    }
                    'x' => match brace_arg(&chars, i) {
                        Some((name, next)) => {
                            if !segments.contains(&name) {
                                out.push(format!("\\x{{{}}}: there is no segment called \"{}\" in [segments]", name, name));
                            }
                            i = next;
                        }
                        None => out.push("\\x needs the name of a segment between braces, like \\x{kube}".to_string()),
                    },
                    'X' => match brace_arg(&chars, i).and_then(|(arg, next)| crate::spark::parse(&arg).map(|(what, _)| (what.to_string(), next))) {
                        Some((what, next)) => {
                            if !crate::spark::is_builtin(&what) && !segments.contains(&what) {
                                out.push(format!("\\X{{{what}}}: it is not cpu, mem, net, down, up or a segment of [segments]"));
                            }
                            i = next;
                        }
                        None => out.push("\\X needs what to draw between braces, like \\X{cpu} or \\X{net:20}".to_string()),
                    },
                    'D' => {
                        if chars.get(i) != Some(&'{') || !chars[i..].contains(&'}') {
                            out.push("\\D needs a format between braces, like \\D{%Y-%m-%d}".to_string());
                        }
                    }
                    'c' => {
                        if !allow_command {
                            out.push("\\c (the command) only means something in command_history and command_result".to_string());
                        }
                    }
                    'e' | 'a' | 'r' => {
                        out.push(format!("\\{} is ignored: colors come from the theme, not from the prompt", e));
                    }
                    d if d.is_digit(8) => {
                        // \nnn: up to three octal digits
                        let mut n = d.to_digit(8).unwrap();
                        let mut k = 0;
                        while k < 2 && i < chars.len() && chars[i].is_digit(8) {
                            n = n * 8 + chars[i].to_digit(8).unwrap();
                            i += 1;
                            k += 1;
                        }
                        if n < 32 || n == 127 {
                            out.push(format!("\\{:03o} is a control character and is ignored (colors come from the theme)", n));
                        }
                    }
                    other => out.push(format!("unknown token \\{}", other)),
                }
            }
            '\\' => {
                out.push("a backslash at the end (write \\\\ for a literal one)".to_string());
                i += 1;
            }
            '$' if chars.get(i + 1) == Some(&'(') => {
                out.push("command substitution $(...) is not supported, it is dropped".to_string());
                i += 2;
            }
            '`' => {
                out.push("command substitution with backticks is not supported, it is dropped".to_string());
                i += 1;
            }
            _ => i += 1,
        }
    }
    out.dedup();
    out
}

/// Expand a prompt string using bash's PS1 escapes:
/// \u \h \H \w \W \$ \n \\ \s \v \V \j \l \! \# \t \T \@ \A \d \D{fmt}
/// \g (git branch, brash extension), \nnn (octal), \[ \] (ignored) and `\_` (a real space,
/// see `title_prompt`). `$VAR` / `${VAR}` come from the environment. Command substitution
/// `$(...)` / backticks are not supported (they are dropped). Each token is returned with its
/// `Role`; the theme colors it.
pub fn expand_prompt(fmt: &str, ctx: &PromptCtx) -> Prompt {
    expand_with(fmt, ctx, false)
}

/// Like `expand_prompt`, for text with art in it (the banner file). Backslash tokens and
/// `${NAME}` work, but `$name`, `$(...)` and backticks stay literal, because ASCII art
/// is full of `$`; write `\\` for a literal backslash before a letter that is a token.
/// Colors the text already has (ANSI escapes) are kept.
pub fn expand_banner(fmt: &str, ctx: &PromptCtx) -> Prompt {
    expand_with(fmt, ctx, true)
}

fn expand_with(fmt: &str, ctx: &PromptCtx, banner: bool) -> Prompt {
    let chars: Vec<char> = fmt.chars().collect();
    let mut b = Builder { segs: Vec::new() };
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        // `$(...)` and `` `...` ``: not supported, drop them instead of showing garbage
        if !banner && c == '$' && chars.get(i + 1) == Some(&'(') {
            let mut depth = 0;
            let mut j = i + 1;
            while j < chars.len() {
                match chars[j] {
                    '(' => depth += 1,
                    ')' => { depth -= 1; if depth == 0 { break; } }
                    _ => {}
                }
                j += 1;
            }
            i = (j + 1).min(chars.len());
            continue;
        }
        if !banner && c == '`' {
            i = chars[i + 1..].iter().position(|&x| x == '`').map_or(chars.len(), |e| i + e + 2);
            continue;
        }
        if c == '$' && i + 1 < chars.len() && (!banner || chars[i + 1] == '{') {
            // $VAR or ${VAR} (only ${VAR} in a banner)
            let (name, next) = if chars[i + 1] == '{' {
                match chars[i + 2..].iter().position(|&x| x == '}') {
                    Some(end) => (chars[i + 2..i + 2 + end].iter().collect::<String>(), i + 3 + end),
                    None => { b.plain_char('$'); i += 1; continue; }
                }
            } else {
                let n: String = chars[i + 1..]
                    .iter()
                    .take_while(|x| x.is_alphanumeric() || **x == '_')
                    .collect();
                let len = n.chars().count();
                (n, i + 1 + len)
            };
            if name.is_empty() {
                b.plain_char('$');
                i += 1;
            } else {
                b.push(&std::env::var(&name).unwrap_or_default(), Role::Variable);
                i = next;
            }
            continue;
        }
        if c != '\\' || i + 1 >= chars.len() {
            b.plain_char(c);
            i += 1;
            continue;
        }
        let e = chars[i + 1];
        i += 2;
        match e {
            'u' => b.push(&username(), Role::User),
            'h' => b.push(hostname().split('.').next().unwrap_or(""), Role::Host),
            'H' => b.push(&hostname(), Role::HostFull),
            'w' => match brace_arg(&chars, i) {
                // \w{3}: only the last three components
                Some((arg, next)) if arg.parse::<usize>().is_ok() => {
                    b.push(&last_components(ctx.cwd, arg.parse().unwrap_or(1)), Role::Cwd);
                    i = next;
                }
                _ => b.push(&shorten_path(ctx.cwd), Role::Cwd),
            },
            'W' => {
                let s = shorten_path(ctx.cwd);
                let last = if s == "~" || s == "/" { s.as_str() } else { s.rsplit('/').next().unwrap_or(&s) };
                b.push(last, Role::Dir);
            }
            '$' => {
                if is_root() { b.push("#", Role::RootSymbol) } else { b.push("$", Role::Symbol) }
            }
            'n' => b.plain_char('\n'),
            'r' | 'a' => {} // control characters: not allowed
            // keep the ESC so `clean_plain` can drop the whole sequence that follows it
            'e' => b.plain_char('\x1b'),
            '\\' => b.plain_char('\\'),
            's' => b.push("brash", Role::Shell),
            'v' => b.push(env!("CARGO_PKG_VERSION"), Role::Version),
            'V' => b.push(env!("CARGO_PKG_VERSION"), Role::VersionFull),
            // (only the shell that stays can have any)
            'j' => b.push(&crate::session::jobs().to_string(), Role::Jobs),
            'l' => b.push(&tty_name(), Role::Tty),
            '!' => b.push(&(ctx.history_len + 1).to_string(), Role::History),
            '#' => b.push(&(ctx.history_len + 1).to_string(), Role::Number),
            't' => b.push(&strftime("%H:%M:%S"), Role::Time),
            'T' => b.push(&strftime("%I:%M:%S"), Role::Time12),
            '@' => b.push(&strftime("%I:%M %p"), Role::TimeAmPm),
            'A' => b.push(&strftime("%H:%M"), Role::TimeShort),
            'd' => b.push(&strftime("%a %b %d"), Role::Date),
            'D' => {
                if chars.get(i) == Some(&'{') {
                    if let Some(end) = chars[i..].iter().position(|&x| x == '}') {
                        let f: String = chars[i + 1..i + end].iter().collect();
                        b.push(&strftime(if f.is_empty() { "%X" } else { &f }), Role::DateFormat);
                        i += end + 1;
                    }
                }
            }
            '[' | ']' => {}
            // current git branch (empty outside a repository) -- brash extension
            'g' => b.push(ctx.git_branch.unwrap_or(""), Role::Git(ctx.git_state)),
            // the line printed when a command runs (brash extensions)
            'c' => b.push(&crate::multiline::one_line(ctx.command.unwrap_or("")), Role::Command),
            'm' => b.push("◆", Role::Mark),
            'M' => b.push("❯", Role::Arrow),
            'G' => {
                if let Some(br) = ctx.git_branch {
                    b.push(&format!(" ({})", br), Role::Git(ctx.git_state));
                }
            }
            // how the last command ended
            '?' => {
                if let Some(l) = ctx.last {
                    b.push(&l.code.to_string(), Role::Exit(l.code == 0));
                }
            }
            'E' => {
                // only when it failed: "✗ 127"
                if let Some(l) = ctx.last.filter(|l| l.code != 0) {
                    b.push(&format!("✗ {}", l.code), Role::Exit(false));
                }
            }
            'R' => {
                if let Some(l) = ctx.last {
                    // in the line printed when a command ends it has its own (dim) look
                    let role = if ctx.in_result { Role::ResultTime } else { Role::Duration };
                    b.push(&format_duration(l.ms), role);
                }
            }
            // the result as a mark: ✓, or ✗ exit N
            'K' => {
                if let Some(l) = ctx.last {
                    if l.code == 0 {
                        b.push("✓", Role::Result(true));
                    } else {
                        b.push(&format!("✗ exit {}", l.code), Role::Result(false));
                    }
                }
            }
            // the directory
            'p' => b.push(&fish_path(ctx.cwd), Role::PathShort),
            // git, beyond the branch
            'b' => {
                let g = &ctx.git;
                let mut s = String::new();
                if g.ahead > 0 {
                    s.push_str(&format!("↑{}", g.ahead));
                }
                if g.behind > 0 {
                    s.push_str(&format!("↓{}", g.behind));
                }
                b.push(&s, Role::GitSync);
            }
            'S' => b.push(&count_text('+', ctx.git.staged), Role::StagedCount),
            'C' => b.push(&count_text('~', ctx.git.changed), Role::ChangedCount),
            'U' => b.push(&count_text('?', ctx.git.untracked), Role::UntrackedCount),
            'Z' => b.push(&count_text('≡', ctx.git.stash), Role::Stash),
            'O' => b.push(ctx.git.operation.as_deref().unwrap_or(""), Role::Operation),
            'N' => b.push(ctx.git.repo.as_deref().unwrap_or(""), Role::Repo),
            'f' => b.push(&ctx.git.repo_path, Role::RepoPath),
            'L' => b.push(ctx.git.tag.as_deref().unwrap_or(""), Role::Tag),
            'o' => b.push(ctx.git.remote.as_deref().unwrap_or(""), Role::Remote),
            // the machine and the environment
            'y' => b.push(&crate::sysinfo::pyenv(), Role::PyEnv),
            'z' => b.push(&crate::sysinfo::ssh(), Role::Ssh),
            'k' => b.push(&crate::sysinfo::uptime(), Role::Uptime),
            'F' => match brace_arg(&chars, i) {
                // \F{vram}: the memory of the video card; \F{swap}; \F{disk}: the filesystem of the directory
                Some((arg, next)) if matches!(arg.as_str(), "vram" | "swap" | "disk" | "tmux" | "windows" | "agents" | "ai") => {
                    let text = match arg.as_str() {
                        "vram" => crate::sysinfo::vram(),
                        "swap" => crate::sysinfo::swap(),
                        "windows" => {
                            for s in crate::tmux::windows() {
                                b.push(&s.text, s.role);
                            }
                            i = next;
                            continue;
                        }
                        "agents" => {
                            use crate::ai::live::State;
                            for (k, (text, state)) in crate::ai::live::on_the_bar(ctx.cwd).into_iter().enumerate() {
                                if k > 0 {
                                    b.push(" ", Role::Plain);
                                }
                                b.push(&text, if state == State::Asks { Role::ChangedCount } else if state == State::Rests { Role::StagedCount } else { Role::Shell });
                            }
                            i = next;
                            continue;
                        }
                        "ai" => {
                            b.push(&crate::ai::live::used_on_the_bar(ctx.cwd), Role::Shell);
                            i = next;
                            continue;
                        }
                        "tmux" => {
                            b.push(&crate::tmux::place(), Role::Shell);
                            i = next;
                            continue;
                        }
                        _ => crate::sysinfo::disk(ctx.cwd),
                    };
                    b.push(&text, Role::Memory);
                    i = next;
                }
                _ => b.push(&crate::sysinfo::memory(), Role::Memory),
            },
            'Q' => {
                let n = crate::sysinfo::cpu_count();
                b.push(&if n > 0 { n.to_string() } else { String::new() }, Role::Cpus);
            }
            'P' => b.push(&crate::sysinfo::cpu_usage(), Role::CpuUsage),
            'Y' => b.push(&crate::sysinfo::net_usage(), Role::Net),
            'q' => b.push(&crate::sysinfo::load(), Role::Load),
            'J' => b.push(&crate::sysinfo::temperature(), Role::Temp),
            'B' => {
                if let Some(bat) = crate::sysinfo::battery() {
                    b.push(&bat.text(), Role::Battery(bat.is_low()));
                }
            }
            // a graph: \X{what} (brash extension)
            'X' if chars.get(i) == Some(&'{') => {
                if let Some((arg, next)) = brace_arg(&chars, i) {
                    if let Some((what, width)) = crate::spark::parse(&arg) {
                        b.push(&crate::spark::graph(what, width, ctx.cwd), Role::Graph);
                    }
                    i = next;
                }
            }
            // a custom segment: \x{name}
            'x' if chars.get(i) == Some(&'{') => {
                if let Some((name, next)) = brace_arg(&chars, i) {
                    let value = crate::segments::value(&name, ctx.cwd);
                    let role = if crate::segments::is_danger(&value) { Role::Danger } else { Role::Segment(crate::segments::copyable(&name)) };
                    b.push(&value, role);
                    i = next;
                }
            }
            // IP addresses (brash extensions)
            'i' => b.push(&crate::net::private_ip(), Role::Ip),
            'I' => b.push(&crate::net::public_ip(), Role::IpPublic),
            // a real, opaque space (a plain space is see-through on the bar's border lines)
            '_' => b.plain_char('\u{a0}'),
            d if d.is_digit(8) => {
                let mut n = d.to_digit(8).unwrap();
                let mut k = 0;
                while k < 2 && i < chars.len() && chars[i].is_digit(8) {
                    n = n * 8 + chars[i].to_digit(8).unwrap();
                    i += 1;
                    k += 1;
                }
                if let Some(ch) = char::from_u32(n) { b.plain_char(ch); }
            }
            other => {
                b.plain_char('\\');
                b.plain_char(other);
            }
        }
    }
    // literal text may hold escape sequences (typed as \e / \033);
    // prompts drop them, a banner keeps its own colors
    for s in &mut b.segs {
        // an environment variable's value is data: no control characters at all
        if matches!(s.role, Role::Variable | Role::Command) {
            s.text = s.text.chars().filter(|c| !c.is_control()).collect();
        }
        if s.role == Role::Plain {
            s.text = if banner {
                s.text.chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t' | '\x1b')).collect()
            } else {
                clean_plain(&s.text)
            };
        }
    }
    b.segs.retain(|s| !s.text.is_empty());
    b.segs
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A context where every token has something to show.
    fn ctx() -> PromptCtx<'static> {
        let git = GitInfo {
            state: GitState::Modified,
            ahead: 2,
            behind: 1,
            staged: 3,
            changed: 2,
            untracked: 1,
            conflicts: 0,
            stash: 1,
            operation: Some("rebase 2/5".to_string()),
            repo: Some("brash".to_string()),
            repo_path: "src/ui".to_string(),
            tag: Some("v0.1-3-g5c3d8e2".to_string()),
            remote: Some("github.com/me/brash".to_string()),
        };
        PromptCtx {
            cwd: "/tmp",
            history_len: 0,
            git_branch: Some("main"),
            git_state: GitState::Modified,
            command: Some("ls -la"),
            git,
            last: Some(LastRun { code: 127, ms: 1200 }),
            in_result: false,
        }
    }

    fn ex(s: &str) -> String {
        plain(&expand_prompt(s, &ctx()))
    }

    fn roles(s: &str) -> Vec<(String, Role)> {
        expand_prompt(s, &ctx()).into_iter().map(|g| (g.text, g.role)).collect()
    }

    #[test]
    fn colors_come_from_roles_not_from_the_prompt() {
        let r = roles("\\W (\\g) \\$");
        assert_eq!(r[0], ("tmp".to_string(), Role::Dir));
        assert_eq!(r[1], (" (".to_string(), Role::Plain));
        assert_eq!(r[2], ("main".to_string(), Role::Git(GitState::Modified)));
        assert_eq!(r[3], (") ".to_string(), Role::Plain));
        assert_eq!(r[4].1, if is_root() { Role::RootSymbol } else { Role::Symbol });
    }

    #[test]
    fn user_colors_are_gone() {
        // $FRED, $RS... are ordinary environment variables (unset here, so empty)
        assert_eq!(ex("$FRED|${HC}|$RS|$F208|$B17"), "||||");
        // there are no color tokens: \~{..} is not a token at all, it is shown literally
        assert_eq!(ex("\\~{208}"), "\\~{208}");
        // escape sequences, however written, are removed
        assert_eq!(ex("\\e[31mx\\e[0m"), "x");
        assert_eq!(ex("\\[\\033[1;32m\\]x\\[\\033[0m\\]"), "x");
        assert_eq!(ex("a\\ab\\rc"), "abc");
        assert!(expand_prompt("\\e[31m\\u\\e[0m", &ctx()).iter().all(|s| !s.text.contains('\x1b')));
    }

    #[test]
    fn env_variables_are_plain_text() {
        std::env::set_var("BRASH_TEST_VAR", "ok");
        assert_eq!(roles("$BRASH_TEST_VAR/${BRASH_TEST_VAR}"), vec![("ok".to_string(), Role::Variable), ("/".to_string(), Role::Plain), ("ok".to_string(), Role::Variable)]);
        assert_eq!(ex("$NOPE_NOT_SET."), ".");
    }

    #[test]
    fn documented_tokens_are_recognized_with_their_role() {
        for (_, tok, role, _) in PROMPT_TOKENS {
            let probe = match *tok {
                "\\D{fmt}" => "\\D{%Y}".to_string(),
                "\\nnn" => "\\101".to_string(),
                "\\[ \\]" | "$NAME ${NAME}" | "\\\\" | "\\n" => continue,
                // network, hardware and environment dependent: tested on their own
                "\\i" | "\\I" | "\\B" | "\\z" | "\\y" | "\\x{name}" | "\\P" | "\\Y" | "\\X{what}" | "\\q" | "\\J" => continue,
                // they read /proc, so they print nothing outside Linux (tested on their own)
                "\\k" | "\\F" if !cfg!(target_os = "linux") => continue,
                other => other.to_string(),
            };
            let segs = expand_prompt(&probe, &ctx());
            assert!(!segs.is_empty(), "token {tok} is documented but expands to nothing");
            assert_ne!(plain(&segs), probe, "token {tok} is documented but not expanded");
            if *role == Role::Symbol {
                assert!(segs.iter().any(|s| matches!(s.role, Role::Symbol | Role::RootSymbol)));
            } else if matches!(role, Role::Git(_)) {
                assert!(segs.iter().all(|s| matches!(s.role, Role::Git(_))));
            } else if matches!(role, Role::Exit(_) | Role::Result(_)) {
                // \? and \K are colored as success or error, depending on the code
                assert!(segs.iter().all(|s| matches!(s.role, Role::Exit(_) | Role::Result(_))));
            } else if *role != Role::Plain {
                assert!(segs.iter().all(|s| s.role == *role), "token {tok} should be {role:?}");
            }
        }
        assert_eq!(ex("\\\\"), "\\");
        let help = prompt_tokens_help();
        assert!(help.contains("\\g") && help.contains("git_clean") && !help.contains("$FRED"));
    }

    #[test]
    fn every_token_has_its_own_color_key() {
        // no two tokens share a role, so each can be colored on its own in a theme
        let mut seen: Vec<(Role, &str)> = Vec::new();
        for (_, tok, role, _) in PROMPT_TOKENS {
            if *role == Role::Plain {
                continue; // \n \\ \nnn \_ \[ \]: characters, colored together as `text`
            }
            if matches!(role, Role::Git(_)) && seen.iter().any(|(r, _)| matches!(r, Role::Git(_))) {
                continue; // \g and \G are the same branch: they share the four git colors
            }
            if let Some((_, other)) = seen.iter().find(|(r, _)| r == role) {
                panic!("{tok} and {other} share the color key {}", role.theme_color());
            }
            seen.push((*role, tok));
        }
        // every key of the [prompt] section is reachable from some token
        let used: Vec<&str> = seen.iter().map(|(r, _)| r.theme_color()).collect();
        for key in ["user", "host", "host_full", "cwd", "dir", "symbol", "shell", "version", "version_full",
                    "jobs", "tty", "number", "history", "time", "time_12", "time_ampm", "time_short",
                    "date", "date_format", "ip", "ip_public", "variable", "command", "mark", "arrow",
                    "exit_ok", "exit_fail", "duration", "path_short", "ahead_behind", "staged_count",
                    "changed_count", "untracked_count", "stash", "operation", "repo", "repo_path", "tag",
                    "remote", "pyenv", "ssh", "battery", "uptime", "segment", "result_ok", "memory", "cpus", "cpu", "load", "temp", "net", "graph"] {
            assert!(used.contains(&key), "no token uses the color key {key}");
        }
    }

    #[test]
    fn the_default_history_line_is_the_one_we_always_had() {
        let lines = history_line(&None, &ctx());
        assert_eq!(lines.len(), 1);
        // ◆ dir (branch) ❯ command
        assert_eq!(plain(&lines[0]), "◆ /tmp (main) ❯ ls -la");
        let roles: Vec<Role> = lines[0].iter().map(|s| s.role).collect();
        assert!(roles.contains(&Role::Mark) && roles.contains(&Role::Arrow) && roles.contains(&Role::Command));
        assert!(roles.contains(&Role::Git(GitState::Modified)) && roles.contains(&Role::Cwd));
        // outside a repository there is no " ()"
        let none = PromptCtx { cwd: "/tmp", command: Some("ls"), ..Default::default() };
        assert_eq!(plain(&history_line(&None, &none)[0]), "◆ /tmp ❯ ls");
        // an empty value means the default
        assert_eq!(history_line(&Some("  ".into()), &ctx()), history_line(&None, &ctx()));
    }

    #[test]
    fn a_custom_history_line_uses_any_token() {
        let fmt = Some("\\t \\W:\\c\\n  \\u".to_string());
        let lines = history_line(&fmt, &ctx());
        assert_eq!(lines.len(), 2); // \n starts a second line
        assert!(plain(&lines[0]).ends_with(":ls -la"));
        assert!(lines[1].iter().any(|s| s.role == Role::User));
    }

    #[test]
    fn the_command_is_data_not_markup() {
        // a command with escape sequences or control characters cannot repaint the screen
        let c = PromptCtx { command: Some("echo \x1b[31mred\x07"), ..ctx() };
        let out = plain(&history_line(&None, &c)[0]);
        assert!(!out.contains('\x1b') && !out.contains('\x07'), "{out:?}");
        assert!(out.ends_with("echo [31mred"));
        // and outside command_history, \c is empty
        let none = PromptCtx { command: None, ..ctx() };
        assert_eq!(plain(&expand_prompt("[\\c]", &none)), "[]");
    }

    #[test]
    fn the_history_help_lists_the_command_tokens_and_the_default() {
        let help = history_tokens_help();
        for tok in ["\\c", "\\m", "\\M", "\\G"] {
            assert!(help.contains(tok), "{tok}");
        }
        assert!(help.contains(DEFAULT_COMMAND_HISTORY) && help.contains(DEFAULT_COMMAND_RESULT));
        assert!(help.contains("command_result") && help.contains("\\K"));
        // the other tokens are all named, none is forgotten
        for (section, tok, _, _) in PROMPT_TOKENS {
            if *section != "Command line" {
                assert!(help.contains(tok.split(' ').next().unwrap()), "{tok} missing");
            }
        }
        // and the examples it gives really expand
        for ex in ["  \\K", "  \\E \\R", "  \\K in \\R\\n"] {
            let lines = result_line(&Some(ex.to_string()), &ended(1, 1200));
            assert!(!lines.is_empty() && plain(&lines[0]).contains('✗'), "{ex}");
        }
        for ex in ["\\t \\W\\G \\M \\c", "[\\!] \\c", "\\m \\u@\\h \\w\\n  \\M \\c"] {
            let lines = history_line(&Some(ex.to_string()), &ctx());
            assert!(plain(&lines[0]).len() > 3 && plain(lines.last().unwrap()).contains("ls -la"), "{ex}");
        }
    }

    #[test]
    fn check_format_finds_the_problems() {
        let ok = ["\\u@\\h \\w", "\\t \\D{%Y} \\n \\\\ \\_ \\[ \\] \\g\\G \\m\\M \\$", "plain ${HOME} text", "\\101", ""];
        for f in ok {
            assert!(check_format(f, false, &[]).is_empty(), "{f}: {:?}", check_format(f, false, &[]));
        }
        let has = |f: &str, cmd: bool, what: &str| check_format(f, cmd, &[]).iter().any(|m| m.contains(what));
        assert!(has("\\q", false, "unknown token \\q"));
        assert!(has("\\J", false, "unknown token \\J"));
        assert!(has("\\e[31mx", false, "\\e is ignored"));
        assert!(has("\\033[0m", false, "\\033 is a control"));
        assert!(has("\\a", false, "\\a is ignored"));
        assert!(has("\\D", false, "\\D needs a format"));
        assert!(has("\\D{%Y", false, "\\D needs a format"));
        assert!(has("$(date)", false, "command substitution"));
        assert!(has("`date`", false, "backticks"));
        assert!(has("abc\\", false, "backslash at the end"));
        // \c is the command: only valid where there is one
        assert!(has("\\c", false, "only means something in command_history"));
        assert!(!has("\\c", true, "command"));
        // each problem is reported once, however often it is repeated
        assert_eq!(check_format("\\q\\q\\q", false, &[]).len(), 1);
    }

    fn ended(code: i32, ms: u128) -> PromptCtx<'static> {
        PromptCtx { last: Some(LastRun { code, ms }), command: Some("make"), ..ctx() }
    }

    #[test]
    fn the_default_result_line_is_the_one_we_always_had() {
        // worked:  "  ✓  50ms"      failed:  "  ✗ exit 1  1.2s"
        let ok = result_line(&None, &ended(0, 50));
        assert_eq!(ok.len(), 1);
        assert_eq!(plain(&ok[0]), "  ✓  50ms");
        let bad = result_line(&None, &ended(1, 1200));
        assert_eq!(plain(&bad[0]), "  ✗ exit 1  1.2s");
        // the same colors as before: ✓ success, ✗ exit N error, the time dim (its own role)
        let roles = |l: &Prompt| l.iter().map(|s| s.role).collect::<Vec<_>>();
        assert_eq!(roles(&ok[0]), vec![Role::Plain, Role::Result(true), Role::Plain, Role::ResultTime]);
        assert_eq!(roles(&bad[0]), vec![Role::Plain, Role::Result(false), Role::Plain, Role::ResultTime]);
        assert_eq!(plain(&result_line(&None, &ended(2, 125_000))[0]), "  ✗ exit 2  2m5s");
        // an empty value means the default
        assert_eq!(result_line(&Some("  ".into()), &ended(0, 5)), result_line(&None, &ended(0, 5)));
    }

    #[test]
    fn a_custom_result_line_uses_any_token() {
        let f = |fmt: &str, code, ms| plain(&result_line(&Some(fmt.into()), &ended(code, ms))[0]);
        assert_eq!(f("\\K \\R", 0, 1500), "✓ 1.5s");
        assert_eq!(f("[\\?] \\E", 3, 10), "[3] ✗ 3");
        assert_eq!(f("[\\?] [\\E]", 0, 10), "[0] []"); // \E is only for failures
        assert_eq!(f("\\c: \\K in \\R", 0, 70), "make: ✓ in 70ms");
        assert_eq!(f("\\W\\G \\K", 0, 1), "tmp (main) ✓");
        // two lines
        let two = result_line(&Some("\\K\\n  took \\R".into()), &ended(1, 90));
        assert_eq!((plain(&two[0]), plain(&two[1])), ("✗ exit 1".to_string(), "  took 90ms".to_string()));
        // in this line \R is colored by its own key, elsewhere by `duration`
        assert_eq!(result_line(&Some("\\R".into()), &ended(0, 1))[0][0].role, Role::ResultTime);
        assert_eq!(expand_prompt("\\R", &ended(0, 1))[0].role, Role::Duration);
    }

    #[test]
    fn the_result_mark_works_in_any_prompt_too() {
        // \K is "how did the last command go", so it can sit in the bar as well
        assert_eq!(ex("\\K"), "✗ exit 127");
        let none = PromptCtx { last: None, ..ctx() };
        assert_eq!(plain(&expand_prompt("[\\K]", &none)), "[]"); // nothing before the first command
        assert_eq!(expand_prompt("\\K", &ended(0, 1))[0].role, Role::Result(true));
        assert!(check_format("\\K \\R \\c", true, &[]).is_empty());
    }

    #[test]
    fn how_the_last_command_ended() {
        // ctx() says: exit code 127 after 1.2 s
        assert_eq!(ex("\\?"), "127");
        assert_eq!(ex("\\E"), "✗ 127");
        assert_eq!(ex("\\R"), "1.2s");
        assert_eq!(roles("\\?")[0].1, Role::Exit(false)); // a failure is colored as an error
        assert_eq!(roles("\\E")[0].1, Role::Exit(false));
        // a command that worked: the code is there, \E is not
        let ok = PromptCtx { last: Some(LastRun { code: 0, ms: 50 }), ..ctx() };
        assert_eq!(plain(&expand_prompt("[\\?][\\E][\\R]", &ok)), "[0][][50ms]");
        assert_eq!(expand_prompt("\\?", &ok)[0].role, Role::Exit(true));
        // before the first command there is nothing to show
        let none = PromptCtx { last: None, ..ctx() };
        assert_eq!(plain(&expand_prompt("[\\?][\\E][\\R]", &none)), "[][][]");
        // a long one
        let long = PromptCtx { last: Some(LastRun { code: 1, ms: 125_000 }), ..ctx() };
        assert_eq!(plain(&expand_prompt("\\R", &long)), "2m5s");
    }

    #[test]
    fn short_and_trimmed_directories() {
        assert_eq!(fish_path("/usr/local/share/doc"), "/u/l/s/doc");
        assert_eq!(fish_path("/usr"), "/usr");
        assert_eq!(fish_path("/"), "/");
        assert_eq!(fish_path("/home/x/.config/brash"), shorten_fish("/home/x/.config/brash"));
        assert_eq!(fish_path("/opt/.hidden/app"), "/o/.h/app"); // a hidden directory keeps its dot
        assert_eq!(last_components("/usr/local/share/doc", 2), "…/share/doc");
        assert_eq!(last_components("/usr/local/share/doc", 1), "…/doc");
        assert_eq!(last_components("/usr/local", 5), "/usr/local"); // nothing to cut
        assert_eq!(last_components("/usr/local", 0), "…/local"); // 0 means 1
        // through the tokens
        let c = PromptCtx { cwd: "/usr/local/share/doc", ..ctx() };
        assert_eq!(plain(&expand_prompt("\\p", &c)), "/u/l/s/doc");
        assert_eq!(plain(&expand_prompt("\\w{2}", &c)), "…/share/doc");
        assert_eq!(plain(&expand_prompt("\\w", &c)), "/usr/local/share/doc");
        assert_eq!(expand_prompt("\\w{2}", &c)[0].role, Role::Cwd);
        assert_eq!(expand_prompt("\\p", &c)[0].role, Role::PathShort);
        // under $HOME the ~ is kept
        if let Some(h) = dirs::home_dir() {
            let h = h.to_string_lossy().to_string();
            assert_eq!(fish_path(&format!("{h}/repos/brash")), "~/r/brash");
            assert_eq!(last_components(&format!("{h}/a/b/c"), 2), "…/b/c");
            assert_eq!(fish_path(&h), "~");
        }
    }

    fn shorten_fish(p: &str) -> String {
        // the same rule written out, for the path with a hidden directory in the middle
        let parts: Vec<&str> = p.split('/').filter(|c| !c.is_empty()).collect();
        let last = parts.len() - 1;
        let s: Vec<String> = parts.iter().enumerate().map(|(i, c)| if i == last { c.to_string() } else { c.chars().take(if c.starts_with('.') { 2 } else { 1 }).collect() }).collect();
        format!("/{}", s.join("/"))
    }

    #[test]
    fn git_details_in_the_prompt() {
        assert_eq!(ex("\\b"), "↑2↓1");
        assert_eq!(ex("\\S"), "+3");
        assert_eq!(ex("\\C"), "~2");
        assert_eq!(ex("\\U"), "?1");
        assert_eq!(ex("\\Z"), "≡1");
        assert_eq!(ex("\\O"), "rebase 2/5");
        assert_eq!(ex("\\N"), "brash");
        assert_eq!(ex("\\f"), "src/ui");
        assert_eq!(ex("\\L"), "v0.1-3-g5c3d8e2");
        assert_eq!(ex("\\o"), "github.com/me/brash");
        // each has its own color key
        for (tok, role) in [("\\b", Role::GitSync), ("\\S", Role::StagedCount), ("\\C", Role::ChangedCount),
                            ("\\U", Role::UntrackedCount), ("\\Z", Role::Stash), ("\\O", Role::Operation),
                            ("\\N", Role::Repo), ("\\f", Role::RepoPath), ("\\L", Role::Tag), ("\\o", Role::Remote)] {
            assert_eq!(roles(tok)[0].1, role, "{tok}");
        }
        // one direction only
        let g = |ahead, behind| PromptCtx { git: GitInfo { ahead, behind, ..ctx().git }, ..ctx() };
        assert_eq!(plain(&expand_prompt("\\b", &g(3, 0))), "↑3");
        assert_eq!(plain(&expand_prompt("\\b", &g(0, 4))), "↓4");
        assert_eq!(plain(&expand_prompt("[\\b]", &g(0, 0))), "[]"); // even, or no upstream
        // outside a repository, and in a clean one, they all disappear (no stray symbols)
        let out = PromptCtx::default();
        assert_eq!(plain(&expand_prompt("[\\b\\S\\C\\U\\Z\\O\\N\\f\\L\\o\\g\\G]", &out)), "[]");
        let clean = PromptCtx { git: GitInfo { state: GitState::Clean, repo: Some("r".into()), ..Default::default() }, ..PromptCtx::default() };
        assert_eq!(plain(&expand_prompt("<\\S\\C\\U\\Z>\\N", &clean)), "<>r");
    }

    #[test]
    fn the_video_memory_is_a_form_of_the_memory() {
        assert!(check_format("\\F \\F{vram} \\F{swap} \\F{disk} \\F{tmux}", false, &[]).is_empty());
        assert_eq!(check_format("\\F{ram}", false, &[]).len(), 1);
        // it is the text that goes after it that is not eaten
        let t = |f: &str| plain(&expand_prompt(f, &PromptCtx::default()));
        assert!(t("[\\F{vram}]x").ends_with("]x"));
    }

    #[test]
    fn memory_and_processors() {
        let _g = crate::segments::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        if std::path::Path::new("/proc/meminfo").exists() {
            let m = ex("\\F");
            let (used, total) = m.split_once('/').expect("used/total");
            assert!((used.ends_with('G') || used.ends_with('M')) && (total.ends_with('G') || total.ends_with('M')), "{m}");
            assert_eq!(roles("\\F")[0].1, Role::Memory);
        }
        if cfg!(target_os = "linux") {
            let n: usize = ex("\\Q").parse().expect("a number");
            assert!(n >= 1);
            assert_eq!(n, crate::sysinfo::cpu_count());
            assert_eq!(roles("\\Q")[0].1, Role::Cpus);
        }
        // the use of the processors is empty at first (it needs two samples) and never garbage
        let u = ex("\\P");
        assert!(u.is_empty() || (u.ends_with('%') && u.trim_end_matches('%').parse::<u8>().is_ok_and(|p| p <= 100)), "{u}");
        assert_eq!(roles("\\P").first().map(|r| r.1).unwrap_or(Role::CpuUsage), Role::CpuUsage);
        assert!(check_format("\\F \\Q \\P \\Y", false, &[]).is_empty());
    }

    #[test]
    fn the_machine_and_the_environment() {
        let _g = crate::segments::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // uptime is read from /proc
        if std::path::Path::new("/proc/uptime").exists() {
            let up = ex("\\k");
            assert!(!up.is_empty() && (up.ends_with('m') || up.ends_with('h')), "{up}");
            assert_eq!(roles("\\k")[0].1, Role::Uptime);
        }
        // ssh and the Python environment come from the environment
        for k in ["SSH_CONNECTION", "SSH_CLIENT", "SSH_TTY", "VIRTUAL_ENV", "VIRTUAL_ENV_PROMPT", "CONDA_DEFAULT_ENV"] {
            std::env::remove_var(k);
        }
        assert_eq!(ex("[\\z][\\y]"), "[][]");
        std::env::set_var("SSH_CONNECTION", "1.2.3.4 5 6.7.8.9 22");
        std::env::set_var("VIRTUAL_ENV", "/home/u/work/api/.venv");
        assert_eq!(ex("[\\z][\\y]"), "[ssh][api]");
        assert_eq!(roles("\\z")[0].1, Role::Ssh);
        assert_eq!(roles("\\y")[0].1, Role::PyEnv);
        std::env::remove_var("SSH_CONNECTION");
        std::env::remove_var("VIRTUAL_ENV");
        // a battery may or may not exist: the token must not fail either way
        let b = ex("\\B");
        assert!(b.is_empty() || b.ends_with('%') || b.ends_with("%+"), "{b}");
    }

    #[test]
    fn custom_segments_in_prompts() {
        let _g = crate::segments::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::segments::init(&[("kube".into(), "echo prod".into())], Some(60), &[]);
        // nothing is computed behind the tests' back
        assert_eq!(ex("[\\x{kube}]"), "[]");
        crate::segments::set_for_test("kube", "prod-cluster", "/tmp");
        assert_eq!(ex("ctx=\\x{kube}!"), "ctx=prod-cluster!");
        assert_eq!(roles("\\x{kube}")[0].1, Role::Segment(false));
        // a dangerous word turns it red, as a word of its own
        crate::segments::set_danger(&["prod".to_string()]);
        assert_eq!(roles("\\x{kube}")[0].1, Role::Danger);
        crate::segments::set_for_test("kube", "reproduce", "/tmp");
        assert_eq!(roles("\\x{kube}")[0].1, Role::Segment(false));
        crate::segments::set_danger(&[]);
        // an undefined segment is empty; without braces it is not a segment at all
        assert_eq!(ex("[\\x{nope}]"), "[]");
        assert_eq!(ex("\\x"), "\\x");
        crate::segments::init(&[], None, &[]);
    }

    #[test]
    fn the_new_tokens_are_checked_in_the_config() {
        let segs = vec!["kube".to_string()];
        let problems = |f: &str| check_format(f, false, &segs);
        assert!(problems("\\? \\E \\R \\p \\b \\S \\C \\U \\Z \\O \\N \\f \\L \\o \\y \\z \\k \\B").is_empty());
        assert!(problems("\\w \\w{3} \\x{kube}").is_empty());
        assert!(problems("\\x{nope}").iter().any(|m| m.contains("no segment called \"nope\"")));
        assert!(problems("\\x").iter().any(|m| m.contains("needs the name of a segment")));
        assert!(problems("\\x{kube").iter().any(|m| m.contains("needs the name of a segment")));
        assert!(problems("\\w{}").iter().any(|m| m.contains("\\w{N} needs a number")));
        assert!(problems("\\w{two}").iter().any(|m| m.contains("\\w{N} needs a number")));
        // the letters that are still free are still unknown
        assert!(problems("\\J").iter().any(|m| m.contains("unknown token \\J")));
    }

    #[test]
    fn splitting_lines() {
        let p = expand_prompt("top\\n\\$ ", &ctx());
        let (head, last) = split_last_line(&p);
        assert_eq!(plain(&head.unwrap()), "top");
        assert!(plain(&last).ends_with(' '));
        let (none, only) = split_last_line(&expand_prompt("one", &ctx()));
        assert!(none.is_none());
        assert_eq!(plain(&only), "one");
        // only the last two lines of a longer prompt are kept
        let (h, l) = split_last_line(&expand_prompt("a\\nb\\nc", &ctx()));
        assert_eq!((plain(&h.unwrap()), plain(&l)), ("b".to_string(), "c".to_string()));
    }

    #[test]
    fn ip_tokens_are_documented_and_use_the_net_module() {
        // \i needs no network; with \I we only check it does not block or crash
        let private = plain(&expand_prompt("\\i", &ctx()));
        assert_eq!(private, crate::net::private_ip());
        let started = std::time::Instant::now();
        let _ = expand_prompt("\\I", &ctx());
        assert!(started.elapsed() < std::time::Duration::from_millis(500), "\\I must not wait for the network");
        let help = prompt_tokens_help();
        assert!(help.contains("\\i ") && help.contains("\\I "));
        assert!(PROMPT_TOKENS.iter().any(|t| t.1 == "\\i") && PROMPT_TOKENS.iter().any(|t| t.1 == "\\I"));
    }

    #[test]
    fn git_branch_token() {
        assert_eq!(ex("(\\g)"), "(main)");
        let none = PromptCtx { cwd: "/tmp", ..Default::default() };
        assert_eq!(plain(&expand_prompt("[\\g]", &none)), "[]");
    }

    #[test]
    fn real_space_escape() {
        assert_eq!(ex("a\\_b c"), "a\u{a0}b c");
        assert_eq!(ex("\\s"), "brash"); // \s keeps its bash meaning
        // the command prompt turns them into ordinary spaces
        let cfg = crate::config::Config { bar_command: Some("a\\_b".into()), ..Default::default() };
        assert_eq!(plain(&command_prompt(&ctx(), &cfg)), "a b");
    }

    #[test]
    fn default_prompt_is_a_colored_symbol() {
        let p = default_prompt();
        assert_eq!(plain(&p), if is_root() { "# " } else { "$ " });
        assert!(matches!(p[0].role, Role::Symbol | Role::RootSymbol));
    }
}

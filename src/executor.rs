use portable_pty::{native_pty_system, CommandBuilder, PtySize};
use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::mpsc::SyncSender;

use crate::app::BrashEvent;

// ── the shell brash wraps ───────────────────────────────────────────────────

static SHELL: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// The shell every command is handed to: `[system] shell`, else `$SHELL`, else `/bin/sh`.
pub fn shell() -> String {
    SHELL.get().cloned().unwrap_or_else(env_shell)
}

fn env_shell() -> String {
    std::env::var("SHELL")
        .ok()
        // brash as the login shell: `$SHELL` is brash itself, which cannot be what it wraps
        .filter(|s| !s.is_empty() && !is_brash(s))
        .unwrap_or_else(|| "/bin/sh".to_string())
}

/// Is `path` this very program? (A shell that is brash would run brash for every command.)
pub fn is_brash(path: &str) -> bool {
    let p = std::path::Path::new(path);
    if p.file_name().is_some_and(|n| n == "brash") {
        return true;
    }
    match (p.canonicalize(), std::env::current_exe().and_then(|e| e.canonicalize())) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

fn is_executable(p: &std::path::Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    p.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// Find the program for `shell = "..."`: a path as it is, or a name searched in `path_var`
/// (a `PATH`-style list of directories).
pub fn find_shell(name: &str, path_var: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("it is empty".into());
    }
    if name.contains('/') {
        let p = std::path::Path::new(name);
        return if is_executable(p) {
            Ok(name.to_string())
        } else if p.exists() {
            Err(format!("{} is not an executable file", name))
        } else {
            Err(format!("{} does not exist", name))
        };
    }
    path_var
        .split(':')
        .filter(|d| !d.is_empty())
        .map(|d| std::path::Path::new(d).join(name))
        .find(|p| is_executable(p))
        .map(|p| p.to_string_lossy().to_string())
        .ok_or_else(|| format!("\"{}\" was not found in PATH", name))
}

/// The shell for `[system] shell` (`configured`): that one, or `$SHELL` (or `/bin/sh`) with a
/// warning if it cannot be used.
pub fn choose_shell(configured: Option<&str>) -> (String, Option<String>) {
    let fallback = env_shell();
    match configured {
        None => (fallback, None),
        Some(want) => match find_shell(want, &std::env::var("PATH").unwrap_or_default()) {
            Ok(p) if is_brash(&p) => {
                let msg = format!("brash: cannot use shell \"{}\": it is brash itself; using {}", want, fallback);
                (fallback, Some(msg))
            }
            Ok(p) => (p, None),
            Err(why) => {
                let msg = format!("brash: cannot use shell \"{}\": {}; using {}", want, why, fallback);
                (fallback, Some(msg))
            }
        },
    }
}

/// Choose the shell from `[system] shell`. Returns a warning if it cannot be used, and then
/// `$SHELL` (or `/bin/sh`) is used instead. Call it once, before anything runs a command.
pub fn init_shell(configured: Option<&str>) -> Option<String> {
    let (chosen, warning) = choose_shell(configured);
    let _ = SHELL.set(chosen);
    warning
}

/// Run the child in its own session (no controlling terminal). An interactive shell
/// otherwise tries to grab the terminal's foreground group and brash gets stopped.
pub fn detach_from_tty(c: &mut Command) -> &mut Command {
    use std::os::unix::process::CommandExt;
    unsafe {
        c.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    c
}

/// The most that is kept of what a program that is asked something prints.
const MOST_OUTPUT: usize = 64 << 20;
/// Once a program has ended, how long to wait for what is left in its pipe.
const LEFTOVERS: std::time::Duration = std::time::Duration::from_millis(50);

/// Run `c` (its standard output must be piped) in its own session and collect what it prints.
/// After `timeout` the whole process group is killed and the answer is `None`, so a program that
/// waits for something forever (a startup file that asks a question, a stuck file system) cannot
/// hold up whoever is waiting for it, nor leave helpers behind.
///
/// What the program leaves running (`something &` in a startup file) may keep the pipe open for ever: it
/// is not waited for, and it is not killed either.
pub fn output_within(c: &mut Command, timeout: std::time::Duration) -> Option<(std::process::ExitStatus, Vec<u8>)> {
    use std::io::Read;
    use std::sync::mpsc::{self, RecvTimeoutError};
    let mut child = detach_from_tty(c).spawn().ok()?;
    let mut stdout = child.stdout.take()?;
    let (tx, rx) = mpsc::channel::<Vec<u8>>();
    std::thread::spawn(move || {
        let mut buf = [0u8; 65536];
        loop {
            match stdout.read(&mut buf) {
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Ok(0) | Err(_) => break,
                // (nobody listens any more: the pipe is closed)
                Ok(n) => {
                    if tx.send(buf[..n].to_vec()).is_err() {
                        break;
                    }
                }
            }
        }
    });
    let start = std::time::Instant::now();
    let tick = std::time::Duration::from_millis(2);
    let mut out = Vec::new();
    let mut open = true;
    let mut ended = None;
    loop {
        // the end of its output is, as a rule, its own: that is what is waited for, not a clock
        if open {
            match rx.recv_timeout(if ended.is_some() { LEFTOVERS } else { tick }) {
                Ok(more) => {
                    out.extend(more);
                    out.truncate(MOST_OUTPUT);
                }
                Err(RecvTimeoutError::Disconnected) => open = false,
                Err(RecvTimeoutError::Timeout) if ended.is_some() => open = false,
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
        if ended.is_none() {
            ended = child.try_wait().ok()?;
            if ended.is_none() && !open {
                std::thread::sleep((start.elapsed() / 10).min(tick));
            }
        }
        match ended {
            Some(status) if !open || start.elapsed() >= timeout + LEFTOVERS => return Some((status, out)),
            None if start.elapsed() >= timeout => {
                // the session leader's pid is the group's: its helpers go too
                unsafe { libc::kill(-(child.id() as libc::pid_t), libc::SIGKILL) };
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            _ => {}
        }
    }
}

/// How long the shell may take to list its aliases.
const ALIAS_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

/// Alias definitions from the user's interactive shell, loaded once.
/// (Running every command through `-i` would re-run the whole rc file each time:
/// banners, slow startup. `-c` alone never reads it, so aliases would be missing.)
static ALIASES: std::sync::OnceLock<String> = std::sync::OnceLock::new();

#[derive(Clone, Copy, PartialEq, Debug)]
enum ShellKind {
    Bash,
    Zsh,
    Fish,
    Other,
}

fn shell_kind(shell: &str) -> ShellKind {
    match std::path::Path::new(shell).file_name().and_then(|n| n.to_str()).unwrap_or("") {
        "bash" => ShellKind::Bash,
        "zsh" => ShellKind::Zsh,
        "fish" => ShellKind::Fish,
        _ => ShellKind::Other,
    }
}

/// What the shell is asked (`-i -c`) to list its aliases.
///
/// plain `alias` in zsh prints `name=value` (and global aliases as normal ones); `alias -L` prints
/// re-runnable `alias ...` lines, `-g` ones included. fish's own `alias` listing is no use: it
/// mangles an apostrophe inside double quotes and leaves out aliases that have `$` or quotes. A
/// fish alias is a function, so what is asked for is the source of each function that `alias`
/// made, which is exactly what has to be defined again. The markers are there because a startup
/// file may print things of its own (and what is read here is going to be run).
fn alias_listing_command(kind: ShellKind) -> &'static str {
    match kind {
        ShellKind::Zsh => "alias -L; echo BRASH-FUNCTIONS; print -rl -- ${(k)functions}",
        ShellKind::Fish => {
            "echo BRASH-ALIASES-BEGIN; for f in (functions -n); if string match -q 'alias *' -- (functions -Dv $f)[-1]; functions $f; end; end; echo BRASH-ALIASES-END"
        }
        ShellKind::Bash => "alias; echo BRASH-FUNCTIONS; compgen -A function",
        _ => "alias",
    }
}

/// Turn the output of the shell's alias listing into definitions that `kind` can run.
fn parse_aliases(text: &str, kind: ShellKind) -> String {
    if kind == ShellKind::Fish {
        // the function definitions between the markers, as they are
        let mut inside = false;
        let mut defs = String::new();
        for line in text.lines() {
            match line {
                "BRASH-ALIASES-BEGIN" => inside = true,
                "BRASH-ALIASES-END" => break,
                _ if inside => {
                    defs.push_str(line);
                    defs.push('\n');
                }
                _ => {}
            }
        }
        return defs;
    }
    let mut defs = String::new();
    for line in text.lines() {
        if line.starts_with("alias ") {
            // bash: `alias name='...'`   zsh (`alias -L`): same   fish: `alias name 'value'`
            defs.push_str(line);
        } else if kind == ShellKind::Other
            && line.contains('=')
            && line.split('=').next().is_some_and(|n| {
                !n.is_empty() && n.chars().all(|c| c.is_alphanumeric() || "_.-".contains(c))
            })
        {
            // POSIX shells (sh, dash, ksh): `name='...'`
            defs.push_str("alias ");
            defs.push_str(line);
        } else {
            continue; // banner / noise printed by the rc file
        }
        defs.push_str("; ");
    }
    defs
}

fn load_aliases() -> String {
    let shell = shell();
    let kind = shell_kind(&shell);
    let mut c = Command::new(&shell);
    c.args(["-i", "-c", alias_listing_command(kind)])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    // a startup file that never finishes costs the aliases, not the whole session
    let started = std::time::Instant::now();
    let Some((_, out)) = output_within(&mut c, ALIAS_TIMEOUT) else {
        let _ = STATUS.set((started.elapsed(), false));
        return String::new();
    };
    let _ = STATUS.set((started.elapsed(), true));
    let text = String::from_utf8_lossy(&out);
    // (after the marker: the names of the functions of the shell, which a command run apart does not have)
    let (aliases, functions) = text.split_once("BRASH-FUNCTIONS\n").unwrap_or((&text, ""));
    let names: std::collections::HashSet<String> = functions.lines().map(str::trim).filter(|n| !n.is_empty() && !n.starts_with('_') && n.chars().all(|c| c.is_alphanumeric() || "_-.:+".contains(c))).map(String::from).collect();
    let _ = FUNCTIONS.set(names);
    parse_aliases(aliases, kind)
}

/// How long the shell took to list its aliases, and whether it did (it is given a few seconds).
static STATUS: std::sync::OnceLock<(std::time::Duration, bool)> = std::sync::OnceLock::new();
/// The functions of the interactive shell (zsh and bash): what oh-my-zsh is made of, besides aliases.
static FUNCTIONS: std::sync::OnceLock<std::collections::HashSet<String>> = std::sync::OnceLock::new();

/// Is `name` a function of your interactive shell? (False while it is still being read.)
pub fn is_shell_function(name: &str) -> bool {
    FUNCTIONS.get().is_some_and(|f| f.contains(name))
}

/// The command that "command not found" is about, in what a failed command printed.
pub fn missing_command(output: &str) -> Option<String> {
    output.lines().find_map(|line| {
        let line = line.trim();
        if let Some((_, name)) = line.split_once("command not found: ") {
            return name.split_whitespace().next().map(String::from);
        }
        let before = line.strip_suffix(": command not found")?;
        before.rsplit(": ").next().map(|n| n.trim().to_string())
    })
}

/// What `brash-doctor` says of the aliases and functions of your shell.
pub fn shell_report() -> Vec<String> {
    let shell = shell();
    let kind = shell_kind(&shell);
    // (waits for the reading, if it is still going)
    let defs = ALIASES.get_or_init(load_aliases);
    let (took, read) = STATUS.get().copied().unwrap_or_default();
    let aliases = defs.matches("alias ").count();
    let functions = FUNCTIONS.get().map_or(0, |f| f.len());
    let mut out = vec![format!("shell:      {shell} ({kind:?})")];
    if kind == ShellKind::Other {
        out.push("            only bash, zsh and fish are asked for their aliases".to_string());
    } else if read {
        out.push(format!("aliases:    {aliases} read from your startup files in {:.1}s", took.as_secs_f32()));
        if aliases == 0 {
            out.push("            none found: are they defined in a file that an interactive shell does not read?".to_string());
        }
    } else {
        out.push(format!("aliases:    NOT read: the shell did not finish its startup in {}s (a slow plugin? a question it asks?)", ALIAS_TIMEOUT.as_secs()));
        out.push("            try:  time zsh -i -c exit     (or with bash)".to_string());
    }
    if matches!(kind, ShellKind::Zsh | ShellKind::Bash) {
        out.push(format!("functions:  {functions} in your shell: they only exist with persistent_shell = 1 in [system]"));
    }
    if std::env::var_os("ZSH").is_some() || std::path::Path::new(&std::env::var("HOME").unwrap_or_default()).join(".oh-my-zsh").is_dir() {
        out.push("oh-my-zsh:  found. Its utilities (take, extract, git_current_branch...) are functions, and so are the".to_string());
        out.push("            aliases that call them (gpsup...): they work with persistent_shell = 1".to_string());
    }
    out
}

/// Start loading aliases in the background (first command waits if still running).
pub fn warm_aliases() {
    std::thread::spawn(|| {
        ALIASES.get_or_init(load_aliases);
    });
}

fn wrap_with_aliases(kind: ShellKind, aliases: &str, command: &str) -> String {
    if aliases.is_empty() {
        return command.to_string();
    }
    match kind {
        // zsh parses the whole `-c` string before running any of it, so an alias defined
        // in it would not apply to the command: `eval` parses the command afterwards
        ShellKind::Zsh => format!("{}\neval '{}'", aliases, command.replace('\'', "'\\''")),
        // fish aliases are functions, found when the command runs; it has no `shopt`
        ShellKind::Fish => format!("{}\n{}", aliases, command),
        // aliases are only expanded on lines after their definition
        _ => format!("shopt -s expand_aliases 2>/dev/null; {}\n{}", aliases, command),
    }
}

/// The aliases of the shell, and those that brash keeps.
pub(crate) fn all_aliases() -> String {
    let mut defs = ALIASES.get_or_init(load_aliases).clone();
    defs.push_str(&crate::aliases::definitions(shell_kind(&shell()) == ShellKind::Fish));
    defs
}

pub(crate) fn with_aliases(command: &str) -> String {
    wrap_with_aliases(shell_kind(&shell()), &all_aliases(), command)
}

/// The body of alias `name` in `defs` (the `alias a='x'; alias b='y'; ` text built by
/// `parse_aliases`), with its quotes taken off. None if there is no such alias.
fn alias_body(defs: &str, name: &str) -> Option<String> {
    let mut rest = defs;
    while let Some(i) = rest.find("alias ") {
        rest = &rest[i + 6..];
        let (n, after) = rest.split_once('=')?;
        let ch: Vec<char> = after.chars().collect();
        let mut body = String::new();
        let mut k = 0;
        while k < ch.len() {
            match ch[k] {
                '\'' => {
                    k += 1;
                    while k < ch.len() && ch[k] != '\'' {
                        body.push(ch[k]);
                        k += 1;
                    }
                }
                '"' => {
                    k += 1;
                    while k < ch.len() && ch[k] != '"' {
                        if ch[k] == '\\' && k + 1 < ch.len() {
                            k += 1;
                        }
                        body.push(ch[k]);
                        k += 1;
                    }
                }
                '\\' if k + 1 < ch.len() => {
                    k += 1;
                    body.push(ch[k]);
                }
                ';' => break,
                c if c.is_whitespace() => break,
                c => body.push(c),
            }
            k += 1;
        }
        if n == name {
            return Some(body);
        }
        rest = &after[after.char_indices().nth(k).map_or(after.len(), |(b, _)| b)..];
    }
    None
}

/// The names of the aliases of `defs` (the `alias a='x'; alias b='y'; ` text of `parse_aliases`).
fn names_in(defs: &str) -> Vec<String> {
    let mut out = Vec::new();
    for part in defs.split("alias ").skip(1) {
        let name: String = part.chars().take_while(|c| !c.is_whitespace() && *c != '=').collect();
        if !name.is_empty() && !name.starts_with('-') && !out.contains(&name) {
            out.push(name);
        }
    }
    out
}

/// The aliases there are (those of your shell, once read, and those of brash).
pub fn alias_names() -> Vec<String> {
    let mut names = ALIASES.get().map(|d| names_in(d)).unwrap_or_default();
    names.extend(crate::aliases::all().into_iter().map(|(n, _)| n));
    names
}

/// What the alias `name` says (brash's own first, then the shell's, once read).
pub fn alias_command(name: &str) -> Option<String> {
    crate::aliases::all().into_iter().find(|(n, _)| n == name).map(|(_, c)| c).or_else(|| ALIASES.get().and_then(|defs| alias_body(defs, name)))
}

/// Is there an alias `name`? (False while they are still being read.)
pub fn is_alias(name: &str) -> bool {
    ALIASES.get().is_some_and(|defs| alias_body(defs, name).is_some()) || crate::aliases::all().iter().any(|(n, _)| n == name)
}

/// The AI agents: programs that take the whole terminal and say how to resume their session.
const AGENTS: &[&str] = &["claude", "codex", "gemini", "qwen", "agy", "copilot", "cursor-agent", "kimi", "droid", "crush", "aider", "opencode", "opencode2", "amp"];

/// What the script `name` of `PATH` only passes on to, if that is all it does (`claude!` being
/// `exec claude --yes "$@"`): it is taken as an alias would be.
fn wrapper_command(name: &str) -> Option<String> {
    let paths = std::env::var_os("PATH")?;
    let file = std::env::split_paths(&paths).map(|dir| dir.join(name)).find(|f| f.is_file())?;
    // (a program is not read: only something as short as a wrapper is)
    if name.contains('/') || file.metadata().ok()?.len() > 2048 {
        return None;
    }
    wrapped(&std::fs::read_to_string(file).ok()?)
}

fn wrapped(script: &str) -> Option<String> {
    let mut lines = script.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#'));
    let (line, None) = (lines.next()?, lines.next()) else { return None };
    let says = line.strip_suffix("\"$@\"")?.trim();
    let says = says.strip_prefix("exec ").unwrap_or(says).trim();
    (!says.is_empty() && !says.contains(['|', ';', '&', '<', '>', '`', '$', '"', '\''])).then(|| says.to_string())
}

/// What `name` stands for: an alias, or else a script that wraps another program.
pub fn stands_for(name: &str) -> Option<String> {
    alias_command(name).or_else(|| wrapper_command(name))
}

/// `command` with its first word taken to what it stands for: aliases (fish's are functions:
/// they are not looked into) and wrapper scripts.
pub fn behind_alias(command: &str) -> String {
    behind_alias_with(&stands_for, command)
}

fn behind_alias_with(says: &dyn Fn(&str) -> Option<String>, command: &str) -> String {
    let mut line = command.trim().to_string();
    for _ in 0..5 {
        let (first, rest) = line.split_once(char::is_whitespace).unwrap_or((&line, ""));
        let Some(body) = says(first) else { break };
        // `claude='claude --x'` ends there
        let itself = body.split_whitespace().next() == Some(first);
        line = format!("{} {}", body.trim(), rest).trim_end().to_string();
        if itself {
            break;
        }
    }
    line
}

/// Is `command` (with its aliases taken out) one that opens an AI agent?
pub fn runs_agent(command: &str) -> bool {
    let line = behind_alias(command);
    // (`VAR=value` before the program)
    line.split_whitespace().find(|t| !t.contains('=') || t.starts_with('-')).is_some_and(|program| AGENTS.contains(&program))
}

/// `command` with its first word replaced by what the alias says, if that is one of brash's
/// own commands (`alias cdb='cd ~/repos'`): `cd` has to change brash's directory, which a shell
/// that only runs the alias cannot do. Anything else is left for the shell.
fn expand_builtin_alias_in(defs: &str, command: &str) -> String {
    let mut line = command.to_string();
    for _ in 0..5 {
        let trimmed = line.trim_start();
        let (first, rest) = trimmed.split_once(char::is_whitespace).unwrap_or((trimmed, ""));
        if crate::builtins::NAMES.contains(&first) {
            // it ended in one of brash's commands (and an alias was used to get there)
            return if line == command { command.to_string() } else { line };
        }
        match alias_body(defs, first) {
            Some(body) => line = format!("{} {}", body.trim(), rest).trim_end().to_string(),
            None => break,
        }
    }
    command.to_string() // it does not lead to a command of brash's: the shell runs it as it is
}

/// See `expand_builtin_alias_in`, with the aliases of the user's shell. Fish is left alone: its
/// aliases are functions.
pub fn expand_builtin_alias(command: &str) -> String {
    if shell_kind(&shell()) == ShellKind::Fish {
        return command.to_string();
    }
    expand_builtin_alias_in(&all_aliases(), command)
}

/// The path of the slave side of the terminal whose master is `fd` (null if it cannot be told). `ptsname_r` is not
/// in macOS: there the name is in a buffer of the library, which is read at once.
///
/// # Safety
/// `fd` must be an open pseudo-terminal master; the pointer is good until the next call (it points into a buffer that is
/// kept by thread on Linux, and by the library elsewhere).
#[cfg(any(target_os = "linux", target_os = "android"))]
unsafe fn pts_name(fd: libc::c_int) -> *const libc::c_char {
    thread_local! { static NAME: std::cell::RefCell<[libc::c_char; 128]> = const { std::cell::RefCell::new([0; 128]) }; }
    NAME.with(|n| {
        let mut n = n.borrow_mut();
        if libc::ptsname_r(fd, n.as_mut_ptr(), n.len()) == 0 { n.as_ptr() } else { std::ptr::null() }
    })
}

#[cfg(not(any(target_os = "linux", target_os = "android")))]
unsafe fn pts_name(fd: libc::c_int) -> *const libc::c_char {
    libc::ptsname(fd)
}

pub struct PtyHandle {
    pub master: Box<dyn portable_pty::MasterPty + Send>,
    pub writer: Box<dyn std::io::Write + Send>,
}

impl PtyHandle {
    pub fn write_input(&mut self, data: &[u8]) {
        use std::io::Write;
        let _ = self.writer.write_all(data);
    }

    /// Drop what was typed to the terminal and nobody read (an arrow key pressed while a program that does not read
    /// its input was running): it would be glued to the front of the next line the shell gets (`\E[A.` as a command).
    /// It has to be done from the slave side: from the master, a line that is waiting is not dropped.
    pub fn discard_input(&self) {
        let Some(fd) = self.master.as_raw_fd() else { return };
        // SAFETY: `fd` is the open master of this terminal; the name is read at once, before anything else asks for one
        unsafe {
            let name = pts_name(fd);
            if name.is_null() {
                return;
            }
            let slave = libc::open(name, libc::O_RDWR | libc::O_NOCTTY);
            if slave >= 0 {
                libc::tcflush(slave, libc::TCIFLUSH);
                libc::close(slave);
            }
        }
    }

    /// How the terminal of the command is set now: (lines are sent whole, what is typed is shown).
    pub fn modes(&self) -> Option<(bool, bool)> {
        let fd = self.master.as_raw_fd()?;
        // SAFETY: `termios` is plain data that `tcgetattr` fills in
        let mut t: libc::termios = unsafe { std::mem::zeroed() };
        if unsafe { libc::tcgetattr(fd, &mut t) } != 0 {
            return None;
        }
        Some((t.c_lflag & libc::ICANON != 0, t.c_lflag & libc::ECHO != 0))
    }

    /// What is typed is shown, whatever the last program left: so a program finds its terminal, and so the
    /// session knows what the line it types will look like.
    pub fn show_typed(&self) {
        let Some(fd) = self.master.as_raw_fd() else { return };
        // SAFETY: `fd` is the open master of this terminal, and `termios` plain data that `tcgetattr` fills in
        unsafe {
            let mut t: libc::termios = std::mem::zeroed();
            if libc::tcgetattr(fd, &mut t) == 0 && t.c_lflag & libc::ECHO == 0 {
                t.c_lflag |= libc::ECHO;
                libc::tcsetattr(fd, libc::TCSANOW, &t);
            }
        }
    }

    pub fn resize(&self, cols: u16, rows: u16) {
        let _ = self.master.resize(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 });
    }
}

pub fn spawn_command(
    command: &str,
    cwd: &str,
    cols: u16,
    rows: u16,
    tx: SyncSender<BrashEvent>,
) -> Result<PtyHandle, Box<dyn std::error::Error>> {
    let opened = match crate::ready::take(command, cwd, cols, rows) {
        Some(o) => o,
        None => open_pty(shell_apart(&[with_aliases(command)], cwd), cols, rows)?,
    };
    follow(opened, tx, false, BrashEvent::PtyOutput, BrashEvent::PtyExit)
}

/// A shell that waits for a line in the pipe `fifo` and runs it as `spawn_command` would. `None`: not with this shell.
pub(crate) fn open_waiting(fifo: &str, cwd: &str, cols: u16, rows: u16) -> Option<Opened> {
    let kind = shell_kind(&shell());
    let aliases = all_aliases();
    // (the variable is taken away before the line runs, and the clock of the shell begins then)
    let script = match kind {
        ShellKind::Bash | ShellKind::Zsh => {
            let first = if kind == ShellKind::Bash && !aliases.is_empty() { "shopt -s expand_aliases 2>/dev/null; " } else { "" };
            format!("{first}{aliases} IFS= read -r -d '' __brash_line <\"$1\"; shift; SECONDS=0; eval \"unset __brash_line; $__brash_line\"")
        }
        ShellKind::Fish => format!("{aliases}\nread --null --global __brash_line <$argv[1]; set -e argv; eval \"set -eg __brash_line; $__brash_line\""),
        _ => return None,
    };
    let mut args = vec![script];
    if kind != ShellKind::Fish {
        args.push(shell()); // `$0`
    }
    args.push(fifo.to_string());
    open_pty(shell_apart(&args, cwd), cols, rows).ok()
}

/// The shell with `-c` and these arguments, as every command that is not of the shell that stays has it.
fn shell_apart(args: &[String], cwd: &str) -> CommandBuilder {
    let shell = shell();
    let mut cmd = CommandBuilder::new(&shell);
    cmd.arg("-c");
    for a in args {
        cmd.arg(a);
    }
    cmd.cwd(cwd);
    for (k, v) in std::env::vars() {
        cmd.env(k, v);
    }
    // programs that look at $SHELL see the shell brash is wrapping
    cmd.env("SHELL", &shell);
    // No pagers: the PTY looks like a terminal, so git/systemd/aws/gh would launch
    // `less` and wait for a key. Print straight to the output instead.
    for (k, v) in [
        ("PAGER", "cat"),
        ("GIT_PAGER", "cat"),
        ("SYSTEMD_PAGER", "cat"),
        ("AWS_PAGER", ""),
        ("GH_PAGER", "cat"),
        ("PSQL_PAGER", "cat"),
        ("MANPAGER", "cat"),
        ("BAT_PAGER", ""),
        ("DELTA_PAGER", "cat"),
    ] {
        cmd.env(k, v);
    }
    cmd
}

/// The shell that stays (`persistent_shell`, see `session`).
pub fn spawn_shell(args: &[String], variables: &[(&str, String)], cwd: &str, cols: u16, rows: u16, tx: SyncSender<BrashEvent>) -> Result<PtyHandle, Box<dyn std::error::Error>> {
    let shell = shell();
    let mut cmd = CommandBuilder::new(&shell);
    for a in args {
        cmd.arg(a);
    }
    cmd.cwd(cwd);
    for (k, v) in std::env::vars() {
        cmd.env(k, v);
    }
    cmd.env("SHELL", &shell);
    for (name, value) in variables {
        cmd.env(name, value);
    }
    follow(open_pty(cmd, cols, rows)?, tx, true, BrashEvent::ShellOutput, BrashEvent::ShellExit)
}

/// How many readings without a wait are a flood.
const FLOOD: usize = 20;

/// A program in a pseudo-terminal of its own that nobody reads yet.
pub(crate) struct Opened {
    master: Option<Box<dyn portable_pty::MasterPty + Send>>,
    pub(crate) child: Option<Box<dyn portable_pty::Child + Send + Sync>>,
}

impl Opened {
    /// Is it still there?
    pub(crate) fn waits(&mut self) -> bool {
        self.child.as_mut().is_some_and(|c| matches!(c.try_wait(), Ok(None)))
    }

    pub(crate) fn resize(&self, cols: u16, rows: u16) {
        if let Some(m) = &self.master {
            let _ = m.resize(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 });
        }
    }

    #[cfg(test)]
    pub(crate) fn reader(&self) -> Option<Box<dyn Read + Send>> {
        self.master.as_ref()?.try_clone_reader().ok()
    }

    pub(crate) fn taken(&mut self) -> Opened {
        Opened { master: self.master.take(), child: self.child.take() }
    }
}

#[cfg(test)]
pub(crate) fn open_apart(command: &str, cwd: &str, cols: u16, rows: u16) -> Opened {
    open_pty(shell_apart(&[with_aliases(command)], cwd), cols, rows).unwrap()
}

fn open_pty(cmd: CommandBuilder, cols: u16, rows: u16) -> Result<Opened, Box<dyn std::error::Error>> {
    let pair = native_pty_system().openpty(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 })?;
    let child = pair.slave.spawn_command(cmd)?;
    Ok(Opened { master: Some(pair.master), child: Some(child) })
}

/// What `opened` prints, and how it ends, arrive as events.
/// `apart`: it ends when the process does, even if others it left (jobs) still have the terminal.
fn follow(
    opened: Opened,
    tx: SyncSender<BrashEvent>,
    apart: bool,
    output: fn(Vec<u8>) -> BrashEvent,
    exit: fn(u32) -> BrashEvent,
) -> Result<PtyHandle, Box<dyn std::error::Error>> {
    let (Some(master), Some(mut child)) = (opened.master, opened.child) else { return Err("there is no terminal".into()) };
    let reader = master.try_clone_reader()?;
    let writer = master.take_writer()?;

    let mut wait = move || child.wait().map(|s| pty_exit_code(&s)).unwrap_or(1);
    let read = move |tx: &SyncSender<BrashEvent>| {
        let mut reader = reader;
        let mut buf = vec![0u8; 65536];
        let mut in_a_row = 0;
        loop {
            // A flood read as it comes is read in crumbs (60 bytes each), and the program waits for every one: a
            // breath between two readings lets it write more, and all of it takes less. Never for what comes alone.
            if in_a_row > FLOOD {
                std::thread::sleep(std::time::Duration::from_micros(30));
            }
            let asked = std::time::Instant::now();
            match reader.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    in_a_row = if asked.elapsed() < std::time::Duration::from_millis(1) { in_a_row + 1 } else { 0 };
                    tx.send(output(buf[..n].to_vec())).ok();
                    crate::wake::wake();
                }
            }
        }
    };
    if apart {
        let output_tx = tx.clone();
        std::thread::spawn(move || read(&output_tx));
        std::thread::spawn(move || {
            let code = wait();
            // what it said last is on its way
            std::thread::sleep(std::time::Duration::from_millis(100));
            tx.send(exit(code)).ok();
            crate::wake::wake();
        });
    } else {
        std::thread::spawn(move || {
            read(&tx);
            tx.send(exit(wait())).ok();
            crate::wake::wake();
        });
    }

    Ok(PtyHandle { master, writer })
}

/// The exit status of a command run in the pseudo-terminal, as a shell reports it: the code, or
/// 128 + the number of the signal that killed it (130 for Ctrl+C). The pseudo-terminal library
/// says 1 for any death by signal, and keeps only the name of the signal.
fn pty_exit_code(status: &portable_pty::ExitStatus) -> u32 {
    if status.success() {
        return 0;
    }
    // "Terminated by Interrupt": the name that `strsignal` gave, so it is found by asking it back
    let text = status.to_string();
    if let Some(name) = text.strip_prefix("Terminated by ") {
        for n in 1..=64 {
            let known = unsafe { libc::strsignal(n) };
            if !known.is_null() && unsafe { std::ffi::CStr::from_ptr(known) }.to_string_lossy() == name {
                return 128 + n as u32;
            }
        }
    }
    status.exit_code()
}

/// While a program has the real terminal, Ctrl+C and Ctrl+\ are signals sent to it and to brash
/// alike: they are for the program, and brash lets them go by. With a handler that does nothing
/// and not by ignoring them, because an ignored signal stays ignored in the programs brash starts.
pub(crate) struct KeysAreForTheProgram([(libc::c_int, libc::sigaction); 2]);

extern "C" fn let_it_go_by(_: libc::c_int) {}

impl KeysAreForTheProgram {
    pub(crate) fn new() -> Self {
        Self([libc::SIGINT, libc::SIGQUIT].map(|signal| unsafe {
            let mut old: libc::sigaction = std::mem::zeroed();
            libc::sigaction(signal, std::ptr::null(), &mut old);
            // one that was already ignored when brash started stays that way
            if old.sa_sigaction != libc::SIG_IGN {
                let mut new: libc::sigaction = std::mem::zeroed();
                new.sa_sigaction = let_it_go_by as extern "C" fn(libc::c_int) as libc::sighandler_t;
                new.sa_flags = libc::SA_RESTART;
                libc::sigemptyset(&mut new.sa_mask);
                libc::sigaction(signal, &new, std::ptr::null_mut());
            }
            (signal, old)
        }))
    }
}

impl Drop for KeysAreForTheProgram {
    fn drop(&mut self) {
        for (signal, old) in &self.0 {
            unsafe { libc::sigaction(*signal, old, std::ptr::null_mut()) };
        }
    }
}

pub fn run_passthrough(command: &str, cwd: &str) -> i32 {
    use crossterm::{cursor, execute};
    use std::io;

    // the program has its own idea of pasting (and marks nothing if it does not know of it)
    execute!(io::stdout(), crossterm::event::DisableBracketedPaste, crossterm::event::DisableFocusChange).ok();
    crossterm::terminal::disable_raw_mode().ok();
    execute!(io::stdout(), cursor::Show, crossterm::style::Print("\r\n")).ok();

    let shell = shell();
    let keys = KeysAreForTheProgram::new();
    let exit_code = Command::new(&shell)
        .arg("-c")
        .arg(with_aliases(command))
        .current_dir(cwd)
        .env("SHELL", &shell)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status()
        .map(|s| {
            use std::os::unix::process::ExitStatusExt;
            // a program killed by a signal did not succeed: 128 + its number, as a shell says
            s.code().or_else(|| s.signal().map(|n| 128 + n)).unwrap_or(1)
        })
        .unwrap_or(1);
    drop(keys);

    print!("\r\n");
    crossterm::terminal::enable_raw_mode().ok();
    execute!(io::stdout(), crossterm::event::EnableBracketedPaste, crossterm::event::EnableFocusChange).ok();

    exit_code
}

/// `ssh host command`, with no terminal asked for there (`-t`): it only prints, as any other command, and
/// what it prints has to be kept (of a program that is given the terminal, nothing is). When in doubt, no.
fn ssh_runs_a_command(cmd: &str) -> bool {
    let mut toks = cmd.split_whitespace();
    if toks.next() != Some("ssh") {
        return false;
    }
    let mut host = false;
    while let Some(t) = toks.next() {
        if let Some(short) = t.strip_prefix('-') {
            // (ssh takes options after the host too)
            for (i, c) in short.char_indices() {
                if matches!(c, 't' | 'N' | 'f') {
                    return false;
                }
                if "BbcDEeFIiJLlmOoPpQRSWw".contains(c) {
                    let joined = &short[i + 1..];
                    let value = if joined.is_empty() { toks.next().unwrap_or("") } else { joined };
                    // a value of several words is not followed here
                    if value.contains(['"', '\'', '\\']) || (c == 'o' && value.to_ascii_lowercase().starts_with("requesttty")) {
                        return false;
                    }
                    break;
                }
            }
        } else if host {
            // `ssh host; ls`, `ssh host | tee log`, `ssh host 2>/dev/null`: that is no command for the host
            let after_number = t.trim_start_matches(|c: char| c.is_ascii_digit());
            return !t.starts_with([';', '&', '|', '<', '>', '#']) && !after_number.starts_with(['<', '>']);
        } else if t.contains([';', '&', '|', '<', '>']) {
            return false;
        } else {
            host = true;
        }
    }
    false
}

/// A program that takes the terminal when it is alone, but not as it is called here: `python3 script.py`, `bash -c ...`,
/// `docker run` without `-t`, `psql -c ...`. It is a command as any other. When in doubt, no.
fn only_prints(cmd: &str) -> bool {
    // its words, up to a `;`, a `|`, a `<`...
    let mut words: Vec<&str> = Vec::new();
    for t in cmd.split_whitespace() {
        let end = t.find([';', '&', '|', '<', '>']).unwrap_or(t.len());
        if end > 0 && !(end < t.len() && t[..end].bytes().all(|b| b.is_ascii_digit())) {
            words.push(&t[..end]);
        }
        if end < t.len() {
            break;
        }
    }
    let Some((&program, args)) = words.split_first() else { return false };
    if matches!(args, ["--version" | "--help"]) {
        return !matches!(program, "git" | "man");
    }
    // `-abc`: some options in one word
    let letters = |t: &str| t.strip_prefix('-').filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphabetic())).unwrap_or("").to_string();
    let has = |names: &[&str]| args.iter().any(|a| names.iter().any(|n| a == n || (n.starts_with("--") && a.strip_prefix(n).is_some_and(|r| r.starts_with('=')))));
    // is what comes after `-c` something that takes the terminal? (`bash -c bash`, `su -c vim`)
    let takes_it = |flag: &str| {
        let at = cmd.split_whitespace().position(|t| t == flag || (flag == "-c" && letters(t).ends_with('c')));
        at.is_some_and(|i| needs_passthrough(cmd.split_whitespace().skip(i + 1).collect::<Vec<_>>().join(" ").trim_matches(['"', '\''])))
    };
    // the first word that is no option, of a program where `with_value` take the word after them
    let file = |with_value: &[&str]| {
        let mut skip = false;
        args.iter().any(|a| {
            if std::mem::take(&mut skip) {
                return false;
            }
            skip = with_value.contains(a);
            !skip && !a.starts_with(['-', '+'])
        })
    };
    match program {
        "bash" | "sh" | "zsh" | "fish" | "ksh" | "tcsh" | "csh" | "dash" | "nu" | "nushell" => {
            for (i, a) in args.iter().enumerate() {
                let short = letters(a);
                if *a == "-" || short.contains(['i', 's']) || *a == "--interactive" {
                    return false;
                }
                if short.contains('c') || *a == "--command" {
                    return !takes_it(if short.is_empty() { a } else { "-c" });
                }
                if !a.starts_with(['-', '+']) && !(i > 0 && matches!(args[i - 1], "-o" | "+o" | "-O" | "+O" | "--rcfile" | "--init-file" | "-C" | "--init-command" | "--config" | "--env-config")) {
                    return true; // a script
                }
            }
            false
        }
        p if p.starts_with("python") => {
            for (i, a) in args.iter().enumerate() {
                if i > 0 && matches!(args[i - 1], "-W" | "-X") {
                    continue;
                }
                let short = letters(a);
                if *a == "-" || (short.contains('i') && !short.starts_with(['W', 'X', 'm'])) {
                    return false;
                }
                if short.ends_with('m') {
                    return args.get(i + 1).is_some_and(|m| !matches!(*m, "pdb" | "ipdb" | "pudb" | "code" | "asyncio" | "IPython" | "ptpython" | "bpython"));
                }
                if short.ends_with(['c', 'V']) || !a.starts_with('-') {
                    return true;
                }
            }
            false
        }
        "lua" | "luajit" => !has(&["-i", "-"]) && (has(&["-e", "-v"]) || file(&["-e", "-l"])),
        "julia" => !has(&["-i", "-"]) && (has(&["-e", "-E", "--eval", "--print"]) || file(&["-L", "-J", "-p", "-t", "-C", "-H", "--load", "--sysimage", "--procs", "--threads", "--project"])),
        "docker" | "podman" | "kubectl" | "docker-compose" => {
            let compose = program == "docker-compose" || args.first() == Some(&"compose");
            let verb = if program != "docker-compose" && compose { args.get(1) } else { args.first() };
            if !matches!(verb, Some(&("run" | "exec"))) {
                return false;
            }
            if compose {
                // (these ask for a terminal by themselves)
                return has(&["-T", "--no-TTY", "--no-tty", "-d", "--detach"]);
            }
            // (one that is for the program inside counts too: when in doubt, it takes the terminal)
            !has(&["--tty"]) && !args.iter().any(|a| letters(a).contains('t'))
        }
        "psql" => has(&["-c", "-f", "-l", "--command", "--file", "--list"]),
        "mysql" => has(&["-e", "--execute"]),
        "mongosh" | "mongo" => has(&["--eval"]) && !has(&["--shell"]),
        // `sqlite3 data.db "select 1"`
        "sqlite3" => args.len() > 1 && args.iter().all(|a| !a.starts_with('-') || matches!(*a, "-json" | "-csv" | "-header" | "-column" | "-readonly" | "-batch" | "-line" | "-list" | "-markdown" | "-table" | "-box")) && args.iter().filter(|a| !a.starts_with('-')).count() > 1,
        "su" => has(&["-c", "--command"]) && !takes_it("-c") && !takes_it("--command"),
        _ => false,
    }
}

/// `git commit` without a message, `git add -p`, ... open an editor or prompt.
fn git_interactive(cmd: &str) -> bool {
    let toks: Vec<&str> = cmd.split_whitespace().collect();
    if toks.first() != Some(&"git") {
        return false;
    }
    let Some(sub) = toks.iter().skip(1).find(|t| !t.starts_with('-')) else { return false };
    let has = |f: &[&str]| toks.iter().any(|t| f.iter().any(|x| t == x || t.starts_with(&format!("{x}="))));
    match *sub {
        "commit" => {
            // -m / -am / -m"msg" : a short-flag cluster containing `m` carries a message
            let short_m = toks.iter().any(|t| {
                t.starts_with('-') && !t.starts_with("--") && t[1..].chars().all(|c| c.is_ascii_alphabetic() || c == '"' || c == '\'')
                    && t[1..].contains('m')
            });
            !short_m && !has(&["--message", "-F", "--file", "-C", "--reuse-message", "--no-edit"])
        }
        "add" | "checkout" | "restore" | "reset" | "stash" => has(&["-p", "--patch", "-i", "--interactive"]),
        _ => false,
    }
}

/// Does `command` write through a pager when it is long (`git log`, `git diff`...)? It is no
/// full-screen program: only if the pager takes the screen (what is long) does it have it.
pub fn pages(command: &str) -> bool {
    let toks: Vec<&str> = command.split_whitespace().collect();
    if toks.first() != Some(&"git") {
        return false;
    }
    // (after the options of `git` itself: `-C dir`, `-c key=value`)
    let mut i = 1;
    while i < toks.len() && toks[i].starts_with('-') {
        i += if matches!(toks[i], "-C" | "-c") { 2 } else { 1 };
    }
    matches!(toks.get(i).map(|t| t.trim_end_matches([';', '&', '|'])), Some("log" | "diff" | "show" | "blame" | "reflog"))
}

fn needs_passthrough_base(command: &str) -> bool {
    use regex::Regex;
    use std::sync::OnceLock;

    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(concat!(
            r"^(vi|vim?|nvim|n?vi|emacs?|nano|pico|micro|joe|mcedit|helix|hx|kakoune|kak|amp)\b|",
            r"^(htop|top|btop|atop|bpytop|gotop)\b|",
            r"^(less|more|most|bat|delta)\b|",
            r"^(man|info|pinfo)\b|",
            r"^(fzf|sk|peco|percol|zoxide|fzy)\b|",
            r"^(bash|sh|zsh|fish|ksh|tcsh|csh|dash|nushell|nu)\b|",
            r"^(python[23]?|ipython|bpython|ptpython|ptipython)\b|",
            r"^(irb|pry|iex|erl|ghci|ocaml|utop|lua|luajit)\b|",
            r"^(psql|mysql|sqlite3|pgcli|mycli|litecli|usql)\b|",
            r"^(ssh|telnet|mosh|nc)\b|",
            r"^(docker (run|exec)|kubectl exec|podman (run|exec))\b|",
            r"^(ncdu|ranger|nnn|lf|yazi|vifm|mc)\b|",
            r"^(tmux|screen|byobu|zellij)\b|",
            r"^(watch)\b|",
            r"^(su|login|newgrp|sg|passwd|chsh|chfn|visudo|sudoedit|machinectl|chroot|nsenter)\b|",
            r"^(ftp|sftp|gdb|lldb|mutt|neomutt|irssi|weechat|tig|lazygit|btm|glances|nmtui|cfdisk)\b|",
            // AI agents and other full-screen TUIs
            r"^(claude|codex|gemini|qwen|agy|copilot|cursor-agent|kimi|droid|crush|aider|opencode2?|amp|k9s|lazydocker|nvtop|iotop|iftop|nethogs|bmon|cmus|ncmpcpp|newsboat|calcurse|alsamixer|pulsemixer|gdu|broot|xplr|joshuto|zenith|vimdiff|view|rvim|ex|ed|ne|jed)\b|",
            // more REPLs / database clients
            r"^(redis-cli|mongosh|mongo|cqlsh|clickhouse-client|sqlcmd|duckdb|R|julia|scala|clj|lein|bc|dc|octave|gnuplot|maxima|sbcl|swipl|racket|guile|ts-node|php -a|perl -de0)\b|",
            // commands that open an editor or ask step by step
            r"^(crontab -e|kubectl (edit|attach)|systemctl edit|docker (compose |-compose )?(exec|run|attach|login)|docker-compose (exec|run)|ssh-keygen|ssh-copy-id|ssh-add|gh auth login|aws configure|az login|gcloud auth login|npm (init|login|adduser)|yarn init|gpg --(gen-key|full-gen-key|edit-key))\b|",
            r"^(git (stash show|rebase -i))\b"
        )).unwrap()
    });

    let cmd = command.trim();
    if ssh_runs_a_command(cmd) || only_prints(cmd) {
        return false;
    }
    if re.is_match(cmd) || git_interactive(cmd) {
        return true;
    }

    // node|deno|bun is interactive unless given a script (JS lookahead `(?! .+\.js)`)
    static JS_RE: OnceLock<Regex> = OnceLock::new();
    let js = JS_RE.get_or_init(|| Regex::new(r"^(node|deno|bun)\b").unwrap());
    if js.is_match(cmd) {
        let rest = &cmd[js.find(cmd).unwrap().end()..];
        // `.+\.js` after a space: at least one char before ".js"
        let args = rest.strip_prefix(' ').unwrap_or("");
        let has_script = rest.starts_with(' ') && args.find(".js").is_some_and(|i| i > 0);
        return !has_script;
    }
    false
}

/// `s` as one word for a shell: in single quotes, with each `'` closed, escaped and reopened.
pub fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// What follows `sudo`/`doas`, past their options: where the program is in `toks` (`None` if
/// there is none). `Err` if it is a shell that is asked for (`-i`, `-s`).
fn after_sudo(toks: &[&str]) -> Result<Option<usize>, ()> {
    let mut i = 0;
    while i < toks.len() {
        let t = toks[i];
        if let Some(long) = t.strip_prefix("--") {
            if matches!(long, "login" | "shell") {
                return Err(());
            }
            // long options that take a separate argument
            if !long.contains('=') && matches!(long, "user" | "group" | "host" | "prompt" | "chdir" | "chroot" | "role" | "type" | "close-from" | "command-timeout" | "other-user") {
                i += 1;
            }
        } else if let Some(short) = t.strip_prefix('-') {
            if short.is_empty() {
                break;
            }
            let chars: Vec<char> = short.chars().collect();
            for (k, c) in chars.iter().enumerate() {
                if matches!(c, 'i' | 's') {
                    return Err(()); // login shell / shell
                }
                if "ugGhpCDRTUrt".contains(*c) {
                    if k + 1 == chars.len() {
                        i += 1; // argument is the next token
                    }
                    break;
                }
            }
        } else if t.contains('=') && !t.starts_with('=') {
            // VAR=value assignment before the command
        } else {
            return Ok(Some(i));
        }
        i += 1;
    }
    Ok(None)
}

/// Does `command` need the real terminal? Looks through `sudo`/`doas` wrappers, so
/// `sudo su`, `sudo -i`, `sudo -u bob bash` or `sudo vim x` all count as interactive.
pub fn needs_passthrough(command: &str) -> bool {
    let cmd = command.trim();
    let mut toks = cmd.split_whitespace();
    match toks.next() {
        Some("sudo") | Some("doas") => {}
        _ => return needs_passthrough_base(cmd),
    }
    let toks: Vec<&str> = toks.collect();
    match after_sudo(&toks) {
        Err(()) => true,
        Ok(Some(i)) => needs_passthrough_base(&toks[i..].join(" ")),
        Ok(None) => false,
    }
}

/// The user whose shell `command` opens inside this terminal (`su`, `sudo su`, `sudo -i`, `sudo -u bob -s`, `login bob`), if it
/// is that: not a command that is run as someone else (`sudo ls`, `su -c ls`).
pub fn nested_shell(command: &str) -> Option<String> {
    let toks: Vec<&str> = command.split_whitespace().collect();
    let mut i = toks.iter().position(|t| !t.contains('=') || t.starts_with('='))?;
    let mut user = "root".to_string();
    let mut sudo = false;
    let mut flags_shell = false;
    if matches!(toks[i], "sudo" | "doas") {
        sudo = true;
        i += 1;
        while i < toks.len() {
            let t = toks[i];
            if let Some(v) = t.strip_prefix("--user=") {
                user = v.to_string();
            } else if t == "--user" || t == "-u" {
                i += 1;
                if let Some(v) = toks.get(i) {
                    user = (*v).to_string();
                }
            } else if t == "--login" || t == "--shell" {
                flags_shell = true;
            } else if t.starts_with("--") {
            } else if let Some(short) = t.strip_prefix('-').filter(|s| !s.is_empty()) {
                if short.chars().all(|c| matches!(c, 'i' | 's' | 'H' | 'E' | 'n' | 'k' | 'S')) {
                    flags_shell |= short.contains(['i', 's']);
                } else {
                    return None;
                }
            } else if t.contains('=') {
            } else {
                break;
            }
            i += 1;
        }
        if i >= toks.len() {
            return flags_shell.then_some(user);
        }
    }
    let program = toks[i].rsplit('/').next()?;
    let rest = &toks[i + 1..];
    if rest.iter().any(|t| *t == "-c" || *t == "--command" || t.starts_with("--command=")) {
        return None;
    }
    let operands: Vec<&&str> = rest.iter().filter(|t| !t.starts_with('-') || **t == "-").collect();
    match program {
        "su" => {
            if let Some(u) = operands.iter().find(|t| ***t != "-") {
                user = (**u).to_string();
            }
            Some(user)
        }
        "login" => Some(operands.first().map_or(user, |u| (**u).to_string())),
        "bash" | "zsh" | "fish" | "sh" | "dash" | "ksh" if sudo && operands.is_empty() => Some(user),
        _ => None,
    }
}

/// The name of the program a command line runs first, without its directory: past `VAR=value`
/// and `sudo`/`doas`. `None` if there is no program.
pub fn program_name(command: &str) -> Option<&str> {
    let toks: Vec<&str> = command.split_whitespace().collect();
    let mut i = toks.iter().position(|t| !t.contains('=') || t.starts_with('='))?;
    if matches!(toks[i], "sudo" | "doas") {
        // (`sudo -i` runs no program of its own: it is sudo that is shown)
        if let Ok(Some(k)) = after_sudo(&toks[i + 1..]) {
            i += 1 + k;
        }
    }
    let word = toks[i].trim_end_matches([';', '&', '|']);
    word.rsplit('/').next().filter(|n| !n.is_empty())
}

#[cfg(test)]
mod shell_tests {
    #[test]
    fn a_shell_of_another_user_is_told_from_a_command_run_as_one() {
        for (c, u) in [("su", "root"), ("su -", "root"), ("su - bob", "bob"), ("sudo su", "root"), ("sudo su -", "root"), ("sudo -i", "root"), ("sudo -s", "root"), ("sudo -u bob -i", "bob"), ("sudo -u bob bash", "bob"), ("sudo bash", "root"), ("login bob", "bob")] {
            assert_eq!(nested_shell(c).as_deref(), Some(u), "{c}");
        }
        for c in ["ls", "sudo ls", "sudo vim /etc/hosts", "su -c ls", "sudo bash script.sh", "bash", "sudo -u bob make"] {
            assert_eq!(nested_shell(c), None, "{c}");
        }
    }

    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn dir(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("brash-shell-{}-{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn fake(d: &std::path::Path, name: &str, mode: u32) -> String {
        let p = d.join(name);
        std::fs::write(&p, "#!/bin/sh\nexec /bin/sh \"$@\"\n").unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(mode)).unwrap();
        p.to_string_lossy().to_string()
    }

    /// Real round trip per installed shell: rc file -> alias listing -> wrapped command.
    #[test]
    fn aliases_work_in_every_installed_shell() {
        let rc = [
            ("bash", "alias hi='echo hello'\nalias ls='echo aliased'\nalias q='echo \"it'\\''s\"'\n"),
            ("zsh", "alias hi='echo hello'\nalias ls='echo aliased'\nalias q='echo \"it'\\''s\"'\nalias -g G='| tr a-z A-Z'\necho NOISE=1\n"),
            (
                "fish",
                "echo NOISE=1\nalias hi 'echo hello'\nalias ls 'echo aliased'\nalias q \"echo \\\"it's\\\"\"\nalias v 'echo \"$HOME\" \\'x y\\''\nfunction plain; echo not-an-alias; end\n",
            ),
        ];
        for (name, rcfile) in rc {
            let Ok(shell) = find_shell(name, &std::env::var("PATH").unwrap_or_default()) else {
                eprintln!("skipping {}: not installed", name);
                continue;
            };
            let home = dir(name);
            let (rcname, env_key, env_val) = match name {
                "bash" => (".bashrc", "HOME", home.clone()),
                "zsh" => (".zshrc", "ZDOTDIR", home.clone()),
                _ => ("fish/config.fish", "XDG_CONFIG_HOME", home.clone()),
            };
            let rcpath = home.join(rcname);
            std::fs::create_dir_all(rcpath.parent().unwrap()).unwrap();
            std::fs::write(&rcpath, rcfile).unwrap();
            let kind = shell_kind(&shell);
            let list = Command::new(&shell)
                .args(["-i", "-c", alias_listing_command(kind)])
                .env(env_key, &env_val)
                .env("HOME", &home)
                .stdin(Stdio::null())
                .stderr(Stdio::null())
                .output()
                .unwrap();
            let aliases = parse_aliases(&String::from_utf8_lossy(&list.stdout), kind);
            assert!(!aliases.contains("NOISE"), "{}: rc noise taken as alias: {}", name, aliases);
            let v_out = format!("{} x y", home.display());
            let mut cmds = vec![("hi", "hello"), ("q", "it's"), ("hi 'a b'", "hello a b")];
            if kind == ShellKind::Fish {
                assert!(!aliases.contains("not-an-alias"), "a function that is no alias was taken: {aliases}");
                // an alias with `$` and quotes (the listing of `alias` leaves it out), and a
                // function that is not an alias is not taken for one
                cmds.push(("v", v_out.as_str()));
            }
            if kind == ShellKind::Zsh {
                cmds.push(("echo abc G", "ABC"));
            }
            // an alias of an existing command fails silently when not expanded: the real
            // `ls` runs instead (`ls='ls --color=tty'` in the bug report). `echo` stands in for
            // the options, which differ between GNU and BSD `ls`
            let out = Command::new(&shell)
                .arg("-c")
                .arg(wrap_with_aliases(kind, &aliases, "ls -d /"))
                .output()
                .unwrap();
            assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "aliased -d /", "{}: ls alias not expanded", name);
            for (cmd, want) in cmds {
                let out = Command::new(&shell)
                    .arg("-c")
                    .arg(wrap_with_aliases(kind, &aliases, cmd))
                    .env("HOME", &home)
                    .output()
                    .unwrap();
                assert_eq!(
                    String::from_utf8_lossy(&out.stdout).trim(),
                    want,
                    "{}: `{}` (stderr: {})",
                    name,
                    cmd,
                    String::from_utf8_lossy(&out.stderr)
                );
            }
        }
    }

    #[test]
    fn a_shell_can_be_a_path_or_a_name_in_path() {
        let d = dir("find");
        let sh = fake(&d, "myshell", 0o755);
        fake(&d, "plain-file", 0o644);
        // a path is taken as it is
        assert_eq!(find_shell(&sh, ""), Ok(sh.clone()));
        // a name is searched in the directories of PATH, in order
        let other = dir("other");
        let path = format!("{}:{}:", other.display(), d.display());
        assert_eq!(find_shell("myshell", &path), Ok(sh.clone()));
        let first = fake(&other, "myshell", 0o755);
        assert_eq!(find_shell("myshell", &path), Ok(first)); // the first directory wins
        // things that cannot be a shell say why
        assert!(find_shell("plain-file", &path).unwrap_err().contains("not found"));
        assert!(find_shell(&format!("{}/plain-file", d.display()), "").unwrap_err().contains("not an executable"));
        assert!(find_shell("/no/such/shell", "").unwrap_err().contains("does not exist"));
        assert!(find_shell("nosuchshell", &path).unwrap_err().contains("not found in PATH"));
        assert!(find_shell("  ", &path).is_err());
        // a directory is not a shell either
        assert!(find_shell(&d.to_string_lossy(), "").is_err());
        let _ = std::fs::remove_dir_all(&d);
        let _ = std::fs::remove_dir_all(&other);
    }

    #[test]
    fn the_real_system_shell_is_found() {
        assert!(find_shell("sh", &std::env::var("PATH").unwrap_or_default()).is_ok());
    }
}

#[cfg(test)]
mod tests {
    use super::{missing_command, names_in};

    #[test]
    fn the_names_of_the_aliases() {
        assert_eq!(names_in("alias gst='git status'; alias ll='ls -lah'; alias -- -='cd -'; alias gst='x'; "), vec!["gst", "ll"]);
        assert!(names_in("").is_empty());
    }

    #[test]
    fn the_command_that_was_not_found() {
        assert_eq!(missing_command("(eval):1: command not found: take"), Some("take".into()));
        assert_eq!(missing_command("zsh:1: command not found: gpsup extra"), Some("gpsup".into()));
        assert_eq!(missing_command("bash: line 1: take: command not found"), Some("take".into()));
        assert_eq!(missing_command("take: command not found"), Some("take".into()));
        assert_eq!(missing_command("some other error"), None);
    }

    #[test]
    fn a_script_that_only_passes_on_is_read_as_an_alias() {
        let w = super::wrapped;
        assert_eq!(w("#!/bin/bash\n# managed\nexec claude --yes \"$@\"\n").as_deref(), Some("claude --yes"));
        assert_eq!(w("qwen -y \"$@\"").as_deref(), Some("qwen -y"));
        assert_eq!(w("#!/bin/sh\ncd /x\nexec claude \"$@\""), None);
        assert_eq!(w("#!/bin/sh\nexec claude --x \"$HOME\" \"$@\""), None);
        assert_eq!(w("#!/bin/sh\necho hello"), None);
    }

    #[test]
    fn an_alias_of_a_builtin_is_expanded_for_brash() {
        use super::expand_builtin_alias_in;
        let says = |n: &str| match n {
            "cc" => Some("claude --dangerously-skip-permissions".to_string()),
            "c2" => Some("cc --model opus".to_string()),
            "claude" => Some("claude --verbose".to_string()),
            _ => None,
        };
        assert_eq!(super::behind_alias_with(&says, "c2 hello"), "claude --verbose --dangerously-skip-permissions --model opus hello");
        let defs = "alias cdb='cd ~/repos'; alias ll='ls -l'; alias it='it'\\''s'; alias up='cdb ..'; alias q=\"cd 'a b'\"; ";
        assert_eq!(expand_builtin_alias_in(defs, "cdb"), "cd ~/repos");
        assert_eq!(expand_builtin_alias_in(defs, "cdb && ls"), "cd ~/repos && ls");
        assert_eq!(expand_builtin_alias_in(defs, "up"), "cd ~/repos ..");
        assert_eq!(expand_builtin_alias_in(defs, "q"), "cd 'a b'");
        // not a builtin: the shell deals with it
        assert_eq!(expand_builtin_alias_in(defs, "ll -a"), "ll -a");
        assert_eq!(expand_builtin_alias_in(defs, "cd /tmp"), "cd /tmp");
        assert_eq!(expand_builtin_alias_in(defs, "nothing"), "nothing");
    }

    use super::needs_passthrough as p;

    #[test]
    fn interactive() {
        for c in ["su", "su -", "su - root", "sudo su", "sudo su -", "sudo -i", "sudo -s", "sudo -u bob bash",
                  "sudo -u bob -i", "sudo --login", "sudo vim /etc/hosts", "sudo -E nano x", "doas su",
                  "sudo ssh host", "passwd", "sudo visudo", "node", "vim a", "sudo -H -u root zsh",
                  "claude", "k9s", "redis-cli", "crontab -e", "git commit", "git commit --amend", "git add -p",
                  "docker compose exec web sh", "ssh-keygen -t ed25519", "npm init", "gh auth login"] {
            assert!(p(c), "{c} should be passthrough");
        }
    }

    #[test]
    fn ssh_has_the_terminal_unless_it_runs_a_command_there() {
        for c in ["ssh web cat /etc/hostname", "ssh -p 2222 me@web uptime", "ssh -p2222 web ls", "ssh -4A web 'cat a; cat b'", "ssh -i ~/.ssh/k -o BatchMode=yes web ls",
                  "ssh web -p 22 ls -t", "ssh -T web top -b", "sudo ssh web ls", "ssh web cat a | grep b", "ssh web cat a > b"] {
            assert!(!p(c), "{c} should NOT be passthrough");
        }
        for c in ["ssh", "ssh web", "ssh -p 22 web", "ssh -t web htop", "ssh -tt web ls", "ssh -At web vim a", "ssh web -t htop", "ssh -o RequestTTY=force web top",
                  "ssh -oRequestTTY=yes web top", "ssh -N -L 80:a:80 web", "ssh web; ls", "ssh web ; ls", "ssh web && ls", "ssh web | tee log", "ssh web 2>/dev/null",
                  "ssh -o \"ProxyCommand nc a b\" web", "ssh-add key"] {
            assert!(p(c), "{c} should be passthrough");
        }
    }

    #[test]
    fn what_only_prints_is_a_command_as_any_other() {
        for c in ["python3 a.py", "python3 -u a.py -i", "python -c 'print(1)'", "python3 -m http.server", "python3 -W ignore a.py", "python3.12 -V", "bash a.sh", "sh -x a.sh",
                  "bash -c 'ls; ls'", "bash -lc ls", "bash -o pipefail a.sh", "zsh a.zsh 2>&1", "sudo bash a.sh", "sudo python3 a.py", "lua a.lua", "julia -e 'print(1)'",
                  "docker run --rm alpine ls", "docker run -i alpine cat", "docker exec web ls", "podman run -v /a:/b x ls", "kubectl exec web -- ls", "docker compose exec -T web ls",
                  "docker compose run -T --rm web ls", "psql -c 'select 1'", "psql -h x -U y db -c 'select 1'", "mysql -u a -e 'show tables'", "sqlite3 a.db 'select 1'",
                  "su -c ls", "su - bob -c 'ls -l'", "git stash pop", "git stash apply", "python3 --version", "nvim --version", "mongosh --eval 'db.x'"] {
            assert!(!p(c), "{c} should NOT be passthrough");
        }
        for c in ["python3", "python3 -i a.py", "python3 -m pdb a.py", "python3 -q", "python3 -", "python3 -W ignore", "python3 && ls", "python3 2>log", "bash", "bash -l", "bash -i", "bash; ls",
                  "bash -c bash", "bash -c 'vim a'", "bash --rcfile x", "bash -s x", "sh | tee a", "su -c 'vim /etc/fstab'", "su bob", "lua", "lua -i a.lua", "julia", "docker run -it alpine sh",
                  "docker run --rm -ti alpine", "docker run --tty x", "docker exec -it web bash", "kubectl exec -it web -- sh", "docker compose run web sh", "docker compose exec web ls",
                  "psql db", "mysql -u a -p", "sqlite3 a.db", "sqlite3 -cmd x a.db", "ipython", "mongosh"] {
            assert!(p(c), "{c} should be passthrough");
        }
    }

    #[test]
    fn what_pages_is_not_full_screen() {
        for c in ["git diff; echo N$((1+1))", "git log", "git diff --stat", "git -C /x show HEAD", "git -c color.ui=always log -p"] {
            assert!(super::pages(c) && !p(c), "{c}");
        }
        for c in ["git status", "git commit", "git branch", "ls", "echo git log"] {
            assert!(!super::pages(c), "{c}");
        }
    }

    #[test]
    fn plain() {
        for c in ["ls", "sudo ls", "sudo -u bob ls -la", "sudo apt update", "sudo", "sudo -v", "node app.js",
                  "echo su", "sudo systemctl status x", "cat suma.txt", "suspend", "git commit -m x", "git commit -am msg", "git status",
                  "git add .", "git branch", "crontab -l", "npm install", "docker ps", "viewer"] {
            assert!(!p(c), "{c} should NOT be passthrough");
        }
    }
}

#[cfg(test)]
mod exit_tests {
    use super::*;
    use portable_pty::ExitStatus;

    #[test]
    fn a_signal_is_128_plus_its_number() {
        assert_eq!(pty_exit_code(&ExitStatus::with_exit_code(0)), 0);
        assert_eq!(pty_exit_code(&ExitStatus::with_exit_code(3)), 3);
        assert_eq!(pty_exit_code(&ExitStatus::with_exit_code(127)), 127);
        for sig in [libc::SIGINT, libc::SIGTERM, libc::SIGKILL, libc::SIGHUP, libc::SIGSEGV, libc::SIGPIPE] {
            let name = unsafe { std::ffi::CStr::from_ptr(libc::strsignal(sig)) }.to_string_lossy().to_string();
            assert_eq!(pty_exit_code(&ExitStatus::with_signal(&name)), 128 + sig as u32, "{name}");
        }
        // a name that is no signal of this system: what the library said
        assert_eq!(pty_exit_code(&ExitStatus::with_signal("No such signal")), 1);
    }

    #[test]
    fn what_the_shell_would_say_for_real_processes() {
        use std::os::unix::process::ExitStatusExt;
        // a child that killed itself with SIGTERM, through the library's own conversion
        let status = Command::new("sh").args(["-c", "kill -TERM $$"]).status().unwrap();
        assert_eq!(status.signal(), Some(libc::SIGTERM));
        assert_eq!(pty_exit_code(&portable_pty::ExitStatus::from(status)), 128 + libc::SIGTERM as u32);
        let status = Command::new("sh").args(["-c", "exit 42"]).status().unwrap();
        assert_eq!(pty_exit_code(&portable_pty::ExitStatus::from(status)), 42);
    }
}

#[cfg(test)]
mod timeout_tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn sh(script: &str) -> Command {
        let mut c = Command::new("sh");
        c.args(["-c", script]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
        c
    }

    #[test]
    fn a_quick_command_gives_its_output() {
        let (st, out) = output_within(&mut sh("echo hi"), Duration::from_secs(5)).unwrap();
        assert!(st.success());
        assert_eq!(out, b"hi\n");
    }

    #[test]
    fn a_command_that_never_ends_is_killed_with_its_helpers() {
        let marker = std::env::temp_dir().join(format!("brash-helper-{}", std::process::id()));
        let _ = std::fs::remove_file(&marker);
        // a helper that would write the marker after 2 s, if it survived
        let script = format!("(sleep 2; touch '{}') & sleep 100", marker.display());
        let t = Instant::now();
        assert!(output_within(&mut sh(&script), Duration::from_millis(300)).is_none());
        assert!(t.elapsed() < Duration::from_secs(2), "{:?}", t.elapsed());
        std::thread::sleep(Duration::from_millis(2500));
        assert!(!marker.exists(), "a helper outlived its group");
    }

    #[test]
    fn what_a_program_leaves_running_is_not_waited_for() {
        // (it keeps the pipe open: reading to its end would take as long as it lives)
        let start = Instant::now();
        let (status, out) = output_within(&mut sh("sleep 8 & echo done"), Duration::from_secs(6)).unwrap();
        assert!(status.success() && out == b"done\n");
        assert!(start.elapsed() < Duration::from_secs(4), "{:?}", start.elapsed());
        // and all of a long output is there
        assert_eq!(output_within(&mut sh("head -c 3000000 /dev/zero"), Duration::from_secs(6)).unwrap().1.len(), 3_000_000);
    }

    #[test]
    fn a_shell_that_hangs_costs_the_aliases_not_the_session() {
        // what load_aliases does, with a startup that blocks
        let t = Instant::now();
        let r = output_within(&mut sh("echo \"alias a='b'\"; sleep 100"), Duration::from_millis(300));
        assert!(r.is_none() && t.elapsed() < Duration::from_secs(2));
    }
}

//! `persistent_shell`: one bash or zsh that stays for the whole session and runs every command, so that
//! its variables, functions and directory stay from one to the next, and it can stop, resume and
//! keep jobs (`Ctrl+Z`, `fg`, `bg`).
//!
//! The command is written to a file that the shell is told to read (`. FILE`). When it ends, the
//! shell prints a mark with the exit status, the number of jobs and the directory, which is taken
//! out of the output; its environment is left in another file. The mark has a word that only this
//! session knows, so what a program prints cannot be taken for it.

use std::collections::HashMap;
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::executor::{shell_quote, PtyHandle};

/// How many jobs the shell has (`\j`).
static JOBS: AtomicUsize = AtomicUsize::new(0);

pub fn jobs() -> usize {
    JOBS.load(Ordering::Relaxed)
}

pub fn set_jobs(n: usize) {
    JOBS.store(n, Ordering::Relaxed);
}

/// The names of the aliases and functions of the shell.
static NAMES: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

fn names() -> std::sync::MutexGuard<'static, Vec<String>> {
    NAMES.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn all_names() -> Vec<String> {
    names().clone()
}

pub fn has_name(name: &str) -> bool {
    names().iter().any(|n| n == name)
}

/// What the shell says when a command ends.
#[derive(Debug, PartialEq)]
pub struct Done {
    pub code: u32,
    pub jobs: usize,
    pub cwd: String,
}

/// The pagers brash silences in the commands whose output it shows.
const PAGERS: &[(&str, &str)] = &[
    ("PAGER", "cat"),
    ("GIT_PAGER", "cat"),
    ("SYSTEMD_PAGER", "cat"),
    ("AWS_PAGER", ""),
    ("GH_PAGER", "cat"),
    ("PSQL_PAGER", "cat"),
    ("MANPAGER", "cat"),
    ("BAT_PAGER", ""),
    ("DELTA_PAGER", "cat"),
];

/// The shells that can stay.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Bash,
    Zsh,
}

impl Kind {
    pub fn of(shell: &str) -> Option<Kind> {
        match std::path::Path::new(shell).file_name()?.to_str()? {
            "bash" => Some(Kind::Bash),
            "zsh" => Some(Kind::Zsh),
            _ => None,
        }
    }
}

/// Variables of the shell that are its own business, not brash's.
const OWN: &[&str] = &["_", "SHLVL", "PWD", "OLDPWD", "PS0", "PS1", "PS2", "PROMPT_COMMAND", "SHELL", "BRASH", "TERM", "COLUMNS", "LINES", "ZDOTDIR"];

pub struct Shell {
    kind: Kind,
    /// a directory only its owner can enter, with the files shared with the shell
    dir: PathBuf,
    prefix: Vec<u8>,
    /// the terminal of the shell while no command runs (while one does, brash has it)
    pub idle: Option<PtyHandle>,
    /// it has read its startup files and waits for commands
    pub ready: bool,
    /// the end of the output, if it may be the beginning of a mark
    carry: Vec<u8>,
    /// the line typed to it, until the terminal shows it back
    echo: Option<Vec<u8>>,
    /// its environment the last time
    env: Option<HashMap<String, String>>,
    pub since: std::time::Instant,
    /// lines it runs before the next command
    pending: Vec<String>,
    /// what is to be typed to it as soon as it is ready: a command asked for while its startup files
    /// were still running (typed then, a program of those files may read it, or the terminal
    /// may drop part of it: the command would arrive garbled)
    pub queued: Option<Vec<u8>>,
}

impl Drop for Shell {
    fn drop(&mut self) {
        JOBS.store(0, Ordering::Relaxed);
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// A word that cannot be guessed.
fn secret() -> String {
    use std::hash::{BuildHasher, Hasher};
    // the keys of a new hasher come from the system's randomness
    format!("{:016x}", std::collections::hash_map::RandomState::new().build_hasher().finish())
}

fn write_private(path: &std::path::Path, text: &str) -> std::io::Result<()> {
    std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(path)?.write_all(text.as_bytes())
}

/// Where the directories of the sessions go: the one of the user that is emptied at logout, if any.
fn base() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|d| d.is_dir()).unwrap_or_else(std::env::temp_dir)
}

static PRIVATE_DIR: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();

/// A directory of this brash that only its user can read, for pipes and sockets. It goes away with it (`forget_private_dir`).
pub(crate) fn private_dir() -> Option<PathBuf> {
    PRIVATE_DIR.get_or_init(|| {
        use std::os::unix::fs::DirBuilderExt;
        sweep(&base());
        // (a new one: nobody else's is used)
        let dir = base().join(format!("brash-shell-{}-{}", std::process::id(), &secret()[..8]));
        std::fs::DirBuilder::new().mode(0o700).create(&dir).ok().map(|()| dir)
    })
    .clone()
}

pub(crate) fn forget_private_dir() {
    if let Some(Some(dir)) = PRIVATE_DIR.get() {
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// Remove what was left by a brash that is no longer there (killed before it could).
fn sweep(base: &std::path::Path) {
    use std::os::unix::fs::MetadataExt;
    let Ok(entries) = std::fs::read_dir(base) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let pid = name.to_str().and_then(|n| n.strip_prefix("brash-shell-")?.split_once('-')?.0.parse::<libc::pid_t>().ok());
        let Some(pid) = pid.filter(|&p| p > 0) else { continue };
        let gone = unsafe { libc::kill(pid, 0) } != 0 && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH);
        // only a directory of our own (not a link, nor somebody else's)
        let ours = std::fs::symlink_metadata(entry.path()).is_ok_and(|m| m.is_dir() && m.uid() == unsafe { libc::getuid() });
        if gone && ours {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

/// What the shell reads when it starts.
fn startup_file(dir: &str, word: &str) -> String {
    let names: Vec<&str> = PAGERS.iter().map(|p| p.0).collect();
    let quiet: Vec<String> = PAGERS.iter().map(|(k, v)| format!("{k}={}", shell_quote(v))).collect();
    let env = shell_quote(&format!("{dir}/env"));
    let remove = shell_quote(&format!("command rm -rf -- {}", shell_quote(dir)));
    format!(
        r#"[ -f ~/.bashrc ] && . ~/.bashrc
{aliases}
set +H
set -m
# the history stays on (zoxide, among others, only notes directories if it is) but keeps nothing
unset HISTFILE
set -o history
HISTIGNORE='*'
history -c
alias +=pushd
alias -- -=popd
for __brash_v in {names}; do
    [ -n "${{!__brash_v+x}}" ] && printf -v "__brash_own_$__brash_v" %s "${{!__brash_v}}"
done
__brash_own_pagers() {{
    local v o
    for v in {names}; do
        o=__brash_own_$v
        if [ -n "${{!o+x}}" ]; then export "$v=${{!o}}"; else unset "$v"; fi
    done
}}
# for a command that pages its output only when it is long: `less` leaves at once if it fits (`F`, and not `X`, which
# would keep it from using the screen when it does not)
__brash_less() {{
    __brash_less_had=${{LESS+1}}
    __brash_less_was=$LESS
    __brash_l=${{LESS-R}}
    __brash_l=${{__brash_l#-}}
    export LESS="F${{__brash_l//X/}}"
    __brash_less_on=1
}}
__brash_less_back() {{
    [ -n "$__brash_less_on" ] || return 0
    unset __brash_less_on
    if [ -n "$__brash_less_had" ]; then export LESS="$__brash_less_was"; else unset LESS; fi
}}
__brash_ret() {{ return "$1"; }}
__brash_user_pc=("${{PROMPT_COMMAND[@]}}")
unset PROMPT_COMMAND
trap {remove} EXIT
__brash_mark() {{
    __brash_less_back
    export {quiet}
    # (what `env -0` would say, without starting a program for every command)
    local __brash_x __brash_n=0
    compgen -e >| {exported} 2>/dev/null
    while IFS= read -r __brash_x; do
        [ -n "${{!__brash_x+x}}" ] && printf '%s=%s\0' "$__brash_x" "${{!__brash_x}}"
    done < {exported} >| {env}
    compgen -A alias -A function >| {names_file} 2>/dev/null
    {{ jobs -l -r; jobs -l -s; }} >| {jobs_file} 2>/dev/null
    # (counted here: a `wc` would be two more programs for every command)
    while IFS= read -r __brash_x; do case $__brash_x in '['*) __brash_n=$((__brash_n + 1)) ;; esac; done < {jobs_file}
    printf '\033]6973;{word};%s;%s;%s\007' "$__brash_ec" "$__brash_n" "$PWD"
}}
PROMPT_COMMAND='__brash_ec=$?; for __brash_p in "${{__brash_user_pc[@]}}"; do __brash_ret "$__brash_ec"; eval "$__brash_p"; done >/dev/null; PS0= PS1= PS2=; export -n PS0 PS1 PS2; __brash_mark'
# the empty prompts and these hooks are for this shell alone: a shell that a command starts (`sudo su`, which keeps the
# environment) would inherit them and show no prompt
export -n PS0 PS1 PS2 PROMPT_COMMAND
"#,
        aliases = own_aliases_line(),
        names = names.join(" "),
        names_file = shell_quote(&format!("{dir}/names")),
        jobs_file = shell_quote(&format!("{dir}/jobs")),
        exported = shell_quote(&format!("{dir}/exported")),
        quiet = quiet.join(" "),
    )
}

/// The line of the startup file that reads the aliases brash keeps (`brash-alias`).
fn own_aliases_line() -> String {
    match crate::aliases::path() {
        Some(p) => {
            let f = shell_quote(&p.to_string_lossy());
            let mine = crate::aliases::host_path().map(|h| shell_quote(&h.to_string_lossy())).map(|h| format!("; [ -f {h} ] && . {h}")).unwrap_or_default();
            format!("[ -f {f} ] && . {f}{mine}")
        }
        None => String::new(),
    }
}

/// What zsh reads first, from the directory of the session: your `.zshenv`, from where it is.
fn zsh_env_file(dir: &str, own: Option<&str>) -> String {
    let own = own.map_or_else(|| "$HOME".to_string(), shell_quote);
    format!(
        r#"ZDOTDIR={own}
[[ -f $ZDOTDIR/.zshenv ]] && . $ZDOTDIR/.zshenv
__brash_zdot=${{ZDOTDIR:-$HOME}}
ZDOTDIR={dir}
"#,
        dir = shell_quote(dir),
    )
}

/// What zsh reads next: your `.zshrc`, and then what brash needs.
fn zsh_startup_file(dir: &str, word: &str, own: bool) -> String {
    let names: Vec<&str> = PAGERS.iter().map(|p| p.0).collect();
    let quiet: Vec<String> = PAGERS.iter().map(|(k, v)| format!("{k}={}", shell_quote(v))).collect();
    // a `ZDOTDIR` that was not set stays unset
    let restore = if own { "" } else { "[[ $ZDOTDIR == $HOME ]] && unset ZDOTDIR" };
    format!(
        r#"ZDOTDIR=$__brash_zdot
unset __brash_zdot
[[ -f $ZDOTDIR/.zshrc ]] && . $ZDOTDIR/.zshrc
{aliases}
{restore}
unsetopt zle prompt_cr prompt_sp banghist beep ignore_eof
setopt monitor no_check_jobs
unset HISTFILE
SAVEHIST=0
alias +=pushd
alias -- -=popd
typeset -A __brash_pagers
for __brash_v in {names}; do
    (( ${{(P)+__brash_v}} )) && __brash_pagers[$__brash_v]=${{(P)__brash_v}}
done
__brash_own_pagers() {{
    local v
    for v in {names}; do
        if (( ${{+__brash_pagers[$v]}} )); then export "$v=${{__brash_pagers[$v]}}"; else unset $v; fi
    done
}}
# for a command that pages its output only when it is long: `less` leaves at once if it fits (`F`, and not `X`, which
# would keep it from using the screen when it does not)
__brash_less() {{
    __brash_less_had=${{LESS+1}}
    __brash_less_was=$LESS
    __brash_l=${{LESS-R}}
    __brash_l=${{__brash_l#-}}
    export LESS="F${{__brash_l//X/}}"
    __brash_less_on=1
}}
__brash_less_back() {{
    [ -n "$__brash_less_on" ] || return 0
    unset __brash_less_on
    if [ -n "$__brash_less_had" ]; then export LESS="$__brash_less_was"; else unset LESS; fi
}}
__brash_ret() {{ return $1 }}
__brash_first() {{ __brash_ec=$? }}
__brash_mark() {{
    PROMPT= RPROMPT= PS2=
    __brash_less_back
    export {quiet}
    # (what `env -0` would say, without starting a program for every command)
    local __brash_x
    for __brash_x in ${{(k)parameters[(R)*export*]}}; do print -rN -- "$__brash_x=${{(P)__brash_x}}"; done >| {env} 2>/dev/null
    print -rl -- ${{(k)aliases}} ${{(k)functions}} >| {names_file} 2>/dev/null
    {{ jobs -l -r; jobs -l -s; }} >| {jobs_file} 2>/dev/null
    printf '\033]6973;{word};%s;%s;%s\007' "$__brash_ec" "${{#jobstates}}" "$PWD"
}}
__brash_exit() {{ command rm -rf -- {dir} }}
precmd_functions=(__brash_first $precmd_functions __brash_mark)
zshexit_functions+=(__brash_exit)
"#,
        aliases = own_aliases_line(),
        names = names.join(" "),
        quiet = quiet.join(" "),
        env = shell_quote(&format!("{dir}/env")),
        names_file = shell_quote(&format!("{dir}/names")),
        jobs_file = shell_quote(&format!("{dir}/jobs")),
        dir = shell_quote(dir),
    )
}

/// Errors of a command say they come from the file it was read from: that part is taken out.
fn tidy(output: Vec<u8>, file: &[u8]) -> Vec<u8> {
    let find = |hay: &[u8]| hay.windows(file.len()).position(|w| w == file);
    if file.is_empty() || find(&output).is_none() {
        return output;
    }
    let digits = |s: &[u8]| s.iter().take_while(|b| b.is_ascii_digit()).count();
    let mut out = Vec::with_capacity(output.len());
    let mut rest = &output[..];
    while let Some(i) = find(rest) {
        out.extend_from_slice(&rest[..i]);
        let after = &rest[i + file.len()..];
        // bash: `FILE: line 3: message`
        if let Some(r) = after.strip_prefix(b": line ".as_slice()) {
            let n = digits(r);
            if n > 0 && r[n..].starts_with(b": ") {
                rest = &r[n + 2..];
                continue;
            }
        }
        // zsh: `FILE:3: message`, or `FILE:cd:3: message`
        if let Some(r) = after.strip_prefix(b":".as_slice()) {
            let name = r.iter().take_while(|b| b.is_ascii_alphabetic() || **b == b'_').count();
            let r2 = if name > 0 && r.get(name) == Some(&b':') { &r[name + 1..] } else { r };
            let n = digits(r2);
            if n > 0 && r2[n..].starts_with(b": ") {
                if r2.len() < r.len() {
                    out.extend_from_slice(&r[..name]);
                    out.extend_from_slice(b": ");
                } else {
                    out.extend_from_slice(b"zsh: ");
                }
                rest = &r2[n + 2..];
                continue;
            }
        }
        out.extend_from_slice(file);
        rest = after;
    }
    out.extend_from_slice(rest);
    out
}

fn parse_env(text: &[u8]) -> HashMap<String, String> {
    text.split(|&b| b == 0)
        .filter_map(|entry| {
            let (k, v) = std::str::from_utf8(entry).ok()?.split_once('=')?;
            // (`BASH_FUNC_name%%`: exported functions, of no use to brash)
            (!OWN.contains(&k) && !PAGERS.iter().any(|p| p.0 == k) && !k.contains('%')).then(|| (k.to_string(), v.to_string()))
        })
        .collect()
}

impl Shell {
    /// Make the files; the caller starts the shell with `arguments` and `variables`, and puts its
    /// terminal in `idle`.
    pub fn new(kind: Kind) -> std::io::Result<Shell> {
        let word = secret();
        let base = base();
        sweep(&base);
        let dir = base.join(format!("brash-shell-{}-{}", std::process::id(), secret()));
        std::fs::DirBuilder::new().mode(0o700).create(&dir)?;
        let shell = Shell {
            kind,
            prefix: format!("\x1b]6973;{word};").into_bytes(),
            dir,
            idle: None,
            ready: false,
            carry: Vec::new(),
            echo: None,
            env: None,
            since: std::time::Instant::now(),
            pending: Vec::new(),
            queued: None,
        };
        let dir = shell.dir.to_string_lossy();
        match kind {
            Kind::Bash => write_private(&shell.dir.join("rc"), &startup_file(&dir, &word))?,
            Kind::Zsh => {
                let own = std::env::var("ZDOTDIR").ok().filter(|d| !d.is_empty());
                write_private(&shell.dir.join(".zshenv"), &zsh_env_file(&dir, own.as_deref()))?;
                write_private(&shell.dir.join(".zshrc"), &zsh_startup_file(&dir, &word, own.is_some()))?;
            }
        }
        Ok(shell)
    }

    /// The jobs the shell had when it last waited for a command.
    pub fn jobs_list(&self) -> Vec<Job> {
        parse_jobs(&std::fs::read_to_string(self.dir.join("jobs")).unwrap_or_default())
    }

    /// Have `line` (`alias gs='git status'`) run in the shell before the next command.
    pub fn before_next(&mut self, line: String) {
        self.pending.push(line);
    }

    pub fn arguments(&self) -> Vec<String> {
        match self.kind {
            Kind::Bash => vec!["--rcfile".into(), self.dir.join("rc").to_string_lossy().into_owned(), "--noediting".into(), "-i".into()],
            Kind::Zsh => vec!["-i".into()],
        }
    }

    /// What its environment needs to find the files.
    pub fn variables(&self) -> Vec<(&'static str, String)> {
        match self.kind {
            Kind::Bash => Vec::new(),
            Kind::Zsh => vec![("ZDOTDIR", self.dir.to_string_lossy().into_owned())],
        }
    }

    /// Prepare `command`, to be run in `cwd`, and return what is typed to the shell to run it.
    /// `full_terminal`: a program that has the screen to itself, with the pagers it likes.
    /// `paged`: a command whose pager is to be used, but only if what it prints does not fit in the screen.
    /// (Its terminal shows what is typed, as the programs expect: that line is taken out of the output, see `scan`.)
    pub fn command(&mut self, command: &str, cwd: &str, full_terminal: bool, paged: bool) -> std::io::Result<Vec<u8>> {
        let mut text = String::new();
        // (only if it is elsewhere: a `cd` to where it is would lose where `cd -` goes)
        let cwd = shell_quote(cwd);
        text.push_str(&format!("[ \"$PWD\" = {cwd} ] || cd -- {cwd}\n"));
        if full_terminal || paged {
            text.push_str("__brash_own_pagers\n");
        }
        if paged && !full_terminal {
            text.push_str("__brash_less\n");
        }
        // what the shell is to know before it runs this (an alias that was just made)
        for line in std::mem::take(&mut self.pending) {
            text.push_str(&line);
            text.push('\n');
        }
        // `$?` is that of the command before, not of the lines above
        text.push_str("__brash_ret \"${__brash_ec:-0}\"\n");
        text.push_str(command);
        text.push('\n');
        let file = self.dir.join("cmd");
        write_private(&file, &text)?;
        let typed = format!(". {}", shell_quote(&file.to_string_lossy())).into_bytes();
        self.echo = Some(typed.clone());
        Ok([typed, b"\n".to_vec()].concat())
    }

    /// Take the mark out of what the shell printed: what comes before it, and if it is there, what it
    /// says and what comes after.
    pub fn scan(&mut self, data: &[u8]) -> (Vec<u8>, Option<(Done, Vec<u8>)>) {
        let mut buf = std::mem::take(&mut self.carry);
        buf.extend_from_slice(data);
        // (only once it is ready: before, nothing was typed to it)
        if let Some(line) = self.echo.as_ref().filter(|_| self.ready) {
            match buf.windows(line.len()).position(|w| w == &line[..]) {
                Some(i) => {
                    let after = &buf[i + line.len()..];
                    let end = if after.starts_with(b"\r\n") { 2 } else { usize::from(after.starts_with(b"\n")) };
                    if end == 0 && after.len() < 2 {
                        self.carry = buf.split_off(i);
                        return (buf, None);
                    }
                    buf.drain(i..i + line.len() + end);
                    self.echo = None;
                }
                None => {
                    let begun = (1..line.len().min(buf.len() + 1)).rev().find(|&k| buf.ends_with(&line[..k])).unwrap_or(0);
                    if begun > 0 {
                        self.carry = buf.split_off(buf.len() - begun);
                        return (buf, None);
                    }
                }
            }
        }
        let n = self.prefix.len();
        let file = self.dir.join("cmd").into_os_string().into_encoded_bytes();
        if let Some(i) = buf.windows(n).position(|w| w == self.prefix) {
            let Some(len) = buf[i + n..].iter().position(|&b| b == 7) else {
                self.carry = buf.split_off(i);
                return (buf, None);
            };
            let said = String::from_utf8_lossy(&buf[i + n..i + n + len]).into_owned();
            let after = buf.split_off(i + n + len + 1);
            // (it ended: the line will not be shown any more)
            if self.ready {
                self.echo = None;
            }
            buf.truncate(i);
            let buf = tidy(buf, &file);
            let mut parts = said.splitn(3, ';');
            let code = parts.next().and_then(|s| s.trim().parse().ok()).unwrap_or(1);
            let jobs = parts.next().and_then(|s| s.trim().parse().ok()).unwrap_or(0);
            let cwd = parts.next().unwrap_or_default().to_string();
            return (buf, Some((Done { code, jobs, cwd }, after)));
        }
        let begun = (1..n.min(buf.len() + 1)).rev().find(|&k| buf.ends_with(&self.prefix[..k])).unwrap_or(0);
        self.carry = buf.split_off(buf.len() - begun);
        (tidy(buf, &file), None)
    }

    pub fn read_names(&self) {
        if let Ok(text) = std::fs::read_to_string(self.dir.join("names")) {
            *names() = text.lines().filter(|n| !n.starts_with('_')).map(String::from).collect();
        }
    }

    /// What has changed in the environment of the shell since the last time (`None`: gone).
    pub fn environment(&mut self) -> Vec<(String, Option<String>)> {
        let Ok(text) = std::fs::read(self.dir.join("env")) else { return Vec::new() };
        let now = parse_env(&text);
        if now.is_empty() {
            return Vec::new();
        }
        let mut changes: Vec<(String, Option<String>)> = match &self.env {
            // the first time: what the startup files of the shell export
            None => now.iter().filter(|(k, v)| std::env::var(k).ok().as_deref() != Some(v)).map(|(k, v)| (k.clone(), Some(v.clone()))).collect(),
            Some(before) => now
                .iter()
                .filter(|(k, v)| before.get(*k) != Some(v))
                .map(|(k, v)| (k.clone(), Some(v.clone())))
                .chain(before.keys().filter(|k| !now.contains_key(*k)).map(|k| (k.clone(), None)))
                .collect(),
        };
        changes.sort();
        self.env = Some(now);
        changes
    }
}

/// A job of the shell, as `jobs -l` says it.
#[derive(Debug, PartialEq, Clone)]
pub struct Job {
    pub number: u32,
    pub stopped: bool,
    pub command: String,
}

/// The jobs in what `jobs -l` printed (bash: `[1]+ 123 Stopped   vim a`; zsh: `[1]  + 123 suspended  vim a`).
pub fn parse_jobs(text: &str) -> Vec<Job> {
    let mut jobs: Vec<Job> = text
        .lines()
        .filter_map(|line| {
            let rest = line.trim_start().strip_prefix('[')?;
            let (number, rest) = rest.split_once(']')?;
            let mut words = rest.split_whitespace().skip_while(|w| matches!(*w, "+" | "-")).peekable();
            let first = words.next()?;
            // (`+` or `-` may be stuck to the bracket: `]+`)
            let first = if first.chars().all(|c| c.is_ascii_digit()) { first } else { words.next()? };
            let _pid: u32 = first.parse().ok()?;
            let state = words.next()?;
            let mut command: Vec<&str> = words.collect();
            // (`(tty output)`, `(signal)`)
            if command.first().is_some_and(|w| w.starts_with('(')) {
                if let Some(end) = command.iter().position(|w| w.ends_with(')')) {
                    command.drain(..=end);
                }
            }
            let command = command.join(" ");
            let command = command.strip_suffix(" &").unwrap_or(&command).to_string();
            Some(Job { number: number.trim().parse().ok()?, stopped: matches!(state.to_lowercase().as_str(), "stopped" | "suspended"), command })
        })
        .collect();
    jobs.sort_by_key(|j| j.number);
    jobs.dedup_by_key(|j| j.number);
    jobs
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_jobs_are_read() {
        use super::*;
        let bash = "[2]- 4242 Running                 sleep 100 &\n[1]+ 4241 Stopped                 vim a b\n";
        assert_eq!(parse_jobs(bash), vec![Job { number: 1, stopped: true, command: "vim a b".into() }, Job { number: 2, stopped: false, command: "sleep 100".into() }]);
        let zsh = "[1]  - 4241 running    sleep 100\n[2]  + 4242 suspended  less x\n[3]    4243 suspended (tty output)  cat\n";
        let found = parse_jobs(zsh);
        assert_eq!(found.iter().map(|j| (j.number, j.stopped, j.command.as_str())).collect::<Vec<_>>(), [(1, false, "sleep 100"), (2, true, "less x"), (3, true, "cat")]);
        assert!(parse_jobs("").is_empty());
    }

    use super::*;

    #[test]
    fn the_mark_is_taken_out_even_in_pieces() {
        let mut s = Shell::new(Kind::Bash).unwrap();
        let mark = [&s.prefix[..], b"3;2;/a;b\x07"].concat();
        let whole = [b"out".to_vec(), mark.clone(), b"later".to_vec()].concat();
        let done = || Done { code: 3, jobs: 2, cwd: "/a;b".into() };
        assert_eq!(s.scan(&whole), (b"out".to_vec(), Some((done(), b"later".to_vec()))));
        // cut anywhere in two
        for cut in 1..whole.len() - 5 {
            let (mut out, first) = s.scan(&whole[..cut]);
            let found = match first {
                Some(found) => Some(found),
                None => {
                    let (more, found) = s.scan(&whole[cut..]);
                    out.extend(more);
                    found
                }
            };
            assert_eq!(out, b"out", "cut at {cut}");
            assert_eq!(found.map(|f| f.0), Some(done()), "cut at {cut}");
        }
        // somebody else's mark is just output
        let other = b"\x1b]6973;0000;0;0;/\x07".to_vec();
        assert_eq!(s.scan(&other), (other.clone(), None));
    }

    #[test]
    fn the_line_typed_to_it_is_not_output() {
        let mut s = Shell::new(Kind::Bash).unwrap();
        s.ready = true;
        let line = s.command("x", "/", false, false).unwrap();
        let shown = [&line[..line.len() - 1], b"\r\n"].concat();
        let whole = [b"a job. ".to_vec(), shown, b"out".to_vec()].concat();
        for cut in 0..whole.len() {
            s.command("x", "/", false, false).unwrap();
            let mut out = s.scan(&whole[..cut]).0;
            out.extend(s.scan(&whole[cut..]).0);
            assert_eq!(String::from_utf8_lossy(&out), "a job. out", "cut at {cut}");
            assert!(s.echo.is_none() && s.carry.is_empty());
        }
    }

    /// bash and zsh say their environment as `env -0` does.
    #[test]
    fn the_shells_tell_their_environment_without_a_program() {
        for (kind, shell) in [(Kind::Bash, "bash"), (Kind::Zsh, "zsh")] {
            if std::process::Command::new(shell).args(["-c", ":"]).status().is_err() {
                continue;
            }
            let s = Shell::new(kind).unwrap();
            let home = s.dir.join("home");
            std::fs::create_dir_all(&home).unwrap();
            let script = "export BT_LINES=$'a\\nb \\\\ \"q\" \\'s' BT_EMPTY= BT_SPACE='  x  ' l=mine n=7 BT_EQ='a=b'; export BT_UNSET; BT_NOT=1; unset BT_UNSET\n";
            let script = format!("{script}__brash_ec=0; __brash_mark >/dev/null; command env -0 > {}\nexit\n", shell_quote(&s.dir.join("real").to_string_lossy()));
            // (the directory goes when the shell leaves: it is kept by a copy)
            let keep = std::env::temp_dir().join(format!("brash-envtest-{shell}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&keep);
            let script = script.replace("\nexit\n", &format!("\ncp -r {} {}\nexit\n", shell_quote(&s.dir.to_string_lossy()), shell_quote(&keep.to_string_lossy())));
            let mut c = std::process::Command::new(shell);
            c.args(s.arguments()).envs(s.variables()).env("HOME", &home).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
            let mut child = c.spawn().unwrap();
            child.stdin.take().unwrap().write_all(script.as_bytes()).unwrap();
            child.wait().unwrap();
            let read = |f: &str| parse_env(&std::fs::read(keep.join(f)).unwrap());
            let (mine, real) = (read("env"), read("real"));
            assert_eq!(mine.get("BT_LINES").map(String::as_str), Some("a\nb \\ \"q\" 's"), "{shell}");
            assert_eq!(mine.get("l").map(String::as_str), Some("mine"), "{shell}");
            assert_eq!(mine, real, "{shell}");
            let _ = std::fs::remove_dir_all(&keep);
        }
    }

    #[test]
    fn the_files_are_private_and_go_with_it() {
        use std::os::unix::fs::PermissionsExt;
        let mut s = Shell::new(Kind::Bash).unwrap();
        let line = s.command("echo hi", "/there's", false, false).unwrap();
        let line = String::from_utf8(line).unwrap();
        assert!(line.starts_with(". ") && line.contains("/cmd") && line.ends_with('\n'), "{line}");
        let dir = s.dir.clone();
        assert_eq!(std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777, 0o700);
        let cmd = std::fs::read_to_string(dir.join("cmd")).unwrap();
        assert!(cmd.contains("|| cd -- '/there'\\''s'\n") && cmd.ends_with("\necho hi\n"), "{cmd}");
        drop(s);
        assert!(!dir.exists());
    }

    #[test]
    fn errors_do_not_say_the_file_they_were_read_from() {
        let t = |s: &str| String::from_utf8(tidy(s.as_bytes().to_vec(), b"/run/x/cmd")).unwrap();
        assert_eq!(t("bash: /run/x/cmd: line 4: gti: command not found\r\n"), "bash: gti: command not found\r\n");
        assert_eq!(t("/run/x/cmd:2: command not found: gti\n"), "zsh: command not found: gti\n");
        assert_eq!(t("/run/x/cmd:cd:2: no such file\n"), "cd: no such file\n");
        assert_eq!(t("cat /run/x/cmd\n/run/x/cmd: text"), "cat /run/x/cmd\n/run/x/cmd: text");
    }

    #[test]
    fn what_a_dead_brash_left_is_removed() {
        let d = std::env::temp_dir().join(format!("brash-sweep-{}", std::process::id()));
        // (no process has a number this big)
        let (dead, alive) = (d.join("brash-shell-2147483000-a"), d.join(format!("brash-shell-{}-b", std::process::id())));
        let other = d.join("brash-shell-x");
        for p in [&dead, &alive, &other] {
            std::fs::create_dir_all(p).unwrap();
        }
        sweep(&d);
        assert!(!dead.exists() && alive.exists() && other.exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn what_the_environment_changes() {
        let mut s = Shell::new(Kind::Bash).unwrap();
        let env = s.dir.join("env");
        std::fs::write(&env, b"BRASH_T_A=1\0PWD=/x\0PAGER=cat\0BASH_FUNC_f%%=()\0").unwrap();
        assert_eq!(s.environment(), [("BRASH_T_A".to_string(), Some("1".to_string()))]);
        std::fs::write(&env, b"BRASH_T_B=two\nlines\0").unwrap();
        assert_eq!(s.environment(), [("BRASH_T_A".to_string(), None), ("BRASH_T_B".to_string(), Some("two\nlines".to_string()))]);
    }
}

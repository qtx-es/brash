use portable_pty::{native_pty_system, CommandBuilder, PtySize};
use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::mpsc::Sender;

use crate::app::BrashEvent;

// ── the shell brash wraps ───────────────────────────────────────────────────

static SHELL: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// The shell every command is handed to: `[system] shell`, else `$SHELL`, else `/bin/sh`.
pub fn shell() -> String {
    SHELL.get().cloned().unwrap_or_else(env_shell)
}

fn env_shell() -> String {
    std::env::var("SHELL").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "/bin/sh".to_string())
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

/// Choose the shell from `[system] shell`. Returns a warning if it cannot be used, and then
/// `$SHELL` (or `/bin/sh`) is used instead. Call it once, before anything runs a command.
pub fn init_shell(configured: Option<&str>) -> Option<String> {
    let fallback = env_shell();
    let (chosen, warning) = match configured {
        None => (fallback, None),
        Some(want) => match find_shell(want, &std::env::var("PATH").unwrap_or_default()) {
            Ok(p) => (p, None),
            Err(why) => {
                let msg = format!("brash: cannot use shell \"{}\": {}; using {}", want, why, fallback);
                (fallback, Some(msg))
            }
        },
    };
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

/// Alias definitions from the user's interactive shell, loaded once.
/// (Running every command through `-i` would re-run the whole rc file each time:
/// banners, slow startup. `-c` alone never reads it, so aliases would be missing.)
static ALIASES: std::sync::OnceLock<String> = std::sync::OnceLock::new();

fn load_aliases() -> String {
    let shell = shell();
    let mut c = Command::new(&shell);
    c.args(["-i", "-c", "alias"]).stdin(Stdio::null()).stderr(Stdio::null());
    let out = detach_from_tty(&mut c).output();
    let Ok(out) = out else { return String::new() };
    let text = String::from_utf8_lossy(&out.stdout);
    let mut defs = String::new();
    for line in text.lines() {
        // bash: `alias name='...'`   zsh: `name='...'`
        if line.starts_with("alias ") {
            defs.push_str(line);
        } else if line.split('=').next().is_some_and(|n| {
            !n.is_empty() && n.chars().all(|c| c.is_alphanumeric() || "_.-".contains(c)) && line.contains('=')
        }) {
            defs.push_str("alias ");
            defs.push_str(line);
        } else {
            continue; // banner / noise printed by the rc file
        }
        defs.push_str("; ");
    }
    defs
}

/// Start loading aliases in the background (first command waits if still running).
pub fn warm_aliases() {
    std::thread::spawn(|| {
        ALIASES.get_or_init(load_aliases);
    });
}

fn with_aliases(command: &str) -> String {
    let aliases = ALIASES.get_or_init(load_aliases);
    if aliases.is_empty() {
        return command.to_string();
    }
    // aliases are only expanded on lines after their definition
    format!("shopt -s expand_aliases 2>/dev/null; {}\n{}", aliases, command)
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

    pub fn resize(&self, cols: u16, rows: u16) {
        let _ = self.master.resize(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 });
    }
}

pub fn spawn_command(
    command: &str,
    cwd: &str,
    cols: u16,
    rows: u16,
    tx: Sender<BrashEvent>,
) -> Result<PtyHandle, Box<dyn std::error::Error>> {
    let pty_system = native_pty_system();
    let pair = pty_system.openpty(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 })?;

    let shell = shell();
    let mut cmd = CommandBuilder::new(&shell);
    cmd.arg("-c");
    cmd.arg(with_aliases(command));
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

    let mut child = pair.slave.spawn_command(cmd)?;
    drop(pair.slave);

    let reader = pair.master.try_clone_reader()?;
    let writer = pair.master.take_writer()?;

    std::thread::spawn(move || {
        let mut reader = reader;
        let mut buf = [0u8; 4096];
        loop {
            match reader.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    tx.send(BrashEvent::PtyOutput(buf[..n].to_vec())).ok();
                }
            }
        }
        let code = child.wait().map(|s| s.exit_code()).unwrap_or(1);
        tx.send(BrashEvent::PtyExit(code)).ok();
    });

    Ok(PtyHandle { master: pair.master, writer })
}

pub fn run_passthrough(command: &str, cwd: &str) -> i32 {
    use crossterm::{cursor, execute};
    use std::io;

    crossterm::terminal::disable_raw_mode().ok();
    execute!(io::stdout(), cursor::Show, crossterm::style::Print("\r\n")).ok();

    let shell = shell();
    let exit_code = Command::new(&shell)
        .arg("-c")
        .arg(with_aliases(command))
        .current_dir(cwd)
        .env("SHELL", &shell)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status()
        .map(|s| s.code().unwrap_or(0))
        .unwrap_or(1);

    print!("\r\n");
    crossterm::terminal::enable_raw_mode().ok();

    exit_code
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
            r"^(claude|codex|gemini|aider|opencode|k9s|lazydocker|nvtop|iotop|iftop|nethogs|bmon|cmus|ncmpcpp|newsboat|calcurse|alsamixer|pulsemixer|gdu|broot|xplr|joshuto|zenith|vimdiff|view|rvim|ex|ed|ne|jed)\b|",
            // more REPLs / database clients
            r"^(redis-cli|mongosh|mongo|cqlsh|clickhouse-client|sqlcmd|duckdb|R|julia|scala|clj|lein|bc|dc|octave|gnuplot|maxima|sbcl|swipl|racket|guile|ts-node|php -a|perl -de0)\b|",
            // commands that open an editor or ask step by step
            r"^(crontab -e|kubectl (edit|attach)|systemctl edit|docker (compose |-compose )?(exec|run|attach|login)|docker-compose (exec|run)|ssh-keygen|ssh-copy-id|ssh-add|gh auth login|aws configure|az login|gcloud auth login|npm (init|login|adduser)|yarn init|gpg --(gen-key|full-gen-key|edit-key))\b|",
            r"^(git (log|diff|show|stash (show|pop|apply)|rebase -i))\b"
        )).unwrap()
    });

    let cmd = command.trim();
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
    let mut i = 0;
    while i < toks.len() {
        let t = toks[i];
        if let Some(long) = t.strip_prefix("--") {
            if matches!(long, "login" | "shell") {
                return true;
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
                    return true; // login shell / shell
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
            return needs_passthrough_base(&toks[i..].join(" "));
        }
        i += 1;
    }
    false
}

#[cfg(test)]
mod shell_tests {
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
    fn plain() {
        for c in ["ls", "sudo ls", "sudo -u bob ls -la", "sudo apt update", "sudo", "sudo -v", "node app.js",
                  "echo su", "sudo systemctl status x", "cat suma.txt", "suspend", "git commit -m x", "git commit -am msg", "git status",
                  "git add .", "git branch", "crontab -l", "npm install", "docker ps", "viewer"] {
            assert!(!p(c), "{c} should NOT be passthrough");
        }
    }
}

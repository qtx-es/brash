//! How brash was invoked, and what that means.
//!
//! brash is a drop-in for a shell where one is expected (`chsh`, `ssh host command`, `scp`,
//! `git` over ssh, `$SHELL -c ...`, `brash script.sh`, `echo ls | brash`):
//!
//! * with no arguments, or only `-i` / `-l` / `--login`, on a terminal: the bar (the program);
//! * with its own options (`--help`, `--version`, `--dump-config`...): those;
//! * with anything else (`-c command`, a script, `-s`, `-e`, `--norc`...), or when standard input
//!   or output is not a terminal: it runs the shell it wraps (`[system] shell`, else `$SHELL`,
//!   else `/bin/sh`) with **the same arguments**, in its place. A shell is not something that
//!   should be reinvented for this, and its exit status, quoting and `$0` stay its own.
//!
//! As a login shell (`-l`, `--login`, or a program name that starts with `-`, as `login` and
//! `sshd` start them) nothing has read `/etc/profile` or `~/.profile`, so brash asks the shell it
//! wraps for the environment of a login session and takes it as its own.

use std::ffi::{OsStr, OsString};
use std::io::Read;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Options that are brash's own, whatever the shell it wraps would make of them.
pub const OWN_OPTIONS: &[&str] = &[
    "-h",
    "--help",
    "-V",
    "--version",
    "--dump-config",
    "--dump-theme",
    "--preview-theme",
    "--list-themes",
    "--themes",
    "--import-base16",
    "--list-prompt-tokens",
    "--list-history-tokens",
    "--list-result-tokens",
    "--list-logo-fx",
    "--update",
    // (what `brash-beside` runs in the other pane)
    "--beside",
    // (what `brash-rehearse` runs, apart from everything)
    "--rehearse",
    "--autostart",
    "--no-autostart",
];

#[derive(Debug, PartialEq, Eq)]
pub enum Invocation {
    /// one of brash's own options: the rest of `main` handles it
    Own,
    /// the bar; `login` when started as a login shell
    Ui { login: bool },
    /// run the wrapped shell with these arguments (instead of brash)
    Forward { args: Vec<OsString> },
}

/// Decide what to do. `args` are the arguments without the program name (`argv[0]`).
pub fn decide(argv0: &OsStr, args: &[OsString], stdin_tty: bool, stdout_tty: bool) -> Invocation {
    let argv0_login = std::path::Path::new(argv0)
        .file_name()
        .is_some_and(|n| n.to_string_lossy().starts_with('-'));
    let forward = || {
        let mut out: Vec<OsString> = args.to_vec();
        // a login shell by name (`-brash`) stays a login shell in the one that takes over
        let has_login_flag = args.iter().any(|a| {
            let s = a.to_string_lossy();
            s == "--login" || (s.starts_with('-') && !s.starts_with("--") && s.contains('l'))
        });
        if argv0_login && !has_login_flag {
            out.insert(0, OsString::from("-l"));
        }
        Invocation::Forward { args: out }
    };

    let mut login = argv0_login;
    for a in args {
        let s = a.to_string_lossy();
        if OWN_OPTIONS.contains(&&*s) {
            return Invocation::Own;
        }
        if s == "--login" {
            login = true;
        } else if s.starts_with("--") || !s.starts_with('-') || s == "-" {
            // `--`, another long option, or the first word that is not an option (a script,
            // or `-c`'s command is reached only after `-c`, which is a short option below)
            return forward();
        } else if s[1..].chars().all(|c| c == 'i' || c == 'l') {
            login |= s.contains('l');
        } else {
            return forward(); // -c, -s, -e, -x, ...: shell business
        }
    }
    if !(stdin_tty && stdout_tty) {
        return forward(); // no terminal to draw on: a shell reads its commands from stdin
    }
    Invocation::Ui { login }
}

pub fn is_tty(fd: i32) -> bool {
    unsafe { libc::isatty(fd) == 1 }
}

/// Replace this process by the shell brash wraps, with `args`. Does not return.
pub fn forward(args: Vec<OsString>) -> ! {
    let (cfg, _) = crate::config::load_full();
    let (shell, warning) = crate::executor::choose_shell(cfg.shell.as_deref());
    if let Some(w) = warning {
        eprintln!("{}", w);
    }
    // what this shell starts can tell it is inside brash (and an interactive one will not start
    // brash again from its startup file), and programs asking `$SHELL` get a real shell
    std::env::set_var("BRASH", "1");
    std::env::set_var("SHELL", &shell);
    let err = Command::new(&shell).args(&args).exec();
    eprintln!("brash: cannot run {}: {}", shell, err);
    std::process::exit(if err.kind() == std::io::ErrorKind::NotFound { 127 } else { 126 });
}

// ── login shell: the environment of a login session ─────────────────────────

/// Variables a login session must not hand over: they describe that process, not the user.
const NOT_IMPORTED: &[&str] = &["_", "SHLVL", "PWD", "OLDPWD", "SHELL", "BRASH"];

/// `NAME=value` entries from the output of `env -0` (NUL separated), or of plain `env` when the
/// system's `env` has no `-0` (one per line; a line that does not start a new variable continues
/// the value of the previous one).
pub fn parse_env(out: &[u8]) -> Vec<(String, String)> {
    let valid = |n: &str| {
        let mut c = n.chars();
        matches!(c.next(), Some(f) if f.is_ascii_alphabetic() || f == '_') && c.all(|x| x.is_ascii_alphanumeric() || x == '_')
    };
    let text = String::from_utf8_lossy(out);
    let mut vars: Vec<(String, String)> = Vec::new();
    if text.contains('\0') {
        for entry in text.split('\0') {
            if let Some((n, v)) = entry.split_once('=') {
                if valid(n) {
                    vars.push((n.to_string(), v.to_string()));
                }
            }
        }
    } else {
        for line in text.lines() {
            match line.split_once('=') {
                Some((n, v)) if valid(n) => vars.push((n.to_string(), v.to_string())),
                _ => {
                    if let Some(last) = vars.last_mut() {
                        last.1.push('\n');
                        last.1.push_str(line);
                    }
                }
            }
        }
    }
    vars
}

/// Run `shell` as a login shell (no terminal, at most `timeout`) and return its environment.
pub fn login_environment(shell: &str, timeout: Duration) -> Option<Vec<(String, String)>> {
    for script in ["env -0", "env"] {
        let mut c = Command::new(shell);
        c.args(["-l", "-c", script]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
        // its own session, as the other helpers: no terminal to fight over, killable as a group
        let mut child = crate::executor::detach_from_tty(&mut c).spawn().ok()?;
        let mut stdout = child.stdout.take()?;
        let reader = std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = (&mut stdout).take(4 << 20).read_to_end(&mut buf);
            buf
        });
        let start = Instant::now();
        let ok = loop {
            match child.try_wait() {
                Ok(Some(s)) => break s.success(),
                Ok(None) if start.elapsed() < timeout => std::thread::sleep(Duration::from_millis(10)),
                _ => {
                    unsafe { libc::kill(-(child.id() as libc::pid_t), libc::SIGKILL) };
                    let _ = child.kill();
                    let _ = child.wait();
                    break false;
                }
            }
        };
        let out = reader.join().unwrap_or_default();
        if ok {
            let vars = parse_env(&out);
            if !vars.is_empty() {
                return Some(vars);
            }
        }
    }
    None
}

/// As a login shell: take the environment of a login session of the wrapped shell. Call it at
/// startup, before any thread exists (changing the environment is not safe after that).
pub fn import_login_environment() {
    let (cfg, _) = crate::config::load_full();
    let (shell, _) = crate::executor::choose_shell(cfg.shell.as_deref());
    if let Some(vars) = login_environment(&shell, Duration::from_secs(10)) {
        for (n, v) in vars {
            if !NOT_IMPORTED.contains(&n.as_str()) {
                std::env::set_var(n, v);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(a: &[&str]) -> Vec<OsString> {
        a.iter().map(OsString::from).collect()
    }
    fn go(argv0: &str, a: &[&str], tty: bool) -> Invocation {
        decide(OsStr::new(argv0), &os(a), tty, tty)
    }
    fn fwd(a: &[&str]) -> Invocation {
        Invocation::Forward { args: os(a) }
    }

    #[test]
    fn no_arguments_on_a_terminal_is_the_bar() {
        assert_eq!(go("brash", &[], true), Invocation::Ui { login: false });
        assert_eq!(go("/usr/bin/brash", &["-i"], true), Invocation::Ui { login: false });
    }

    #[test]
    fn login_by_flag_or_by_name() {
        for a in [&["-l"][..], &["--login"], &["-il"], &["-li"], &["-i", "-l"]] {
            assert_eq!(go("brash", a, true), Invocation::Ui { login: true }, "{:?}", a);
        }
        assert_eq!(go("-brash", &[], true), Invocation::Ui { login: true });
        assert_eq!(go("/bin/-brash", &[], true), Invocation::Ui { login: true });
    }

    #[test]
    fn brashs_own_options_stay_brashs() {
        for o in ["--help", "-h", "--version", "-V", "--dump-config", "--list-themes", "--preview-theme"] {
            assert_eq!(go("brash", &[o], true), Invocation::Own, "{o}");
            assert_eq!(go("brash", &[o], false), Invocation::Own, "{o} without a terminal");
        }
        assert_eq!(go("brash", &["--login", "--help"], true), Invocation::Own);
    }

    #[test]
    fn a_command_a_script_or_a_shell_option_goes_to_the_shell() {
        assert_eq!(go("brash", &["-c", "echo hi"], true), fwd(&["-c", "echo hi"]));
        assert_eq!(go("brash", &["-lc", "echo hi"], true), fwd(&["-lc", "echo hi"]));
        assert_eq!(go("brash", &["-l", "-c", "x", "name", "a"], true), fwd(&["-l", "-c", "x", "name", "a"]));
        assert_eq!(go("brash", &["script.sh", "a", "--help"], true), fwd(&["script.sh", "a", "--help"]));
        assert_eq!(go("brash", &["-s"], true), fwd(&["-s"]));
        assert_eq!(go("brash", &["-e", "x.sh"], true), fwd(&["-e", "x.sh"]));
        assert_eq!(go("brash", &["--norc"], true), fwd(&["--norc"]));
        assert_eq!(go("brash", &["--", "-weird"], true), fwd(&["--", "-weird"]));
        // after the command, `--help` is the command's own
        assert_eq!(go("brash", &["-c", "ls --help"], true), fwd(&["-c", "ls --help"]));
    }

    #[test]
    fn without_a_terminal_a_shell_reads_its_commands_from_stdin() {
        assert_eq!(go("brash", &[], false), fwd(&[]));
        assert_eq!(decide(OsStr::new("brash"), &[], true, false), fwd(&[]));
        assert_eq!(decide(OsStr::new("brash"), &[], false, true), fwd(&[]));
        assert_eq!(go("brash", &["-i"], false), fwd(&["-i"]));
    }

    #[test]
    fn a_login_name_stays_login_in_the_shell_that_takes_over() {
        assert_eq!(go("-brash", &["-c", "x"], true), fwd(&["-l", "-c", "x"]));
        assert_eq!(go("-brash", &[], false), fwd(&["-l"]));
        // not twice
        assert_eq!(go("-brash", &["-lc", "x"], true), fwd(&["-lc", "x"]));
        assert_eq!(go("-brash", &["--login", "-c", "x"], true), fwd(&["--login", "-c", "x"]));
    }

    #[test]
    fn env_output_with_nul_separators() {
        let v = parse_env(b"PATH=/bin:/usr/bin\0A=multi\nline\0EMPTY=\0bad name=x\0noequals\0");
        assert_eq!(
            v,
            vec![
                ("PATH".to_string(), "/bin:/usr/bin".to_string()),
                ("A".to_string(), "multi\nline".to_string()),
                ("EMPTY".to_string(), String::new()),
            ]
        );
    }

    #[test]
    fn env_output_by_lines_when_there_is_no_dash_zero() {
        let v = parse_env(b"PATH=/bin\nA=multi\nline two\nB==x\n");
        assert_eq!(
            v,
            vec![
                ("PATH".to_string(), "/bin".to_string()),
                ("A".to_string(), "multi\nline two".to_string()),
                ("B".to_string(), "=x".to_string()),
            ]
        );
    }

    #[test]
    fn a_login_session_gives_an_environment() {
        let vars = login_environment("/bin/sh", Duration::from_secs(10)).expect("a login sh runs");
        assert!(vars.iter().any(|(n, _)| n == "PATH"), "{:?}", vars.iter().map(|v| &v.0).collect::<Vec<_>>());
        // a shell that does not exist, or hangs, gives nothing
        assert!(login_environment("/no/such/shell", Duration::from_secs(1)).is_none());
    }
}

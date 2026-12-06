//! brash standing where a shell is expected: `-c`, scripts, stdin, login shells.
//! These run the real binary (no terminal: stdin and stdout are pipes, so it never draws).

use std::io::Write;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

fn tmp(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("brash-cli-{}-{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn have(shell: &str) -> bool {
    std::env::var("PATH").unwrap_or_default().split(':').any(|d| Path::new(d).join(shell).is_file())
}

/// brash with a clean environment: `shell` in `[system]` (or none), `$SHELL` as given.
fn brash(home: &Path, shell_conf: Option<&str>, env_shell: &str) -> Command {
    let cfg = home.join("cfg/brash");
    std::fs::create_dir_all(&cfg).unwrap();
    let conf = shell_conf.map(|s| format!("[system]\nshell = \"{}\"\n", s)).unwrap_or_default();
    std::fs::write(cfg.join("brash.conf"), conf).unwrap();
    let mut c = Command::new(env!("CARGO_BIN_EXE_brash"));
    c.env_clear()
        .env("PATH", std::env::var("PATH").unwrap())
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home.join("cfg"))
        .env("SHELL", env_shell)
        .stdin(Stdio::null());
    c
}

fn text(o: &Output) -> (String, String, Option<i32>) {
    (
        String::from_utf8_lossy(&o.stdout).to_string(),
        String::from_utf8_lossy(&o.stderr).to_string(),
        o.status.code(),
    )
}

#[test]
fn dash_c_runs_the_command_in_the_shell_and_keeps_its_status() {
    let h = tmp("c");
    let (out, _, code) = text(&brash(&h, None, "/bin/sh").args(["-c", "echo hello; echo err >&2"]).output().unwrap());
    assert_eq!((out.as_str(), code), ("hello\n", Some(0)));
    for n in [0, 1, 3, 42, 127] {
        let o = brash(&h, None, "/bin/sh").args(["-c", &format!("exit {n}")]).output().unwrap();
        assert_eq!(o.status.code(), Some(n));
    }
}

#[test]
fn dash_c_passes_the_name_and_the_arguments() {
    let h = tmp("args");
    let o = brash(&h, None, "/bin/sh")
        .args(["-c", r#"printf '%s|%s|%s|%s' "$0" "$1" "$2" "$#""#, "myname", "a b", "c"])
        .output()
        .unwrap();
    assert_eq!(text(&o).0, "myname|a b|c|2");
}

#[test]
fn what_looks_like_brash_options_after_the_command_is_not_brashs() {
    let h = tmp("opts");
    let o = brash(&h, None, "/bin/sh").args(["-c", "echo \"$1\"", "x", "--help"]).output().unwrap();
    assert_eq!(text(&o).0, "--help\n");
    // while before it, it is brash's
    let o = brash(&h, None, "/bin/sh").arg("--version").output().unwrap();
    assert!(text(&o).0.starts_with("brash "), "{:?}", text(&o));
}

#[test]
fn the_shell_can_tell_it_is_inside_brash() {
    let h = tmp("env");
    let o = brash(&h, None, "/bin/sh").args(["-c", r#"echo "$BRASH $SHELL""#]).output().unwrap();
    assert_eq!(text(&o).0, "1 /bin/sh\n");
}

#[test]
fn a_script_and_commands_on_stdin_are_run_by_the_shell() {
    let h = tmp("script");
    let script = h.join("s.sh");
    std::fs::write(&script, "echo script $1\nexit 5\n").unwrap();
    let o = brash(&h, None, "/bin/sh").arg(&script).arg("arg").output().unwrap();
    assert_eq!((text(&o).0.as_str(), o.status.code()), ("script arg\n", Some(5)));

    // `echo ls | brash`: no terminal, so the shell reads its commands from stdin
    let mut c = brash(&h, None, "/bin/sh");
    let mut child = c.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    child.stdin.take().unwrap().write_all(b"echo from stdin\n").unwrap();
    let o = child.wait_with_output().unwrap();
    assert_eq!(text(&o).0, "from stdin\n");
}

#[test]
fn the_configured_shell_is_the_one_that_runs() {
    if !have("bash") {
        return;
    }
    let h = tmp("conf");
    let o = brash(&h, Some("bash"), "/bin/sh").args(["-c", "echo ${BASH_VERSION:+bash}"]).output().unwrap();
    assert_eq!(text(&o).0, "bash\n");
    if have("zsh") {
        let o = brash(&h, Some("zsh"), "/bin/sh").args(["-c", "echo ${ZSH_VERSION:+zsh}"]).output().unwrap();
        assert_eq!(text(&o).0, "zsh\n");
    }
}

#[test]
fn login_flags_reach_the_shell() {
    if !have("bash") {
        return;
    }
    let h = tmp("login");
    let probe = "shopt -q login_shell && echo login || echo plain";
    let run = |args: &[&str]| text(&brash(&h, Some("bash"), "/bin/sh").args(args).output().unwrap()).0;
    assert_eq!(run(&["-c", probe]), "plain\n");
    assert_eq!(run(&["-lc", probe]), "login\n");
    assert_eq!(run(&["-l", "-c", probe]), "login\n");
    assert_eq!(run(&["--login", "-c", probe]), "login\n");
    // started as `-brash` (what login(1) and sshd do): the shell that takes over is a login shell
    let o = brash(&h, Some("bash"), "/bin/sh").arg0("-brash").args(["-c", probe]).output().unwrap();
    assert_eq!(text(&o).0, "login\n");
}

#[test]
fn brash_as_its_own_shell_does_not_loop() {
    let h = tmp("loop");
    let me = env!("CARGO_BIN_EXE_brash");
    // $SHELL is brash (it was made the login shell): the fallback is /bin/sh
    let o = brash(&h, None, me).args(["-c", "echo ok"]).output().unwrap();
    assert_eq!((text(&o).0.as_str(), o.status.code()), ("ok\n", Some(0)));
    // `[system] shell = brash` is refused, with a warning
    let o = brash(&h, Some(me), "/bin/sh").args(["-c", "echo ok"]).output().unwrap();
    let (out, err, code) = text(&o);
    assert_eq!((out.as_str(), code), ("ok\n", Some(0)));
    assert!(err.contains("it is brash itself"), "{err}");
}

#[test]
fn a_shell_that_cannot_run_gives_the_shell_exit_codes() {
    let h = tmp("missing");
    let o = brash(&h, Some("/no/such/shell"), "/no/such/shell").args(["-c", "true"]).output().unwrap();
    assert_eq!(o.status.code(), Some(127), "{:?}", text(&o));
}

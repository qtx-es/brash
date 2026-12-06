//! brash on a real pseudo-terminal: what is typed, what the programs print, what stays alive.
//! The terminal side answers the cursor-position query (`ESC [ 6 n`) that brash makes at start.

use portable_pty::{native_pty_system, CommandBuilder, PtySize};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub struct Session {
    out: Arc<Mutex<Vec<u8>>>,
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
    pub pid: Option<u32>,
    pub home: PathBuf,
    child: Box<dyn portable_pty::Child + Send + Sync>,
    _master: Box<dyn portable_pty::MasterPty + Send>,
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

impl Session {
    /// brash with a configuration of its own (no banner), a home of its own, and `args`.
    pub fn start(tag: &str, conf: &str, args: &[&str], envs: &[(&str, &str)]) -> Session {
        Session::start_with(tag, conf, args, envs, true)
    }

    /// `answer_cursor`: whether this terminal tells where the cursor is when asked.
    pub fn start_with(tag: &str, conf: &str, args: &[&str], envs: &[(&str, &str)], answer_cursor: bool) -> Session {
        let home = std::env::temp_dir().join(format!("brash-pty-{}-{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join("cfg/brash")).unwrap();
        std::fs::write(home.join("cfg/brash/brash.conf"), format!("[style]\nshow_banner = 0\n{}", conf)).unwrap();

        let pair = native_pty_system()
            .openpty(PtySize { rows: 30, cols: 100, pixel_width: 0, pixel_height: 0 })
            .unwrap();
        let mut cmd = CommandBuilder::new(env!("CARGO_BIN_EXE_brash"));
        cmd.args(args);
        cmd.env_clear();
        cmd.env("PATH", std::env::var("PATH").unwrap());
        cmd.env("HOME", &home);
        cmd.env("XDG_CONFIG_HOME", home.join("cfg"));
        cmd.env("SHELL", "/bin/sh");
        cmd.env("TERM", "xterm-256color");
        for (k, v) in envs {
            cmd.env(k, v);
        }
        cmd.cwd(&home);
        let child = pair.slave.spawn_command(cmd).unwrap();
        drop(pair.slave);
        let mut reader = pair.master.try_clone_reader().unwrap();
        let writer: Arc<Mutex<Box<dyn Write + Send>>> = Arc::new(Mutex::new(pair.master.take_writer().unwrap()));
        let out = Arc::new(Mutex::new(Vec::new()));
        let (o, w) = (out.clone(), writer.clone());
        std::thread::spawn(move || {
            let mut buf = [0u8; 65536];
            // the last bytes of the previous read: a question can be split between two reads
            let mut tail: Vec<u8> = Vec::new();
            loop {
                match reader.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        // the terminal's side: tell where the cursor is, once per question
                        tail.extend_from_slice(&buf[..n]);
                        let asked = if answer_cursor { tail.windows(4).filter(|w| *w == b"\x1b[6n").count() } else { 0 };
                        for _ in 0..asked {
                            let _ = w.lock().unwrap().write_all(b"\x1b[28;1R");
                        }
                        let keep = tail.len().saturating_sub(3);
                        tail.drain(..keep);
                        let mut o = o.lock().unwrap();
                        o.extend_from_slice(&buf[..n]);
                        // keep the end only: tests look at what arrived lately
                        if o.len() > 1 << 20 {
                            let cut = o.len() - (1 << 19);
                            o.drain(..cut);
                        }
                    }
                }
            }
        });
        let pid = child.process_id();
        Session { out, writer, pid, home, child, _master: pair.master }
    }

    pub fn send(&self, bytes: &[u8]) {
        let mut w = self.writer.lock().unwrap();
        w.write_all(bytes).unwrap();
        w.flush().unwrap();
    }

    /// Wait until `needle` has been printed (since the last `clear`).
    pub fn wait_for(&self, needle: &str, timeout: Duration) -> bool {
        self.wait_for_any(&[needle], timeout)
    }

    /// Wait until one of `needles` has been printed (since the last `clear`).
    pub fn wait_for_any(&self, needles: &[&str], timeout: Duration) -> bool {
        let start = Instant::now();
        loop {
            {
                let out = self.out.lock().unwrap();
                if needles.iter().any(|n| find(&out, n.as_bytes()).is_some()) {
                    return true;
                }
            }
            if start.elapsed() > timeout {
                return false;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// Everything printed since the last `clear`, as text.
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.out.lock().unwrap()).to_string()
    }

    pub fn clear(&self) {
        self.out.lock().unwrap().clear();
    }

    /// Wait for brash to end and give its exit status.
    pub fn exit_code(&mut self, timeout: Duration) -> Option<u32> {
        let start = Instant::now();
        loop {
            if let Ok(Some(status)) = self.child.try_wait() {
                return Some(status.exit_code());
            }
            if start.elapsed() > timeout {
                return None;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    pub fn alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    /// Resident memory of brash, in KiB (Linux only).
    pub fn rss_kib(&self) -> Option<u64> {
        let status = std::fs::read_to_string(format!("/proc/{}/status", self.pid?)).ok()?;
        status.lines().find_map(|l| l.strip_prefix("VmRSS:"))?.split_whitespace().next()?.parse().ok()
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = std::fs::remove_dir_all(&self.home);
    }
}

fn wait_ready(s: &Session) {
    // the first command also tells the bar is up: it prints what the shell computes
    s.send(b"echo READY$((20+22))\r");
    assert!(s.wait_for("READY42", Duration::from_secs(20)), "brash did not start");
    s.clear();
}

#[test]
fn a_flood_of_output_does_not_eat_the_memory_and_ctrl_c_is_heard() {
    let mut s = Session::start("flood", "", &[], &[]);
    wait_ready(&s);
    s.send(b"yes\r");
    std::thread::sleep(Duration::from_secs(4));
    if let Some(kib) = s.rss_kib() {
        // it was over 10 GiB after 25 s with an unbounded queue
        assert!(kib < 1_000_000, "brash holds {} MiB after 4 s of `yes`", kib / 1024);
    }
    s.send(b"\x03"); // Ctrl+C
    s.clear();
    // what is left of the output is shown, the program's result line (✓ or ✗) closes it...
    assert!(s.wait_for_any(&["\u{2713}", "\u{2717}"], Duration::from_secs(60)), "no result line after Ctrl+C");
    // ...and the bar answers again: a command typed now runs
    s.clear();
    s.send(b"echo ALIVE$((1+1))\r");
    assert!(s.wait_for("ALIVE2", Duration::from_secs(30)), "brash did not come back after Ctrl+C");
    assert!(s.alive());
}

#[test]
fn cd_chained_with_a_command_runs_the_command_there_and_stays() {
    let s = Session::start("cd", "", &[], &[]);
    std::fs::create_dir_all(s.home.join("cdtarget")).unwrap();
    wait_ready(&s);
    // `cd dir && command` and `cd dir; command`: the command runs in dir, and brash is left there
    s.send(b"cd cdtarget && echo AND:$(pwd)\r");
    assert!(s.wait_for("AND:/", Duration::from_secs(10)), "the command after `cd ... &&` did not run");
    s.send(b"echo NEXT:$(pwd)\r");
    assert!(s.wait_for("NEXT:/", Duration::from_secs(10)));
    let text = s.text();
    assert!(text.contains("AND:/") && text.contains("cdtarget"), "{text:?}");
    let next = text.split("NEXT:/").nth(1).unwrap();
    assert!(next.split_whitespace().next().unwrap().ends_with("cdtarget"), "the directory did not stay: {next:?}");

    // `cd nowhere && command` stops, like the shell: the command does not run
    s.clear();
    s.send(b"cd nowhere && echo SHOULD_NOT$((1+1))\r");
    assert!(s.wait_for("no such file or directory: nowhere", Duration::from_secs(10)));
    std::thread::sleep(Duration::from_millis(500));
    assert!(!s.text().contains("SHOULD_NOT2"));
}

#[test]
fn a_paste_with_line_breaks_is_not_run_until_enter() {
    let s = Session::start("paste", "", &[], &[]);
    // brash asks the terminal to mark pastes
    assert!(s.wait_for("\x1b[?2004h", Duration::from_secs(20)), "bracketed paste was not asked for");
    wait_ready(&s);
    let marker = s.home.join("pasted");
    // as a terminal sends it: the text between the two marks, line break included
    s.send(b"\x1b[200~echo PASTED > pasted\necho second\x1b[201~");
    std::thread::sleep(Duration::from_secs(1));
    assert!(!marker.exists(), "the first pasted line ran by itself");
    // it is on the line, as one line; Enter runs it
    s.send(b"\r");
    for _ in 0..100 {
        if marker.exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(std::fs::read_to_string(&marker).unwrap_or_default().trim(), "PASTED echo second");
}

#[test]
fn control_characters_in_the_output_never_reach_the_terminal() {
    let s = Session::start("ctl", "", &[], &[]);
    wait_ready(&s);
    // a bell, a C1 CSI and OSC (xterm and VTE take those as controls in UTF-8), a tab
    s.send(b"printf 'P1\\007Q1 P2\\302\\233Q2 P3\\302\\235Q3 P4\\tQ4\\n'\r");
    assert!(s.wait_for("Q4", Duration::from_secs(10)));
    std::thread::sleep(Duration::from_millis(300));
    let text = s.text();
    let shown = &text[text.find("P1Q1").expect("the output was shown")..];
    for c in ['\x07', '\u{9b}', '\u{9d}', '\t'] {
        assert!(!shown.contains(c), "{c:?} reached the terminal: {shown:?}");
    }
    assert!(shown.contains("P2Q2") && shown.contains("P3Q3"), "{shown:?}");
}

/// A "shell" that says it ran, to see that brash handed over to it.
fn marker_shell(dir: &std::path::Path) -> String {
    use std::os::unix::fs::PermissionsExt;
    let p = dir.join("fallback-shell");
    std::fs::write(&p, "#!/bin/sh\necho FALLBACK_SHELL_RAN BRASH=$BRASH\n").unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    p.to_string_lossy().to_string()
}

fn scratch(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("brash-pty-fb-{}-{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn a_terminal_that_does_not_answer_gets_the_shell_not_a_dead_session() {
    let d = scratch("cpr");
    let shell = marker_shell(&d);
    let s = Session::start_with("cpr", "", &[], &[("SHELL", &shell)], false);
    assert!(s.wait_for("FALLBACK_SHELL_RAN BRASH=1", Duration::from_secs(30)), "{:?}", s.text());
    let t = s.text();
    assert!(t.contains("brash: the terminal does not answer"), "{t:?}");
    assert!(t.contains("\x1b[?2004l"), "the terminal was not given back: {t:?}"); // bracketed paste off
}

// the panic hook that these two use exists in debug builds only
#[cfg(debug_assertions)]
#[test]
fn an_internal_error_gives_the_terminal_back_and_starts_the_shell() {
    let d = scratch("panic");
    let shell = marker_shell(&d);
    let s = Session::start("panic", "", &[], &[("SHELL", &shell), ("BRASH_TEST_PANIC", "1")]);
    assert!(s.wait_for("FALLBACK_SHELL_RAN BRASH=1", Duration::from_secs(30)), "{:?}", s.text());
    let t = s.text();
    assert!(t.contains("brash: internal error") && t.contains("BRASH_TEST_PANIC"), "{t:?}");
    assert!(t.contains("\x1b[?2004l") && t.contains("\x1b[?25h"), "{t:?}");
}

// the panic hook that these two use exists in debug builds only
#[cfg(debug_assertions)]
#[test]
fn without_any_shell_to_hand_over_to_it_ends_with_its_own_status() {
    let d = scratch("noshell");
    let mut s = Session::start("noshell", "", &[], &[("SHELL", "/no/such/shell"), ("BRASH_TEST_PANIC", "1")]);
    assert_eq!(s.exit_code(Duration::from_secs(30)), Some(70), "{:?}", s.text());
    assert!(s.text().contains("cannot run /no/such/shell"));
    drop(d);
}

#[test]
fn the_history_is_private_and_keeps_secrets_out() {
    use std::os::unix::fs::PermissionsExt;
    let s = Session::start("history", "", &[], &[]);
    wait_ready(&s);
    // a space before it keeps a command out of the history; the same twice in a row is kept once
    s.send(b" echo SECRET$((1+1))\r");
    assert!(s.wait_for("SECRET2", Duration::from_secs(10)));
    s.send(b"echo PUBLIC$((1+1))\r");
    assert!(s.wait_for("PUBLIC2", Duration::from_secs(10)));
    s.clear();
    s.send(b"echo PUBLIC$((1+1))\r");
    assert!(s.wait_for("PUBLIC2", Duration::from_secs(10)));
    std::thread::sleep(Duration::from_millis(300));
    let file = s.home.join(".brash_history");
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(!text.contains("SECRET"), "a secret reached the history: {text:?}");
    assert_eq!(text.matches("echo PUBLIC").count(), 1, "{text:?}");
    assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
}

#[test]
fn a_program_killed_by_ctrl_c_reports_130() {
    let s = Session::start("sigint", "command_result = \"RC=\\?\"\n", &[], &[]);
    wait_ready(&s);
    s.send(b"sleep 100\r");
    std::thread::sleep(Duration::from_millis(800));
    s.send(b"\x03");
    assert!(s.wait_for("49m130", Duration::from_secs(10)), "the result line says: {:?}", s.text());
    s.clear();
    s.send(b"sh -c 'exit 7'\r");
    assert!(s.wait_for("49m7\u{1b}", Duration::from_secs(10)));
}

#[test]
fn a_shell_whose_startup_never_ends_does_not_block_the_first_command() {
    use std::os::unix::fs::PermissionsExt;
    let d = scratch("hang");
    // an interactive shell that waits for ever (an rc file that asks a question); `-c` works
    let shell = d.join("hangsh");
    std::fs::write(&shell, "#!/bin/sh\ncase \"$1\" in -i) sleep 1000 ;; *) exec /bin/sh \"$@\" ;; esac\n").unwrap();
    std::fs::set_permissions(&shell, std::fs::Permissions::from_mode(0o755)).unwrap();
    let conf = format!("[system]\nshell = \"{}\"\n", shell.display());
    let s = Session::start("hang", &conf, &[], &[]);
    s.send(b"echo READY$((20+22))\r");
    // the aliases are given up on after 5 s; the command runs, without them
    assert!(s.wait_for("READY42", Duration::from_secs(25)), "the command never ran: {:?}", s.text());
}

#[test]
fn export_with_a_command_substitution_reaches_the_next_command() {
    let s = Session::start("exportsub", "", &[], &[]);
    wait_ready(&s);
    s.send(b"export BRASH_GREETING=$(echo hel)lo; echo not-this\r");
    std::thread::sleep(Duration::from_millis(500));
    s.clear();
    s.send(b"export BRASH_SUB=$(echo val$((1+1)))\r");
    std::thread::sleep(Duration::from_millis(500));
    s.send(b"echo GOT[$BRASH_SUB]\r");
    assert!(s.wait_for("GOT[val2]", Duration::from_secs(10)), "{:?}", s.text());
}

#[test]
fn the_history_goes_where_the_configuration_says_or_nowhere() {
    let d = scratch("histfile");
    let file = d.join("elsewhere/history");
    let s = Session::start("histfile", &format!("[system]\nhistory_file = \"{}\"\n", file.display()), &[], &[]);
    wait_ready(&s);
    s.send(b"echo ELSEWHERE$((1+1))\r");
    assert!(s.wait_for("ELSEWHERE2", Duration::from_secs(10)));
    std::thread::sleep(Duration::from_millis(300));
    assert!(std::fs::read_to_string(&file).unwrap().contains("echo ELSEWHERE"));
    assert!(!s.home.join(".brash_history").exists(), "the default file was used too");

    let off = Session::start("histoff", "[system]\nhistory_file = \"\"\n", &[], &[]);
    wait_ready(&off);
    off.send(b"echo NOWHERE$((1+1))\r");
    assert!(off.wait_for("NOWHERE2", Duration::from_secs(10)));
    std::thread::sleep(Duration::from_millis(300));
    assert!(!off.home.join(".brash_history").exists());
}

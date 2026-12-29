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
    /// whether this terminal tells where the cursor is when asked
    answers: Arc<std::sync::atomic::AtomicBool>,
    child: Box<dyn portable_pty::Child + Send + Sync>,
    _master: Box<dyn portable_pty::MasterPty + Send>,
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// The binary under test is the one of this code. (After `cargo package` in the same `target/`, cargo can take an old
/// one for good: every test here passed, and none had tested the changes.)
fn binary_is_current() {
    static WRONG: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    let wrong = WRONG.get_or_init(|| {
        let binary = std::path::Path::new(env!("CARGO_BIN_EXE_brash"));
        let when = |p: &std::path::Path| std::fs::metadata(p).and_then(|m| m.modified()).unwrap();
        let sources = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let newest = std::fs::read_dir(&sources).unwrap().chain(std::fs::read_dir(sources.join("magit")).unwrap()).chain(std::fs::read_dir(sources.join("peek")).unwrap()).chain(std::fs::read_dir(sources.join("ai")).unwrap()).map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|x| x == "rs")).max_by_key(|p| when(p)).unwrap();
        if when(binary) < when(&newest) {
            return Some(format!(
                "{} is older than {}: these tests would try old code. Was a file saved while it was compiled? Run them again. If it stays, `cargo clean -p brash-cli --profile dev`",
                binary.display(),
                newest.display()
            ));
        }
        let said = std::process::Command::new(binary).arg("--version").output().unwrap();
        let said = String::from_utf8_lossy(&said.stdout).trim().to_string();
        (said != concat!("brash ", env!("CARGO_PKG_VERSION"))).then(|| format!("{} says it is {said}", binary.display()))
    });
    if let Some(wrong) = wrong {
        panic!("{wrong}");
    }
}

impl Session {
    /// brash with a configuration of its own (no banner), a home of its own, and `args`.
    pub fn start(tag: &str, conf: &str, args: &[&str], envs: &[(&str, &str)]) -> Session {
        Session::start_with(tag, conf, args, envs, true)
    }

    /// `answer_cursor`: whether this terminal tells where the cursor is when asked.
    pub fn start_with(tag: &str, conf: &str, args: &[&str], envs: &[(&str, &str)], answer_cursor: bool) -> Session {
        binary_is_current();
        let home = std::env::temp_dir().join(format!("brash-pty-{}-{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join("cfg/brash")).unwrap();
        std::fs::write(home.join("cfg/brash/brash.conf"), format!("[style]\nshow_banner = 0\ncompletion_from = none\n{}", conf)).unwrap();

        // fork() from several threads at once crashes the test process on musl (SIGSEGV, seen on the
        // release builds): spawn one at a time
        static SPAWN: Mutex<()> = Mutex::new(());
        let _spawning = SPAWN.lock().unwrap_or_else(|e| e.into_inner());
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
        cmd.env("BRASH_NO_UPGRADE", "1"); // no network, and no binary replaced under the tests
        for (k, v) in envs {
            cmd.env(k, v);
        }
        cmd.cwd(&home);
        let child = pair.slave.spawn_command(cmd).unwrap();
        drop(pair.slave);
        drop(_spawning);
        let mut reader = pair.master.try_clone_reader().unwrap();
        let writer: Arc<Mutex<Box<dyn Write + Send>>> = Arc::new(Mutex::new(pair.master.take_writer().unwrap()));
        let out = Arc::new(Mutex::new(Vec::new()));
        let (o, w) = (out.clone(), writer.clone());
        let answers = Arc::new(std::sync::atomic::AtomicBool::new(answer_cursor));
        let answers_now = answers.clone();
        std::thread::spawn(move || {
            let mut buf = [0u8; 65536];
            // the last bytes of the previous read: a question can be split between two reads
            let mut tail: Vec<u8> = Vec::new();
            loop {
                match reader.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        // the terminal's side: it answers what is asked of it, once per question
                        // (where the cursor is; what it is: the two kinds of device attributes)
                        tail.extend_from_slice(&buf[..n]);
                        if answers_now.load(std::sync::atomic::Ordering::Relaxed) {
                            const QA: [(&[u8], &[u8]); 3] = [
                                (b"\x1b[6n", b"\x1b[28;1R"),
                                (b"\x1b[>0c", b"\x1b[>41;388;0c"),
                                (b"\x1b[c", b"\x1b[?62;4;22c"),
                            ];
                            let mut consumed = 0;
                            for (q, a) in QA {
                                let mut at = 0;
                                while let Some(i) = tail[at..].windows(q.len()).position(|w| w == q) {
                                    let _ = w.lock().unwrap().write_all(a);
                                    at += i + q.len();
                                    consumed = consumed.max(at);
                                }
                            }
                            tail.drain(..consumed);
                        }
                        // what may be the beginning of a question split between two reads
                        let keep = tail.len().saturating_sub(4);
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
        Session { out, writer, pid, home, answers, child, _master: pair.master }
    }

    /// The user drags the window to another size.
    pub fn resize(&self, cols: u16, rows: u16) {
        self._master.resize(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 }).unwrap();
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
                if needles.iter().any(|n| seen(&out, n)) {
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

    pub fn alive_now(&self) -> String {
        format!("pid {:?}", self.pid)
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

/// Is `needle` in what was printed? The spaces of a line may not be written (the terminal is told
/// where the next word goes instead): between words, a space or any escape sequence counts.
fn seen(out: &[u8], needle: &str) -> bool {
    if find(out, needle.as_bytes()).is_some() {
        return true;
    }
    if !needle.contains(' ') {
        return false;
    }
    let words: Vec<String> = needle.split(' ').map(regex::escape).collect();
    let gap = r"(?:[ ]|\x1b\[[0-9;:?]*[A-Za-z])+";
    regex::bytes::Regex::new(&words.join(gap)).is_ok_and(|re| re.is_match(out))
}

fn wait_ready(s: &Session) {
    // the first command also tells the bar is up: it prints what the shell computes
    s.send(b"echo READY$((20+22))\r");
    assert!(s.wait_for("READY42", Duration::from_secs(20)), "brash did not start; alive: {}; screen: {:?}", s.alive_now(), s.text());
    ended(s);
    s.clear();
}

/// What a command prints is seen before it ends, and what is typed until then is for it: wait for its result
/// (a moment, for the tests that write the result their own way).
fn ended(s: &Session) {
    s.wait_for_any(&["\u{2713}", "\u{2717}", "RC="], Duration::from_millis(500));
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
fn thousands_of_letters_at_once_reach_the_line_and_the_bar_grows_for_them() {
    // (a paste in a terminal that does not mark them: over 2 KiB waiting used to hide the answer of the
    // terminal to where the cursor was, brash gave up and what was left of the text went to a bare shell)
    let mut s = Session::start("letters", "", &[], &[]);
    wait_ready(&s);
    s.send(format!("echo {} | wc -c > letters\r", "a".repeat(3000)).as_bytes());
    let file = s.home.join("letters");
    let start = Instant::now();
    while std::fs::read_to_string(&file).unwrap_or_default().trim() != "3001" {
        assert!(start.elapsed() < Duration::from_secs(20), "{:?}; {:?}", std::fs::read_to_string(&file), s.text());
        std::thread::sleep(Duration::from_millis(50));
    }
    // (the file is there before the command has ended, and on a slow machine what is typed until then is for it)
    assert!(s.wait_for_any(&["\u{2713}", "\u{2717}"], Duration::from_secs(20)), "{:?}", s.text());
    s.clear();
    s.send(b"echo STILL$((1+1))\r");
    assert!(s.wait_for("STILL2", Duration::from_secs(10)));
    assert!(s.alive() && !s.text().contains("instead"), "{:?}", s.text());
}

#[test]
fn what_is_typed_ahead_of_a_quick_command_is_not_lost() {
    for shell in ["/bin/sh", "/bin/bash"] {
        let s = Session::start("ahead", "", &[], &[("SHELL", shell)]);
        std::fs::create_dir_all(s.home.join("sub")).unwrap();
        wait_ready(&s);
        // several commands in one go, as fast as they can be typed
        s.send(b"cd sub\recho one >log\recho two >>log\rtrue\recho th");
        std::thread::sleep(Duration::from_millis(30));
        s.send(b"ree >>log\recho DONE$((1+1))\r");
        assert!(s.wait_for("DONE2", Duration::from_secs(20)), "{shell}: {:?}", s.text());
        assert_eq!(std::fs::read_to_string(s.home.join("sub/log")).unwrap_or_default(), "one\ntwo\nthree\n", "{shell}");
        ended(&s);
        // and a program that goes on gets it all, in order, however early it was typed
        s.send(b"head -n 2 >got\rfirst line\rsecond\r");
        std::thread::sleep(Duration::from_millis(600));
        assert_eq!(std::fs::read_to_string(s.home.join("sub/got")).unwrap_or_default(), "first line\nsecond\n", "{shell}: {:?}", s.text());
    }
}

/// A `fish` that takes `wait` to say that `alpha-one` goes there, and counts the times it is asked. Its directory.
fn slow_fish(tag: &str, wait: &str) -> PathBuf {
    let d = scratch(tag);
    let fish = d.join("fish");
    std::fs::write(&fish, format!("#!/bin/sh\necho x >> {}/asked\nsleep {wait}\necho alpha-one\n", d.display())).unwrap();
    std::fs::set_permissions(&fish, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    d
}

#[test]
fn what_is_typed_after_tab_waits_a_moment_for_the_answer() {
    let d = slow_fish("quickfish", "0.05");
    let path = format!("{}:{}", d.display(), std::env::var("PATH").unwrap());
    let s = Session::start("quickfish", "completion_from = fish\ncompletion_keep = 0\n", &[], &[("PATH", &path)]);
    wait_ready(&s);
    s.send(b"echo al\t\r");
    assert!(s.wait_for("alpha-one\r\n", Duration::from_secs(10)) || s.text().matches("alpha-one").count() > 1, "{:?}", s.text());
    ended(&s);
    std::thread::sleep(Duration::from_millis(300));
    // the same line again, twice within a moment: it is asked once
    let asked = || std::fs::read_to_string(d.join("asked")).unwrap_or_default().lines().count();
    let before = asked();
    for _ in 0..2 {
        s.clear();
        s.send(b"echo al\t");
        assert!(s.wait_for("pha-one", Duration::from_secs(10)), "{:?}", s.text());
        s.send(b"\x15");
        std::thread::sleep(Duration::from_millis(200));
    }
    assert_eq!(asked(), before + 1);
}

#[test]
fn a_slow_answer_to_tab_stops_nobody() {
    let d = slow_fish("slowfish", "2");
    let path = format!("{}:{}", d.display(), std::env::var("PATH").unwrap());
    let s = Session::start("slowfish", "completion_from = fish\ncompletion_keep = 0\ncommand_preview = 0\n", &[], &[("PATH", &path)]);
    std::fs::write(s.home.join("alligator"), "").unwrap();
    std::fs::write(s.home.join("almond"), "").unwrap();
    wait_ready(&s);
    s.clear();
    let start = Instant::now();
    s.send(b"echo al\t");
    // the files meanwhile
    assert!(s.wait_for("alligator", Duration::from_secs(10)), "{:?}", s.text());
    // and what is written is written, and runs
    s.send(b"so$((40+2))\r");
    assert!(s.wait_for("also42", Duration::from_secs(10)), "{:?}", s.text());
    assert!(start.elapsed() < Duration::from_millis(1700), "{:?}", start.elapsed());
    ended(&s);
    // left alone, the answer comes and is offered
    std::thread::sleep(Duration::from_millis(300));
    s.clear();
    s.send(b"echo al\t");
    std::thread::sleep(Duration::from_millis(500));
    let before = std::fs::read_to_string(d.join("asked")).unwrap().lines().count();
    s.send(b"p");
    std::thread::sleep(Duration::from_millis(100));
    s.send(b"h");
    // (in the list, not on the line: Enter could be on its way)
    assert!(s.wait_for("alpha-one", Duration::from_secs(10)), "{:?}", s.text());
    assert_eq!(std::fs::read_to_string(d.join("asked")).unwrap().lines().count(), before, "asked again for each letter");
    s.send(b"\t\r");
    assert!(s.wait_for("alpha-one\r\n", Duration::from_secs(2)) || s.text().matches("alpha-one").count() > 1, "{:?}", s.text());
}

#[test]
fn the_doctor_says_how_long_things_took() {
    let d = slow_fish("doctorfish", "0.3");
    let path = format!("{}:{}", d.display(), std::env::var("PATH").unwrap());
    let conf = "completion_from = fish\ncompletion_keep = 0\nbar_above_left = \"\\x{slug}\"\n[segments]\nslug = \"sleep 0.1; echo SLUG\"\n[system]\npersistent_shell = 1\n";
    let s = Session::start("doctor", conf, &[], &[("PATH", &path), ("SHELL", "/bin/bash")]);
    // (looked for before `wait_ready`, that forgets what was seen: it is painted once, sooner or later than the first command)
    assert!(s.wait_for("SLUG", Duration::from_secs(20)), "{:?}", s.text());
    wait_ready(&s);
    s.send(b"brash-doctor\r");
    for said in ["took:", "Tab, to ask fish or bash  ", "slow: it does not stop you", "segment slug", "your shell, to start"] {
        assert!(s.wait_for(said, Duration::from_secs(10)), "{said}: {:?}", s.text());
    }
}

#[test]
fn the_persistent_shell_does_not_show_what_brash_types_to_it() {
    for shell in ["/bin/bash", "/usr/bin/zsh", "/bin/zsh"] {
        if !std::path::Path::new(shell).exists() {
            continue;
        }
        let s = Session::start("echoes", "[system]\npersistent_shell = 1\n", &[], &[("SHELL", shell)]);
        wait_ready(&s);
        s.clear();
        // (one that leaves the terminal without echo, too)
        for (line, want) in [("export QQ=a$((40+2))\r", ""), ("stty -echo\r", ""), ("echo $QQ-b\r", "a42-b"), ("stty -a | tr ' ' '\\n' | grep -x -e echo -e -echo | sed s/^/is:/\r", "is:echo")] {
            s.send(line.as_bytes());
            assert!(want.is_empty() || s.wait_for(want, Duration::from_secs(10)), "{shell} {line}: {:?}", s.text());
            std::thread::sleep(Duration::from_millis(400));
        }
        assert!(!s.text().contains("brash-shell-"), "{shell}: {:?}", s.text());
    }
}

#[test]
fn what_a_program_says_is_seen_at_once() {
    // (it used to wait for the next turn of the loop, and then for another: over 50 ms, always)
    let s = Session::start("latency", "", &[], &[]);
    wait_ready(&s);
    s.send(b"cat\r");
    std::thread::sleep(Duration::from_millis(500));
    let mut took: Vec<Duration> = "ABCDEFGHI"
        .chars()
        .map(|c| {
            std::thread::sleep(Duration::from_millis(70));
            s.clear();
            let start = Instant::now();
            s.send(c.to_string().as_bytes());
            while !s.text().contains(c) {
                assert!(start.elapsed() < Duration::from_secs(5), "{c} was not shown");
                std::thread::sleep(Duration::from_micros(500));
            }
            start.elapsed()
        })
        .collect();
    took.sort();
    // (the middle one: a busy machine may delay a few)
    assert!(took[took.len() / 2] < Duration::from_millis(35), "{took:?}");
    s.send(b"\x03");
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
    // it is on the line, its lines as they were; Enter runs it
    s.send(b"\r");
    for _ in 0..100 {
        if marker.exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(std::fs::read_to_string(&marker).unwrap_or_default().trim(), "PASTED");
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

/// One that stops answering later (it is far, or slow) does not end the session when a program gives the screen back.
#[test]
fn a_terminal_that_stops_answering_does_not_end_brash() {
    use std::os::unix::fs::PermissionsExt;
    let dir = scratch("noanswer");
    std::fs::write(dir.join("less"), "#!/bin/sh\necho SAID$((40+2))\n").unwrap();
    std::fs::set_permissions(dir.join("less"), std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!("{}:{}", dir.display(), std::env::var("PATH").unwrap());
    let mut s = Session::start("noanswer", "", &[], &[("PATH", &path)]);
    wait_ready(&s);
    s.answers.store(false, std::sync::atomic::Ordering::Relaxed);
    s.send(b"less x\r");
    assert!(s.wait_for("SAID42", Duration::from_secs(10)), "{:?}", s.text());
    assert!(s.wait_for("\u{2713}", Duration::from_secs(10)), "{:?}", s.text());
    s.clear();
    s.send(b"echo STILL$((20+22))\r");
    assert!(s.wait_for("STILL42", Duration::from_secs(10)) && s.alive() && !s.text().contains("starting"), "{:?}", s.text());
    let _ = std::fs::remove_dir_all(&dir);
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
fn ctrl_c_in_a_program_on_the_real_terminal_does_not_end_brash() {
    let mut s = Session::start("sigint-tty", "command_result = \"RC=\\?\"\n", &[], &[]);
    wait_ready(&s);
    // Ctrl+C and Ctrl+\ are signals for the program, not for brash
    for key in [b"\x03", b"\x1c"] {
        s.clear();
        s.send(b"sh -c 'echo GO$((1+1)); exec sleep 100'\r");
        assert!(s.wait_for("GO2", Duration::from_secs(10)), "{:?}", s.text());
        std::thread::sleep(Duration::from_millis(300));
        s.send(key);
        std::thread::sleep(Duration::from_millis(800));
        assert!(s.alive(), "brash ended with the program");
    }
    s.clear();
    s.send(b"echo STILL$((20+22))\r");
    assert!(s.wait_for("STILL42", Duration::from_secs(10)), "{:?}", s.text());
}

#[test]
fn command_blocks_are_chosen_copied_folded_and_run_again() {
    let s = Session::start("blocks", "", &[], &[]);
    wait_ready(&s);
    // keys typed while a command runs are for it: give each one time to end
    std::thread::sleep(Duration::from_millis(700));
    s.clear();
    s.send(b"printf 'o%s\\ntwo\\n' ne\r");
    assert!(s.wait_for("one", Duration::from_secs(10)), "{:?}", s.text());
    std::thread::sleep(Duration::from_millis(700));
    let ctrl_up: &[u8] = b"\x1b[1;5A";
    s.clear();
    s.send(ctrl_up);
    assert!(s.wait_for("2/2", Duration::from_secs(10)), "{:?}", s.text());
    s.send(b"c");
    // OSC 52 with "one\ntwo"
    assert!(s.wait_for("]52;cp;b25lCnR3bw==", Duration::from_secs(10)), "{:?}", s.text());
    s.clear();
    s.send(b" ");
    assert!(s.wait_for("2 lines folded", Duration::from_secs(10)), "{:?}", s.text());
    // Tab does the same as Space: unfold, and fold again
    for want in ["two", "2 lines folded"] {
        s.clear();
        s.send(b"\t");
        assert!(s.wait_for(want, Duration::from_secs(10)), "{:?}", s.text());
    }
    s.clear();
    // Enter leaves the command on the line, and a second one runs it
    s.send(b"\r");
    std::thread::sleep(Duration::from_millis(500));
    s.send(b"\r");
    assert!(s.wait_for("two", Duration::from_secs(10)), "{:?}", s.text());
}

#[test]
fn the_completions_and_the_history_float_over_the_output() {
    let s = Session::start("panel", "command_preview = 0\n", &[], &[]);
    wait_ready(&s);
    std::fs::write(s.home.join("zz-first"), "").unwrap();
    std::fs::write(s.home.join("zz-second"), "").unwrap();
    std::thread::sleep(Duration::from_millis(700));
    s.clear();
    s.send(b"echo got >zz-out zz-\t");
    assert!(s.wait_for("1/2", Duration::from_secs(10)), "{:?}", s.text());
    s.clear();
    // the first is on the line already; down to the second: the first Enter takes it (the list
    // closes, nothing runs), the next one runs it
    s.send(b"\x1b[B");
    std::thread::sleep(Duration::from_millis(300));
    s.send(b"\r");
    std::thread::sleep(Duration::from_millis(1000));
    assert!(!s.home.join("zz-out").exists(), "Enter ran the line when it should only take the completion");
    s.send(b"\r");
    for _ in 0..100 {
        if std::fs::read_to_string(s.home.join("zz-out")).is_ok_and(|t| t == "got zz-second\n") {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(std::fs::read_to_string(s.home.join("zz-out")).ok().as_deref(), Some("got zz-second\n"), "{:?}", s.text());
    std::thread::sleep(Duration::from_millis(700));
    // the history: search, take, run
    s.clear();
    s.send(b"\x12READY");
    assert!(s.wait_for("everywhere", Duration::from_secs(10)), "{:?}", s.text());
    std::thread::sleep(Duration::from_millis(300));
    s.send(b"\r");
    std::thread::sleep(Duration::from_millis(500));
    s.clear();
    s.send(b"\r");
    assert!(s.wait_for("READY42", Duration::from_secs(10)), "{:?}", s.text());
    let meta = std::fs::read_to_string(s.home.join(".brash_history.meta")).unwrap();
    assert!(meta.lines().any(|l| l.contains("\t0\t") && l.ends_with("echo got >zz-out zz-second")), "{meta}");
}

#[test]
fn tab_on_an_empty_line_takes_the_suggestion_without_running_it() {
    let s = Session::start("tabsuggest", "command_preview = 0\n", &[], &[]);
    wait_ready(&s);
    // a mistyped program: `touch` is what it suggests (command_preview only governs the faint text of Tab)
    s.send(b"toucj zz-made\r");
    std::thread::sleep(Duration::from_millis(1500));
    s.clear();
    s.send(b"\t");
    assert!(s.wait_for("touch zz-made", Duration::from_secs(10)), "{:?}", s.text());
    std::thread::sleep(Duration::from_millis(800));
    assert!(!s.home.join("zz-made").exists(), "Tab ran the suggestion");
    // it is only on the line: Enter runs it
    s.send(b"\r");
    for _ in 0..50 {
        if s.home.join("zz-made").exists() {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("Enter did not run the line that Tab had put there: {:?}", s.text());
}

#[test]
fn brash_inside_brash_does_nothing() {
    let s = Session::start("nested", "command_preview = 0\n", &[], &[]);
    wait_ready(&s);
    s.clear();
    s.send(b"brash\r");
    assert!(s.wait_for("already in brash", Duration::from_secs(10)), "{:?}", s.text());
    // no second brash was started: the next command runs here, and the banner of a new one never shows
    s.clear();
    s.send(b"echo back-in-the-same\r");
    assert!(s.wait_for("back-in-the-same", Duration::from_secs(10)), "{:?}", s.text());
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

/// What a full-screen program reads when the terminal answers its questions (emacs asks for
/// the terminal's version, colors and keyboard protocol on start): it must be exactly what the
/// terminal sent, not typed text.
#[test]
fn a_terminals_answers_reach_a_full_screen_program_untouched() {
    use std::os::unix::fs::PermissionsExt;
    let d = scratch("replies");
    let out = d.join("got.hex");
    let prog = d.join("fullscreen");
    // enter the alternate screen, ask, and keep the bytes that come back (as hex)
    std::fs::write(
        &prog,
        format!(
            "#!/bin/sh\nprintf '\\033[?1049h'\nstty raw -echo\nprintf '\\033]11;?\\033\\\\READY'\n\
             dd bs=1 count=@N@ 2>/dev/null | od -An -v -tx1 | tr -d ' \\n' > '{}'\nprintf '\\033[?1049l'\n",
            out.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&prog, std::fs::Permissions::from_mode(0o755)).unwrap();
    // what a terminal answers: device attributes, the background color, the keyboard protocol
    let reply: &[u8] = b"\x1b[?62;4;22c\x1b]11;rgb:1e1e/1e1e/2e2e\x1b\\\x1b[?0u";
    let script = std::fs::read_to_string(&prog).unwrap().replace("@N@", &reply.len().to_string());
    std::fs::write(&prog, script).unwrap();

    let s = Session::start("replies", "", &[], &[]);
    wait_ready(&s);
    s.send(format!("{}\r", prog.display()).as_bytes());
    assert!(s.wait_for("READY", Duration::from_secs(10)), "{:?}", s.text());
    s.send(reply);
    for _ in 0..100 {
        if out.exists() && std::fs::metadata(&out).map(|m| m.len() > 0).unwrap_or(false) {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let want: String = reply.iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(std::fs::read_to_string(&out).unwrap_or_default(), want, "the program did not get what the terminal sent");
}

/// The report: with emacs in a terminal, characters appeared in the buffer.
#[test]
fn emacs_gets_no_text_from_the_terminals_answers() {
    if std::process::Command::new("emacs").arg("--version").output().is_err() {
        eprintln!("skipping: emacs is not installed");
        return;
    }
    let d = scratch("emacs");
    let out = d.join("buffer.txt");
    let s = Session::start("emacs", "", &[], &[("TERM", "xterm-256color")]);
    wait_ready(&s);
    // after 4 s emacs writes down what its buffer holds, and ends
    s.send(
        format!(
            "emacs -nw -Q --eval '(run-with-timer 4 nil (lambda () (write-region (buffer-string) nil \"{}\") (kill-emacs)))'\r",
            out.display()
        )
        .as_bytes(),
    );
    // (the test terminal answers emacs's questions as a real one does, as soon as they come)
    for _ in 0..100 {
        if out.exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let buffer = std::fs::read_to_string(&out).unwrap_or_else(|_| format!("<no file> {:?}", s.text()));
    // *scratch* holds its own greeting (a comment) and nothing that was not typed
    for junk in ["62;4", "41;388", "388;0", "[?", "[>"] {
        assert!(!buffer.contains(junk), "{junk:?} was typed into the buffer: {buffer:?}");
    }
    assert!(buffer.trim_end().ends_with("enter text in its buffer."), "something was typed after the greeting: {buffer:?}");
}

#[test]
fn a_full_screen_program_is_told_when_the_window_changes_size() {
    use std::os::unix::fs::PermissionsExt;
    let d = scratch("winch");
    let out = d.join("size.txt");
    let prog = d.join("fullscreen");
    std::fs::write(
        &prog,
        format!(
            "#!/bin/sh\nprintf '\\033[?1049h'\ntrap 'stty size > {0}; printf \"\\033[?1049l\"; exit' WINCH\nprintf READY\nwhile :; do sleep 0.1; done\n",
            out.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&prog, std::fs::Permissions::from_mode(0o755)).unwrap();
    let s = Session::start("winch", "", &[], &[]);
    wait_ready(&s);
    s.send(format!("{}\r", prog.display()).as_bytes());
    assert!(s.wait_for("READY", Duration::from_secs(10)), "{:?}", s.text());
    std::thread::sleep(Duration::from_millis(300));
    s.resize(120, 40);
    for _ in 0..50 {
        if out.exists() && std::fs::metadata(&out).map(|m| m.len() > 0).unwrap_or(false) {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(std::fs::read_to_string(&out).unwrap_or_default().trim(), "40 120");
}

const WHEEL_UP: &[u8] = b"\x1b[<64;10;5M";
const WHEEL_DOWN: &[u8] = b"\x1b[<65;10;5M";

#[test]
fn the_wheel_belongs_to_brash_unless_the_bar_is_left_to_scroll() {
    let off = Session::start("wheel-off", "[system]\nfixed_bar = 0\n", &[], &[]);
    wait_ready(&off);
    assert!(!off.text().contains("\x1b[?1000h"), "the mouse was taken though it was turned off");

    // nothing said: on
    let on = Session::start("wheel-on", "", &[], &[]);
    on.wait_for("\x1b[?1000h", Duration::from_secs(20));
    assert!(on.text().contains("\x1b[?1000h") && on.text().contains("\x1b[?1006h"), "{:?}", on.text());
}

#[test]
fn the_wheel_scrolls_the_output_and_a_key_brings_it_back() {
    let s = Session::start("wheel", "", &[], &[]);
    wait_ready(&s);
    s.send(b"seq -f 'LINE%g' 1 100\r");
    assert!(s.wait_for("LINE100", Duration::from_secs(10)));
    std::thread::sleep(Duration::from_millis(800));

    // up: older lines appear, and the newest ones are not painted again
    s.clear();
    for _ in 0..15 {
        s.send(WHEEL_UP);
    }
    assert!(s.wait_for("LINE45", Duration::from_secs(10)), "the older lines did not appear: {:?}", s.text());
    std::thread::sleep(Duration::from_millis(300));
    let t = s.text();
    assert!(!t.contains("LINE99") && !t.contains("LINE100"), "the end of the output was painted while scrolled up");
    assert!(t.contains("\u{2193}"), "no mark that the output is scrolled: {t:?}");
    // the bar is not repainted by scrolling: nothing moved it, and no full-screen reset was sent
    assert!(!t.contains("\x1b[2J") && !t.contains("\x1b[3J") && !t.contains("\x1b[?1049"), "{t:?}");

    // down again: the end comes back
    s.clear();
    for _ in 0..15 {
        s.send(WHEEL_DOWN);
    }
    assert!(s.wait_for("LINE100", Duration::from_secs(10)), "{:?}", s.text());

    // up, then a key: it goes back to the end by itself (and the key is typed)
    for _ in 0..15 {
        s.send(WHEEL_UP);
    }
    assert!(s.wait_for("LINE45", Duration::from_secs(10)));
    s.clear();
    s.send(b"echo BACK$((1+1))");
    assert!(s.wait_for("LINE100", Duration::from_secs(10)), "{:?}", s.text());
    s.send(b"\r");
    assert!(s.wait_for("BACK2", Duration::from_secs(10)));
}

#[test]
fn output_that_comes_while_scrolled_waits_and_nothing_is_lost() {
    let s = Session::start("wheel-wait", "", &[], &[]);
    wait_ready(&s);
    s.send(b"seq -f 'OLD%g' 1 100\r");
    assert!(s.wait_for("OLD100", Duration::from_secs(10)));
    std::thread::sleep(Duration::from_millis(500));
    // a command that prints later, while we look at old lines
    s.send(b"sleep 1; echo NEWSTUFF$((1+1))\r");
    std::thread::sleep(Duration::from_millis(300));
    s.clear();
    for _ in 0..10 {
        s.send(WHEEL_UP);
    }
    assert!(s.wait_for("OLD", Duration::from_secs(10)));
    std::thread::sleep(Duration::from_millis(2500));
    assert!(!s.text().contains("NEWSTUFF2"), "new output moved the screen under the reader: {:?}", s.text());
    // back at the end it is there
    s.clear();
    for _ in 0..10 {
        s.send(WHEEL_DOWN);
    }
    assert!(s.wait_for("NEWSTUFF2", Duration::from_secs(10)), "{:?}", s.text());
}

#[test]
fn shift_page_up_and_down_scroll_like_the_wheel() {
    let s = Session::start("wheel-keys", "", &[], &[]);
    wait_ready(&s);
    s.send(b"seq -f 'ROW%g' 1 100\r");
    assert!(s.wait_for("ROW100", Duration::from_secs(10)));
    std::thread::sleep(Duration::from_millis(800));
    s.clear();
    s.send(b"\x1b[5;2~\x1b[5;2~"); // Shift+PageUp twice
    assert!(s.wait_for("ROW6", Duration::from_secs(10)) || s.wait_for("ROW5", Duration::from_secs(1)), "{:?}", s.text());
    assert!(!s.text().contains("ROW100"));
    s.clear();
    s.send(b"\x1b[6;2~\x1b[6;2~\x1b[6;2~"); // and down
    assert!(s.wait_for("ROW100", Duration::from_secs(10)), "{:?}", s.text());
}

// ── selecting text with the mouse (fixed_bar) ───────────────────────────────

/// What was put in the clipboard: the last OSC 52 the terminal was sent, decoded.
fn copied(s: &Session) -> Option<String> {
    use std::io::Write;
    let text = s.text();
    let start = text.rfind("\x1b]52;cp;")? + "\x1b]52;cp;".len();
    let end = start + text[start..].find('\x07')?;
    let mut child = std::process::Command::new("base64")
        .arg("-d")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .ok()?;
    child.stdin.take()?.write_all(&text.as_bytes()[start..end]).ok()?;
    Some(String::from_utf8_lossy(&child.wait_with_output().ok()?.stdout).to_string())
}

/// Where `needle` was last drawn: (row, column), counted from 1, as the mouse reports them.
fn where_is(s: &Session, needle: &str) -> Option<(u16, u16)> {
    let text = s.text();
    let at = text.rfind(needle)?;
    let before = &text[..at];
    let sgr = regex::Regex::new(r"\x1b\[[0-9;:]*m").unwrap();
    let pos = regex::Regex::new(r"\x1b\[(\d+);(\d+)H").unwrap();
    let last = pos.captures_iter(before).last()?;
    let (row, col): (u16, u16) = (last[1].parse().ok()?, last[2].parse().ok()?);
    let between = &before[last.get(0)?.end()..];
    let shown = sgr.replace_all(between, "");
    Some((row, col + shown.chars().count() as u16))
}

fn press(col: u16, row: u16) -> Vec<u8> {
    format!("\x1b[<0;{col};{row}M").into_bytes()
}
fn drag(col: u16, row: u16) -> Vec<u8> {
    format!("\x1b[<32;{col};{row}M").into_bytes()
}
fn release(col: u16, row: u16) -> Vec<u8> {
    format!("\x1b[<0;{col};{row}m").into_bytes()
}

/// Make the output region be drawn again (so that `where_is` can find what is in it).
fn redraw_region(s: &Session) {
    s.clear();
    s.send(WHEEL_UP);
    std::thread::sleep(Duration::from_millis(200));
    s.send(WHEEL_DOWN);
    std::thread::sleep(Duration::from_millis(400));
}

#[test]
fn a_drag_selects_and_copies_when_brash_does_the_selecting() {
    let s = Session::start("sel-drag", "[system]\nselection = 1\n", &[], &[]);
    wait_ready(&s);
    s.send(b"clear\r");
    std::thread::sleep(Duration::from_millis(600));
    s.send(b"echo ALPHA BRAVO; echo CHARLIE DELTA\r");
    assert!(s.wait_for("CHARLIE", Duration::from_secs(10)));
    std::thread::sleep(Duration::from_millis(600));
    redraw_region(&s);
    let (row1, col1) = where_is(&s, "ALPHA").expect("ALPHA was not drawn");
    let (row2, col2) = where_is(&s, "CHARLIE").expect("CHARLIE was not drawn");
    s.clear();
    // from the A of ALPHA to the E of CHARLIE's first six letters
    s.send(&press(col1, row1));
    s.send(&drag(col2 + 2, row2));
    s.send(&drag(col2 + 5, row2));
    s.send(&release(col2 + 5, row2));
    assert!(s.wait_for("Copied", Duration::from_secs(10)), "no word that it was copied: {:?}", s.text());
    let got = copied(&s).expect("nothing was sent to the clipboard");
    assert_eq!(got, "ALPHA BRAVO\nCHARLI", "{got:?}");
    assert!(s.text().contains("\x1b[7m"), "what was selected was not marked");
    // a key drops the selection (and is typed)
    s.clear();
    s.send(b"x");
    std::thread::sleep(Duration::from_millis(500));
    assert!(s.text().contains("\x1b[27m") || s.text().contains("x"), "{:?}", s.text());
}

#[test]
fn a_double_click_copies_a_word_and_a_triple_click_the_row() {
    let s = Session::start("sel-click", "[system]\nselection = 1\n", &[], &[]);
    wait_ready(&s);
    s.send(b"clear\r");
    std::thread::sleep(Duration::from_millis(600));
    s.send(b"echo /usr/bin/ls -la\r");
    assert!(s.wait_for("/usr/bin/ls", Duration::from_secs(10)));
    std::thread::sleep(Duration::from_millis(600));
    redraw_region(&s);
    // the output line (the command line above it has the same words)
    let text = s.text();
    let _ = text;
    // (the address is colored, so it is looked for alone)
    let (row, col) = where_is(&s, "/usr/bin/ls").expect("the line was not drawn");
    s.clear();
    for _ in 0..2 {
        s.send(&press(col + 5, row));
        s.send(&release(col + 5, row));
    }
    let ok = s.wait_for("Copied", Duration::from_secs(10));
    let t = s.text();
    assert!(ok, "tail: {:?}", &t[t.len().saturating_sub(900)..]);
    assert_eq!(copied(&s).as_deref(), Some("/usr/bin/ls"));
    // a third click: the row
    std::thread::sleep(Duration::from_millis(100));
    s.clear();
    s.send(&press(col + 5, row));
    s.send(&release(col + 5, row));
    // (the message may be the same text as before, and the screen only repaints what changed)
    for _ in 0..50 {
        if copied(&s).as_deref() == Some("/usr/bin/ls -la") {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(copied(&s).as_deref(), Some("/usr/bin/ls -la"));
}

#[test]
fn scrolling_while_dragging_reaches_what_is_off_screen() {
    let s = Session::start("sel-scroll", "[system]\nselection = 1\n", &[], &[]);
    wait_ready(&s);
    s.send(b"seq -f 'N%03g' 1 100\r");
    assert!(s.wait_for("N100", Duration::from_secs(10)));
    std::thread::sleep(Duration::from_millis(800));
    redraw_region(&s);
    let (row, col) = where_is(&s, "N100").expect("N100 was not drawn");
    s.clear();
    s.send(&press(col + 3, row));
    for _ in 0..10 {
        s.send(WHEEL_UP); // 30 rows up with the button down
    }
    std::thread::sleep(Duration::from_millis(500));
    s.send(&drag(col + 3, 2));
    s.send(&release(col + 3, 2));
    assert!(s.wait_for("Copied", Duration::from_secs(10)), "{:?}", s.text());
    let got = copied(&s).unwrap();
    // from a line far above down to N100: many lines, in order
    let lines: Vec<&str> = got.lines().collect();
    assert!(lines.len() > 25, "{} lines: {got:?}", lines.len());
    assert!(lines.last().is_some_and(|l| l.starts_with("N100")), "{got:?}");
    assert!(lines.windows(2).filter(|w| w[0].starts_with('N') && w[1].starts_with('N')).all(|w| w[0] < w[1]), "{got:?}");
}

#[test]
fn where_brash_does_not_select_it_says_how() {
    // a terminal that is not known to take the copy
    let s = Session::start("hint", "", &[], &[("TERM", "xterm-256color")]);
    wait_ready(&s);
    s.send(b"echo SOMETHING$((1+1))\r");
    assert!(s.wait_for("SOMETHING2", Duration::from_secs(10)));
    std::thread::sleep(Duration::from_millis(500));
    s.clear();
    s.send(&press(5, 5));
    s.send(&drag(20, 8));
    s.send(&release(20, 8));
    assert!(s.wait_for("Hold Shift", Duration::from_secs(10)), "{:?}", s.text());
    assert!(!s.text().contains("\x1b]52;"), "something was copied");
}

#[test]
fn the_hint_can_be_turned_off() {
    let s = Session::start("nohint", "[system]\nselect_hint = 0\n", &[], &[]);
    wait_ready(&s);
    s.clear();
    s.send(&press(5, 5));
    s.send(&drag(20, 8));
    s.send(&release(20, 8));
    std::thread::sleep(Duration::from_millis(1200));
    assert!(!s.text().contains("Hold Shift"), "{:?}", s.text());
}

#[test]
fn a_terminal_that_is_known_to_take_the_copy_gets_the_selection_without_being_told() {
    let s = Session::start("sel-auto", "", &[], &[("TERM", "xterm-kitty")]);
    wait_ready(&s);
    s.send(b"clear\r");
    std::thread::sleep(Duration::from_millis(600));
    s.send(b"echo AUTOWORD here\r");
    assert!(s.wait_for("AUTOWORD", Duration::from_secs(10)));
    std::thread::sleep(Duration::from_millis(600));
    redraw_region(&s);
    let (row, col) = where_is(&s, "AUTOWORD here").expect("not drawn");
    s.clear();
    s.send(&press(col, row));
    s.send(&release(col, row));
    s.send(&press(col, row));
    s.send(&release(col, row));
    assert!(s.wait_for("Copied", Duration::from_secs(10)), "{:?}", s.text());
    assert_eq!(copied(&s).as_deref(), Some("AUTOWORD"));
    assert!(!s.text().contains("Hold Shift"));
}

/// The first output line the region shows once it is scrolled as far up as it goes.
fn oldest_line_shown(conf: &str, lines: u32) -> u32 {
    let s = Session::start("scrollback", conf, &[], &[]);
    wait_ready(&s);
    s.send(format!("seq -f 'Z%g' 1 {lines}\r").as_bytes());
    assert!(s.wait_for(&format!("Z{lines}"), Duration::from_secs(60)));
    std::thread::sleep(Duration::from_millis(1500));
    s.clear();
    // every notch is 3 rows: far more than there are lines
    // (in small batches: a long burst of input stalls this test terminal, not brash's use)
    for _ in 0..(lines as usize / 2 / 300 + 1) {
        s.send(&WHEEL_UP.repeat(300));
        std::thread::sleep(Duration::from_millis(30));
    }
    std::thread::sleep(Duration::from_secs(4));
    let text = s.text();

    let numbers = regex::Regex::new(r"Z(\d+)").unwrap();
    // every line the region showed while going up: the smallest is the oldest there is
    numbers.captures_iter(&text).filter_map(|c| c[1].parse::<u32>().ok()).min().expect("no output line shown")
}

#[test]
fn how_many_lines_are_kept_is_configurable_but_never_less_than_20000() {
    // the default: the last 20000 lines (a few more rows are the lines the commands print)
    let kept_default = oldest_line_shown("", 30_000);
    assert!((9_990..=10_020).contains(&kept_default), "the oldest line shown is Z{kept_default}");
    // asking for more keeps more
    let kept_more = oldest_line_shown("[system]\nscrollback_lines = 40000\n", 30_000);
    assert!(kept_more <= 5, "the oldest line shown is Z{kept_more}");
}

#[test]
fn what_is_copied_is_what_was_under_the_drag_without_scrolling_first() {
    let s = Session::start("sel-plain", "[system]\nselection = 1\n", &[], &[]);
    wait_ready(&s);
    s.send(b"echo one two three four; seq 1 5; echo ALPHA BRAVO CHARLIE; echo tail line\r");
    assert!(s.wait_for("tail line", Duration::from_secs(10)));
    std::thread::sleep(Duration::from_millis(600));
    // the screen as the terminal has it: nothing was scrolled, the region was never repainted
    let (row, col) = where_is(&s, "BRAVO").expect("BRAVO was not drawn");
    s.clear();
    s.send(&press(col, row));
    s.send(&drag(col + 2, row));
    s.send(&release(col + 2, row));
    assert!(s.wait_for("Copied", Duration::from_secs(10)), "{:?}", s.text());
    let got = copied(&s).expect("nothing was copied");
    assert_eq!(got, "BRA", "{got:?}");
}

#[test]
fn holding_the_drag_at_the_edge_scrolls_by_itself_and_the_selection_follows() {
    let s = Session::start("sel-edge", "[system]\nselection = 1\n", &[], &[]);
    wait_ready(&s);
    s.send(b"seq -f 'L%g' 1 120\r");
    assert!(s.wait_for("L120", Duration::from_secs(10)));
    std::thread::sleep(Duration::from_millis(600));
    redraw_region(&s);
    let (row, col) = where_is(&s, "L118").expect("L118 was not drawn");
    s.clear();
    s.send(&press(col, row));
    s.send(&drag(col, row - 3));
    // up to the top row, and the mouse stays there, without a single movement
    s.send(&drag(col, 1));
    std::thread::sleep(Duration::from_millis(5000));
    s.send(&release(col, 1));
    assert!(s.wait_for("Copied", Duration::from_secs(10)), "{:?}", s.text());
    let got = copied(&s).expect("nothing was copied");
    assert!(got.contains("L1\nL2\nL3\n"), "it did not go up to the start: {got:?}");
    assert!(got.contains("L117\n"), "{got:?}");
}

#[test]
fn holding_the_drag_under_the_output_scrolls_down() {
    let s = Session::start("sel-auto-down", "[system]\nselection = 1\n", &[], &[]);
    wait_ready(&s);
    s.send(b"seq -f 'L%g' 1 120\r");
    assert!(s.wait_for("L120", Duration::from_secs(10)));
    std::thread::sleep(Duration::from_millis(600));
    s.send(&WHEEL_UP.repeat(10)); // 30 rows up
    std::thread::sleep(Duration::from_millis(500));
    let (row, col) = where_is(&s, "L9").or_else(|| where_is(&s, "L8")).expect("nothing drawn");
    s.clear();
    s.send(&press(col, row));
    s.send(&drag(col, 29)); // into the bar
    std::thread::sleep(Duration::from_millis(2500));
    s.send(&release(col, 29));
    assert!(s.wait_for("Copied", Duration::from_secs(10)), "{:?}", s.text());
    let got = copied(&s).expect("nothing was copied");
    assert!(got.lines().last().unwrap().starts_with("L12") || got.contains("L120"), "{:?}", got.lines().last());
}

#[test]
fn a_click_on_the_directory_in_the_bar_copies_it_and_the_middle_button_pastes_it() {
    let s = Session::start("sel-token", "bar_above_left = \"DIR:\\w\"\n[system]\nselection = 1\n", &[], &[]);
    wait_ready(&s);
    std::thread::sleep(Duration::from_millis(500));
    // the row above the bar, at the left (it is not repainted: nothing in it changes)
    let (row, col) = (26, 1);
    s.clear();
    // the directory (shown as ~) comes after "DIR:"
    s.send(&press(col + 4, row));
    s.send(&release(col + 4, row));
    assert!(s.wait_for("Copied", Duration::from_secs(10)), "{:?}", s.text());
    let got = copied(&s).expect("nothing was copied");
    assert!(got.starts_with('/'), "{got:?}");
    // the middle button puts it on the line
    s.clear();
    s.send(b"\x1b[<1;10;5M\x1b[<1;10;5m");
    std::thread::sleep(Duration::from_millis(600));
    assert!(s.text().contains(&got), "{:?}", s.text());
}

#[test]
fn brash_update_talks_on_the_terminal_and_not_at_the_right_of_the_bar() {
    // a repository that does not exist: the answer is a failure, with or without a network
    let s = Session::start("update", "", &[], &[("BRASH_REPO", "brash-no-such-owner/brash-no-such-repo")]);
    wait_ready(&s);
    s.send(b"brash-update\r");
    assert!(s.wait_for("looking for a new version", Duration::from_secs(10)), "{:?}", s.text());
    assert!(s.wait_for("brash-update: ", Duration::from_secs(30)), "{:?}", s.text());
    // the old name still works, and the bar's right end never said anything about it
    assert!(!s.text().contains("upgrade failed"), "{:?}", s.text());
}

#[test]
fn asking_a_brash_built_from_source_to_update_itself_is_told() {
    let s = Session::start("noupdate", "[system]\nauto_upgrade = 1\n", &[], &[]);
    assert!(s.wait_for("auto_upgrade = 1 has no effect", Duration::from_secs(10)), "{:?}", s.text());
}

/// A `curl` that answers that the latest release is 9.9.9, for the `PATH` of a session.
fn curl_with_a_new_release(tag: &str) -> (std::path::PathBuf, String) {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("brash-curl-{}-{}", tag, std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let curl = dir.join("curl");
    std::fs::write(&curl, "#!/bin/sh\nprintf https://github.com/x/y/releases/tag/v9.9.9\ntouch \"$0.asked\"\n").unwrap();
    std::fs::set_permissions(&curl, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!("{}:{}", dir.display(), std::env::var("PATH").unwrap());
    (dir, path)
}

#[test]
fn a_new_release_that_will_not_be_installed_is_said_at_startup() {
    let (_dir, path) = curl_with_a_new_release("said");
    let s = Session::start("newrelease", "", &[], &[("PATH", &path), ("BRASH_NO_UPGRADE", "")]);
    assert!(s.wait_for("9.9.9", Duration::from_secs(10)), "{:?}", s.text());
}

#[test]
fn update_notice_0_does_not_even_look_for_a_new_release() {
    let (dir, path) = curl_with_a_new_release("quiet");
    let s = Session::start("nonotice", "[system]\nupdate_notice = 0\n", &[], &[("PATH", &path), ("BRASH_NO_UPGRADE", "")]);
    wait_ready(&s);
    std::thread::sleep(Duration::from_secs(1));
    assert!(!dir.join("curl.asked").exists() && !s.text().contains("9.9.9"), "{:?}", s.text());
}

#[test]
fn shift_tab_goes_through_the_modes_unless_it_is_turned_off() {
    let conf = "bar_under_left = \"UNDERROW\"\n";
    let s = Session::start("shifttab", conf, &[], &[]);
    assert!(s.wait_for("UNDERROW", Duration::from_secs(10)), "{:?}", s.text());
    wait_ready(&s);
    // full -> simple (no under row) -> minimal -> empty -> full: the under row comes back
    for _ in 0..3 {
        s.send(b"\x1b[Z");
        std::thread::sleep(Duration::from_millis(300));
    }
    s.clear();
    s.send(b"\x1b[Z");
    assert!(s.wait_for("UNDERROW", Duration::from_secs(10)), "{:?}", s.text());

    let s = Session::start("noshifttab", "shift_tab_mode = 0\nbar_under_left = \"UNDERROW\"\nmode = \"empty\"\n", &[], &[]);
    wait_ready(&s);
    s.send(b"\x1b[Z");
    std::thread::sleep(Duration::from_millis(600));
    assert!(!s.text().contains("UNDERROW"), "{:?}", s.text());
}

#[test]
fn brash_version_prints_the_version_and_the_internal_commands_are_completed() {
    let s = Session::start("version", "", &[], &[]);
    wait_ready(&s);
    s.send(b"brash-vers\t");
    std::thread::sleep(Duration::from_millis(500));
    s.send(b"\r");
    assert!(s.wait_for(&format!("brash {}", env!("CARGO_PKG_VERSION")), Duration::from_secs(10)), "{:?}", s.text());
}

#[test]
fn nothing_is_left_empty_under_the_bar_unless_bottom_margin_says_so() {
    // a mark in the under row (cpu and memory, its default, do not exist on macOS): the row it is
    // drawn on says how many rows are free below it
    let row_of = |conf: &str, tag: &str| -> usize {
        let s = Session::start(tag, &format!("bar_under_right = \"UNDER-MARK\"\n{conf}"), &[], &[]);
        assert!(s.wait_for("UNDER-MARK", Duration::from_secs(10)), "{:?}", s.text());
        let text = s.text();
        // the cursor move before the text is the row it is drawn on: `ESC [ row ; col H`
        let before = &text[..text.find("UNDER-MARK").unwrap()];
        let h = before.rfind('H').unwrap();
        let start = before[..h].rfind('[').unwrap();
        before[start + 1..h].split(';').next().unwrap().parse().unwrap()
    };
    assert_eq!(row_of("", "margin0"), 30, "the under row is the last row of the screen");
    assert_eq!(row_of("bottom_margin = 2\n", "margin2"), 28);
}

#[test]
fn the_output_is_searched_and_its_links_are_clicked() {
    // (as over ssh: an address is copied, not opened in a browser, on macOS too)
    let s = Session::start("find", "", &[], &[("SSH_CONNECTION", "test")]);
    wait_ready(&s);
    std::thread::sleep(Duration::from_millis(700));
    s.send(b"printf 'nee%s\\n' dle dle; echo http://x.org/hi\r");
    assert!(s.wait_for("needle", Duration::from_secs(10)), "{:?}", s.text());
    std::thread::sleep(Duration::from_millis(700));
    s.send(b"\x1b/");
    std::thread::sleep(Duration::from_millis(300));
    s.clear();
    // (pasted in one go: written key by key, only the digits that change are sent again)
    s.send(b"\x1b[200~needle\x1b[201~");
    assert!(s.wait_for("1/2", Duration::from_secs(10)), "{:?}", s.text());
    s.send(b"\x1b");
    std::thread::sleep(Duration::from_millis(500));
    // Ctrl+click: with no desktop the address is copied (OSC 52). Its row is not known: try them
    s.clear();
    for row in 1..15 {
        s.send(format!("\x1b[<16;3;{row}M\x1b[<16;3;{row}m").as_bytes());
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(s.wait_for("]52;cp;aHR0cDovL3gub3JnL2hp", Duration::from_secs(10)), "{:?}", s.text());
}

#[test]
fn the_bar_fills_up_with_the_progress_of_the_command() {
    let s = Session::start("progress", "", &[], &[]);
    wait_ready(&s);
    std::thread::sleep(Duration::from_millis(700));
    s.clear();
    s.send(b"printf '\\rwork 45%%'; sleep 2; echo\r");
    // (the line grows a few cells at a time: what is written is the sum of them)
    let filled = |s: &Session| s.text().matches('━').count() >= 8;
    let start = Instant::now();
    while !filled(&s) && start.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(filled(&s), "{:?}", s.text());
}

#[test]
fn the_list_of_completions_follows_what_is_written_and_rubbed_out() {
    let s = Session::start("follow", "command_preview = 0\n", &[], &[]);
    wait_ready(&s);
    for name in ["zz-first", "zz-second", "zz-sx"] {
        std::fs::write(s.home.join(name), "").unwrap();
    }
    std::thread::sleep(Duration::from_millis(700));
    s.clear();
    s.send(b"echo got zz-\t");
    assert!(s.wait_for("1/3", Duration::from_secs(10)), "{:?}", s.text());
    // one Backspace takes the whole proposal away (back to `zz-`), then `zz-s`: two are left, and
    // Tab takes the first of them
    s.send(b"\x7fs");
    std::thread::sleep(Duration::from_millis(300));
    s.clear();
    s.send(b"\t");
    assert!(s.wait_for("1/2", Duration::from_secs(10)), "{:?}", s.text());
    // the first Enter takes the one chosen, the second runs the line
    s.send(b"\r");
    std::thread::sleep(Duration::from_millis(500));
    s.send(b"\r");
    assert!(s.wait_for("got zz-second", Duration::from_secs(10)), "{:?}", s.text());
}

#[test]
fn a_theme_is_chosen_in_the_gallery() {
    let s = Session::start("themes", "", &["--themes"], &[]);
    assert!(s.wait_for("filter:", Duration::from_secs(10)), "{:?}", s.text());
    s.send(b"dracu");
    std::thread::sleep(Duration::from_millis(500));
    s.send(b"\r");
    assert!(s.wait_for("written in", Duration::from_secs(10)), "{:?}", s.text());
    let conf = std::fs::read_to_string(s.home.join("cfg/brash/brash.conf")).unwrap();
    assert!(conf.contains("theme = \"dracula\"") && conf.contains("show_banner = 0"), "{conf}");
}

#[test]
fn a_proposed_completion_is_not_yours_until_you_take_it() {
    let s = Session::start("propose", "command_preview = 0\n", &[], &[]);
    wait_ready(&s);
    for name in ["qq-conf", "qq-cors", "uni-only"] {
        std::fs::write(s.home.join(name), "").unwrap();
    }
    std::thread::sleep(Duration::from_millis(700));
    let run = |keys: &[&[u8]], want: &str| {
        s.clear();
        for k in keys {
            s.send(k);
            std::thread::sleep(Duration::from_millis(250));
        }
        s.send(b"\r");
        assert!(s.wait_for(want, Duration::from_secs(10)), "{want}: {:?}", s.text());
        std::thread::sleep(Duration::from_millis(700));
    };
    // (printed between brackets: the line with the command does not have it like that)
    // a sign takes the proposal and goes after it
    run(&[b"printf '<%s>\\n' q\t", b".bak"], "<qq-conf.bak>");
    // Backspace takes the proposal away whole (what both share stays), also when there was only one
    run(&[b"printf '<%s>\\n' q\t", b"\x7f"], "<qq-co>");
    run(&[b"printf '<%s>\\n' uni\t", b"\x7f"], "<uni>");
    // a letter goes in place of the proposal
    run(&[b"printf '<%s>\\n' q\t", b"z"], "<qq-coz>");
}

#[test]
fn the_completions_keep_what_they_share_and_put_first_what_you_use() {
    let s = Session::start("ranked", "command_preview = 0\ncompletion_anywhere = 1\n", &[], &[]);
    wait_ready(&s);
    for name in ["informe-01", "informe-02"] {
        std::fs::write(s.home.join(name), "").unwrap();
    }
    std::thread::sleep(Duration::from_millis(700));
    let run = |keys: &[&[u8]], want: &str| {
        s.clear();
        for k in keys {
            s.send(k);
            std::thread::sleep(Duration::from_millis(250));
        }
        s.send(b"\r");
        assert!(s.wait_for(want, Duration::from_secs(10)), "{want}: {:?}", s.text());
        std::thread::sleep(Duration::from_millis(700));
    };
    // one Backspace leaves what both share, a second one what was written
    run(&[b"printf '<%s>\\n' inf\t", b"\x7f"], "<informe-0>");
    run(&[b"printf '<%s>\\n' inf\t", b"\x7f", b"\x7f"], "<inf>");
    // by the middle of the name
    run(&[b"printf '<%s>\\n' rme-02\t"], "<informe-02>");
    // and it is now the one proposed first
    run(&[b"printf '<%s>\\n' inf\t", b" x"], "<x>");
    assert!(s.text().contains("<informe-02>"), "{:?}", s.text());
}

#[test]
fn the_arguments_of_a_program_are_asked_to_fish_or_to_bash() {
    use std::os::unix::fs::PermissionsExt;
    // stand-ins for both, so that the test does not depend on what is installed
    let bin = std::env::temp_dir().join(format!("brash-pty-args-bin-{}", std::process::id()));
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::write(bin.join("fish"), "#!/bin/sh\nprintf 'checkout\\tSwitch branches\\ncherry\\tFind commits\\n'\n").unwrap();
    std::fs::set_permissions(bin.join("fish"), std::fs::Permissions::from_mode(0o755)).unwrap();
    let script = bin.join("bash_completion");
    std::fs::write(&script, "_mine() { COMPREPLY=(zz-from-bash); }\n_comp_load() { complete -F _mine \"$1\"; }\n").unwrap();
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());

    let s = Session::start("args-fish", "command_preview = 0\ncompletion_from = auto\n", &[], &[("PATH", &path)]);
    wait_ready(&s);
    std::thread::sleep(Duration::from_millis(700));
    s.clear();
    s.send(b"printf '<%s>\\n' che\t");
    assert!(s.wait_for("Switch branches", Duration::from_secs(10)), "{:?}", s.text());
    s.send(b"\r"); // takes the one chosen
    std::thread::sleep(Duration::from_millis(500));
    s.send(b"\r"); // runs it
    assert!(s.wait_for("<checkout>", Duration::from_secs(10)), "{:?}", s.text());

    let script = script.to_string_lossy().to_string();
    let s = Session::start("args-bash", "command_preview = 0\ncompletion_from = bash\n", &[], &[("BRASH_BASH_COMPLETION", &script)]);
    wait_ready(&s);
    std::thread::sleep(Duration::from_millis(700));
    s.clear();
    s.send(b"printf '<%s>\\n' zz\t");
    std::thread::sleep(Duration::from_millis(700));
    s.send(b"\r");
    assert!(s.wait_for("<zz-from-bash>", Duration::from_secs(10)), "{:?}", s.text());
    let _ = std::fs::remove_dir_all(&bin);
}

#[test]
fn the_persistent_shell_keeps_its_state_and_its_jobs() {
    let s = Session::start("persist", "command_preview = 0\nbar_under_right = \"jobs:\\j\"\n[system]\npersistent_shell = 1\n", &[], &[("SHELL", "/bin/bash")]);
    std::fs::write(s.home.join(".bashrc"), "echo startup-noise\nfrom_rc() { echo rc-$((6*7)); }\n").unwrap();
    wait_ready(&s);
    let run = |line: &str, want: &str| {
        std::thread::sleep(Duration::from_millis(700));
        s.clear();
        s.send(line.as_bytes());
        s.send(b"\r");
        assert!(s.wait_for(want, Duration::from_secs(10)), "{line}: {want}: {:?}", s.text());
    };
    // what the startup file defines is there, and what it prints is not shown
    run("from_rc", "rc-42");
    assert!(!s.text().contains("startup-noise"), "{:?}", s.text());
    // variables, functions and `$?` stay from one command to the next
    run("X=41; plus() { echo \"sum=$((X+1))\"; mkdir -p sub; cd sub; }", "✓");
    run("plus", "sum=42");
    // the function moved: brash follows
    run("printf 'at=%s\\n' \"${PWD##*/}\"", "at=sub");
    run("false", "exit 1");
    run("echo \"was=$?\"", "was=1");
    run("export Y=exp; printf 'v=%s\\n' \"$Y\"", "v=exp");
    // a job: stopped, listed, brought back and interrupted
    std::thread::sleep(Duration::from_millis(700));
    s.send(b"sleep 30\r");
    std::thread::sleep(Duration::from_millis(900));
    s.clear();
    s.send(b"\x1a");
    assert!(s.wait_for("Stopped", Duration::from_secs(10)), "{:?}", s.text());
    run("jobs | tr a-z A-Z", "SLEEP 30");
    std::thread::sleep(Duration::from_millis(700));
    s.clear();
    s.send(b"fg\r");
    std::thread::sleep(Duration::from_millis(900));
    s.send(b"\x03");
    assert!(s.wait_for("exit 130", Duration::from_secs(10)), "{:?}", s.text());
    // what asks for an answer gets it, and sees it typed
    std::thread::sleep(Duration::from_millis(700));
    s.send(b"read -r name; echo \"hello=$name\"\r");
    std::thread::sleep(Duration::from_millis(900));
    s.clear();
    s.send(b"ana\r");
    assert!(s.wait_for("hello=ana", Duration::from_secs(10)), "{:?}", s.text());
    // a job in the background writes when no command runs, and leaving warns about jobs
    run("(sleep 1; echo late-$((3+3))) &", "✓");
    assert!(s.wait_for("late-6", Duration::from_secs(10)), "{:?}", s.text());
    run("sleep 30 &", "✓");
    run("exit", "there are jobs");
    run("kill $!; sleep 0.3", "✓");
    // a program that has the whole terminal, run by the same shell
    run("sh -c 'echo full-$((1+1))'", "full-2");
    // the shell goes away, even leaving a job that has the terminal: another one comes
    run("sleep 20 &", "✓");
    run("kill -9 $$", "the shell ended");
    run("echo \"back-$((2+3)) [$X]\"", "back-5 []");
}

#[test]
fn z_jumps_to_a_directory_that_was_used() {
    let s = Session::start("jump", "command_preview = 0\n", &[], &[]);
    std::fs::create_dir_all(s.home.join("deep/inside/target-dir")).unwrap();
    wait_ready(&s);
    let run = |line: &str, want: &str| {
        std::thread::sleep(Duration::from_millis(700));
        s.clear();
        s.send(line.as_bytes());
        s.send(b"\r");
        assert!(s.wait_for(want, Duration::from_secs(10)), "{line}: {want}: {:?}", s.text());
    };
    run("cd deep/inside/target-dir", "✓");
    run("true", "✓");
    run("cd", "✓");
    run("z targ", "✓");
    run("printf 'at=%s\\n' \"${PWD##*/}\"", "at=target-dir");
    run("z nowhere-at-all", "among those you have used");
}

#[test]
fn the_persistent_shell_can_be_zsh() {
    let Some(zsh) = ["/bin/zsh", "/usr/bin/zsh"].into_iter().find(|p| std::path::Path::new(p).exists()) else { return };
    let s = Session::start("zshpersist", "command_preview = 0\nhighlight = 0\n[system]\npersistent_shell = 1\n", &[], &[("SHELL", zsh)]);
    std::fs::write(s.home.join(".zshrc"), "from_rc() { echo rc-$((6*7)); }\n").unwrap();
    wait_ready(&s);
    let run = runner(&s);
    run("from_rc", "rc-42");
    run("X=41; plus() { echo \"sum=$((X+1))\"; mkdir -p sub; cd sub }", "✓");
    run("plus", "sum=42");
    run("printf 'at=%s\\n' \"${PWD##*/}\"", "at=sub");
    run("false", "exit 1");
    run("echo \"was=$?\"", "was=1");
    run("no-such-thing", "zsh: command not found");
    std::thread::sleep(Duration::from_millis(700));
    s.send(b"sleep 30\r");
    std::thread::sleep(Duration::from_millis(900));
    s.clear();
    s.send(b"\x1a");
    assert!(s.wait_for("suspended", Duration::from_secs(10)), "{:?}", s.text());
    std::thread::sleep(Duration::from_millis(700));
    s.clear();
    s.send(b"fg\r");
    std::thread::sleep(Duration::from_millis(900));
    s.send(b"\x03");
    assert!(s.wait_for("exit 130", Duration::from_secs(10)), "{:?}", s.text());
}

fn runner(s: &Session) -> impl Fn(&str, &str) + '_ {
    move |line: &str, want: &str| {
        std::thread::sleep(Duration::from_millis(700));
        s.clear();
        s.send(line.as_bytes());
        s.send(b"\r");
        assert!(s.wait_for(want, Duration::from_secs(10)), "{line}: {want}: {:?}", s.text());
    }
}

#[test]
fn what_ran_can_be_compared_shared_and_watched() {
    let s = Session::start("blocktools", "command_preview = 0\nhighlight = 0\n", &[], &[]);
    wait_ready(&s);
    let run = runner(&s);
    std::fs::write(s.home.join("data"), "same\nbefore\n").unwrap();
    run("cat data", "before");
    run("brash-diff", "only once here");
    std::fs::write(s.home.join("data"), "same\nafter\n").unwrap();
    run("cat data", "after");
    run("brash-diff", "+ after");
    run("brash-share", "written:");
    // and its text is sent to the clipboard (OSC 52; `<svg` in base64 begins so)
    assert!(s.wait_for("52;cp;PHN2Z", Duration::from_secs(10)), "{:?}", s.text());
    let picture = std::fs::read_dir(&s.home).unwrap().flatten().find(|e| e.file_name().to_string_lossy().ends_with(".svg")).expect("a picture");
    let svg = std::fs::read_to_string(picture.path()).unwrap();
    assert!(svg.contains(">after</text>") && svg.contains("cat data"), "{svg}");
    std::fs::remove_file(picture.path()).unwrap();
    // watched: it runs again by itself when a file changes
    run("brash-watch cat data", "after");
    std::thread::sleep(Duration::from_millis(1500));
    s.clear();
    std::fs::write(s.home.join("data"), "same\nchanged-again\n").unwrap();
    assert!(s.wait_for("changed-again", Duration::from_secs(10)), "{:?}", s.text());
}

#[test]
fn recipes_the_palette_and_what_you_meant() {
    let s = Session::start("recipes", "command_preview = 0\nhighlight = 0\n", &[], &[]);
    wait_ready(&s);
    let run = runner(&s);
    run("recipe add two printf '<%s:%s>\\n' {{first}} {{second}}", "kept:");
    // on the line with its holes: type, Tab, type
    std::thread::sleep(Duration::from_millis(700));
    s.send(b"recipe two\r");
    std::thread::sleep(Duration::from_millis(500));
    s.clear();
    s.send(b"\r");
    assert!(s.wait_for("fill the holes", Duration::from_secs(10)), "{:?}", s.text());
    s.send(b"uno\tdos");
    run("", "<uno:dos>");
    // the palette finds it too
    std::thread::sleep(Duration::from_millis(700));
    s.send(b"\x1bp");
    std::thread::sleep(Duration::from_millis(500));
    s.send(b"two");
    std::thread::sleep(Duration::from_millis(500));
    s.send(b"\r");
    std::thread::sleep(Duration::from_millis(500));
    s.send(b"a\tb");
    run("", "<a:b>");
    // a typo: → takes what was meant
    run("prinft 'x%sx\\n' ok", "did you mean");
    std::thread::sleep(Duration::from_millis(500));
    s.send(b"\x1b[C");
    run("", "xokx");
}

#[test]
fn commands_of_several_lines() {
    let s = Session::start("multiline", "command_preview = 0\nhighlight = 0\n", &[], &[]);
    wait_ready(&s);
    let run = runner(&s);
    // unfinished: Enter goes to the next line
    std::thread::sleep(Duration::from_millis(500));
    s.send(b"for i in one two; do\r");
    std::thread::sleep(Duration::from_millis(500));
    s.send(b"printf '<%s>\\n' \"$i\"\r");
    std::thread::sleep(Duration::from_millis(500));
    s.clear();
    s.send(b"done\r");
    assert!(s.wait_for("<two>", Duration::from_secs(10)), "{:?}", s.text());
    // Alt+Enter makes a line; ↑ goes back up in it to correct
    std::thread::sleep(Duration::from_millis(500));
    s.send(b"echo [A\x1b\recho [B]");
    std::thread::sleep(Duration::from_millis(500));
    s.send(b"\x1b[A");
    std::thread::sleep(Duration::from_millis(500));
    s.send(b"\x05]");
    run("", "[A]");
    // what was run comes back from the history whole
    std::thread::sleep(Duration::from_millis(500));
    s.clear();
    s.send(b"\x1b[A");
    std::thread::sleep(Duration::from_millis(300));
    run("", "[B]");
    let history = std::fs::read_to_string(s.home.join(".brash_history")).unwrap();
    assert!(history.lines().any(|l| l == "echo [A]\u{2028}echo [B]"), "{history:?}");
}

#[test]
fn the_editor_things_of_the_output_and_tables() {
    let s = Session::start("editpick", "command_preview = 0\nhighlight = 0\n", &[], &[]);
    // a stand-in editor: it writes the line itself
    let editor = s.home.join("ed.sh");
    std::fs::write(&editor, "#!/bin/sh\nprintf 'echo from-the-%s\\n' editor > \"$1\"\n").unwrap();
    std::fs::set_permissions(&editor, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    wait_ready(&s);
    let run = runner(&s);
    run(&format!("export EDITOR={}", editor.display()), "✓");
    std::thread::sleep(Duration::from_millis(700));
    s.send(b"\x18\x05");
    std::thread::sleep(Duration::from_millis(900));
    run("", "from-the-editor");
    // something printed before, taken with Alt+O
    run("printf 'id: %s\\n' abc$((100+23))xyz", "abc123xyz");
    std::thread::sleep(Duration::from_millis(700));
    s.send(b"printf '[%s]\\n' ");
    s.send(b"\x1bo");
    std::thread::sleep(Duration::from_millis(500));
    s.send(b"xyz");
    std::thread::sleep(Duration::from_millis(500));
    s.send(b"\r");
    std::thread::sleep(Duration::from_millis(300));
    run("", "[abc123xyz]");
    // a table: sort by the second column and take a cell
    run("printf 'name,size\\nbig,300\\nsmall,%s\\n' 4", "small,4");
    std::thread::sleep(Duration::from_millis(700));
    s.clear();
    s.send(b"brash-table\r");
    assert!(s.wait_for("take the cell", Duration::from_secs(10)), "{:?}", s.text());
    std::thread::sleep(Duration::from_millis(300));
    s.send(b"\x1b[C");
    s.send(b"s");
    std::thread::sleep(Duration::from_millis(300));
    s.send(b"\x1b[D");
    std::thread::sleep(Duration::from_millis(300));
    s.send(b"\r");
    std::thread::sleep(Duration::from_millis(700));
    s.send(b"\x01printf '{%s}\\n' ");
    run("", "{small}");
}

/// The screen as a terminal would show it: `brash` in tmux, if there is one.
#[test]
fn after_block_mode_what_comes_next_does_not_write_over_the_output() {
    // (a server of its own: two runs of the tests at once would type in the same one)
    let server = format!("brash-test-blocks-{}", std::process::id());
    let tmux = |args: &[&str]| std::process::Command::new("tmux").args(["-L", &server]).args(args).output();
    if tmux(&["-V"]).is_err() {
        return;
    }
    let home = std::env::temp_dir().join(format!("brash-blockscreen-{}", std::process::id()));
    std::fs::create_dir_all(home.join("brash")).unwrap();
    std::fs::write(home.join("brash/brash.conf"), "[style]\nshow_banner = 0\ncommand_preview = 0\n[system]\nauto_upgrade = 0\nupdate_notice = 0\n").unwrap();
    let h = home.to_string_lossy().to_string();
    let start = format!("env HOME={h} XDG_CONFIG_HOME={h} SHELL=/bin/sh BRASH_NO_UPGRADE=1 {}", env!("CARGO_BIN_EXE_brash"));
    let _ = tmux(&["kill-server"]);
    tmux(&["-f", "/dev/null", "new-session", "-d", "-x", "80", "-y", "24", "-c", &h, &start]).unwrap();
    let pause = |ms| std::thread::sleep(Duration::from_millis(ms));
    let keys = |k: &[&str]| {
        tmux(&[&["send-keys"], k].concat()).unwrap();
        pause(700);
    };
    let run = |line: &str| {
        keys(&["-l", line]);
        keys(&["Enter"]);
    };
    pause(2000);
    run("seq 30");
    run("seq 101 105");
    keys(&["C-Up"]);
    keys(&["Escape"]);
    // a command that makes the bar grow, and shrink when it runs
    run(&format!("echo {}", "y".repeat(170)));
    pause(700);
    let screen = String::from_utf8_lossy(&tmux(&["capture-pane", "-p"]).unwrap().stdout).into_owned();
    let _ = tmux(&["kill-server"]);
    let _ = std::fs::remove_dir_all(&home);
    for line in ["101", "105", "yyyy"] {
        assert!(screen.lines().any(|l| l.starts_with(line)), "{line}: {screen}");
    }
}

#[test]
fn the_tour_is_walked_and_gives_its_example() {
    let s = Session::start("tour", "", &[], &[]);
    wait_ready(&s);
    let long = Duration::from_secs(10);
    let pause = || std::thread::sleep(Duration::from_millis(600));
    s.send(b"brash-tour\r");
    // the menu first, with the introduction chosen; Enter opens it
    assert!(s.wait_for("what would you like to see", long), "{:?}", s.text());
    s.send(b"\r");
    assert!(s.wait_for("Welcome", long), "{:?}", s.text());
    s.send(b" ");
    pause();
    // Enter takes the example of the page to the line; nothing runs until another Enter
    s.send(b"\r");
    pause();
    s.clear();
    s.send(b" > /dev/null 2>&1; echo $((400+1))done\r");
    assert!(s.wait_for("401done", long), "{:?}", s.text());
    assert!(s.text().contains("git status"), "{:?}", s.text());
}

#[test]
fn what_was_printed_is_used_again_gone_through_and_saved() {
    let s = Session::start("reuse", "command_preview = 0\nhighlight = 0\n[system]\neditor = \"echo EDITED\"\n", &[], &[]);
    wait_ready(&s);
    let run = runner(&s);
    std::fs::write(s.home.join("x.rs"), "").unwrap();
    std::fs::write(s.home.join("list"), "apple\nbanana\nerror at x.rs:7:2 here\nand x.rs:9\n").unwrap();
    run("cat list", "banana");
    // `| command` reads what was printed, and another one reads the same
    run("| grep -c an", "2");
    run("| tr a-z A-Z", "BANANA");
    // Alt+E goes through the places, one after another
    std::thread::sleep(Duration::from_millis(700));
    run("cat list", "banana");
    std::thread::sleep(Duration::from_millis(700));
    s.clear();
    s.send(b"\x1be");
    assert!(s.wait_for("EDITED +7", Duration::from_secs(10)), "{:?}", s.text());
    std::thread::sleep(Duration::from_millis(700));
    s.clear();
    s.send(b"\x1be");
    assert!(s.wait_for("EDITED +9", Duration::from_secs(10)), "{:?}", s.text());
    std::thread::sleep(Duration::from_millis(700));
    // a secret is not written in what is saved
    run("echo API_TOKEN=hunter2hunter", "hunter2");
    run("brash-save out.sh", "hidden");
    let script = std::fs::read_to_string(s.home.join("out.sh")).unwrap();
    assert!(script.starts_with("#!") && script.contains("cat list\n") && script.contains("API_TOKEN=••••"), "{script}");
    assert!(!script.contains("hunter2"), "{script}");
    run("brash-save out.cast", "written:");
    let cast = std::fs::read_to_string(s.home.join("out.cast")).unwrap();
    assert!(cast.starts_with("{\"version\": 2") && cast.contains("banana") && !cast.contains("hunter2"), "{cast}");
    // it does not write over what is there
    run("brash-save out.sh", "cannot write");
}

#[test]
fn json_and_a_chart_have_screens_of_their_own_and_a_block_stays_pinned() {
    let s = Session::start("views", "command_preview = 0\nhighlight = 0\n", &[], &[]);
    wait_ready(&s);
    let run = runner(&s);
    std::fs::write(s.home.join("d.json"), "{\"servers\": [{\"name\": \"web-one\"}]}\n").unwrap();
    std::fs::write(s.home.join("t.csv"), "name,load\nweb,4\ndb,8\n").unwrap();
    run("cat d.json", "servers");
    std::thread::sleep(Duration::from_millis(700));
    s.clear();
    s.send(b"brash-json\r");
    assert!(s.wait_for("servers", Duration::from_secs(10)) && s.wait_for("\x1b[?1049h", Duration::from_secs(10)), "{:?}", s.text());
    // search, and the path goes to the line
    s.send(b"/web-one\r");
    std::thread::sleep(Duration::from_millis(400));
    s.send(b"\r");
    std::thread::sleep(Duration::from_millis(700));
    s.clear();
    s.send(b"\x01printf 'P=%s\\n' \r");
    assert!(s.wait_for("P=.servers[0].name", Duration::from_secs(10)), "{:?}", s.text());
    std::thread::sleep(Duration::from_millis(700));
    s.clear();
    s.send(b"brash-table t.csv\r");
    assert!(s.wait_for("load", Duration::from_secs(10)), "{:?}", s.text());
    s.send(b"\x1b[Cg");
    assert!(s.wait_for("load by name", Duration::from_secs(10)) && s.wait_for("████", Duration::from_secs(10)), "{:?}", s.text());
    s.send(b"qq");
    std::thread::sleep(Duration::from_millis(700));
    run("cat t.csv", "db,8");
    std::thread::sleep(Duration::from_millis(700));
    s.clear();
    s.send(b"brash-pin\r");
    assert!(s.wait_for("pinned:", Duration::from_secs(10)), "{:?}", s.text());
    // it stays while other things run, and follows its command
    run("echo other$((1+1))", "other2");
    std::fs::write(s.home.join("t.csv"), "name,load\nweb,4\ndb,8\nnew-one,9\n").unwrap();
    run("cat t.csv", "new-one");
    std::thread::sleep(Duration::from_millis(700));
    s.send(b"brash-unpin\r");
    std::thread::sleep(Duration::from_millis(900));
    run("echo last$((2+2))", "last4");
    assert!(!s.text().contains("pinned:"), "{:?}", s.text());
}

#[test]
fn how_long_it_takes_and_what_is_often_changed() {
    let s = Session::start("habits", "command_preview = 0\nhighlight = 0\n", &[], &[]);
    // two runs of six seconds, as the history keeps them
    let at = |ms| format!("1\t0\t{ms}\t\t{}\tsleep 3\n", s.home.display());
    std::fs::write(s.home.join(".brash_history.meta"), at(6000) + &at(6000)).unwrap();
    wait_ready(&s);
    let run = runner(&s);
    s.send(b"sleep 3\r");
    assert!(s.wait_for("usually", Duration::from_secs(10)), "{:?}", s.text());
    std::thread::sleep(Duration::from_secs(4));
    run("echo the value is aaaa", "aaaa");
    run("echo the value is bbbb", "bbbb");
    run("echo the value is cccc", "keeps it as a recipe");
    std::thread::sleep(Duration::from_millis(500));
    s.send(b"\x1b[C");
    run("", "kept:");
}

#[test]
fn the_next_command_waits_for_the_one_that_runs() {
    let s = Session::start("queue", "command_preview = 0\nhighlight = 0\n", &[], &[]);
    wait_ready(&s);
    let run = runner(&s);
    s.clear();
    s.send(b"sleep 2\r");
    std::thread::sleep(Duration::from_millis(500));
    s.send(b"\x1bqecho q$((40+2))\r");
    assert!(s.wait_for("q42", Duration::from_secs(10)), "{:?}", s.text());
    // after one that fails, it stays on the line
    std::thread::sleep(Duration::from_millis(700));
    s.send(b"sleep 1; false\r");
    std::thread::sleep(Duration::from_millis(400));
    s.send(b"\x1bqecho w$((40+3))\r");
    assert!(s.wait_for("it failed", Duration::from_secs(10)), "{:?}", s.text());
    assert!(!s.text().contains("w43"), "{:?}", s.text());
    run("", "w43");
}

#[test]
fn options_are_explained_values_chosen_and_outputs_decoded_and_compared() {
    let s = Session::start("helpers", "command_preview = 0\nhighlight = 0\n", &[], &[]);
    wait_ready(&s);
    let run = runner(&s);
    // what the options do (`man` if there is one, else `--help`)
    std::thread::sleep(Duration::from_millis(700));
    s.clear();
    s.send(b"sort -r\x1bh");
    assert!(s.wait_for_any(&["--reverse", "-r"], Duration::from_secs(10)) && s.wait_for("esc", Duration::from_secs(10)), "{:?}", s.text());
    s.send(b"\x1b");
    std::thread::sleep(Duration::from_millis(500));
    s.send(b"\x15");
    run("brash-decode aG9sYSBtdW5kbw==", "hola mundo");
    // Tab where a branch goes: found by what its commit says, and Esc leaves the line as it was
    run("git init -q -b main . && git -c user.name=a -c user.email=a@b commit -q --allow-empty -m first && git branch feature-xyz && echo made$((1+1))", "made2");
    std::thread::sleep(Duration::from_millis(900));
    s.clear();
    s.send(b"git switch \t");
    assert!(s.wait_for("feature-xyz", Duration::from_secs(10)), "{:?}", s.text());
    s.send(b"\r");
    std::thread::sleep(Duration::from_millis(500));
    run("", "Switched");
    run("printf 'same\\nleft-only\\n'", "left-only");
    run("printf 'same\\nright-only\\n'", "right-only");
    std::thread::sleep(Duration::from_millis(700));
    s.clear();
    s.send(b"brash-side\r");
    assert!(s.wait_for("1 row differs", Duration::from_secs(10)) && s.wait_for("right-only", Duration::from_secs(10)), "{:?}", s.text());
    s.send(b"q");
}

#[test]
fn a_command_that_ends_tells_you_and_an_alias_is_kept() {
    let s = Session::start("tellalias", "command_preview = 0\nhighlight = 0\n[system]\nnotify = command\nnotify_after = 1\nnotify_when = always\nnotify_command = echo $BRASH_CODE:$BRASH_COMMAND > told\n", &[], &[]);
    wait_ready(&s);
    let run = runner(&s);
    // long: told by itself
    run("sleep 1.3", "✓");
    let told = s.home.join("told");
    for _ in 0..50 {
        if told.exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(std::fs::read_to_string(&told).unwrap_or_default().trim(), "0:sleep 1.3");
    // short, but asked for
    let _ = std::fs::remove_file(&told);
    run("brash-notify false", "✗");
    for _ in 0..50 {
        if told.exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(std::fs::read_to_string(&told).unwrap_or_default().trim(), "1:false");
    // an alias: kept in a file, and used by the next command
    run("brash-alias gx echo aliased-$((20+1))", "→ echo aliased");
    run("gx", "aliased-21");
    let file = std::fs::read_to_string(s.home.join("cfg/brash/aliases")).unwrap_or_default();
    assert!(file.contains("alias gx='echo aliased-$((20+1))'"), "{file}");
    run("brash-alias -d gx", "gone");
    run("brash-alias", "no aliases yet");
}

#[test]
fn the_directories_hosts_and_variables_are_found_with_the_keys_of_the_configuration() {
    let s = Session::start("keysfind", "command_preview = 0\nhighlight = 0\n[keys]\ncd_back = alt+,\n[system]\n", &[], &[("BRASH_T_VAR", "seen-value"), ("BRASH_T_TOKEN", "hidden-value")]);
    wait_ready(&s);
    let run = runner(&s);
    std::fs::create_dir_all(s.home.join(".ssh")).unwrap();
    std::fs::write(s.home.join(".ssh/config"), "Host alpha-box\n  HostName 10.1.2.3\n  User deploy\nHost alps\n").unwrap();
    // back with the key that was chosen, forward with the one that is the default
    run("mkdir -p one two", "✓");
    run("cd one && echo in-one", "in-one");
    run("cd ../two && echo in-two", "in-two");
    std::thread::sleep(Duration::from_millis(700));
    s.send(b"\x1b,");
    run("pwd", "/one");
    std::thread::sleep(Duration::from_millis(700));
    s.send(b"\x1b[1;3C");
    run("pwd", "/two");
    // the hosts of the ssh configuration
    std::thread::sleep(Duration::from_millis(700));
    s.clear();
    s.send(b"ssh al\t");
    assert!(s.wait_for("deploy@10.1.2.3", Duration::from_secs(10)), "{:?}", s.text());
    s.send(b"\x1b");
    s.send(b"\x15");
    // the variables: the secret one is not shown
    std::thread::sleep(Duration::from_millis(500));
    s.clear();
    s.send(b"echo \x1bv");
    assert!(s.wait_for("$BRASH_T_VAR", Duration::from_secs(10)) && s.wait_for("seen-value", Duration::from_secs(10)), "{:?}", s.text());
    assert!(!s.text().contains("hidden-value"), "{:?}", s.text());
    s.send(b"T_VAR");
    std::thread::sleep(Duration::from_millis(300));
    s.send(b"\r");
    std::thread::sleep(Duration::from_millis(300));
    s.clear();
    s.send(b"\r");
    assert!(s.wait_for("seen-value", Duration::from_secs(10)), "{:?}", s.text());
}

#[test]
fn a_question_goes_to_the_bar_with_what_can_be_answered() {
    let s = Session::start("asks", "command_preview = 0\nhighlight = 0\n", &[], &[]);
    wait_ready(&s);
    let run = runner(&s);
    // a question with a default: the hint says what Enter gives, and the answer is typed there
    run("printf 'Continue? [Y/n] '; read a; echo got-$a", "= Y");
    std::thread::sleep(Duration::from_millis(300));
    s.send(b"n\r");
    assert!(s.wait_for("got-n", Duration::from_secs(10)), "{:?}", s.text());
    // a password is not shown, and it says so
    run("stty -echo; printf 'Password: '; read p; stty echo; echo had-${#p}", "hidden");
    std::thread::sleep(Duration::from_millis(300));
    s.send(b"abc\r");
    assert!(s.wait_for("had-3", Duration::from_secs(10)), "{:?}", s.text());
    // a line that is not a question is nothing to answer
    run("printf 'working...'; sleep 1; echo", "working");
    std::thread::sleep(Duration::from_millis(600));
    assert!(!s.text().contains("hidden") && !s.text().contains("⏎ ="), "{:?}", s.text());
}

#[test]
fn a_dangerous_paste_needs_a_second_enter_and_a_command_can_repeat() {
    let s = Session::start("pasteevery", "command_preview = 0\nhighlight = 0\n", &[], &[]);
    assert!(s.wait_for("\x1b[?2004h", Duration::from_secs(20)));
    wait_ready(&s);
    let marker = s.home.join("ran");
    s.send(b"\x1b[200~touch ran\nrm -rf nowhere-at-all\x1b[201~");
    assert!(s.wait_for("line 2: rm -rf", Duration::from_secs(10)), "{:?}", s.text());
    s.send(b"\r");
    assert!(s.wait_for("Enter again runs it", Duration::from_secs(10)), "{:?}", s.text());
    assert!(!marker.exists(), "the first Enter ran the dangerous paste");
    s.send(b"\r");
    for _ in 0..100 {
        if marker.exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(marker.exists(), "the second Enter did not run it");
    // run again and again, saying what changed
    std::thread::sleep(Duration::from_millis(700));
    s.clear();
    s.send(b"brash-every 0.5 date +%s%N\r");
    assert!(s.wait_for("changed: +1", Duration::from_secs(15)), "{:?}", s.text());
    s.send(b"\x1b");
    assert!(s.wait_for("no longer watching", Duration::from_secs(10)), "{:?}", s.text());
    std::thread::sleep(Duration::from_millis(1500));
    s.clear();
    std::thread::sleep(Duration::from_millis(1500));
    assert!(!s.text().contains("changed"), "it went on after Esc: {:?}", s.text());
}

#[test]
fn tab_lists_what_a_project_has_and_the_jobs_are_at_hand() {
    let s = Session::start("lists", "command_preview = 0\nhighlight = 0\n[system]\npersistent_shell = 1\n", &[], &[("SHELL", "/bin/bash")]);
    wait_ready(&s);
    std::fs::write(s.home.join("package.json"), r#"{ "scripts": { "build": "tsc -p .", "test": "jest --ci" } }"#).unwrap();
    // the scripts of the project, with what each does
    std::thread::sleep(Duration::from_millis(500));
    s.send(b"npm run \t");
    assert!(s.wait_for("tsc -p .", Duration::from_secs(10)), "{:?}", s.text());
    // writing finds one, and Enter takes it
    s.send(b"te\r");
    std::thread::sleep(Duration::from_millis(500));
    s.send(b"\x01echo GOT: \r");
    assert!(s.wait_for("GOT: npm run test", Duration::from_secs(10)), "{:?}", s.text());
    std::thread::sleep(Duration::from_millis(500));
    // a job in the background: Alt+J says what can be done with it
    s.clear();
    s.send(b"sleep 60 &\r");
    assert!(s.wait_for("✓", Duration::from_secs(10)), "{:?}", s.text());
    std::thread::sleep(Duration::from_millis(500));
    s.clear();
    s.send(b"\x1bj");
    assert!(s.wait_for("bring to the front", Duration::from_secs(10)), "{:?}", s.text());
    assert!(s.text().contains("sleep 60"), "{:?}", s.text());
    // ending it from there
    s.send(b"end\r");
    std::thread::sleep(Duration::from_millis(800));
    s.clear();
    s.send(b"jobs; echo DONE$((1+1))\r");
    assert!(s.wait_for("DONE2", Duration::from_secs(10)), "{:?}", s.text());
    assert!(!s.text().contains("Running"), "{:?}", s.text());
}

#[test]
fn up_goes_through_the_commands_that_begin_like_what_is_written() {
    let s = Session::start("upprefix", "command_preview = 0\nhighlight = 0\n", &[], &[]);
    wait_ready(&s);
    let run = runner(&s);
    run("echo zq-1-$((1+1))", "zq-1-2");
    run("echo other-$((1+1))", "other-2");
    run("echo zq-3-$((1+1))", "zq-3-2");
    std::thread::sleep(Duration::from_millis(700));
    s.clear();
    // `echo zq` and two Alt+Up: the one before the last that begins so, not `other`
    s.send(b"echo zq\x1b[1;3A\x1b[1;3A\r");
    assert!(s.wait_for("zq-1-2", Duration::from_secs(10)), "{:?}", s.text());
    assert!(!s.text().contains("other-2"), "{:?}", s.text());
    // down comes back to what was written
    std::thread::sleep(Duration::from_millis(700));
    s.clear();
    s.send(b"echo zq\x1b[1;3A\x1b[1;3B-end$((1+1))\r");
    assert!(s.wait_for("zq-end2", Duration::from_secs(10)), "{:?}", s.text());
    // the arrow alone goes through all of them: the last, whatever it begins with
    run("echo plain-$((1+1))", "plain-2");
    std::thread::sleep(Duration::from_millis(700));
    s.clear();
    s.send(b"echo zq\x1b[A\r");
    assert!(s.wait_for("plain-2", Duration::from_secs(10)), "{:?}", s.text());
}

#[test]
fn the_arrow_alone_can_go_by_prefix() {
    let s = Session::start("uparrow", "command_preview = 0\nhighlight = 0\n[keys]\nhistory_up = \"up\"\nhistory_down = \"down\"\n", &[], &[]);
    wait_ready(&s);
    let run = runner(&s);
    run("echo zq-1-$((1+1))", "zq-1-2");
    run("echo other-$((1+1))", "other-2");
    run("echo zq-3-$((1+1))", "zq-3-2");
    std::thread::sleep(Duration::from_millis(700));
    s.clear();
    s.send(b"echo zq\x1b[A\x1b[A\r");
    assert!(s.wait_for("zq-1-2", Duration::from_secs(10)), "{:?}", s.text());
    assert!(!s.text().contains("other-2"), "{:?}", s.text());
}

#[test]
fn random_bytes_do_not_break_it() {
    let s = Session::start("noise", "command_preview = 0\nhighlight = 0\n", &[], &[]);
    wait_ready(&s);
    std::thread::sleep(Duration::from_millis(500));
    s.clear();
    // bytes that are not text (but no escape sequences, which would be the terminal's business), and
    // the words that once broke the coloring: a character of several bytes before `://`
    s.send("head -c 200000 /dev/urandom | tr -d '\\033'; yes 'é://abc 日本https://a.b/c \u{fffd}://x' | head -n 1500; echo FIN-$((6*7))\r".as_bytes());
    let tail = |s: &Session| {
        let t = s.text();
        t[t.len().saturating_sub(600)..].to_string()
    };
    assert!(s.wait_for("FIN-42", Duration::from_secs(150)), "{:?}", tail(&s));
    assert!(!s.text().contains("internal error"), "it panicked");
}

#[test]
fn what_a_full_screen_program_says_as_it_goes_is_kept_and_offered() {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("brash-resume-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let prog = dir.join("agent");
    std::fs::write(&prog, "#!/bin/sh\nprintf '\\033[?1049h'\nprintf INSIDE\nsleep 1\nprintf '\\033[?1049l\\r\\nResume this session with:\\r\\nclaude --resume ab-%s\\r\\n' 12\n").unwrap();
    std::fs::set_permissions(&prog, std::fs::Permissions::from_mode(0o755)).unwrap();
    let s = Session::start("resume", "", &[], &[]);
    wait_ready(&s);
    s.send(format!("{}\r", prog.display()).as_bytes());
    // said by the program, and painted again by brash from what it keeps
    assert!(s.wait_for("resumes the session", Duration::from_secs(20)), "{:?}", s.text());
    let t = s.text();
    assert_eq!(t.matches("Resume this session with:").count(), 2, "{t:?}");
    s.clear();
    s.send(b"\x1b[C");
    assert!(s.wait_for("claude --resume ab-12", Duration::from_secs(10)), "{:?}", s.text());
    // still suggested after other commands, to whoever begins to type it
    s.send(b"\x15echo other-$((1+1))\r");
    assert!(s.wait_for("other-2", Duration::from_secs(10)), "{:?}", s.text());
    std::thread::sleep(Duration::from_millis(500));
    s.clear();
    s.send(b"claude --r");
    assert!(s.wait_for("ab-12", Duration::from_secs(10)), "{:?}", s.text());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_agent_behind_an_alias_is_resumed_with_the_alias() {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("brash-resume-alias-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // it does not use the alternate screen: only its name says that it takes the terminal
    let prog = dir.join("claude");
    std::fs::write(&prog, "#!/bin/sh\nprintf 'Resume this session with:\\r\\nclaude --resume cd-%s\\r\\n' 34\n").unwrap();
    std::fs::set_permissions(&prog, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!("{}:{}", dir.display(), std::env::var("PATH").unwrap_or_default());
    let s = Session::start("resume-alias", "", &[], &[("PATH", &path)]);
    wait_ready(&s);
    // an alias that brash keeps
    s.send(b"brash-alias cc claude --verbose\r");
    std::thread::sleep(Duration::from_millis(800));
    s.send(b"cc\r");
    assert!(s.wait_for("resumes", Duration::from_secs(20)), "{:?}", s.text());
    s.clear();
    s.send(b"\x1b[C");
    assert!(s.wait_for("cc --resume cd-34", Duration::from_secs(10)), "{:?}", s.text());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn what_another_window_ran_is_in_the_history() {
    let file = std::env::temp_dir().join(format!("brash-live-{}", std::process::id()));
    std::fs::write(&file, "echo first-one\n").unwrap();
    let s = Session::start("live", &format!("[system]\nhistory_file = \"{}\"\n[style]\nhistory_scope = \"all\"\nhistory_live = 1\n", file.display()), &[], &[]);
    wait_ready(&s);
    std::thread::sleep(Duration::from_millis(1500));
    // another window runs something: it ends up in the same file
    let mut f = std::fs::OpenOptions::new().append(true).open(&file).unwrap();
    std::io::Write::write_all(&mut f, b"echo from-the-other-window\n").unwrap();
    drop(f);
    std::thread::sleep(Duration::from_millis(2500));
    s.clear();
    s.send(b"\x1b[A");
    assert!(s.wait_for("from-the-other-window", Duration::from_secs(10)), "{:?}", s.text());
    let _ = std::fs::remove_file(&file);
}

#[test]
fn a_flood_shows_its_end_and_keeps_all_of_it() {
    let s = Session::start("floodend", "[system]\nselection = \"on\"\n", &[], &[]);
    wait_ready(&s);
    std::thread::sleep(Duration::from_millis(500));
    s.clear();
    s.send(b"seq 1 60000; echo FIN-$((6*7))\r");
    assert!(s.wait_for("FIN-42", Duration::from_secs(60)), "{:?}", &s.text()[s.text().len().saturating_sub(400)..]);
    assert!(s.wait_for("lines held", Duration::from_secs(5)) || s.text().contains("60000"), "no notice of the lines held");
    // what the history keeps (it has a limit) is still there to search, though it was not painted
    s.clear();
    s.send(b"\x1b/");
    std::thread::sleep(Duration::from_millis(800));
    for c in b"55555" {
        s.send(&[*c]);
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(s.wait_for_any(&["1/1"], Duration::from_secs(10)), "{:?}", s.text());
}

/// The report: `git diff` took the whole terminal (the bar went and came back) when there was nothing to see or it fitted.
#[test]
fn a_command_that_pages_leaves_the_screen_alone_unless_it_is_long() {
    let d = scratch("pages");
    let run = |args: &[&str]| assert!(std::process::Command::new("git").args(["-c", "user.name=a", "-c", "user.email=a@b"]).args(args).current_dir(&d).status().unwrap().success(), "git {args:?}");
    run(&["init", "-q"]);
    std::fs::write(d.join("a"), "1\n2\n3\n").unwrap();
    run(&["add", "a"]);
    run(&["commit", "-q", "-m", "x"]);

    let s = Session::start("pages", "", &[], &[("SHELL", "/bin/bash")]);
    wait_ready(&s);
    s.send(format!("cd {}\r", d.display()).as_bytes());
    // what a program that took the terminal leaves behind when it ends
    let took = |s: &Session| s.text().contains("\x1b[?1002l");

    s.clear();
    s.send(b"git diff; echo NOTHING$((1+1))\r");
    assert!(s.wait_for("NOTHING2", Duration::from_secs(20)), "{:?}", s.text());
    ended(&s);
    assert!(!took(&s), "nothing to see, and the terminal was taken: {:?}", s.text());

    std::fs::write(d.join("a"), "1\n2\n3\n4\n").unwrap();
    s.clear();
    s.send(b"git diff; echo SHORT$((1+1))\r");
    assert!(s.wait_for("SHORT2", Duration::from_secs(20)), "{:?}", s.text());
    ended(&s);
    assert!(!took(&s), "it fitted, and the terminal was taken: {:?}", s.text());
    assert!(s.text().contains('4'), "{:?}", s.text());

    // long: the pager has the screen, `q` gives it back (the `less` of macOS is another one: there the diff is just printed)
    if !cfg!(target_os = "linux") {
        return;
    }
    let long: String = (1..=300).map(|n| format!("{n}\n")).collect();
    std::fs::write(d.join("a"), long).unwrap();
    s.clear();
    s.send(b"git diff; echo LONG$((1+1))\r");
    assert!(s.wait_for("\x1b[?1049h", Duration::from_secs(20)), "a long diff did not get the pager: {:?}", s.text());
    s.send(b"q");
    assert!(s.wait_for("LONG2", Duration::from_secs(20)), "{:?}", s.text());
}

/// The report: the time and how it went, at the right of the line of the command and not in a line of its own.
#[test]
fn the_result_goes_at_the_right_of_the_command_when_asked() {
    let ask = |conf: &str, tag: &str| {
        let s = Session::start(tag, conf, &[], &[]);
        wait_ready(&s);
        // (a short directory: the temporary one of macOS is so long that the result would not fit, and goes below, as it should)
        s.send(b"cd /\r");
        std::thread::sleep(Duration::from_millis(800));
        s.send(b"echo hello_there\r");
        assert!(s.wait_for("hello_there", Duration::from_secs(20)), "{:?}", s.text());
        std::thread::sleep(Duration::from_millis(800));
        redraw_region(&s);
        let command = where_is(&s, "echo hello_there");
        let result = where_is(&s, "✓");
        eprintln!("SCREEN {tag}: {:?}", s.text());
        (command, result)
    };
    let (command, result) = ask("result_right = 1\n", "right");
    let (command, result) = (command.expect("the command"), result.expect("the result"));
    assert_eq!(command.0, result.0, "the result is not in the row of the command: {command:?} {result:?}");
    assert!(result.1 > command.1 + 16, "the result is not at the right: {command:?} {result:?}");
    // as it was: in the line below the output
    let (command, result) = ask("", "below");
    assert!(result.expect("the result").0 > command.expect("the command").0);
}

#[test]
fn the_result_is_in_the_row_of_the_command_also_for_the_first_command() {
    let s = Session::start("first", "[style]\nresult_right = 1\n", &[], &[]);
    s.send(b"seq 1 17\r");
    assert!(s.wait_for("17", Duration::from_secs(20)), "{:?}", s.text());
    std::thread::sleep(Duration::from_millis(1500));
    redraw_region(&s);
    let (command, result) = (where_is(&s, "seq 1 17").expect("the command"), where_is(&s, "✓").expect("the result"));
    assert_eq!(command.0, result.0, "{command:?} {result:?}");
}

#[test]
fn the_result_has_its_rule_also_when_the_command_has_gone_off_the_screen() {
    let s = Session::start("rule", "[style]\nresult_right = 1\n", &[], &[]);
    wait_ready(&s);
    s.send(b"cd /\r");
    std::thread::sleep(Duration::from_millis(800));
    s.send(b"seq 1 200\r");
    assert!(s.wait_for("200", Duration::from_secs(20)), "{:?}", s.text());
    std::thread::sleep(Duration::from_millis(1500));
    redraw_region(&s);
    let text = s.text();
    let at = text.rfind('✓').expect("the result");
    let before: String = text[..at].chars().rev().take(80).collect();
    assert!(before.contains('─'), "no rule before the result: {before:?}");
    // and it is below the output, not in the row of the command
    let (ok, last) = (where_is(&s, "✓").unwrap(), where_is(&s, "199").unwrap());
    assert!(ok.0 > last.0, "{ok:?} {last:?}");
}

#[test]
fn ctrl_a_leaves_the_history_search_like_esc_does() {
    for (tag, conf) in [("panel", ""), ("incremental", "[style]\nhistory_panel = 0\n")] {
        let s = Session::start(&format!("ctrla-{tag}"), conf, &[], &[]);
        wait_ready(&s);
        s.send(b"echo first\r");
        std::thread::sleep(Duration::from_millis(1000));
        s.send(b"echo kee$((1+1))pme");
        std::thread::sleep(Duration::from_millis(300));
        s.send(b"\x12first");
        std::thread::sleep(Duration::from_millis(500));
        s.clear();
        s.send(b"\x01");
        std::thread::sleep(Duration::from_millis(500));
        s.send(b"\r");
        assert!(s.wait_for("kee2pme", Duration::from_secs(10)), "{tag}: the line was not as it was: {:?}", s.text());
    }
}

#[test]
fn brash_copy_sends_the_last_output_or_command_to_the_clipboard() {
    let s = Session::start("copy", "", &[], &[]);
    wait_ready(&s);
    s.send(b"echo copy$((20+1))me\r");
    assert!(s.wait_for("copy21me", Duration::from_secs(20)), "{:?}", s.text());
    std::thread::sleep(Duration::from_millis(800));
    s.clear();
    s.send(b"brash-copy\r");
    assert!(s.wait_for("the output to the clipboard", Duration::from_secs(10)), "{:?}", s.text());
    // the text itself goes in an OSC 52 sequence, in base64
    assert!(s.text().contains("Y29weTIxbWU"), "{:?}", s.text());
    std::thread::sleep(Duration::from_millis(500));
    s.clear();
    s.send(b"brash-copy -c\r");
    assert!(s.wait_for("the command to the clipboard", Duration::from_secs(10)), "{:?}", s.text());
    std::thread::sleep(Duration::from_millis(500));
    s.clear();
    s.send(b"brash-copy x\r");
    assert!(s.wait_for("brash-copy [-c] [N]", Duration::from_secs(10)), "{:?}", s.text());
}

/// A tmux of its own (a socket in a temporary directory) with brash in its first window.
struct Tmux {
    dir: std::path::PathBuf,
}

impl Tmux {
    fn start(tag: &str, conf: &str) -> Option<Tmux> {
        std::process::Command::new("tmux").arg("-V").output().ok()?;
        let dir = std::env::temp_dir().join(format!("brash-tmux-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("cfg/brash")).unwrap();
        std::fs::write(dir.join("cfg/brash/brash.conf"), format!("[style]\nshow_banner = 0\ncompletion_from = none\n{conf}")).unwrap();
        let t = Tmux { dir };
        let brash = format!(
            "env HOME={d} XDG_CONFIG_HOME={d}/cfg SHELL=/bin/sh TERM=xterm-256color BRASH_NO_UPGRADE=1 {b}",
            d = t.dir.display(),
            b = env!("CARGO_BIN_EXE_brash")
        );
        let ok = t.run(&["new-session", "-d", "-s", "bt", "-x", "100", "-y", "30", &brash]).is_some();
        ok.then_some(t)
    }

    fn run(&self, args: &[&str]) -> Option<String> {
        let out = std::process::Command::new("tmux").arg("-S").arg(self.dir.join("sock")).args(["-f", "/dev/null"]).args(args).output().ok()?;
        out.status.success().then(|| String::from_utf8_lossy(&out.stdout).to_string())
    }

    fn wait_for(&self, target: &str, what: &str) -> bool {
        for _ in 0..200 {
            if self.run(&["capture-pane", "-p", "-t", target]).is_some_and(|t| t.contains(what)) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        false
    }
}

impl Drop for Tmux {
    fn drop(&mut self) {
        self.run(&["kill-server"]);
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn brash_win_and_brash_send_work_with_tmux() {
    let Some(t) = Tmux::start("win", "") else { return };
    assert!(t.wait_for("bt:0", "────"), "brash did not start: {:?}", t.run(&["capture-pane", "-p", "-t", "bt:0"]));
    t.run(&["send-keys", "-t", "bt:0", "brash-win -d", "Enter"]);
    for _ in 0..100 {
        if t.run(&["list-windows", "-t", "bt"]).is_some_and(|l| l.lines().count() == 2) {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(t.run(&["list-windows", "-t", "bt"]).map_or(0, |l| l.lines().count()), 2, "no new window");
    // what is typed in the other window
    t.run(&["send-keys", "-t", "bt:0", "brash-send bt:1 echo sent$((20+1))", "Enter"]);
    assert!(t.wait_for("bt:1", "sent21"), "{:?}", t.run(&["capture-pane", "-p", "-t", "bt:1"]));
    // and the output of the last command, pasted
    t.run(&["send-keys", "-t", "bt:0", "echo pasted$((20+2))", "Enter"]);
    assert!(t.wait_for("bt:0", "pasted22"));
    t.run(&["send-keys", "-t", "bt:0", "brash-send -o bt:1", "Enter"]);
    assert!(t.wait_for("bt:1", "pasted22"), "{:?}", t.run(&["capture-pane", "-p", "-t", "bt:1"]));
}

#[test]
fn the_window_says_how_a_long_command_went_when_it_ended_out_of_sight() {
    let Some(t) = Tmux::start("done", "[system]\nnotify_after = 1\n") else { return };
    assert!(t.wait_for("bt:0", "────"));
    t.run(&["new-window", "-d", "-t", "bt:1"]);
    t.run(&["send-keys", "-t", "bt:0", "sleep 2", "Enter"]);
    // out of sight: the other window is the one in front
    t.run(&["select-window", "-t", "bt:1"]);
    let mut name = String::new();
    for _ in 0..100 {
        name = t.run(&["display-message", "-p", "-t", "bt:0", "#{window_name}"]).unwrap_or_default();
        if name.contains('✓') {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(name.contains("✓ sleep"), "the name of the window: {name:?}");
}

impl Tmux {
    /// What the terminal of `target` shows now.
    fn screen(&self, target: &str) -> String {
        self.run(&["-u", "capture-pane", "-p", "-t", target]).unwrap_or_default()
    }

    /// Another window with brash, configured like the first.
    fn another(&self) {
        let start = self.run(&["display-message", "-p", "-t", "bt:0", "#{pane_start_command}"]).unwrap();
        self.run(&["new-window", "-d", "-t", "bt:", start.trim().trim_matches('"')]).unwrap();
    }

    fn line(&self, target: &str, line: &str) {
        self.run(&["send-keys", "-t", target, "-l", line]);
        self.run(&["send-keys", "-t", target, "Enter"]);
    }

    fn until(&self, what: impl Fn() -> bool) -> bool {
        for _ in 0..200 {
            if what() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        false
    }
}

#[test]
fn the_bar_has_the_windows_of_tmux_and_goes_to_them() {
    let Some(t) = Tmux::start("bar", "tmux_windows = above_right\ntmux_windows_every = 0.3\ntmux_windows_states = \"RUNS DONE FAILED\"\n") else { return };
    assert!(t.wait_for("bt:0", "0 brash"), "{}", t.screen("bt:0"));
    t.another();
    assert!(t.wait_for("bt:0", "0 brash · 1 brash"), "{}", t.screen("bt:0"));
    assert!(t.wait_for("bt:1", "────"));
    t.line("bt:1", "sh -c 'sleep 2; exit 3'");
    assert!(t.wait_for("bt:0", "RUNS"), "{}", t.screen("bt:0"));
    assert!(t.wait_for("bt:0", "1 brash FAILED"), "{}", t.screen("bt:0"));
    let front = || t.run(&["display-message", "-p", "-t", "bt", "#{window_index}"]).unwrap_or_default().trim().to_string();
    assert_eq!(front(), "0");
    t.run(&["send-keys", "-t", "bt:0", "M-1"]);
    assert!(t.until(|| front() == "1"), "Alt+1 did not go to the window 1");
    // a click on the first one, in the bar of the second
    assert!(t.wait_for("bt:1", "0 brash"), "{}", t.screen("bt:1"));
    // (being in it takes its mark away, and the bar moves: the place to click is looked for after that)
    assert!(t.until(|| !t.screen("bt:1").contains("FAILED")), "{}", t.screen("bt:1"));
    let screen = t.screen("bt:1");
    let (y, line) = screen.lines().enumerate().filter(|(_, l)| l.contains("0 brash ·")).last().unwrap();
    let x = line[..line.find("0 brash ·").unwrap()].chars().count();
    t.run(&["send-keys", "-t", "bt:1", "-l", &format!("\x1b[<0;{};{}M\x1b[<0;{};{}m", x + 2, y + 1, x + 2, y + 1)]);
    assert!(t.until(|| front() == "0"), "the click did not go to the window 0: {screen}");
}

#[test]
fn brash_panes_lists_the_others_and_goes_to_one() {
    let Some(t) = Tmux::start("panes", "") else { return };
    assert!(t.wait_for("bt:0", "────"));
    t.another();
    assert!(t.wait_for("bt:1", "────"));
    t.line("bt:1", "sh -c 'echo x | cat; exit 4'");
    assert!(t.until(|| t.run(&["show-environment", "-gh", "BRASH_STATE_1"]).is_some_and(|s| s.contains("|4|"))), "the pane says nothing");
    t.line("bt:0", "brash-panes");
    assert!(t.wait_for("bt:0", "exit 4"), "{}", t.screen("bt:0"));
    let screen = t.screen("bt:0");
    assert!(screen.contains("bt:1.0") && screen.contains("echo x | cat"), "{screen}");
    t.run(&["send-keys", "-t", "bt:0", "Enter"]);
    assert!(t.until(|| t.run(&["display-message", "-p", "-t", "bt", "#{window_index}"]).is_some_and(|w| w.trim() == "1")), "{}", t.screen("bt:0"));
    // and one that leaves says nothing any more
    t.run(&["set-option", "-t", "bt", "remain-on-exit", "on"]);
    t.line("bt:1", "exit");
    assert!(t.until(|| t.run(&["show-environment", "-gh", "BRASH_STATE_1"]).is_none_or(|s| s.trim().is_empty())));
}

/// tmux paints the window again, with all its panes, when an option is set: what brash tells must not be one.
#[test]
fn a_command_in_a_pane_sets_no_option_of_tmux() {
    let Some(t) = Tmux::start("quiet", "") else { return };
    assert!(t.wait_for("bt:0", "────"));
    t.line("bt:0", "sleep 1");
    let name = || t.run(&["display-message", "-p", "-t", "bt:0", "#{window_name}"]).unwrap_or_default();
    assert!(t.until(|| name().contains("sleep")), "{}", name());
    assert!(t.until(|| name().contains("brash")), "{}", name());
    assert!(t.until(|| t.run(&["show-environment", "-gh", "BRASH_STATE_0"]).is_some_and(|s| s.contains("sleep 1"))));
    let options = t.run(&["show-options", "-p", "-t", "bt:0"]).unwrap();
    assert!(!options.contains("@brash"), "{options}");
    // and when it leaves nothing of it stays, not even what an older one said by options
    t.run(&["set-option", "-t", "bt", "remain-on-exit", "on"]);
    t.run(&["set-option", "-p", "-t", "bt:0", "@brash_state", "old"]);
    t.line("bt:0", "exit");
    assert!(t.until(|| t.run(&["show-environment", "-gh"]).is_some_and(|s| !s.contains("BRASH_"))), "{:?}", t.run(&["show-environment", "-gh"]));
    assert!(t.until(|| t.run(&["show-options", "-p", "-t", "bt:0"]).is_some_and(|s| !s.contains("@brash"))));
}

#[test]
fn a_line_runs_beside_and_its_result_comes_back() {
    let Some(t) = Tmux::start("beside", "tmux_beside_tell = both\n") else { return };
    assert!(t.wait_for("bt:0", "────"));
    let panes = || t.run(&["list-panes", "-t", "bt:0"]).map_or(0, |l| l.lines().count());
    // with the key, and the variables of this brash; its pane is closed when it goes well
    t.line("bt:0", "export WORD=hello");
    t.run(&["send-keys", "-t", "bt:0", "-l", "test $WORD = hello && sleep 1;"]);
    t.run(&["send-keys", "-t", "bt:0", "M-x"]);
    assert!(t.until(|| panes() == 2), "no pane: {}", t.screen("bt:0.0"));
    assert!(t.wait_for("bt:0.0", "beside: ✓ test $WORD"), "{}", t.screen("bt:0.0"));
    assert!(t.until(|| panes() == 1), "its pane did not close");
    // one that fails stays, until Enter
    t.line("bt:0", "brash-beside echo so$((40+2)); exit 5");
    assert!(t.wait_for("bt:0.0", "exit 5"), "{}", t.screen("bt:0.0"));
    assert!(t.wait_for("bt:0.1", "so42"), "{}", t.screen("bt:0.1"));
    assert_eq!(panes(), 2);
    t.run(&["send-keys", "-t", "bt:0.1", "Enter"]);
    assert!(t.until(|| panes() == 1), "{}", t.screen("bt:0.1"));
    // Ctrl+C is for what runs, and what it was is still told
    t.line("bt:0", "brash-beside sleep 60");
    assert!(t.wait_for("bt:0.1", "❯ sleep 60"), "{}", t.screen("bt:0.1"));
    std::thread::sleep(Duration::from_millis(500));
    t.run(&["send-keys", "-t", "bt:0.1", "C-c"]);
    assert!(t.wait_for("bt:0.0", "exit 130"), "{}", t.screen("bt:0.0"));
    t.run(&["send-keys", "-t", "bt:0.1", "Enter"]);
    assert!(t.until(|| panes() == 1));
    // a pane closed by hand
    t.line("bt:0", "brash-beside sleep 61");
    assert!(t.wait_for("bt:0.1", "❯ sleep 61"));
    t.run(&["kill-pane", "-t", "bt:0.1"]);
    assert!(t.wait_for("bt:0.0", "its pane was closed"), "{}", t.screen("bt:0.0"));
}

#[test]
fn brash_grab_brings_the_output_of_another_pane() {
    let Some(t) = Tmux::start("grab", "") else { return };
    assert!(t.wait_for("bt:0", "────"));
    t.another();
    assert!(t.wait_for("bt:1", "────"));
    t.line("bt:1", "seq 1000 1300");
    assert!(t.wait_for("bt:1", "1300"));
    t.line("bt:1", "echo last$((50+5))");
    assert!(t.wait_for("bt:1", "last55"));
    t.line("bt:0", "brash-grab 1.0");
    assert!(t.wait_for("bt:0", "last55"), "{}", t.screen("bt:0"));
    // all of the one before, also what is off its screen; and a filter works on what was brought
    t.line("bt:0", "brash-grab 1.0 2");
    assert!(t.wait_for("bt:0", "1300"), "{}", t.screen("bt:0"));
    t.line("bt:0", "| head -n 1 | sed s/^/first:/");
    assert!(t.wait_for("bt:0", "first:1000"), "{}", t.screen("bt:0"));
    // a pane without brash: its screen
    t.run(&["new-window", "-d", "-t", "bt:", "echo plain$((60+6)); sleep 100"]);
    assert!(t.wait_for("bt:2", "plain66"));
    t.line("bt:0", "brash-grab 2.0");
    assert!(t.wait_for("bt:0", "plain66"), "{}", t.screen("bt:0"));
    t.line("bt:0", "brash-grab 0.0");
    assert!(t.wait_for("bt:0", "that is this pane"), "{}", t.screen("bt:0"));
    t.line("bt:0", "brash-grab nowhere:9.9");
    assert!(t.wait_for("bt:0", "there is no pane nowhere:9.9"), "{}", t.screen("bt:0"));
}

#[test]
fn a_narrow_terminal_takes_the_compact_bar_when_asked() {
    // (the terminal of the tests has 100 columns)
    let rules = |conf: &str, tag: &str| {
        let s = Session::start(tag, conf, &[], &[]);
        assert!(s.wait_for("─", Duration::from_secs(20)), "{:?}", s.text());
        std::thread::sleep(Duration::from_millis(800));
        s.text().chars().filter(|c| *c == '─').count()
    };
    let wide = rules("", "wide");
    let narrow = rules("compact_below = 120\n", "narrow");
    let fits = rules("compact_below = 80\n", "fits");
    assert!(narrow < wide, "the bar did not get smaller: {narrow} {wide}");
    assert_eq!(fits, wide);
}

#[test]
fn the_lines_of_the_bar_change_color_in_an_ssh_session_when_asked() {
    let color = |conf: &str, tag: &str, env: &[(&str, &str)]| {
        let s = Session::start(tag, conf, &[], env);
        assert!(s.wait_for("─", Duration::from_secs(20)), "{:?}", s.text());
        std::thread::sleep(Duration::from_millis(800));
        let text = s.text();
        let re = regex::Regex::new("((?:\x1b\\[[0-9;:]*m)+)─").unwrap();
        re.captures(&text).map(|c| c[1].to_string())
    };
    let ssh = [("SSH_CONNECTION", "1.2.3.4 5 6.7.8.9 22")];
    let plain = color("", "sshplain", &[]).expect("a rule");
    let asked_here = color("ssh_border = 1\n", "sshhere", &[]).expect("a rule");
    let asked_there = color("ssh_border = 1\n", "sshthere", &ssh).expect("a rule");
    let not_asked = color("", "sshnot", &ssh).expect("a rule");
    assert_eq!(plain, asked_here, "not in ssh: nothing changes");
    assert_eq!(plain, not_asked, "not asked: nothing changes");
    assert_ne!(plain, asked_there, "in ssh and asked: the color changes");
}

#[test]
fn a_sum_shows_its_result_and_can_be_used_again() {
    let s = Session::start("calc", "calc_kb = 1024\n", &[], &[]);
    wait_ready(&s);
    s.send(b"= 3GB / 12MB/s");
    assert!(s.wait_for("4 min 16 s", Duration::from_secs(10)), "{:?}", s.text());
    s.send(b"\r");
    std::thread::sleep(Duration::from_millis(500));
    s.send(b"= ans * 2");
    assert!(s.wait_for("8 min 32 s", Duration::from_secs(10)), "{:?}", s.text());
    // -> puts the result on the line
    s.send(b"\x15= 6*7");
    std::thread::sleep(Duration::from_millis(300));
    s.send(b"\x1b[C");
    std::thread::sleep(Duration::from_millis(300));
    s.send(b"\x01echo is-\r");
    assert!(s.wait_for("is-42", Duration::from_secs(10)), "{:?}", s.text());
}

#[test]
fn what_a_command_would_delete_is_seen_before_and_many_need_enter_twice() {
    let d = scratch("impact");
    for n in 0..5 {
        std::fs::write(d.join(format!("f{n}.log")), "x".repeat(1000)).unwrap();
    }
    let s = Session::start("impact", "impact_confirm = 3\n", &[], &[]);
    wait_ready(&s);
    s.send(format!("cd {}\r", d.display()).as_bytes());
    std::thread::sleep(Duration::from_millis(600));
    s.send(b"rm *.log");
    assert!(s.wait_for("rm · 5 files · 5.0 KB", Duration::from_secs(10)), "{:?}", s.text());
    s.send(b"\r");
    assert!(s.wait_for("Enter again runs it", Duration::from_secs(10)), "{:?}", s.text());
    assert!(d.join("f0.log").exists());
    s.send(b"\r");
    let start = Instant::now();
    while d.join("f0.log").exists() && start.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(!d.join("f0.log").exists());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_picture_goes_to_kitty_once_before_its_cells_and_is_taken_away() {
    let d = scratch("picture");
    // (one pixel of BMP, enough for a picture)
    let mut bmp = b"BM\x3a\0\0\0\0\0\0\0\x36\0\0\0\x28\0\0\0\x01\0\0\0\x01\0\0\0\x01\0\x18\0".to_vec();
    bmp.extend([0u8; 24]);
    bmp.extend([0, 0, 255, 0]);
    std::fs::write(d.join("a.bmp"), &bmp).unwrap();
    std::fs::write(d.join("b.txt"), "x").unwrap();
    let s = Session::start("picture", "", &[], &[("TERM", "xterm-kitty"), ("COLORTERM", "truecolor")]);
    wait_ready(&s);
    s.send(format!("ls {}/\t", d.display()).as_bytes());
    std::thread::sleep(Duration::from_millis(500));
    s.send(b"\t");
    assert!(s.wait_for("\u{10eeee}", Duration::from_secs(10)), "{:?}", s.text());
    let text = s.text();
    let (sent, cell) = (text.find("\x1b_Ga=T,U=1,f=100,i=").expect("it is sent"), text.find('\u{10eeee}').unwrap());
    assert!(sent < cell, "the cells came before the picture");
    assert!(text.contains("1×1 · BMP"), "{text:?}");
    assert_eq!(text.matches("\x1b_Ga=T").count(), 1);
    s.send(b"\x1b");
    assert!(s.wait_for("\x1b_Ga=d,d=I,i=", Duration::from_secs(10)), "{:?}", s.text());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn the_git_panel_commits_and_gives_the_bar_back() {
    let d = scratch("gitpanel");
    let git = |args: &[&str]| {
        let o = std::process::Command::new("git").args(["-c", "user.name=T", "-c", "user.email=t@example.org"]).args(args).current_dir(&d).output().unwrap();
        String::from_utf8_lossy(&o.stdout).into_owned()
    };
    git(&["init", "-q", "-b", "main"]);
    git(&["config", "user.name", "T"]);
    git(&["config", "user.email", "t@example.org"]);
    git(&["config", "commit.gpgsign", "false"]);
    std::fs::write(d.join("one"), "1\n").unwrap();
    let s = Session::start("gitpanel", "", &[], &[]);
    wait_ready(&s);
    s.send(b"\x1bg");
    assert!(s.wait_for("not in a git repository", Duration::from_secs(10)), "{:?}", s.text());
    s.send(format!("cd {}\r", d.display()).as_bytes());
    std::thread::sleep(Duration::from_millis(600));
    s.send(b"\x1bg");
    assert!(s.wait_for("Untracked", Duration::from_secs(10)), "{:?}", s.text());
    s.send(b"s");
    assert!(s.wait_for("Staged", Duration::from_secs(10)), "{:?}", s.text());
    s.send(b"c");
    assert!(s.wait_for("Commit to main", Duration::from_secs(10)));
    s.send(b"c");
    std::thread::sleep(Duration::from_millis(400));
    s.send(b"The first one\x13");
    let start = Instant::now();
    while git(&["log", "--format=%s"]).trim() != "The first one" && start.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(30));
    }
    assert_eq!(git(&["log", "--format=%s"]).trim(), "The first one", "{:?}", s.text());
    std::thread::sleep(Duration::from_millis(400));
    s.send(b"q");
    std::thread::sleep(Duration::from_millis(400));
    s.send(b"echo back-$((40+2))\r");
    assert!(s.wait_for("back-42", Duration::from_secs(10)), "{:?}", s.text());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_command_slower_than_usual_says_so() {
    let conf = "slow_note = 1.5\n";
    let s = Session::start("slow", conf, &[], &[]);
    wait_ready(&s);
    std::fs::write(s.home.join("t"), "0.6").unwrap();
    let run = "sleep $(cat ~/t); echo end$((5+5))\r";
    for n in 1..=2 {
        s.send(run.as_bytes());
        let start = Instant::now();
        while s.text().matches("end10").count() < n && start.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(20));
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    assert!(!s.text().contains("slower"), "{:?}", s.text());
    std::fs::write(s.home.join("t"), "3.2").unwrap();
    s.send(run.as_bytes());
    assert!(s.wait_for("slower)", Duration::from_secs(12)), "{:?}", s.text());
}

#[test]
fn what_was_copied_and_the_ports_are_listed() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let s = Session::start("clips", "", &[], &[]);
    wait_ready(&s);
    s.send(b"brash-clips\r");
    assert!(s.wait_for("nothing has been copied", Duration::from_secs(10)), "{:?}", s.text());
    s.send(b"echo keep-$((1+1))-this\r");
    assert!(s.wait_for("keep-2-this", Duration::from_secs(10)));
    std::thread::sleep(Duration::from_millis(400));
    s.send(b"brash-copy\r");
    std::thread::sleep(Duration::from_millis(500));
    s.send(b"echo again-\x1bk");
    assert!(s.wait_for("paste it", Duration::from_secs(10)), "{:?}", s.text());
    s.send(b"\r");
    std::thread::sleep(Duration::from_millis(300));
    s.send(b"\r");
    assert!(s.wait_for("again-keep-2-this", Duration::from_secs(10)), "{:?}", s.text());
    if cfg!(target_os = "linux") {
        std::thread::sleep(Duration::from_millis(400));
        s.send(format!("brash-ports {port}\r").as_bytes());
        assert!(s.wait_for("this machine only", Duration::from_secs(10)), "{:?}", s.text());
        s.send(b"\r");
        assert!(s.wait_for("by force", Duration::from_secs(10)), "{:?}", s.text());
        s.send(b"\x1b");
    }
}

#[test]
fn what_is_in_a_file_is_seen_next_to_the_list_and_on_a_screen_of_its_own() {
    let d = scratch("peek");
    std::fs::write(d.join("a.txt"), "first thing\nsecond thing\n").unwrap();
    std::fs::write(d.join("b.csv"), "who,years\nAna,30\n").unwrap();
    std::fs::write(d.join(".env"), "TOKEN=hunter2\n").unwrap();
    std::fs::create_dir(d.join("ls")).unwrap();
    let s = Session::start("peek", "", &[], &[]);
    wait_ready(&s);
    s.send(format!("cd {}\r", d.display()).as_bytes());
    std::thread::sleep(Duration::from_millis(600));
    s.send(b"cat \t");
    std::thread::sleep(Duration::from_millis(500));
    s.send(b"\t");
    assert!(s.wait_for("second thing", Duration::from_secs(10)), "{:?}", s.text());
    s.send(b"\t");
    assert!(s.wait_for("1 row · 2 columns", Duration::from_secs(10)), "{:?}", s.text());
    // the one chosen, on its own screen, and the one before it
    s.send(b"\x1bi");
    assert!(s.wait_for("the ones beside", Duration::from_secs(10)), "{:?}", s.text());
    s.send(b"\x1b[D");
    assert!(s.wait_for("2 lines · 25 B", Duration::from_secs(10)), "{:?}", s.text());
    s.send(b"q");
    std::thread::sleep(Duration::from_millis(400));
    s.send(b"\x15brash-peek .env\r");
    assert!(s.wait_for("it keeps secrets", Duration::from_secs(10)), "{:?}", s.text());
    s.send(b"q");
    std::thread::sleep(Duration::from_millis(400));
    s.send(b"brash-peek nowhere\r");
    assert!(s.wait_for("nowhere is not there", Duration::from_secs(10)), "{:?}", s.text());
    s.send(b"echo back-$((40+2))\r");
    assert!(s.wait_for("back-42", Duration::from_secs(10)), "{:?}", s.text());
    assert!(!s.text().contains("hunter2"));
    let _ = std::fs::remove_dir_all(&d);
}

/// A directory with pretend agents and a pretend `gh`, and the `PATH` that has it first.
fn pretend(tag: &str) -> (PathBuf, String) {
    let d = scratch(tag);
    let put = |name: &str, text: &str| {
        use std::os::unix::fs::PermissionsExt;
        std::fs::write(d.join(name), text).unwrap();
        std::fs::set_permissions(d.join(name), std::fs::Permissions::from_mode(0o755)).unwrap();
    };
    // (alone, `-p`, it answers by what it is asked; in a terminal, or let to edit, it changes files)
    put(
        "claude",
        r#"#!/bin/sh
case " $* " in
*" acceptEdits "*) cat >/dev/null; echo two >>one; echo made >two; exit 0 ;;
*" -p "*) ;;
*) echo "claude is open"; read x; echo two >>one; echo made >two; exit 0 ;;
esac
q=$(cat); printf '%s' "$q" >"$(dirname "$0")/asked"
case "$q" in
"Review these"*) echo "one:2: high: that is not a number" ;;
"Write the message"*) printf 'Count to two\n\nIt was one.\n' ;;
"Write the title"*) printf 'Count more\n\nThe why of it.\n' ;;
"A command"*) printf 'The file is **not there**.\n\n```sh\necho mended-$((6*7))\n```\n' ;;
*) printf 'echo asked-$((40+2))\nit says a number\n' ;;
esac
"#,
    );
    put(
        "gh",
        r#"#!/bin/sh
echo "$*" >>"$(dirname "$0")/gh.log"
case "$1 $2" in
"pr list") echo '[{"number":42,"title":"Greet by name","author":{"login":"ana"},"isDraft":false,"reviewDecision":"APPROVED","statusCheckRollup":[],"headRefName":"x","updatedAt":"2026-01-01T00:00:00Z","additions":1,"deletions":0,"labels":[]}]' ;;
"pr view") echo '{"number":42,"title":"Greet by name","author":{"login":"ana"},"state":"OPEN","body":"It says hello","comments":[],"reviews":[],"updatedAt":"2026-01-01T00:00:00Z"}' ;;
"pr diff") printf 'diff --git a/a b/a\n--- a/a\n+++ b/a\n@@ -1 +1 @@\n-old\n+brandnew\n' ;;
"pr create") cat >"$(dirname "$0")/body" ;;
*) echo done ;;
esac
"#,
    );
    let path = format!("{}:{}", d.display(), std::env::var("PATH").unwrap());
    (d, path)
}

/// A repository with a commit, and a function that runs git in it.
fn small_repo(tag: &str) -> (PathBuf, impl Fn(&[&str]) -> String) {
    let d = scratch(tag);
    let at = d.clone();
    let git = move |args: &[&str]| {
        let o = std::process::Command::new("git").args(args).current_dir(&at).env("GIT_CONFIG_GLOBAL", "/dev/null").output().unwrap();
        String::from_utf8_lossy(&o.stdout).into_owned()
    };
    for a in [&["init", "-q", "-b", "main"][..], &["config", "user.name", "T"], &["config", "user.email", "t@example.org"], &["config", "commit.gpgsign", "false"]] {
        git(a);
    }
    std::fs::write(d.join("one"), "1\n").unwrap();
    git(&["add", "-A"]);
    git(&["commit", "-qm", "First"]);
    (d, git)
}

fn until(s: &Session, what: &str, done: impl Fn() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < Duration::from_secs(15), "{what}: {:?}", s.text());
        std::thread::sleep(Duration::from_millis(30));
    }
}

const SOON: Duration = Duration::from_secs(10);

/// OpenCode goes by $PWD and not by its directory, and its own agents may run commands.
#[test]
fn opencode_is_asked_where_there_is_nothing_and_with_nothing_allowed() {
    use std::os::unix::fs::PermissionsExt;
    let p = scratch("aiopen");
    let program = p.join("opencode2");
    std::fs::write(&program, format!("#!/bin/sh\nprintf '%s\\n' \"$*\" \"$PWD\" \"$OPENCODE_CONFIG_CONTENT\" >{0}/told\ncat >{0}/asked\necho 'echo open-$((40+2))'\necho 'it says a number'\n", p.display())).unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!("{}:{}", p.display(), std::env::var("PATH").unwrap());
    let s = Session::start("aiopen", "ai = opencode2\nai_model = a/b\n", &[], &[("PATH", &path)]);
    wait_ready(&s);
    s.send(b"? say a number\r");
    assert!(s.wait_for("it says a number", SOON), "{:?}", s.text());
    let told = std::fs::read_to_string(p.join("told")).unwrap();
    let mut lines = told.lines();
    assert_eq!(lines.next(), Some("run --model a/b --standalone --agent brash"));
    assert!(lines.next().unwrap().ends_with("brash/ask"), "{told}");
    assert!(told.contains(r#""brash":{"mode":"primary","permissions":[{"action":"*","resource":"*","effect":"deny"}]}"#), "{told}");
    assert!(std::fs::read_to_string(p.join("asked")).unwrap().contains("say a number"));
}

#[test]
fn words_become_a_command_that_waits_for_enter_and_a_failure_is_explained() {
    let (p, path) = pretend("aiask");
    let s = Session::start("aiask", "", &[], &[("PATH", &path)]);
    wait_ready(&s);
    s.send(b"? say a number\r");
    assert!(s.wait_for("it says a number", SOON), "{:?}", s.text());
    std::thread::sleep(Duration::from_millis(400));
    assert!(!s.text().contains("asked-42"), "it was run by itself");
    s.send(b"\r");
    assert!(s.wait_for("asked-42", SOON), "{:?}", s.text());
    ended(&s);
    s.clear();
    // what is sent is seen before, without the passwords
    s.send(b"cat nothing; echo TOKEN=hunter2hunter2; false\r");
    assert!(s.wait_for("exit 1", SOON), "{:?}", s.text());
    s.send(b"\x1ba");
    assert!(s.wait_for("This goes to", SOON), "{:?}", s.text());
    assert!(!std::fs::read_to_string(p.join("asked")).unwrap().contains("cat nothing"));
    s.send(b"\r");
    assert!(s.wait_for("not there", SOON), "{:?}", s.text());
    let asked = std::fs::read_to_string(p.join("asked")).unwrap();
    assert!(asked.contains("cat nothing") && !asked.contains("hunter2"), "{asked}");
    s.send(b"\r");
    std::thread::sleep(Duration::from_millis(500));
    s.send(b"\r");
    assert!(s.wait_for("mended-42", SOON), "{:?}", s.text());
    let _ = std::fs::remove_dir_all(&p);
}

#[test]
fn it_reviews_what_is_staged_and_writes_the_message() {
    let (p, path) = pretend("aigit");
    let (d, git) = small_repo("aigitrepo");
    std::fs::write(d.join("one"), "1\ntwo\n").unwrap();
    let s = Session::start("aigit", "ai_confirm = 0\n", &[], &[("PATH", &path)]);
    wait_ready(&s);
    s.send(format!("cd {}\r", d.display()).as_bytes());
    std::thread::sleep(Duration::from_millis(600));
    s.send(b"brash-git review\r");
    assert!(s.wait_for("that is not a number", SOON), "{:?}", s.text());
    assert!(std::fs::read_to_string(p.join("asked")).unwrap().contains("    2 +two"));
    // from the note to its line, and stage that piece
    s.send(b"\r");
    std::thread::sleep(Duration::from_millis(300));
    s.send(b"s");
    until(&s, "staged", || git(&["diff", "--cached", "--name-only"]).trim() == "one");
    std::thread::sleep(Duration::from_millis(500));
    s.send(b"a");
    assert!(s.wait_for("with a message it writes", SOON), "{:?}", s.text());
    s.send(b"c");
    assert!(s.wait_for("Count to two", SOON), "{:?}", s.text());
    assert_eq!(git(&["log", "--format=%s"]).trim(), "First", "it is not committed by itself");
    s.send(b"\x13");
    until(&s, "committed", || git(&["log", "-1", "--format=%B"]).trim() == "Count to two\n\nIt was one.");
    for d in [d, p] {
        let _ = std::fs::remove_dir_all(d);
    }
}

#[test]
fn pull_requests_are_read_merged_and_made() {
    let (p, path) = pretend("hub");
    let (d, git) = small_repo("hubrepo");
    let far = scratch("hubfar");
    std::process::Command::new("git").args(["init", "-q", "--bare"]).current_dir(&far).status().unwrap();
    git(&["remote", "add", "origin", far.to_str().unwrap()]);
    git(&["push", "-q", "-u", "origin", "main"]);
    git(&["switch", "-qc", "more"]);
    std::fs::write(d.join("one"), "1\n2\n").unwrap();
    git(&["commit", "-qam", "More"]);
    let s = Session::start("hub", "ai_confirm = 0\n", &[], &[("PATH", &path)]);
    wait_ready(&s);
    s.send(format!("cd {}\r", d.display()).as_bytes());
    std::thread::sleep(Duration::from_millis(600));
    s.send(b"brash-git prs\r");
    assert!(s.wait_for("Greet by name", SOON), "{:?}", s.text());
    s.send(b"\r");
    assert!(s.wait_for("brandnew", SOON), "{:?}", s.text());
    s.send(b"H");
    assert!(s.wait_for("all in one commit", SOON), "{:?}", s.text());
    s.send(b"-d");
    std::thread::sleep(Duration::from_millis(200));
    s.send(b"s");
    // (the question is drawn over the menu, and only the letters that change are written)
    std::thread::sleep(Duration::from_millis(500));
    let log = || std::fs::read_to_string(p.join("gh.log")).unwrap();
    assert!(!log().contains("pr merge"));
    s.send(b"y");
    until(&s, "merged", || log().contains("pr merge 42 --squash --delete-branch"));
    std::thread::sleep(Duration::from_millis(500));
    // back to the first screen, and a new one, with its text written by the agent
    s.send(b"q");
    std::thread::sleep(Duration::from_millis(200));
    s.send(b"q");
    std::thread::sleep(Duration::from_millis(200));
    s.send(b"H");
    assert!(s.wait_for("from this branch", SOON), "{:?}", s.text());
    s.send(b"n");
    assert!(s.wait_for("ask to merge it into main", SOON), "{:?}", s.text());
    s.send(b"\x12");
    assert!(s.wait_for("The why of it", SOON), "{:?}", s.text());
    s.send(b"\x13");
    until(&s, "made", || log().contains("pr create --title Count more --body-file - --base main --head more"));
    until(&s, "its text", || std::fs::read_to_string(p.join("body")).unwrap_or_default() == "The why of it.");
    assert!(git(&["ls-remote", "origin"]).contains("refs/heads/more"));
    for d in [d, p, far] {
        let _ = std::fs::remove_dir_all(d);
    }
}

#[test]
fn what_an_agent_changed_is_told_and_taken_back() {
    let (p, path) = pretend("touched");
    let (d, git) = small_repo("touchedrepo");
    std::fs::write(d.join("one"), "1\nmine\n").unwrap();
    let s = Session::start("touched", "", &[], &[("PATH", &path)]);
    wait_ready(&s);
    s.send(format!("cd {}\r", d.display()).as_bytes());
    std::thread::sleep(Duration::from_millis(600));
    s.send(b"claude\r");
    assert!(s.wait_for("claude is open", SOON), "{:?}", s.text());
    // (the files are looked at apart, as it opens)
    std::thread::sleep(Duration::from_millis(1500));
    s.send(b"go\r");
    assert!(s.wait_for("claude changed 2 files", SOON), "{:?}", s.text());
    assert!(!git(&["status", "--porcelain"]).contains('A'), "the index was touched");
    s.send(b"brash-touched\r");
    assert!(s.wait_for("what claude changed", SOON), "{:?}", s.text());
    s.send(b"X");
    assert!(s.wait_for("Undo all of it (2 files)?", SOON), "{:?}", s.text());
    s.send(b"y");
    until(&s, "undone", || std::fs::read_to_string(d.join("one")).unwrap() == "1\nmine\n" && !d.join("two").exists());
    for d in [d, p] {
        let _ = std::fs::remove_dir_all(d);
    }
}

#[test]
fn a_task_is_tried_apart_and_one_is_kept() {
    let (p, path) = pretend("tries");
    let (d, git) = small_repo("triesrepo");
    // (a space in it, as macOS has in the one it uses whatever this says)
    let data = p.join("my data");
    let s = Session::start("tries", "", &[], &[("PATH", &path), ("XDG_DATA_HOME", data.to_str().unwrap())]);
    let data = if cfg!(target_os = "macos") { s.home.join("Library/Application Support") } else { data };
    wait_ready(&s);
    s.send(format!("cd {}\r", d.display()).as_bytes());
    std::thread::sleep(Duration::from_millis(600));
    s.send(b"brash-try claude count to two\r");
    assert!(s.wait_for("alone: it can change files", SOON), "{:?}", s.text());
    let copy = std::fs::read_dir(data.join("brash/tries")).unwrap().next().unwrap().unwrap().path().join("claude");
    until(&s, "it ends", || copy.with_file_name("claude.end").exists());
    assert_eq!(std::fs::read_to_string(d.join("one")).unwrap(), "1\n", "the repository is as it was");
    s.send(b"brash-try\r");
    assert!(s.wait_for("has ended", SOON), "{:?}", s.text());
    s.send(b"ky");
    until(&s, "kept", || git(&["diff", "--cached", "--name-only"]).trim() == "one\ntwo");
    std::thread::sleep(Duration::from_millis(400));
    s.send(b"xy");
    until(&s, "deleted", || !copy.exists());
    until(&s, "its branch", || !git(&["branch", "--list"]).contains("try/"));
    s.send(b"q");
    std::thread::sleep(Duration::from_millis(400));
    s.send(b"brash-git blame one:1\r");
    assert!(s.wait_for("see the commit", SOON), "{:?}", s.text());
    for d in [d, p] {
        let _ = std::fs::remove_dir_all(d);
    }
}

#[test]
fn the_conversations_and_the_repositories_are_listed() {
    let (p, path) = pretend("lists");
    let (d, _git) = small_repo("listsrepo");
    let s = Session::start("chatslist", &format!("repos = {}\n", d.display()), &[], &[("PATH", &path)]);
    wait_ready(&s);
    let chats = s.home.join(".claude/projects/-x");
    std::fs::create_dir_all(&chats).unwrap();
    std::fs::write(chats.join("1.jsonl"), format!("{{\"type\":\"user\",\"sessionId\":\"ab-1\",\"cwd\":\"{}\",\"message\":{{\"role\":\"user\",\"content\":\"mend the login\"}}}}\n", d.display())).unwrap();
    s.send(b"brash-repos\r");
    assert!(s.wait_for("not pushed", SOON), "{:?}", s.text());
    s.send(b"q");
    std::thread::sleep(Duration::from_millis(400));
    s.send(b"brash-chats\r");
    assert!(s.wait_for("mend the login", SOON), "{:?}", s.text());
    s.send(b"\r");
    assert!(s.wait_for("claude is open", SOON), "{:?}", s.text());
    s.send(b"\r");
    std::thread::sleep(Duration::from_millis(500));
    for d in [d, p] {
        let _ = std::fs::remove_dir_all(d);
    }
}

/// Can a command be set apart from the rest here? (Some machines do not let it.)
fn sets_apart() -> bool {
    cfg!(target_os = "macos") || std::process::Command::new("unshare").args(["-Urm", "true"]).status().is_ok_and(|s| s.success())
}

#[test]
fn a_command_is_rehearsed_and_then_done_or_thrown_away() {
    if !sets_apart() {
        return;
    }
    let s = Session::start("rehearse", "", &[], &[]);
    let d = s.home.join("work");
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("old.txt"), "one\n").unwrap();
    wait_ready(&s);
    s.send(format!("cd {}\r", d.display()).as_bytes());
    ended(&s);
    s.clear();
    s.send(b"rm old.txt; echo hi > made.txt; echo RAN$((40+2))");
    std::thread::sleep(Duration::from_millis(200));
    s.send(b"\x1bz");
    assert!(s.wait_for("do it for real", SOON), "{:?}", s.text());
    assert!(d.join("old.txt").exists() && !d.join("made.txt").exists());
    // thrown away: the command is on the line again
    s.send(b"\x1b");
    assert!(s.wait_for("nothing has changed", SOON), "{:?}", s.text());
    // (what it printed is seen before that screen, or after it if it was very quick)
    assert!(s.wait_for("RAN42", SOON), "{:?}", s.text());
    assert!(d.join("old.txt").exists());
    s.clear();
    s.send(b"\x1bz");
    assert!(s.wait_for("do it for real", SOON), "{:?}", s.text());
    s.send(b"\r");
    until(&s, "done", || !d.join("old.txt").exists() && d.join("made.txt").exists());
    // and what needs to be root is not tried
    s.clear();
    s.send(b"brash-rehearse sudo rm x\r");
    assert!(s.wait_for("as root", SOON), "{:?}", s.text());
}

#[test]
fn what_goes_through_the_pipes_is_seen_while_it_is_written() {
    let s = Session::start("pipes", "", &[], &[]);
    wait_ready(&s);
    s.send(b"seq 1 1234 | grep 7 | tail -n 2");
    assert!(s.wait_for("1 234", SOON), "{:?}", s.text());
    assert!(s.wait_for("1227", SOON), "{:?}", s.text());
    // what may write is not run
    s.clear();
    let made = s.home.join("made");
    s.send(format!(" | tee {}", made.display()).as_bytes());
    assert!(s.wait_for("only with", SOON), "{:?}", s.text());
    std::thread::sleep(Duration::from_millis(500));
    assert!(!made.exists());
    s.send(b"\r");
    until(&s, "run", || made.exists());
}

#[test]
fn an_output_says_what_is_not_as_the_last_time() {
    let s = Session::start("again", "", &[], &[]);
    let f = s.home.join("list");
    std::fs::write(&f, "web-1 Running\nweb-2 Pending\n").unwrap();
    wait_ready(&s);
    let line = format!("cat {}\r", f.display());
    s.send(line.as_bytes());
    ended(&s);
    std::fs::write(&f, "web-1 Running\nweb-2 Running\n").unwrap();
    s.clear();
    s.send(line.as_bytes());
    assert!(s.wait_for("1 other than last time", SOON), "{:?}", s.text());
    ended(&s);
    s.clear();
    s.send(line.as_bytes());
    assert!(s.wait_for("as last time", SOON), "{:?}", s.text());
}

#[test]
fn a_number_is_moved_with_the_arrows() {
    let s = Session::start("knob", "", &[], &[]);
    wait_ready(&s);
    s.send(b"echo --quality 80 N$((1+1))");
    std::thread::sleep(Duration::from_millis(200));
    s.send(b"\x1b+");
    assert!(s.wait_for("the next number", SOON), "{:?}", s.text());
    s.send(b"\x1b[A\x1b[A\x1b[A\x1b[D");
    std::thread::sleep(Duration::from_millis(300));
    s.clear();
    // (the first Enter lets it go, the second runs it)
    s.send(b"\r");
    std::thread::sleep(Duration::from_millis(200));
    s.send(b"\r");
    assert!(s.wait_for("--quality 99 N2", SOON), "{:?}", s.text());
}

#[test]
fn a_file_says_which_command_made_it() {
    let s = Session::start("origin", "", &[], &[("XDG_STATE_HOME", "")]);
    let d = s.home.join("work");
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("data.csv"), "b\na\n").unwrap();
    wait_ready(&s);
    s.send(format!("cd {}\r", d.display()).as_bytes());
    ended(&s);
    s.clear();
    s.send(b"sort data.csv > report.csv\r");
    ended(&s);
    std::thread::sleep(Duration::from_millis(800));
    s.clear();
    s.send(b"brash-origin report.csv\r");
    assert!(s.wait_for("sort data.csv > report.csv", SOON) && s.wait_for("data.csv", SOON), "{:?}", s.text());
    ended(&s);
    std::fs::remove_file(d.join("report.csv")).unwrap();
    s.send(b"brash-origin --again report.csv\r");
    assert!(s.wait_for("makes it again", SOON), "{:?}", s.text());
    s.send(b"\r");
    until(&s, "made again", || d.join("report.csv").exists());
}

#[test]
fn the_day_the_sky_and_the_script_are_screens() {
    let (d, _git) = small_repo("screens");
    let s = Session::start("screens", "", &[], &[]);
    wait_ready(&s);
    s.send(format!("cd {}\r", d.display()).as_bytes());
    ended(&s);
    s.clear();
    s.send(b"echo made > thing\r");
    ended(&s);
    std::thread::sleep(Duration::from_millis(300));
    s.send(b"brash-river\r");
    assert!(s.wait_for("the next that failed", SOON) && s.wait_for("today", SOON), "{:?}", s.text());
    s.send(b"q");
    std::thread::sleep(Duration::from_millis(400));
    s.send(b"brash-sky\r");
    assert!(s.wait_for("another branch", SOON), "{:?}", s.text());
    // a commit is seen in brash-git, and then the sky again
    s.send(b"\r");
    std::thread::sleep(Duration::from_millis(800));
    s.clear();
    s.send(b"q");
    std::thread::sleep(Duration::from_millis(400));
    s.send(b"q");
    std::thread::sleep(Duration::from_millis(400));
    s.send(b"q");
    std::thread::sleep(Duration::from_millis(400));
    s.clear();
    s.send(b"brash-script\r");
    assert!(s.wait_for("of this session", SOON), "{:?}", s.text());
    s.send(b"\r");
    until(&s, "written", || std::fs::read_to_string(d.join("session.sh")).is_ok_and(|t| t.contains("echo made > thing") && t.contains("set -euo pipefail")));
    let _ = std::fs::remove_dir_all(d);
}

/// `ssh host command` prints as any command does: what it printed is still there when the screen is painted again.
#[test]
fn what_ssh_runs_there_stays_when_the_window_changes_size() {
    use std::os::unix::fs::PermissionsExt;
    let dir = scratch("sshcat");
    // (it asks for the password as ssh does: on the terminal, without showing it)
    let ssh = "#!/bin/sh\nprintf 'password: ' >/dev/tty\nstty -echo </dev/tty\nread p </dev/tty\nstty echo </dev/tty\necho \"got-$p\"\necho FAR$((40+2))\n";
    std::fs::write(dir.join("ssh"), ssh).unwrap();
    std::fs::set_permissions(dir.join("ssh"), std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!("{}:{}", dir.display(), std::env::var("PATH").unwrap());
    for shell in [0, 1] {
        let conf = format!("command_preview = 0\n[system]\nfixed_bar = 1\npersistent_shell = {shell}\n");
        let s = Session::start(&format!("sshcat{shell}"), &conf, &[], &[("PATH", &path), ("SHELL", "/bin/bash")]);
        wait_ready(&s);
        s.send(b"ssh web cat file\r");
        assert!(s.wait_for("password:", Duration::from_secs(10)), "{:?}", s.text());
        s.send(b"abc\r");
        assert!(s.wait_for("got-abc", Duration::from_secs(10)) && s.wait_for("FAR42", Duration::from_secs(10)), "{:?}", s.text());
        ended(&s);
        s.clear();
        s.resize(90, 28);
        assert!(s.wait_for("FAR42", Duration::from_secs(10)), "persistent_shell = {shell}: {:?}", s.text());
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// What was said in a program that had the terminal (`ssh host`, `python3`...) is output too: it stays when the screen is painted
/// again, once, as it ended after being edited, and with what came before a full screen inside it. Of one that paints, nothing.
#[test]
fn what_an_interactive_program_said_stays() {
    use std::os::unix::fs::PermissionsExt;
    let dir = scratch("said");
    let bash = "#!/bin/bash\nexec bash --norc --noprofile\n";
    let top = "#!/bin/sh\nprintf '\\033[H\\033[2Jframe-1\\r\\nx\\r\\n\\033[Hframe-2\\r\\n'\nsleep 1\n";
    for (name, text) in [("ssh", bash), ("top", top), ("claude", "#!/bin/sh\necho ANSWER$((40+2))\n")] {
        std::fs::write(dir.join(name), text).unwrap();
        std::fs::set_permissions(dir.join(name), std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let path = format!("{}:{}", dir.display(), std::env::var("PATH").unwrap());
    let done = Duration::from_secs(10);
    std::thread::scope(|scope| {
        for (shell, frame) in [(0, "0"), (1, "0"), (1, "lines")] {
            let path = &path;
            scope.spawn(move || {
                let conf = format!("command_preview = 0\nframe = {frame}\n[system]\nfixed_bar = 1\npersistent_shell = {shell}\n");
                let s = Session::start(&format!("said{shell}{frame}"), &conf, &[], &[("PATH", path), ("SHELL", "/bin/bash"), ("PS1", "far> ")]);
                wait_ready(&s);
                s.send(b"ssh web\r");
                assert!(s.wait_for("$ ", done) || s.wait_for("far> ", done), "{:?}", s.text());
                s.send(b"echo one-$((1+1))X\x7f\r");
                assert!(s.wait_for("one-2", done), "{:?}", s.text());
                s.send(b"printf '\\033[?1049hIN''SIDE\\033[?1049l'; echo two-$((1+1))\r");
                assert!(s.wait_for("two-2", done), "{:?}", s.text());
                s.clear();
                s.send(b"exit\r");
                ended(&s);
                s.clear();
                s.resize(90, 28);
                assert!(s.wait_for("two-2", done), "{shell} {frame}: {:?}", s.text());
                std::thread::sleep(Duration::from_millis(500));
                let t = s.text();
                assert!(t.contains("one-2") && !t.contains("INSIDE") && !t.contains("one-2X") && t.matches("two-2").count() == 1, "{shell} {frame}: {t:?}");
                // an agent that just answers
                s.clear();
                s.send(b"claude -p hello\r");
                assert!(s.wait_for("ANSWER42", done), "{:?}", s.text());
                ended(&s);
                s.clear();
                s.resize(100, 30);
                assert!(s.wait_for("ANSWER42", done), "{shell} {frame}: {:?}", s.text());
                s.clear();
                s.send(b"top\r");
                assert!(s.wait_for("frame-2", done), "{:?}", s.text());
                ended(&s);
                s.clear();
                s.resize(90, 28);
                assert!(s.wait_for("ANSWER42", done), "{:?}", s.text());
                assert!(!s.text().contains("frame-"), "{:?}", s.text());
            });
        }
    });
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_frame_around_the_terminal_and_a_program_that_takes_it() {
    let s = Session::start("frame", "command_preview = 0\nframe = full\nborder = rounded\nframe_top_left = \"FR\\W\"\n", &[], &[]);
    // (before anything is run: it is painted once, and then only what changes of it)
    for part in ["╭", "╯", "├", "┤", "FR"] {
        assert!(s.wait_for(part, Duration::from_secs(20)), "{part}: {:?}", s.text());
    }
    wait_ready(&s);
    // the commands have the room that is left inside
    s.send(b"stty size\r");
    assert!(s.wait_for("28 98", Duration::from_secs(10)), "{:?}", s.text());
    std::thread::sleep(Duration::from_millis(500));
    // what scrolls does it under the line above, which is not touched
    s.clear();
    s.send(b"seq 100 160\r");
    assert!(s.wait_for("160", Duration::from_secs(10)), "{:?}", s.text());
    std::thread::sleep(Duration::from_millis(500));
    let t = s.text();
    assert!(t.contains("\x1b[2;") && !t.contains("\x1b[1;24r"), "{t:?}");
    // one that takes the screen has all of it
    s.clear();
    s.send(b"sh -c 'printf \"\\033[?1049h\"; sleep 1; stty size; sleep 1; printf \"\\033[?1049l\"'\r");
    assert!(s.wait_for("30 100", Duration::from_secs(10)), "{:?}", s.text());
    std::thread::sleep(Duration::from_millis(400));
    s.clear();
    // and then the frame is there again, and its room is that of before
    assert!(s.wait_for("╭", Duration::from_secs(10)) && s.wait_for("╯", Duration::from_secs(10)), "{:?}", s.text());
    std::thread::sleep(Duration::from_millis(500));
    s.clear();
    s.send(b"stty size\r");
    assert!(s.wait_for("28 98", Duration::from_secs(10)), "{:?}", s.text());
}

#[test]
fn without_a_fixed_bar_there_is_no_frame_and_it_is_told() {
    let s = Session::start("noframe", "frame = full\nborder = rounded\n[system]\nfixed_bar = 0\n", &[], &[]);
    assert!(s.wait_for("frame needs fixed_bar = 1", Duration::from_secs(20)), "{:?}", s.text());
    assert!(!s.text().contains("╭"), "{:?}", s.text());
    wait_ready(&s);
    assert!(!s.text().contains("╭"), "{:?}", s.text());
}

#[test]
fn a_note_about_a_command_is_seen_and_found() {
    let s = Session::start("notes", "command_preview = 0\nhighlight = 0\n", &[], &[]);
    wait_ready(&s);
    s.send(b"echo one-$((1+1))\r");
    assert!(s.wait_for("one-2", Duration::from_secs(10)), "{:?}", s.text());
    std::thread::sleep(Duration::from_millis(500));
    s.send(b"echo two-$((1+1))\r");
    assert!(s.wait_for("two-2", Duration::from_secs(10)), "{:?}", s.text());
    std::thread::sleep(Duration::from_millis(500));
    // on the block before the last (Ctrl+Up, Up), with a quote that is not closed
    s.send(b"\x1b[1;5A");
    std::thread::sleep(Duration::from_millis(300));
    s.send(b"\x1b[A");
    std::thread::sleep(Duration::from_millis(300));
    s.send(b"n");
    std::thread::sleep(Duration::from_millis(300));
    s.clear();
    s.send(b"it's the good one!!\r");
    assert!(s.wait_for("\u{270e}", Duration::from_secs(10)) && s.wait_for("note kept: echo one-", Duration::from_secs(10)), "{:?}", s.text());
    let kept = std::fs::read_to_string(s.home.join(".brash_history.notes")).unwrap();
    assert!(kept.ends_with("\tit's the good one!!\techo one-$((1+1))\n") && kept.lines().count() == 1, "{kept:?}");
    // the history panel finds the command by it, and Enter puts it on the line
    s.send(b"\x12good");
    std::thread::sleep(Duration::from_millis(500));
    assert!(!std::fs::read_to_string(s.home.join(".brash_history")).unwrap().contains("brash-note"));
    s.send(b"\r");
    std::thread::sleep(Duration::from_millis(400));
    s.clear();
    s.send(b"9\r");
    assert!(s.wait_for("one-29", Duration::from_secs(10)), "{:?}", s.text());
}

/// What a compiler says has colors, also from a script; `build_colors = 0` leaves it as it came.
#[test]
fn a_build_has_colors() {
    let script = "printf 'app.c:4:9: warning: unused x\\n    4 | int x;\\n      |     ^\\nmake: *** [app] Error 1\\n'; echo EN''D\r";
    for (tag, conf, lit) in [("build", "command_preview = 0\nhighlight = 0\nmark_copyable = 0\n[style]\nheat = 0\n", true), ("buildoff", "command_preview = 0\nhighlight = 0\nmark_copyable = 0\n[style]\nbuild_colors = 0\n", false)] {
        let s = Session::start(tag, conf, &[], &[]);
        s.send(script.as_bytes());
        assert!(s.wait_for("END", Duration::from_secs(20)), "{:?}", s.text());
        // the word comes right after a change of color only if it has one of its own
        let raw = String::from_utf8_lossy(&s.out.lock().unwrap()).into_owned();
        let printed = raw.rfind("Error 1").map(|i| &raw[..i]).unwrap_or("");
        let colored = printed.rfind("warning").is_some_and(|i| printed[..i].ends_with('m'));
        assert_eq!(colored, lit, "{raw:?}");
    }
}

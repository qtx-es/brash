//! A line run beside, in another pane of tmux: brash goes on with other things and is told how it went.
//!
//! What runs in that pane is this same program (`brash --beside FILE`): it takes the line, the variables and the
//! directory from a file only you can read, gives the pane to the shell, and writes how it went in a pipe.

use std::io::{Read, Write};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::tmux::{argument, tmux, Keep, Options, Side};

/// How long the pane has to begin.
const PATIENCE: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, PartialEq)]
pub struct Ended {
    /// as it was written, for the history (`None`: it was typed to be kept out of it)
    pub command: Option<String>,
    /// as it is told
    pub shown: String,
    pub cwd: String,
    /// `None`: the pane was closed before the end
    pub result: Option<(i32, u64)>,
}

static ENDED: Mutex<Vec<Ended>> = Mutex::new(Vec::new());

/// What ended since the last time this was asked.
pub fn ended() -> Vec<Ended> {
    std::mem::take(&mut *ENDED.lock().unwrap_or_else(|e| e.into_inner()))
}

fn private(path: &Path) -> std::io::Result<std::fs::File> {
    std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(path)
}

/// What the pane needs: each thing ends in NUL (the variables are the rest of them).
fn request(shell: &str, keep: Keep, shown: &str, exec: &str) -> Vec<u8> {
    let keep = match keep {
        Keep::Failed => "failed",
        Keep::Always => "always",
        Keep::Never => "never",
    };
    let mut out = Vec::new();
    for t in [shell, keep, shown, exec] {
        out.extend(t.bytes().filter(|b| *b != 0));
        out.push(0);
    }
    for (k, v) in std::env::vars_os() {
        // (what says which pane it is, is the pane's own)
        if !matches!(k.to_str(), Some("TMUX" | "TMUX_PANE" | "TERM" | "TERM_PROGRAM" | "TERM_PROGRAM_VERSION")) {
            out.extend_from_slice(k.as_bytes());
            out.push(b'=');
            out.extend_from_slice(v.as_bytes());
            out.push(0);
        }
    }
    out
}

/// Run `line` in a new pane. `shown`: as it is told (without what looks like a password).
pub fn run(line: &str, shown: &str, cwd: &str, o: &Options, exe: &str) -> Result<(), String> {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let own = crate::tmux::pane().ok_or("that works inside tmux")?;
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = crate::session::private_dir().ok_or("there is no place for the files it needs")?;
    let (file, pipe) = (dir.join(format!("beside-{n}")), dir.join(format!("beside-{n}.pipe")));
    let name = std::ffi::CString::new(pipe.as_os_str().as_bytes()).map_err(|e| e.to_string())?;
    // SAFETY: `name` is a string that ends in NUL and lives until after the call
    if unsafe { libc::mkfifo(name.as_ptr(), 0o600) } != 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    let clean = || {
        let _ = std::fs::remove_file(&file);
        let _ = std::fs::remove_file(&pipe);
    };
    let request = request(&crate::executor::shell(), o.keep, shown, &crate::executor::with_aliases(line));
    if let Err(e) = private(&file).and_then(|mut f| f.write_all(&request)) {
        clean();
        return Err(e.to_string());
    }
    let mut argv: Vec<String> = match o.beside {
        Side::Window => vec!["new-window".into(), "-d".into(), "-a".into()],
        side => {
            let mut v: Vec<String> = vec!["split-window".into(), "-d".into(), if matches!(side, Side::Right | Side::Left) { "-h" } else { "-v" }.into()];
            if matches!(side, Side::Left | Side::Above) {
                v.push("-b".into());
            }
            v.extend(["-l".into(), o.size.clone()]);
            v
        }
    };
    argv.extend(["-t".into(), own, "-c".into(), argument(cwd), exe.to_string(), "--beside".into(), file.to_string_lossy().into_owned()]);
    if tmux(&argv.iter().map(String::as_str).collect::<Vec<_>>()).is_none() {
        clean();
        return Err("tmux did not open the pane (is there room for it?)".into());
    }
    let (command, shown, cwd) = ((!line.starts_with([' ', '\t'])).then(|| line.trim().to_string()), shown.to_string(), cwd.to_string());
    std::thread::spawn(move || {
        let result = listen(&pipe);
        let _ = std::fs::remove_file(&file);
        let _ = std::fs::remove_file(&pipe);
        ENDED.lock().unwrap_or_else(|e| e.into_inner()).push(Ended { command, shown, cwd, result });
        crate::wake::wake();
    });
    Ok(())
}

/// Wait for how it went. `None`: the pane is gone without saying it.
fn listen(pipe: &Path) -> Option<(i32, u64)> {
    use std::os::fd::AsRawFd;
    let mut f = std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK).open(pipe).ok()?;
    let (begun, mut said, mut buf) = (Instant::now(), Vec::new(), [0u8; 256]);
    loop {
        match f.read(&mut buf) {
            // nobody is at the other end: not yet, or not any more
            Ok(0) => {
                if !said.is_empty() || begun.elapsed() > PATIENCE {
                    break;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Ok(n) => said.extend_from_slice(&buf[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                let mut p = libc::pollfd { fd: f.as_raw_fd(), events: libc::POLLIN, revents: 0 };
                // SAFETY: `p` is one valid `pollfd`, of a pipe that is open
                unsafe { libc::poll(&mut p, 1, 5000) };
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => break,
        }
    }
    parse(&String::from_utf8_lossy(&said))
}

/// `begun`, and then `CODE MS`.
fn parse(said: &str) -> Option<(i32, u64)> {
    let (code, ms) = said.strip_prefix("begun\n")?.trim_end().split_once(' ')?;
    Some((code.parse().ok()?, ms.parse().ok()?))
}

/// `brash --beside FILE`: what runs in the pane.
pub fn main(file: &str) -> i32 {
    use std::os::unix::process::ExitStatusExt;
    let path = PathBuf::from(file);
    let Ok(text) = std::fs::read(&path) else {
        eprintln!("brash: --beside is for brash itself (see brash-beside)");
        return 2;
    };
    let _ = std::fs::remove_file(&path);
    let mut parts = text.split(|b| *b == 0).map(<[u8]>::to_vec);
    let mut word = || String::from_utf8_lossy(&parts.next().unwrap_or_default()).into_owned();
    let (shell, keep, shown, exec) = (word(), word(), word(), word());
    let mut c = std::process::Command::new(&shell);
    c.arg("-c").arg(&exec);
    for pair in parts.filter(|p| !p.is_empty()) {
        if let Some(i) = pair.iter().position(|b| *b == b'=').filter(|i| *i > 0) {
            c.env(std::ffi::OsString::from_vec(pair[..i].to_vec()), std::ffi::OsString::from_vec(pair[i + 1..].to_vec()));
        }
    }
    c.env("SHELL", &shell);
    let mut pipe = std::fs::OpenOptions::new().write(true).open(path.with_extension("pipe")).ok();
    let mut tell = |t: String| {
        if let Some(p) = pipe.as_mut() {
            let _ = p.write_all(t.as_bytes());
        }
    };
    tell("begun\n".into());
    println!("\x1b[2m❯ {}\x1b[0m", crate::multiline::one_line(&shown));
    let begun = Instant::now();
    let keys = crate::executor::KeysAreForTheProgram::new();
    let code = match c.status() {
        Ok(s) => s.code().or_else(|| s.signal().map(|n| 128 + n)).unwrap_or(1),
        Err(e) => {
            eprintln!("brash: {shell}: {e}");
            127
        }
    };
    let ms = begun.elapsed().as_millis() as u64;
    tell(format!("{code} {ms}\n"));
    drop(tell);
    drop(pipe);
    drop(keys);
    if keep == "always" || (keep == "failed" && code != 0) {
        let (color, mark) = if code == 0 { ("32", "✓".to_string()) } else { ("31", format!("✗ exit {code}")) };
        print!("\x1b[{color}m{mark}\x1b[0m \x1b[2m{} · Enter closes this\x1b[0m ", crate::progress::time(ms));
        let _ = std::io::stdout().flush();
        // (what was typed for the program is not for this)
        // SAFETY: only drops what is waiting in the terminal of the process
        unsafe { libc::tcflush(0, libc::TCIFLUSH) };
        let _ = std::io::stdin().read_line(&mut String::new());
    }
    code
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn how_it_went_is_read_and_a_pane_that_was_closed_is_told_apart() {
        assert_eq!(parse("begun\n0 1200\n"), Some((0, 1200)));
        assert_eq!(parse("begun\n130 3\n"), Some((130, 3)));
        assert_eq!(parse("begun\n"), None);
        assert_eq!(parse(""), None);
    }

    #[test]
    fn what_is_asked_has_the_line_and_the_variables() {
        let r = request("/bin/sh", Keep::Failed, "x", "echo a\nb");
        let parts: Vec<&[u8]> = r.split(|b| *b == 0).collect();
        assert_eq!(&parts[..4], [&b"/bin/sh"[..], b"failed", b"x", b"echo a\nb"]);
        assert!(parts[4..].iter().any(|p| p.starts_with(b"PATH=")));
        assert!(!parts[4..].iter().any(|p| p.starts_with(b"TMUX=") || p.starts_with(b"TERM=")));
    }
}

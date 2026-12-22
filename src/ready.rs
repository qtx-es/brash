//! A shell already open that waits for the next command, when each one runs in a shell of its own
//! (`persistent_shell = 0`, or a shell that is neither bash nor zsh): most of what a short command takes is
//! that shell starting, and this one started while you typed.
//!
//! It is opened in the directory, with the variables and the aliases of the moment. If any of them is another
//! when the command comes, it is let go and the command runs as always.

use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::executor::Opened;

/// A line longer than this goes to a shell of its own (this one reads it letter by letter).
const LONGEST: usize = 1500;
/// One that waited longer than this is let go.
const OLD: Duration = Duration::from_secs(600);

struct Ready {
    opened: Opened,
    fifo: PathBuf,
    key: u64,
    size: (u16, u16),
    born: Instant,
}

impl Drop for Ready {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.fifo);
        if let Some(mut child) = self.opened.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

struct Place {
    ready: Option<Ready>,
    opening: bool,
    looked: Option<Instant>,
}

static PLACE: Mutex<Place> = Mutex::new(Place { ready: None, opening: false, looked: None });
static ON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// `[system] shell_ready` (default 1).
pub fn set(on: bool) {
    ON.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// What a shell is opened with: another of any of them needs another shell.
fn key(cwd: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut all: Vec<_> = std::env::vars_os().collect();
    all.sort();
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (all, cwd, crate::executor::shell(), crate::executor::all_aliases()).hash(&mut h);
    h.finish()
}

fn open(cwd: &str, cols: u16, rows: u16) -> Option<Ready> {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let key = key(cwd);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let fifo = crate::session::private_dir()?.join(format!("ready-{n}"));
    let path = std::ffi::CString::new(fifo.to_str()?).ok()?;
    // SAFETY: `path` is a string that ends in NUL and lives until after the call
    if unsafe { libc::mkfifo(path.as_ptr(), 0o600) } != 0 {
        return None;
    }
    match crate::executor::open_waiting(&fifo.to_string_lossy(), cwd, cols, rows) {
        Some(opened) => Some(Ready { opened, fifo, key, size: (cols, rows), born: Instant::now() }),
        None => {
            let _ = std::fs::remove_file(&fifo);
            None
        }
    }
}

/// Something is being typed: have a shell ready for it, if there is none.
pub fn prepare(cwd: &str, cols: u16, rows: u16) {
    if !ON.load(std::sync::atomic::Ordering::Relaxed) || cfg!(test) {
        return;
    }
    let Ok(mut place) = PLACE.try_lock() else { return };
    if place.opening || (place.ready.is_some() && place.looked.is_some_and(|t| t.elapsed() < Duration::from_secs(1))) {
        return;
    }
    (place.opening, place.looked) = (true, Some(Instant::now()));
    let cwd = cwd.to_string();
    std::thread::spawn(move || {
        let wanted = key(&cwd);
        let lock = || PLACE.lock().unwrap_or_else(|e| e.into_inner());
        let old = lock().ready.take_if(|r| r.key != wanted || r.born.elapsed() > OLD || !r.opened.waits());
        drop(old);
        let new = if lock().ready.is_none() { open(&cwd, cols, rows) } else { None };
        let mut place = lock();
        place.opening = false;
        if new.is_some() {
            place.ready = new;
        }
    });
}

/// The shell that waits, with `command` given to it. `None`: there is none that serves.
pub fn take(command: &str, cwd: &str, cols: u16, rows: u16) -> Option<Opened> {
    if command.len() > LONGEST || command.contains('\0') {
        return None;
    }
    let mut ready = PLACE.try_lock().ok()?.ready.take()?;
    if ready.key != key(cwd) || ready.born.elapsed() > OLD || !ready.opened.waits() {
        return None;
    }
    if ready.size != (cols, rows) {
        ready.opened.resize(cols, rows);
    }
    // (it is not opened if nobody reads it yet: a shell that is still starting)
    let mut pipe = std::fs::OpenOptions::new().write(true).custom_flags(libc::O_NONBLOCK).open(&ready.fifo).ok()?;
    pipe.write_all(format!("{command}\0").as_bytes()).ok()?;
    Some(ready.opened.taken())
}

/// brash is leaving.
pub fn let_go() {
    set(false);
    let old = PLACE.lock().unwrap_or_else(|e| e.into_inner()).ready.take();
    drop(old);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    fn run(mut opened: Opened) -> (String, u32) {
        let mut out = Vec::new();
        let mut reader = opened.reader().unwrap();
        let mut child = opened.child.take().unwrap();
        let mut buf = [0u8; 4096];
        while let Ok(n @ 1..) = reader.read(&mut buf) {
            out.extend_from_slice(&buf[..n]);
        }
        (String::from_utf8_lossy(&out).replace("\r\n", "\n"), child.wait().unwrap().exit_code())
    }

    /// What it does is what the shell of always does.
    #[test]
    fn a_line_is_run_as_in_a_shell_of_its_own() {
        // (the shell of the tests is the one of the machine)
        if !matches!(crate::executor::shell().rsplit('/').next(), Some("bash" | "zsh")) {
            return;
        }
        let dir = std::env::temp_dir().to_string_lossy().to_string();
        for line in [
            "echo hello",
            "echo $0 $# $SECONDS [$__brash_line] [$1]",
            "pwd; exit 7",
            "false",
            "cat <<END\na 'b' \"c\" $HOME\nEND\necho \\\\ 'x y'",
            "for i in 1 2; do\n  echo $i # not this\ndone",
            "f() { return 3; }; f",
            "[ -t 0 ] && [ -t 1 ] && echo terminal; stty size",
            "trap 'echo bye' EXIT; echo a",
            "# nothing",
        ] {
            let ready = open(&dir, 90, 20).unwrap();
            let mut pipe = std::fs::OpenOptions::new().write(true).open(&ready.fifo).unwrap();
            pipe.write_all(format!("{line}\0").as_bytes()).unwrap();
            drop(pipe);
            let mut ready = ready;
            let kept = run(ready.opened.taken());
            let apart = run(crate::executor::open_apart(line, &dir, 90, 20));
            assert_eq!(kept, apart, "{line}");
        }
        // (the private directory stays: other tests are using it, and the next brash sweeps it)
    }
}

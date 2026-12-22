//! A fish that stays, to be asked by `Tab`: most of what a `complete -C` takes is fish starting and reading the
//! completions of the program, and this one has them already.
//!
//! It runs nothing of yours: it is given a directory and a line, and prints what completes it. One that does not
//! answer, or that was started with other variables, is let go, and the question goes to a fish of its own.

use std::io::{Read, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Mutex, TryLockError};
use std::time::{Duration, Instant};

/// (What completes a line may run programs: they do not get the questions as their input.)
const SCRIPT: &str = "while read --null dir; and read --null line
    builtin cd -- $dir 2>/dev/null; or builtin cd /
    begin; complete -C $line; end </dev/null 2>/dev/null
    printf '\\0'
end";
/// After this long without a question it is let go.
const IDLE: Duration = Duration::from_secs(900);

struct Kept {
    child: Child,
    ask: ChildStdin,
    answer: ChildStdout,
    program: String,
    /// the variables it was started with
    variables: u64,
    used: Instant,
}

impl Drop for Kept {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

static KEPT: Mutex<Option<Kept>> = Mutex::new(None);

fn variables() -> u64 {
    // (the tests share theirs, and some change them while others run)
    if cfg!(test) {
        return 0;
    }
    use std::hash::{Hash, Hasher};
    let mut all: Vec<_> = std::env::vars_os().filter(|(k, _)| k != "OLDPWD" && k != "PWD").collect();
    all.sort();
    let mut h = std::collections::hash_map::DefaultHasher::new();
    all.hash(&mut h);
    h.finish()
}

fn start(program: &str) -> Option<Kept> {
    use std::os::unix::process::CommandExt;
    let mut c = Command::new(program);
    // (a group of its own: a `Ctrl+C` is not for it)
    c.args(["-c", SCRIPT]).current_dir("/").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).process_group(0);
    let mut child = c.spawn().ok()?;
    let (ask, answer) = (child.stdin.take()?, child.stdout.take()?);
    Some(Kept { child, ask, answer, program: program.to_string(), variables: variables(), used: Instant::now() })
}

impl Kept {
    /// `Err(true)`: it did not answer in time; `Err(false)`: it is not there, or it is something else.
    fn complete(&mut self, line: &str, cwd: &str, within: Duration) -> Result<String, bool> {
        use std::os::fd::AsRawFd;
        self.used = Instant::now();
        self.ask.write_all(format!("{cwd}\0{line}\0").as_bytes()).map_err(|_| false)?;
        let until = Instant::now() + within;
        let (mut out, mut buf) = (Vec::new(), [0u8; 16384]);
        loop {
            let left = until.checked_duration_since(Instant::now()).ok_or(true)?;
            let mut p = libc::pollfd { fd: self.answer.as_raw_fd(), events: libc::POLLIN, revents: 0 };
            // SAFETY: `p` is one valid `pollfd`, of a pipe that is open
            if unsafe { libc::poll(&mut p, 1, left.as_millis() as i32 + 1) } < 0 {
                continue; // (a signal)
            }
            if p.revents == 0 {
                continue;
            }
            match self.answer.read(&mut buf) {
                Ok(0) | Err(_) => return Err(false),
                Ok(n) => out.extend_from_slice(&buf[..n]),
            }
            if out.last() == Some(&0) {
                out.pop();
                return Ok(String::from_utf8_lossy(&out).into_owned());
            }
        }
    }
}

/// Have it ready before it is needed.
pub fn warm(program: String) {
    std::thread::spawn(move || {
        if let Ok(mut kept) = KEPT.try_lock() {
            if kept.is_none() {
                *kept = start(&program);
            }
        }
    });
}

/// What completes `line`, as `complete -C` prints it. `None`: it is to be asked to another one.
pub fn complete(program: &str, line: &str, cwd: &str, within: Duration) -> Option<String> {
    if line.contains('\0') || cwd.contains('\0') {
        return None;
    }
    let mut kept = match KEPT.try_lock() {
        Ok(k) => k,
        Err(TryLockError::Poisoned(p)) => p.into_inner(),
        // it is still with a question that takes long
        Err(TryLockError::WouldBlock) => return None,
    };
    if kept.as_mut().is_none_or(|k| k.program != program || k.variables != variables() || !matches!(k.child.try_wait(), Ok(None))) {
        *kept = start(program);
    }
    match kept.as_mut()?.complete(line, cwd, within) {
        Ok(said) => Some(said),
        Err(slow) => {
            *kept = None;
            // (too slow to answer: asking another would take as long)
            slow.then(String::new)
        }
    }
}

/// Not used for a long time, or brash is leaving.
pub fn let_go(now: bool) {
    if let Ok(mut kept) = KEPT.try_lock() {
        if now || kept.as_ref().is_some_and(|k| k.used.elapsed() > IDLE) {
            *kept = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// (One test: what is kept is one for the whole program.)
    #[test]
    fn it_stays_and_when_it_cannot_answer_another_comes() {
        let d = std::env::temp_dir().join(format!("brash-fishkept-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        // a stand-in: says how many questions it had, dies on `die`, is quiet on `wait`
        let fish = d.join("fish");
        std::fs::write(&fish, "#!/bin/bash\nn=0\nwhile IFS= read -r -d '' dir && IFS= read -r -d '' line; do\n n=$((n+1))\n [ \"$line\" = die ] && exit\n [ \"$line\" = wait ] && continue\n printf '%s\\n%s\\n\\0' \"$n $dir\" \"$line\"\ndone\n").unwrap();
        std::fs::set_permissions(&fish, std::fs::Permissions::from_mode(0o755)).unwrap();
        let fish = fish.to_string_lossy().to_string();
        let ask = |line: &str| complete(&fish, line, "/a b", Duration::from_millis(400));
        let is = |s: &str| Some(s.to_string());
        assert_eq!(ask("git 'x"), is("1 /a b\ngit 'x\n"));
        assert_eq!(ask("two\nlines"), is("2 /a b\ntwo\nlines\n"));
        assert_eq!(ask("die"), None);
        assert_eq!(ask("again"), is("1 /a b\nagain\n"));
        assert_eq!(ask("wait"), is(""));
        assert_eq!(ask("again"), is("1 /a b\nagain\n"), "a late answer is not taken for the next one's");
        let_go(true);
        assert!(KEPT.lock().unwrap().is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_real_one_says_what_a_fish_of_its_own_says() {
        if Command::new("fish").args(["-c", "true"]).status().is_err() {
            return;
        }
        let mut kept = start("fish").unwrap();
        for line in ["ls --al", "cat /etc/hostn", "git che", "echo 'a b"] {
            let mut c = Command::new("fish");
            c.args(["-c", "complete -C $argv[1]", line]);
            assert_eq!(kept.complete(line, "/etc", Duration::from_secs(20)).ok(), crate::external::output_of(c, "/etc"), "{line}");
        }
    }
}

//! Waking the main loop. It waits for the keyboard, but what a program prints, the faint text, the
//! state of git... come from other threads: `wake` ends that wait, so they are on the screen at once
//! and not at the next turn.

use std::io;
use std::sync::OnceLock;
use std::time::Duration;

use crossterm::event;

/// The two ends of a pipe: who has something for the main loop writes a byte.
static PIPE: OnceLock<Option<[libc::c_int; 2]>> = OnceLock::new();

fn pipe() -> Option<[libc::c_int; 2]> {
    *PIPE.get_or_init(|| {
        let mut fds = [0; 2];
        // SAFETY: `fds` has room for the two descriptors; they stay open for as long as brash runs
        unsafe {
            if libc::pipe(fds.as_mut_ptr()) != 0 {
                return None;
            }
            for fd in fds {
                // (nobody waits on it, and the programs brash starts do not get it)
                libc::fcntl(fd, libc::F_SETFL, libc::fcntl(fd, libc::F_GETFL) | libc::O_NONBLOCK);
                libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC);
            }
        }
        Some(fds)
    })
}

/// There is something new for the main loop: call it once it can be found.
pub fn wake() {
    if let Some([_, w]) = pipe() {
        // (a full pipe is fine: it will wake up anyway)
        // SAFETY: one byte from a valid buffer, to a descriptor that is never closed
        unsafe { libc::write(w, [1u8].as_ptr().cast(), 1) };
    }
}

/// Wait up to `ms` for the keyboard or a `wake`. True if the keyboard has something to be read.
pub fn wait(ms: u64) -> bool {
    let [r, _] = pipe().unwrap_or([-1; 2]);
    let mut fds = [libc::pollfd { fd: 0, events: libc::POLLIN, revents: 0 }, libc::pollfd { fd: r, events: libc::POLLIN, revents: 0 }];
    // SAFETY: two entries, as said (one with a negative descriptor is skipped)
    let ready = unsafe { libc::poll(fds.as_mut_ptr(), 2, ms.min(60_000) as libc::c_int) };
    if ready <= 0 {
        return false;
    }
    if fds[1].revents != 0 {
        let mut buf = [0u8; 256];
        // SAFETY: a valid buffer of the length given; the descriptor does not block
        while unsafe { libc::read(r, buf.as_mut_ptr().cast(), buf.len()) } == buf.len() as isize {}
    }
    fds[0].revents & (libc::POLLIN | libc::POLLHUP) != 0
}

/// crossterm reads 1 KiB at a time and is told only of what *arrives* (epoll, by edges): what was left
/// unread stays there until another key is pressed. Setting the terminal to what it already is makes the
/// kernel tell it again.
fn tell_again() {
    // SAFETY: `termios` is plain data that `tcgetattr` fills in, and it is given back as it was
    unsafe {
        let mut t: libc::termios = std::mem::zeroed();
        if libc::tcgetattr(0, &mut t) == 0 {
            libc::tcsetattr(0, libc::TCSANOW, &t);
        }
    }
}

/// Ask the terminal something with crossterm (`ask`), which waits for the answer. If the window changes size as the
/// answer comes, crossterm sees only that and leaves the answer unread: it is told again until it has it.
pub fn insisting<T>(ask: impl FnOnce() -> T) -> T {
    let (done, over) = std::sync::mpsc::channel::<()>();
    std::thread::scope(|scope| {
        // (one that cannot be started: it is asked as ever)
        let _ = std::thread::Builder::new().spawn_scoped(scope, move || {
            while over.recv_timeout(Duration::from_millis(100)) == Err(std::sync::mpsc::RecvTimeoutError::Timeout) {
                tell_again();
            }
        });
        let answer = ask();
        drop(done);
        answer
    })
}

/// Where the cursor is, on the whole terminal.
pub fn cursor_position() -> io::Result<(u16, u16)> {
    insisting(crossterm::cursor::position)
}

/// `event::poll`, but a `wake` ends the wait too, and nothing that has arrived is left behind.
pub fn poll_event(ms: u64) -> io::Result<bool> {
    // what has been read already, and a window that changed size, are known to crossterm alone
    if event::poll(Duration::ZERO)? {
        return Ok(true);
    }
    if !wait(ms) || event::poll(Duration::ZERO)? {
        return event::poll(Duration::ZERO);
    }
    tell_again();
    // (half a sequence is no event yet: the rest is waited for as ever, without spinning)
    event::poll(Duration::from_millis(ms))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wake_ends_the_wait_and_is_not_lost() {
        // (whatever the keyboard of the tests is, only the pipe is looked at)
        let [r, _] = pipe().unwrap();
        let ready = |ms| {
            let mut fd = libc::pollfd { fd: r, events: libc::POLLIN, revents: 0 };
            unsafe { libc::poll(&mut fd, 1, ms) == 1 }
        };
        // one given before anybody waits is still there; many are one
        (0..1000).for_each(|_| wake());
        assert!(ready(0));
        wait(0);
        assert!(!ready(0));
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_millis(30));
            wake();
        });
        let start = std::time::Instant::now();
        assert!(ready(5000) && start.elapsed() < Duration::from_secs(2));
        wait(0);
    }
}

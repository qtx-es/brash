//! The output of the last command of another pane (`brash-grab`): the brash that is there is asked for it, in a
//! socket only you can reach, and of a pane without brash what tmux has on the screen is taken.

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

/// Somebody asks for the output of the command `n` (1 is the last).
pub struct Question {
    pub n: usize,
    to: UnixStream,
}

static ASKED: Mutex<Vec<Question>> = Mutex::new(Vec::new());

/// What was asked since the last time.
pub fn questions() -> Vec<Question> {
    std::mem::take(&mut *ASKED.lock().unwrap_or_else(|e| e.into_inner()))
}

impl Question {
    /// The command and what it printed, or why not.
    pub fn answer(mut self, said: Result<(String, String), String>) {
        // (somebody that does not read must not hold brash)
        std::thread::spawn(move || {
            let _ = self.to.set_write_timeout(Some(Duration::from_secs(5)));
            let text = match said {
                Ok((command, output)) => format!("ok {}\n{output}", crate::multiline::one_line(&command)),
                Err(e) => format!("no {e}\n"),
            };
            let _ = self.to.write_all(text.as_bytes());
        });
    }
}

/// Where this brash answers ("" if it cannot). It begins to listen the first time.
pub fn socket() -> String {
    static AT: OnceLock<String> = OnceLock::new();
    AT.get_or_init(|| {
        let Some(path) = crate::session::private_dir().map(|d| d.join("grab")) else { return String::new() };
        let Ok(listener) = UnixListener::bind(&path) else { return String::new() };
        std::thread::spawn(move || {
            for s in listener.incoming().flatten() {
                let _ = s.set_read_timeout(Some(Duration::from_millis(500)));
                let Ok(copy) = s.try_clone() else { continue };
                let mut line = String::new();
                let _ = BufReader::new(copy.take(64)).read_line(&mut line);
                if let Some(n) = line.trim().strip_prefix("output ").and_then(|n| n.parse().ok()) {
                    ASKED.lock().unwrap_or_else(|e| e.into_inner()).push(Question { n, to: s });
                    crate::wake::wake();
                }
            }
        });
        path.to_string_lossy().into_owned()
    })
    .clone()
}

/// Ask the brash that answers at `socket`. `None`: it does not answer (it has given the terminal to a program, or it is gone).
pub fn ask(socket: &str, n: usize) -> Option<Result<(String, String), String>> {
    let mut s = UnixStream::connect(socket).ok()?;
    s.set_read_timeout(Some(Duration::from_millis(800))).ok()?;
    s.write_all(format!("output {n}\n").as_bytes()).ok()?;
    let mut text = Vec::new();
    s.read_to_end(&mut text).ok()?;
    let text = String::from_utf8_lossy(&text);
    let (head, output) = text.split_once('\n')?;
    if let Some(command) = head.strip_prefix("ok ") {
        return Some(Ok((command.to_string(), output.to_string())));
    }
    head.strip_prefix("no ").map(|e| Err(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_asks_and_the_other_answers() {
        let at = socket();
        let asks = |n: usize| {
            let at = at.clone();
            std::thread::spawn(move || ask(&at, n))
        };
        let next = || loop {
            if let Some(q) = questions().pop() {
                return q;
            }
            std::thread::sleep(Duration::from_millis(2));
        };
        let a = asks(2);
        let q = next();
        assert_eq!(q.n, 2);
        let long = "line ñ\n".repeat(50_000);
        q.answer(Ok(("make".into(), long.clone())));
        assert_eq!(a.join().unwrap(), Some(Ok(("make".into(), long))));
        let b = asks(1);
        next().answer(Err("nothing yet".into()));
        assert_eq!(b.join().unwrap(), Some(Err("nothing yet".into())));
        // nobody answers
        let c = asks(1);
        let q = next();
        assert_eq!(c.join().unwrap(), None);
        drop(q);
        assert_eq!(ask("/nowhere/at/all", 1), None);
        // (the private directory stays: other tests are using it, and the next brash sweeps it)
    }
}

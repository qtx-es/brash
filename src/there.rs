//! What there is at a path, for what is asked while the screen is painted: is that word of the line, or of the output, a
//! file? A disk of the network can take long to say it (or never do), and nothing may wait for it: other threads look. An
//! answer that takes longer than a moment is not waited for: it is painted when it comes.
//!
//! On a disk that answers at once, asking another thread for each word would be the slow part: in a directory where the last
//! look was quick, the next ones are made here.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum What {
    Nothing,
    Dir,
    /// a file that can be run
    Program,
    File,
    /// a device, a socket...
    Other,
}

impl What {
    pub fn exists(self) -> bool {
        self != What::Nothing
    }

    pub fn is_file(self) -> bool {
        matches!(self, What::Program | What::File)
    }
}

/// How long an answer is good for.
const KEPT: Duration = Duration::from_secs(3);
/// How long an answer is waited for. After one that does not come, none is for a while (`GRUDGE`).
const PATIENCE: Duration = Duration::from_millis(if cfg!(test) { 5000 } else { 4 });
const GRUDGE: Duration = Duration::from_secs(1);
/// A look that takes less is a quick one, and how long its directory is taken for quick.
const QUICK: Duration = Duration::from_millis(1);
const TRUSTED: Duration = Duration::from_secs(1);
/// The most that are remembered, and that wait to be looked at (what is still on the screen is asked again later).
const MOST: usize = 8000;
const WAITING: usize = 500;
const LOOKERS: usize = 4;

#[derive(Default)]
struct State {
    known: HashMap<PathBuf, (Instant, What)>,
    /// asked and not answered yet; whether who asked has gone on without the answer
    asked: HashMap<PathBuf, bool>,
    /// directories, and when a look in them was quick
    quick: HashMap<PathBuf, Instant>,
    /// one that was not waited for until the end
    late: Option<Instant>,
    /// some were not even asked: too many were waiting
    left_out: bool,
}

struct Lookers {
    state: Arc<(Mutex<State>, Condvar)>,
    to: Mutex<mpsc::Sender<PathBuf>>,
}

/// Goes up when something comes that was painted without knowing it.
static LATE: AtomicU64 = AtomicU64::new(0);
/// The same, if the output may look different for it.
static NEWS: AtomicBool = AtomicBool::new(false);

fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state.lock().unwrap_or_else(|e| e.into_inner())
}

fn look(path: &Path) -> What {
    use std::os::unix::fs::PermissionsExt;
    match std::fs::metadata(path) {
        Err(_) => What::Nothing,
        Ok(m) if m.is_dir() => What::Dir,
        Ok(m) if m.is_file() && m.permissions().mode() & 0o111 != 0 => What::Program,
        Ok(m) if m.is_file() => What::File,
        Ok(_) => What::Other,
    }
}

fn lookers() -> &'static Lookers {
    static ALL: OnceLock<Lookers> = OnceLock::new();
    ALL.get_or_init(|| {
        let (to, from) = mpsc::channel::<PathBuf>();
        let from = Arc::new(Mutex::new(from));
        let state = Arc::new((Mutex::new(State::default()), Condvar::new()));
        for _ in 0..LOOKERS {
            let (from, state) = (from.clone(), state.clone());
            std::thread::spawn(move || loop {
                let next = from.lock().unwrap_or_else(|e| e.into_inner()).recv();
                let Ok(path) = next else { return };
                let start = Instant::now();
                let what = look(&path);
                let took = start.elapsed();
                let mut st = lock(&state.0);
                let gone_on = st.asked.remove(&path).unwrap_or(false);
                let before = st.known.get(&path).map(|k| k.1);
                st.learn(path, what, took);
                // (an answer that is the one there was changes nothing: painting again would ask again, for ever)
                if gone_on && before != Some(what) {
                    LATE.fetch_add(1, Ordering::Relaxed);
                    if what.exists() || before.is_some() {
                        NEWS.store(true, Ordering::Relaxed);
                    }
                }
                let over = st.asked.is_empty();
                if over && std::mem::take(&mut st.left_out) {
                    NEWS.store(true, Ordering::Relaxed);
                }
                drop(st);
                state.1.notify_all();
                if gone_on && (over || before != Some(what)) {
                    crate::wake::wake();
                }
            });
        }
        Lookers { state, to: Mutex::new(to) }
    })
}

impl State {
    fn learn(&mut self, path: PathBuf, what: What, took: Duration) {
        if let Some(dir) = path.parent() {
            if took < QUICK {
                if self.quick.len() > MOST {
                    self.quick.clear();
                }
                self.quick.insert(dir.to_path_buf(), Instant::now());
            } else {
                self.quick.remove(dir);
            }
        }
        if self.known.len() > MOST {
            self.known.retain(|_, k| k.0.elapsed() < KEPT);
            if self.known.len() > MOST {
                self.known.clear();
            }
        }
        self.known.insert(path, (Instant::now(), what));
    }
}

/// What is at `path`. `None`: not known yet (`late` and `news` say when it is).
pub fn what(path: &Path) -> Option<What> {
    let all = lookers();
    let mut st = lock(&all.state.0);
    let old = match st.known.get(path) {
        Some((at, what)) if at.elapsed() < KEPT => return Some(*what),
        old => old.map(|k| k.1),
    };
    if path.parent().and_then(|d| st.quick.get(d)).is_some_and(|t| t.elapsed() < TRUSTED) {
        drop(st);
        let start = Instant::now();
        let what = look(path);
        lock(&all.state.0).learn(path.to_path_buf(), what, start.elapsed());
        return Some(what);
    }
    if !st.asked.contains_key(path) {
        if st.asked.len() >= WAITING {
            st.left_out = true;
            return old;
        }
        st.asked.insert(path.to_path_buf(), false);
        let _ = all.to.lock().unwrap_or_else(|e| e.into_inner()).send(path.to_path_buf());
    }
    let start = Instant::now();
    if st.late.is_none_or(|t| t.elapsed() > GRUDGE) {
        while let Some(left) = PATIENCE.checked_sub(start.elapsed()).filter(|l| !l.is_zero()) {
            if !st.asked.contains_key(path) {
                return st.known.get(path).map(|k| k.1);
            }
            st = all.state.1.wait_timeout(st, left).unwrap_or_else(|e| e.into_inner()).0;
        }
        if !st.asked.contains_key(path) {
            return st.known.get(path).map(|k| k.1);
        }
        st.late = Some(Instant::now());
    }
    if let Some(gone_on) = st.asked.get_mut(path) {
        *gone_on = true;
    }
    old
}

/// Another number each time that something came late: what was painted with `what` may be another.
pub fn late() -> u64 {
    LATE.load(Ordering::Relaxed)
}

/// Is there something to paint again in the output? Said once, and when no more is on its way or `waited` long enough.
pub fn news(waited: bool) -> bool {
    if !NEWS.load(Ordering::Relaxed) || !(waited || lock(&lookers().state.0).asked.is_empty()) {
        return false;
    }
    NEWS.swap(false, Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_says_what_there_is() {
        let d = std::env::temp_dir().join(format!("brash-there-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("a"), "").unwrap();
        // (the first is asked to another thread, and the ones after it are looked at here)
        assert_eq!(what(&d.join("a")), Some(What::File));
        assert_eq!(what(&d.join("no")), Some(What::Nothing));
        assert_eq!(what(&d), Some(What::Dir));
        assert_eq!(what(Path::new("/bin/sh")), Some(What::Program));
        assert_eq!(what(Path::new("/dev/null")), Some(What::Other));
        // remembered for a moment
        std::fs::remove_file(d.join("a")).unwrap();
        assert_eq!(what(&d.join("a")), Some(What::File));
        let _ = std::fs::remove_dir_all(&d);
    }
}

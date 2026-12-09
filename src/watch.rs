//! `brash-watch`: run a command again when a file of the directory changes.

use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

/// The most files looked at.
const MOST: usize = 5000;
/// Directories that are written by building, not by you.
const SKIPPED: &[&str] = &["target", "node_modules", "__pycache__", "build", "dist"];
const EVERY: Duration = Duration::from_millis(700);

/// Something that changes when a file under `dir` does: names, sizes and times. Hidden files and
/// the directories of what is built are left out.
pub fn state(dir: &str) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let mut pending = vec![PathBuf::from(dir)];
    let mut seen = 0;
    while let Some(dir) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        let mut entries: Vec<_> = entries.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            if seen == MOST {
                return h.finish();
            }
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.starts_with('.') || name.ends_with('~') {
                continue;
            }
            // (a link is not followed: it could go round)
            let Ok(meta) = entry.metadata() else { continue };
            seen += 1;
            if meta.is_dir() {
                if !SKIPPED.contains(&name.as_ref()) {
                    pending.push(entry.path());
                }
            } else {
                let changed = meta.modified().ok().and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok()).map(|d| d.as_nanos());
                (entry.path(), meta.len(), changed).hash(&mut h);
            }
        }
    }
    h.finish()
}

pub struct Watch {
    pub command: String,
    pub dir: String,
    /// `brash-every`: run again after this long, whatever the files do
    pub every: Option<Duration>,
    /// when it was seen to be idle again (a timed one counts from there)
    idle_since: Option<Instant>,
    /// what the run before printed, to say if it changed
    pub prev: Option<String>,
    /// how the files were when it last ended (`None`: it is running)
    before: Option<u64>,
    looked: Instant,
}

impl Watch {
    pub fn new(command: String, dir: String) -> Watch {
        Watch { command, dir, every: None, idle_since: None, prev: None, before: None, looked: Instant::now() }
    }

    /// A command run again every `every`.
    pub fn timed(command: String, dir: String, every: Duration) -> Watch {
        Watch { every: Some(every), ..Watch::new(command, dir) }
    }

    /// Call while nothing runs: true when it is time to run the command again. (What the command
    /// itself writes does not count: the files are noted when it has ended.)
    pub fn due(&mut self) -> bool {
        if let Some(every) = self.every {
            let since = *self.idle_since.get_or_insert_with(Instant::now);
            if since.elapsed() < every {
                return false;
            }
            self.idle_since = None;
            return true;
        }
        if self.before.is_some() && self.looked.elapsed() < EVERY {
            return false;
        }
        self.looked = Instant::now();
        let now = state(&self.dir);
        match self.before.replace(now) {
            Some(before) if before != now => {
                self.before = None;
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_is_seen_but_not_in_what_is_built() {
        let d = std::env::temp_dir().join(format!("brash-watch-{}", std::process::id()));
        std::fs::create_dir_all(d.join("src")).unwrap();
        std::fs::create_dir_all(d.join("target")).unwrap();
        std::fs::write(d.join("src/a"), "1").unwrap();
        let dir = d.to_string_lossy().to_string();
        let first = state(&dir);
        std::fs::write(d.join("target/out"), "x").unwrap();
        std::fs::write(d.join(".hidden"), "x").unwrap();
        assert_eq!(state(&dir), first);
        std::fs::write(d.join("src/a"), "22").unwrap();
        assert_ne!(state(&dir), first);
        let _ = std::fs::remove_dir_all(&d);
    }
}

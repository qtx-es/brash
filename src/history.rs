//! The history of commands: `~/.brash_history` (or `[system] history_file`), one command per line.
//!
//! It is the file where passwords end up (`mysql -pSECRET`, `export TOKEN=...`), so it belongs to
//! its owner alone (mode 0600, also for a file an older version made with the default mode), it
//! does not grow without end, and a command typed with a space before it is not recorded.

use std::fs::OpenOptions;
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

/// How many commands are kept when `[system] history_size` does not say.
const DEFAULT_SIZE: usize = 2000;

/// Where the history is and how long it is (`[system] history_file` and `history_size`).
#[derive(Debug, Clone, PartialEq)]
pub struct Store {
    /// `None`: no history is read or written.
    path: Option<PathBuf>,
    size: usize,
}

impl Store {
    /// From the configuration: no file given is `~/.brash_history`, an empty one is no history.
    pub fn new(file: Option<&str>, size: Option<usize>) -> Store {
        let path = match file {
            None => Some(dirs::home_dir().unwrap_or_else(|| PathBuf::from(".")).join(".brash_history")),
            Some("") => None,
            Some(f) => Some(PathBuf::from(f)),
        };
        Store { path, size: size.unwrap_or(DEFAULT_SIZE) }
    }

    /// The file beside this one with what is known about each run (see `recall`).
    pub fn meta(&self) -> Store {
        let path = self.path.as_ref().map(|p| {
            let mut name = p.clone().into_os_string();
            name.push(".meta");
            PathBuf::from(name)
        });
        Store { path, size: self.size }
    }

    pub fn load(&self) -> Vec<String> {
        match &self.path {
            Some(p) if self.size > 0 => load_from(p, self.size),
            _ => Vec::new(),
        }
    }

    /// When the file changed and how long it is: another window of brash that wrote to it changes this.
    pub fn stamp(&self) -> Option<(std::time::SystemTime, u64)> {
        let m = std::fs::metadata(self.path.as_ref()?).ok()?;
        Some((m.modified().ok()?, m.len()))
    }

    pub fn append(&self, cmd: &str) {
        if let Some(p) = &self.path {
            if self.size > 0 {
                append_to(p, cmd);
            }
        }
    }
}

/// Is this command to be remembered? Not one that began with a space (that is how you keep a
/// secret out of the history), and not the same as the one before it.
pub fn should_record(typed: &str, last: Option<&str>) -> bool {
    let trimmed = typed.trim();
    !trimmed.is_empty() && !typed.starts_with([' ', '\t']) && last != Some(trimmed)
}

/// Make the file readable by its owner only.
fn private(path: &Path) {
    if let Ok(meta) = std::fs::metadata(path) {
        if meta.permissions().mode() & 0o077 != 0 {
            let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
        }
    }
}

fn load_from(path: &Path, max: usize) -> Vec<String> {
    let Ok(content) = std::fs::read_to_string(path) else { return Vec::new() };
    private(path);
    let lines: Vec<String> = content.lines().filter(|l| !l.is_empty()).map(crate::multiline::restored).collect();
    if lines.len() <= max {
        return lines;
    }
    let keep = lines[lines.len() - max..].to_vec();
    if lines.len() > 2 * max {
        compact(path, &keep);
    }
    keep
}

/// Replace the file by `keep`: written aside, then renamed over it, so a crash leaves one or the
/// other and never half of it.
fn compact(path: &Path, keep: &[String]) {
    let tmp = path.with_extension(format!("tmp{}", std::process::id()));
    let written = (|| -> std::io::Result<()> {
        let mut f = OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp)?;
        for l in keep {
            writeln!(f, "{}", crate::multiline::kept(l))?;
        }
        f.flush()
    })();
    if written.is_ok() && std::fs::rename(&tmp, path).is_ok() {
        return;
    }
    let _ = std::fs::remove_file(&tmp);
}

fn append_to(path: &Path, cmd: &str) {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty() && !d.exists()) {
        // a directory made for it is private too
        let _ = std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir);
    }
    if let Ok(mut f) = OpenOptions::new().append(true).create(true).mode(0o600).open(path) {
        let _ = writeln!(f, "{}", crate::multiline::kept(cmd));
        private(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAX_ENTRIES: usize = DEFAULT_SIZE;
    const COMPACT_ABOVE: usize = 2 * MAX_ENTRIES;

    fn dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("brash-hist-{}-{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    fn mode(p: &Path) -> u32 {
        std::fs::metadata(p).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn what_is_recorded() {
        assert!(should_record("ls", None));
        assert!(should_record("ls", Some("pwd")));
        assert!(!should_record("  ls  ", Some("pwd")), "begins with a space: a secret");
        assert!(!should_record(" mysql -pSECRET", None));
        assert!(!should_record("\tmysql", None));
        assert!(!should_record("ls", Some("ls")), "the same twice in a row");
        assert!(!should_record("ls  ", Some("ls")));
        assert!(should_record("ls", Some("ls -l")));
        assert!(!should_record("", None));
        assert!(!should_record("   ", None));
    }

    #[test]
    fn the_file_is_private_from_the_start() {
        let d = dir("new");
        let f = d.join("h");
        append_to(&f, "one");
        append_to(&f, "two");
        assert_eq!(mode(&f), 0o600);
        assert_eq!(load_from(&f, MAX_ENTRIES), vec!["one", "two"]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_file_made_with_the_default_mode_is_closed() {
        let d = dir("old");
        let f = d.join("h");
        std::fs::write(&f, "old secret\n").unwrap();
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o644)).unwrap();
        append_to(&f, "new");
        assert_eq!(mode(&f), 0o600, "closed when something is added");
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o666)).unwrap();
        assert_eq!(load_from(&f, MAX_ENTRIES), vec!["old secret", "new"]);
        assert_eq!(mode(&f), 0o600, "and when it is only read");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_file_does_not_grow_without_end() {
        let d = dir("big");
        let f = d.join("h");
        // a little over the limit: only the last ones are loaded, the file is left alone
        let few: String = (0..MAX_ENTRIES + 10).map(|i| format!("cmd {i}\n")).collect();
        std::fs::write(&f, &few).unwrap();
        let loaded = load_from(&f, MAX_ENTRIES);
        assert_eq!((loaded.len(), loaded[0].as_str()), (MAX_ENTRIES, "cmd 10"));
        assert_eq!(std::fs::read_to_string(&f).unwrap(), few);
        // far over it: shortened to the last ones
        let n = COMPACT_ABOVE + 500;
        let many: String = (0..n).map(|i| format!("cmd {i}\n")).collect();
        std::fs::write(&f, &many).unwrap();
        let loaded = load_from(&f, MAX_ENTRIES);
        assert_eq!((loaded.len(), loaded[0].as_str(), loaded.last().unwrap().as_str()), (MAX_ENTRIES, "cmd 2500", "cmd 4499"));
        let after = std::fs::read_to_string(&f).unwrap();
        assert_eq!(after.lines().count(), MAX_ENTRIES);
        assert!(after.starts_with("cmd 2500\n") && after.ends_with("cmd 4499\n"));
        assert_eq!(mode(&f), 0o600);
        // and nothing is left behind
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1);
        append_to(&f, "next");
        assert_eq!(load_from(&f, MAX_ENTRIES).last().map(String::as_str), Some("next"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn no_file_is_an_empty_history() {
        assert!(load_from(Path::new("/no/such/dir/h"), 10).is_empty());
    }

    #[test]
    fn the_store_follows_the_configuration() {
        let home = dirs::home_dir().unwrap().join(".brash_history");
        assert_eq!(Store::new(None, None).path, Some(home));
        assert_eq!(Store::new(None, None).size, 2000);
        assert_eq!(Store::new(Some(""), None).path, None);
        assert_eq!(Store::new(Some("/x/h"), Some(7)), Store { path: Some(PathBuf::from("/x/h")), size: 7 });
    }

    #[test]
    fn a_file_of_your_choice_with_its_own_size_and_directory() {
        let d = dir("store");
        let f = d.join("deep/er/history");
        let st = Store::new(Some(&f.to_string_lossy()), Some(3));
        for c in ["a", "b", "c", "d", "e"] {
            st.append(c);
        }
        assert_eq!(st.load(), vec!["c", "d", "e"]);
        assert_eq!(mode(&f), 0o600);
        assert_eq!(mode(f.parent().unwrap()), 0o700, "the directory made for it is private");
        // more than twice the size: the file is shortened
        for c in ["f", "g", "h"] {
            st.append(c);
        }
        assert_eq!(st.load(), vec!["f", "g", "h"]);
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "f\ng\nh\n");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn no_history_when_it_is_turned_off() {
        let d = dir("off");
        let f = d.join("h");
        let off = Store::new(Some(""), None);
        off.append("secret");
        assert!(off.load().is_empty());
        let zero = Store::new(Some(&f.to_string_lossy()), Some(0));
        zero.append("secret");
        assert!(zero.load().is_empty());
        assert!(!f.exists());
        let _ = std::fs::remove_dir_all(&d);
    }
}

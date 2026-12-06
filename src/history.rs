//! The history of commands: `~/.brash_history`, one command per line.
//!
//! It is the file where passwords end up (`mysql -pSECRET`, `export TOKEN=...`), so it belongs to
//! its owner alone (mode 0600, also for a file an older version made with the default mode), it
//! does not grow without end, and a command typed with a space before it is not recorded.

use std::fs::OpenOptions;
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

/// How many commands are loaded (and kept when the file is shortened).
const MAX_ENTRIES: usize = 2000;
/// The file is shortened to `MAX_ENTRIES` when it holds more than this many.
const COMPACT_ABOVE: usize = 2 * MAX_ENTRIES;

fn history_path() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from(".")).join(".brash_history")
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

pub fn load_history() -> Vec<String> {
    load_from(&history_path())
}

pub fn append_history(cmd: &str) {
    append_to(&history_path(), cmd);
}

fn load_from(path: &Path) -> Vec<String> {
    let Ok(content) = std::fs::read_to_string(path) else { return Vec::new() };
    private(path);
    let lines: Vec<String> = content.lines().filter(|l| !l.is_empty()).map(String::from).collect();
    if lines.len() <= MAX_ENTRIES {
        return lines;
    }
    let keep = lines[lines.len() - MAX_ENTRIES..].to_vec();
    if lines.len() > COMPACT_ABOVE {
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
            writeln!(f, "{}", l)?;
        }
        f.flush()
    })();
    if written.is_ok() && std::fs::rename(&tmp, path).is_ok() {
        return;
    }
    let _ = std::fs::remove_file(&tmp);
}

fn append_to(path: &Path, cmd: &str) {
    if let Ok(mut f) = OpenOptions::new().append(true).create(true).mode(0o600).open(path) {
        let _ = writeln!(f, "{}", cmd);
        private(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(load_from(&f), vec!["one", "two"]);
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
        assert_eq!(load_from(&f), vec!["old secret", "new"]);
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
        let loaded = load_from(&f);
        assert_eq!((loaded.len(), loaded[0].as_str()), (MAX_ENTRIES, "cmd 10"));
        assert_eq!(std::fs::read_to_string(&f).unwrap(), few);
        // far over it: shortened to the last ones
        let n = COMPACT_ABOVE + 500;
        let many: String = (0..n).map(|i| format!("cmd {i}\n")).collect();
        std::fs::write(&f, &many).unwrap();
        let loaded = load_from(&f);
        assert_eq!((loaded.len(), loaded[0].as_str(), loaded.last().unwrap().as_str()), (MAX_ENTRIES, "cmd 2500", "cmd 4499"));
        let after = std::fs::read_to_string(&f).unwrap();
        assert_eq!(after.lines().count(), MAX_ENTRIES);
        assert!(after.starts_with("cmd 2500\n") && after.ends_with("cmd 4499\n"));
        assert_eq!(mode(&f), 0o600);
        // and nothing is left behind
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1);
        append_to(&f, "next");
        assert_eq!(load_from(&f).last().map(String::as_str), Some("next"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn no_file_is_an_empty_history() {
        assert!(load_from(Path::new("/no/such/dir/h")).is_empty());
    }
}

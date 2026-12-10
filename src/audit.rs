//! `brash-log`: a record of what was run, kept in a file (`audit_log = 1` in `[style]`): when, where, who, how it
//! ended, and the command. Useful when you work as root on machines that are not only yours.

use std::io::Write;
use std::path::PathBuf;

pub fn path() -> Option<PathBuf> {
    let dir = dirs::state_dir().or_else(dirs::data_local_dir)?;
    Some(dir.join("brash").join("audit.log"))
}

/// One line: tab-separated, with the command on one line (a command of several has its line breaks as `\n`).
pub fn line(at: &str, user: &str, host: &str, cwd: &str, code: i32, ms: u128, command: &str) -> String {
    let command = command.replace('\\', "\\\\").replace('\n', "\\n").replace('\t', " ");
    format!("{at}\t{user}@{host}\t{cwd}\t{code}\t{ms}ms\t{command}")
}

/// Add a command to the record.
pub fn record(cwd: &str, code: i32, ms: u128, command: &str) {
    let Some(path) = path() else { return };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let at = crate::prompt::strftime("%Y-%m-%d %H:%M:%S");
    let user = std::env::var("USER").unwrap_or_default();
    let text = line(&at, &user, &crate::aliases::host_name(), cwd, code, ms, command.trim());
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{text}");
    }
}

/// The last `n` lines of the record that have `filter` in them.
pub fn last(n: usize, filter: &str) -> Vec<String> {
    let text = path().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
    let mut lines: Vec<String> = text.lines().filter(|l| filter.is_empty() || l.contains(filter)).map(String::from).collect();
    let from = lines.len().saturating_sub(n);
    lines.drain(..from);
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_is_one_line_with_its_fields() {
        let l = line("2026-12-10 10:00:00", "root", "web1", "/etc", 1, 250, "echo a\nb\tc");
        assert_eq!(l, "2026-12-10 10:00:00\troot@web1\t/etc\t1\t250ms\techo a\\nb c");
        assert_eq!(l.lines().count(), 1);
    }
}

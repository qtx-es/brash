//! `Ctrl+X Ctrl+E` and `e` on a block: the line, or what a command printed, in your editor.

use std::io::Write;
use std::path::PathBuf;

/// What to open.
pub enum Edit {
    /// the line: what is saved takes its place (nothing runs)
    Line,
    /// something to read, or to cut from: what is saved is thrown away
    Text(String),
    /// a file at a line (`Alt+E`): the command that opens it, and what to say afterwards
    File(String, String),
}

/// `[system] editor`.
static CONFIGURED: std::sync::OnceLock<String> = std::sync::OnceLock::new();

pub fn configure(editor: Option<&str>) {
    if let Some(editor) = editor.map(str::trim).filter(|e| !e.is_empty()) {
        let _ = CONFIGURED.set(editor.to_string());
    }
}

/// The editor: that of the configuration, else `$VISUAL`, else `$EDITOR`, else `vi`. It is run
/// by your shell, so it may be an alias or have options.
pub fn command() -> String {
    CONFIGURED
        .get()
        .cloned()
        .or_else(|| ["VISUAL", "EDITOR"].iter().find_map(|v| std::env::var(v).ok().filter(|e| !e.trim().is_empty())))
        .unwrap_or_else(|| "vi".to_string())
}

/// A new file only you can read, with `text`. `kind`: its extension, for the colors of the editor.
pub fn scratch(text: &str, kind: &str) -> std::io::Result<PathBuf> {
    use std::os::unix::fs::OpenOptionsExt;
    let dir = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|d| d.is_dir()).unwrap_or_else(std::env::temp_dir);
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let path = dir.join(format!("brash-edit-{}-{stamp}.{kind}", std::process::id()));
    // (it must not be there: nobody else's file or link is written)
    std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path)?.write_all(text.as_bytes())?;
    Ok(path)
}

/// What was saved, as a line to edit: without the line breaks at its end.
pub fn as_line(text: &str) -> Vec<char> {
    text.replace("\r\n", "\n").trim_end_matches(['\n', '\r', ' ']).chars().map(|c| if c == '\t' { ' ' } else { c }).filter(|&c| c == '\n' || !c.is_control()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_saved_becomes_the_line() {
        assert_eq!(as_line("for i in 1; do\r\n\techo $i\ndone\n\n").iter().collect::<String>(), "for i in 1; do\n echo $i\ndone");
        assert!(as_line("\n").is_empty());
    }
}

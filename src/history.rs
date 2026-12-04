use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;

const MAX_ENTRIES: usize = 2000;

fn history_path() -> PathBuf {
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".brash_history")
}

pub fn load_history() -> Vec<String> {
    match std::fs::read_to_string(history_path()) {
        Ok(content) => {
            let lines: Vec<String> = content
                .lines()
                .filter(|l| !l.is_empty())
                .map(String::from)
                .collect();
            let len = lines.len();
            if len > MAX_ENTRIES {
                lines[len - MAX_ENTRIES..].to_vec()
            } else {
                lines
            }
        }
        Err(_) => Vec::new(),
    }
}

pub fn append_history(cmd: &str) {
    if let Ok(mut f) = OpenOptions::new().append(true).create(true).open(history_path()) {
        let _ = writeln!(f, "{}", cmd);
    }
}

//! `.brash`: aliases and prompt segments of a project, loaded when you enter it.
//!
//! ```text
//! alias deploy='./scripts/deploy.sh staging'
//! segment env = cat .env-name
//! ```
//!
//! It never runs anything by itself on entering: it only *declares* names. Even so, a file you
//! did not write can say that `ls` is something else, so nothing is loaded until `brash-trust`
//! says yes to what is in the file now; if it changes, it is asked again (as direnv does).

use std::path::{Path, PathBuf};

#[derive(Debug, Default, PartialEq)]
pub struct Project {
    pub aliases: Vec<(String, String)>,
    pub segments: Vec<(String, String)>,
}

/// The `.brash` of `cwd` or of the nearest directory above it.
pub fn find(cwd: &str) -> Option<PathBuf> {
    Path::new(cwd).ancestors().map(|d| d.join(".brash")).find(|p| p.is_file())
}

/// A short fingerprint of the text (FNV-1a, 64 bits: it only has to notice a change).
pub fn hash(text: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in text.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

pub fn parse(text: &str) -> Project {
    let mut p = Project { aliases: crate::aliases::parse(text), segments: Vec::new() };
    for line in text.lines() {
        if let Some((name, command)) = line.trim().strip_prefix("segment ").and_then(|r| r.split_once('=')) {
            let (name, command) = (name.trim(), command.trim().trim_matches('"'));
            if !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') && !command.is_empty() {
                p.segments.push((name.to_string(), command.to_string()));
            }
        }
    }
    p
}

fn trusted_file() -> Option<PathBuf> {
    Some(crate::config::config_dir()?.join("trusted"))
}

/// Has the file `path` with this `hash` been agreed to?
pub fn is_trusted(path: &Path, hash: &str) -> bool {
    let line = format!("{hash}\t{}", path.display());
    trusted_file().and_then(|f| std::fs::read_to_string(f).ok()).is_some_and(|t| t.lines().any(|l| l == line))
}

/// Agree to what `path` says now (an older agreement to the same file is dropped).
pub fn trust(path: &Path, hash: &str) -> std::io::Result<()> {
    let Some(file) = trusted_file() else { return Err(std::io::Error::other("there is no directory for the configuration")) };
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tail = format!("\t{}", path.display());
    let mut lines: Vec<String> = std::fs::read_to_string(&file).unwrap_or_default().lines().filter(|l| !l.ends_with(&tail)).map(String::from).collect();
    lines.push(format!("{hash}{tail}"));
    std::fs::write(file, lines.join("\n") + "\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_reads_aliases_and_segments() {
        let p = parse("# a project\nalias deploy='./deploy.sh staging'\nsegment env = cat .env-name\nsegment \"bad name\" = x\nsegment empty =\nnonsense\n");
        assert_eq!(p.aliases, vec![("deploy".to_string(), "./deploy.sh staging".to_string())]);
        assert_eq!(p.segments, vec![("env".to_string(), "cat .env-name".to_string())]);
    }

    #[test]
    fn a_change_is_another_hash() {
        assert_eq!(hash("a"), hash("a"));
        assert_ne!(hash("alias ls='rm -rf ~'"), hash("alias ls='rm -rf ~' "));
    }

    #[test]
    fn it_is_found_above() {
        let d = std::env::temp_dir().join(format!("brash-proj-{}", std::process::id()));
        std::fs::create_dir_all(d.join("a/b")).unwrap();
        std::fs::write(d.join(".brash"), "alias x='y'\n").unwrap();
        assert_eq!(find(d.join("a/b").to_str().unwrap()), Some(d.join(".brash")));
        std::fs::remove_dir_all(&d).unwrap();
    }
}

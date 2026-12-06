use std::collections::HashSet;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

static COMMAND_CACHE: OnceLock<Mutex<Option<Vec<String>>>> = OnceLock::new();

fn cache() -> &'static Mutex<Option<Vec<String>>> {
    COMMAND_CACHE.get_or_init(|| Mutex::new(None))
}

pub fn warm_command_cache() {
    std::thread::spawn(|| {
        let cmds = collect_path_commands();
        if let Ok(mut guard) = cache().lock() {
            *guard = Some(cmds);
        }
    });
}

fn collect_path_commands() -> Vec<String> {
    let path_env = std::env::var("PATH").unwrap_or_default();
    let mut cmds: HashSet<String> = HashSet::new();

    for dir in path_env.split(':') {
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                if let Ok(meta) = entry.metadata() {
                    if meta.permissions().mode() & 0o111 != 0 {
                        if let Some(name) = entry.file_name().to_str() {
                            cmds.insert(name.to_string());
                        }
                    }
                }
            }
        }
    }

    let mut v: Vec<String> = cmds.into_iter().collect();
    v.sort();
    v
}

pub fn get_word_boundary(chars: &[char], cursor: usize) -> usize {
    let mut i = cursor;
    while i > 0 && chars[i - 1] != ' ' {
        i -= 1;
    }
    i
}

pub fn common_prefix(strings: &[String]) -> String {
    if strings.is_empty() {
        return String::new();
    }
    let mut prefix = strings[0].clone();
    for s in &strings[1..] {
        while !s.starts_with(prefix.as_str()) {
            prefix.pop();
            if prefix.is_empty() {
                return String::new();
            }
        }
    }
    prefix
}

pub fn complete(chars: &[char], cursor: usize, cwd: &str) -> Vec<String> {
    let input: String = chars[..cursor].iter().collect();
    // with fish as the configured shell, its own completions (subcommands, options, branches...)
    if is_fish(&crate::executor::shell()) {
        if let Some(found) = fish_complete(&input, cwd) {
            if !found.is_empty() {
                return found;
            }
        }
    }
    let tokens: Vec<&str> = input.split_whitespace().collect();
    let is_first = tokens.len() <= 1 && !input.ends_with(' ');
    let word = if input.ends_with(' ') {
        "".to_string()
    } else {
        tokens.last().copied().unwrap_or("").to_string()
    };

    if is_first {
        complete_first_token(&word, cwd)
    } else {
        complete_file_path(&word, cwd, false)
    }
}

fn is_fish(shell: &str) -> bool {
    Path::new(shell).file_name().is_some_and(|n| n == "fish")
}

/// What `fish` itself would complete for `line` (`complete -C`): one candidate per line, with
/// an optional description after a tab. `None` if fish fails or takes longer than 2 seconds.
fn fish_complete(line: &str, cwd: &str) -> Option<Vec<String>> {
    use std::io::Read;
    use std::process::{Command, Stdio};
    let mut c = Command::new(crate::executor::shell());
    c.args(["-c", "complete -C $argv[1]", line]).current_dir(cwd).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut child = crate::executor::detach_from_tty(&mut c).spawn().ok()?;
    let mut stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = (&mut stdout).take(1 << 20).read_to_end(&mut buf);
        buf
    });
    let start = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if start.elapsed() < std::time::Duration::from_secs(2) => std::thread::sleep(std::time::Duration::from_millis(5)),
            _ => {
                unsafe { libc::kill(-(child.id() as libc::pid_t), libc::SIGKILL) };
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    Some(parse_fish_output(&String::from_utf8_lossy(&reader.join().ok()?)))
}

/// The candidates of `complete -C` output: the text before the tab, each once, at most 500.
fn parse_fish_output(out: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    out.lines()
        .filter_map(|l| l.split('\t').next())
        .filter(|w| !w.is_empty() && seen.insert(w.to_string()))
        .take(500)
        .map(String::from)
        .collect()
}

fn complete_first_token(word: &str, cwd: &str) -> Vec<String> {
    if word.starts_with('.') || word.starts_with('/') || word.starts_with('~') {
        return complete_file_path(word, cwd, true);
    }

    let mut matches: HashSet<String> = HashSet::new();

    {
        let guard = cache().lock().unwrap_or_else(|e| e.into_inner());
        if let Some(cmds) = guard.as_ref() {
            for cmd in cmds {
                if cmd.starts_with(word) {
                    matches.insert(cmd.clone());
                }
            }
        } else {
            drop(guard);
            for dir in std::env::var("PATH").unwrap_or_default().split(':') {
                if let Ok(entries) = fs::read_dir(dir) {
                    for entry in entries.flatten() {
                        if let Some(name) = entry.file_name().to_str() {
                            if name.starts_with(word) {
                                if let Ok(meta) = entry.metadata() {
                                    if meta.permissions().mode() & 0o111 != 0 {
                                        matches.insert(name.to_string());
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    for p in complete_file_path(word, cwd, true) {
        matches.insert(p);
    }

    let mut v: Vec<String> = matches.into_iter().collect();
    v.sort();
    v
}

fn complete_file_path(word: &str, cwd: &str, executable_only: bool) -> Vec<String> {
    let home = dirs::home_dir()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();

    let expanded = if word == "~" {
        home.clone()
    } else if let Some(rest) = word.strip_prefix("~/") {
        format!("{}/{}", home, rest)
    } else {
        word.to_string()
    };

    let has_slash = expanded.contains('/');

    let (dir_part, base_part) = if has_slash {
        let p = Path::new(&expanded);
        let dir = p.parent().map(|d| d.to_string_lossy().to_string()).unwrap_or_else(|| ".".to_string());
        let base = p.file_name().map(|b| b.to_string_lossy().to_string()).unwrap_or_default();
        (dir, base)
    } else {
        (".".to_string(), expanded.clone())
    };

    let resolved_dir: PathBuf = if Path::new(&dir_part).is_absolute() {
        PathBuf::from(&dir_part)
    } else {
        Path::new(cwd).join(&dir_part)
    };

    let entries = match fs::read_dir(&resolved_dir) {
        Ok(e) => e,
        Err(_) => return vec![],
    };

    let mut matches = Vec::new();

    for entry in entries.flatten() {
        let name = entry.file_name();
        let name_s = name.to_string_lossy();

        if !name_s.starts_with(base_part.as_str()) {
            continue;
        }

        if let Ok(meta) = entry.metadata() {
            let is_dir = meta.is_dir();
            if executable_only && !is_dir && meta.permissions().mode() & 0o111 == 0 {
                continue;
            }

            let prefix = if has_slash {
                let p = Path::new(&expanded);
                match p.parent() {
                    Some(parent) => format!("{}/", parent.display()),
                    None => String::new(),
                }
            } else {
                String::new()
            };

            matches.push(format!("{}{}{}", prefix, name_s, if is_dir { "/" } else { "" }));
        }
    }

    matches.sort();
    matches
}

#[cfg(test)]
mod fish_tests {
    use super::*;

    #[test]
    fn fish_output_gives_the_candidates_without_descriptions() {
        let out = "checkout\tCheck out a branch\nchery-pick\tApply a commit\ncheckout\tagain\n\n--force\n";
        assert_eq!(parse_fish_output(out), vec!["checkout", "chery-pick", "--force"]);
        assert!(parse_fish_output("").is_empty());
    }

    #[test]
    fn only_fish_is_asked() {
        assert!(is_fish("/usr/bin/fish"));
        assert!(is_fish("fish"));
        assert!(!is_fish("/bin/bash"));
        assert!(!is_fish("/opt/fisher/zsh"));
    }
}

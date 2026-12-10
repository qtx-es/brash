//! Aliases of brash: a long command that you run again and again is offered a short name. They
//! are kept in `aliases` next to brash.conf, written as the shell reads them (`alias gs='git
//! status -sb'`), so the shell that stays started can read the same file.

use std::path::PathBuf;
use std::sync::Mutex;

/// The times a command has to be in the history for an alias to be offered.
const TIMES: usize = 4;
/// How far back in the history it looks.
const BACK: usize = 500;

pub fn path() -> Option<PathBuf> {
    Some(crate::config::config_dir()?.join("aliases"))
}

/// `command` (the last of `history`), if it is long and has been run often enough.
pub fn wanted(history: &[String], command: &str) -> bool {
    let command = command.trim();
    if command.len() < 14 || command.contains('\n') || command.contains(['`', '\\']) || command.starts_with(['#', ' ']) {
        return false;
    }
    let first = command.split_whitespace().next().unwrap_or("");
    if matches!(first, "cd" | "recipe" | "exit" | "quit" | "clear" | "export" | "unset" | "pushd" | "popd") || first.starts_with("brash-") {
        return false;
    }
    history.iter().rev().take(BACK).filter(|c| c.trim() == command).count() >= TIMES
}

/// A name for the command: the initials of its first words (`git status -sb`: `gs`), and if
/// that is taken, with more letters or a number.
pub fn name_for(command: &str, taken: &dyn Fn(&str) -> bool) -> String {
    let words: Vec<&str> = command.split_whitespace().filter(|w| !w.starts_with('-') && !w.contains(['=', '/', '$', '"', '\''])).collect();
    let initials: String = words.iter().take(3).filter_map(|w| w.chars().find(|c| c.is_ascii_alphabetic())).map(|c| c.to_ascii_lowercase()).collect();
    let base = if initials.len() >= 2 { initials.clone() } else { words.first().map_or("a".to_string(), |w| w.chars().filter(|c| c.is_ascii_alphanumeric()).take(3).collect::<String>().to_lowercase()) };
    let base = if base.is_empty() { "al".to_string() } else { base };
    let mut candidates = vec![base.clone()];
    if let (Some(w), true) = (words.get(1), words.len() >= 2) {
        candidates.push(format!("{}{}", &base[..1], w.chars().filter(|c| c.is_ascii_alphanumeric()).take(3).collect::<String>().to_lowercase()));
    }
    candidates.extend((2..10).map(|n| format!("{base}{n}")));
    candidates.into_iter().find(|n| !n.is_empty() && !taken(n)).unwrap_or(base)
}

/// Is `name` usable as the name of an alias?
pub fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || "_-.".contains(c)) && !name.starts_with('-')
}

fn quote(command: &str) -> String {
    format!("'{}'", command.replace('\'', "'\\''"))
}

fn unquote(body: &str) -> String {
    let body = body.trim();
    match body.strip_prefix('\'').and_then(|b| b.strip_suffix('\'')) {
        Some(inner) => inner.replace("'\\''", "'"),
        None => body.to_string(),
    }
}

/// The aliases of a file.
pub fn parse(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|l| {
            let rest = l.trim().strip_prefix("alias ")?;
            let (name, body) = rest.split_once('=')?;
            valid_name(name.trim()).then(|| (name.trim().to_string(), unquote(body)))
        })
        .collect()
}

fn cache() -> &'static Mutex<Option<Vec<(String, String)>>> {
    static CACHE: Mutex<Option<Vec<(String, String)>>> = Mutex::new(None);
    &CACHE
}

/// Every alias of brash.
pub fn all() -> Vec<(String, String)> {
    let mut list = user();
    let project = PROJECT.lock().unwrap_or_else(|e| e.into_inner());
    list.retain(|(n, _)| !project.iter().any(|(p, _)| p == n));
    list.extend(project.iter().cloned());
    list
}

/// The aliases of the project you are in (`.brash`, once trusted); they are not written to the file.
static PROJECT: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());

pub fn set_project(list: Vec<(String, String)>) {
    *PROJECT.lock().unwrap_or_else(|e| e.into_inner()) = list;
}

/// The name of this machine, as far as it can be told.
pub fn host_name() -> String {
    let mut buf = [0u8; 256];
    // SAFETY: gethostname writes at most buf.len() bytes
    let ok = unsafe { libc::gethostname(buf.as_mut_ptr() as *mut libc::c_char, buf.len()) == 0 };
    let name = if ok { String::from_utf8_lossy(&buf[..buf.iter().position(|&b| b == 0).unwrap_or(buf.len())]).to_string() } else { String::new() };
    name.chars().filter(|c| c.is_ascii_alphanumeric() || "-_.".contains(*c)).collect()
}

/// The aliases of this machine only (`brash-alias --host`): another file, next to `aliases`, so that the two can be
/// kept in one repository of dotfiles and each machine reads its own.
pub fn host_path() -> Option<PathBuf> {
    let host = host_name();
    (!host.is_empty()).then(|| crate::config::config_dir().map(|d| d.join(format!("aliases.{host}")))).flatten()
}

fn read(path: Option<PathBuf>) -> Vec<(String, String)> {
    path.and_then(|p| std::fs::read_to_string(p).ok()).map(|t| parse(&t)).unwrap_or_default()
}

/// Those of the file for everybody and those of this machine (which win), as the shell reads them.
fn user() -> Vec<(String, String)> {
    let mut c = cache().lock().unwrap_or_else(|e| e.into_inner());
    c.get_or_insert_with(|| {
        let mut list = read(path());
        for (n, command) in read(host_path()) {
            list.retain(|(m, _)| *m != n);
            list.push((n, command));
        }
        list
    })
    .clone()
}

fn write_to(path: Option<PathBuf>, header: &str, list: &[(String, String)]) -> std::io::Result<()> {
    let Some(path) = path else { return Err(std::io::Error::other("there is no directory for the configuration")) };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut text = format!("# {header}\n");
    for (n, c) in list {
        text.push_str(&format!("alias {n}={}\n", quote(c)));
    }
    std::fs::write(path, text)?;
    *cache().lock().unwrap_or_else(|e| e.into_inner()) = None;
    Ok(())
}

fn write(list: &[(String, String)]) -> std::io::Result<()> {
    write_to(path(), "aliases of brash (brash-alias); the shell can read this file too", list)
}

fn write_host(list: &[(String, String)]) -> std::io::Result<()> {
    write_to(host_path(), "aliases of this machine only (brash-alias --host); the shell can read this file too", list)
}

/// Keep `name` as `command` (a name that exists is changed). `host`: only on this machine.
pub fn save(name: &str, command: &str, host: bool) -> std::io::Result<()> {
    let mut list = read(if host { host_path() } else { path() });
    list.retain(|(n, _)| n != name);
    list.push((name.to_string(), command.trim().to_string()));
    if host {
        write_host(&list)
    } else {
        // (what this machine has under that name would hide it)
        let mut mine = read(host_path());
        if mine.iter().any(|(n, _)| n == name) {
            mine.retain(|(n, _)| n != name);
            write_host(&mine)?;
        }
        write(&list)
    }
}

/// The names of the aliases that are only of this machine.
pub fn host_names() -> Vec<String> {
    read(host_path()).into_iter().map(|(n, _)| n).collect()
}

/// Take `name` away, from the file for everybody and from that of this machine: false if there was no such alias.
pub fn remove(name: &str) -> std::io::Result<bool> {
    let mut found = false;
    for host in [false, true] {
        let mut list = read(if host { host_path() } else { path() });
        let before = list.len();
        list.retain(|(n, _)| n != name);
        if list.len() != before {
            found = true;
            if host {
                write_host(&list)?;
            } else {
                write(&list)?;
            }
        }
    }
    Ok(found)
}

/// When the file of aliases changed and how long it is (another window of brash that wrote to it changes this).
pub fn stamp() -> Option<(std::time::SystemTime, u64)> {
    let one = |p: Option<PathBuf>| p.and_then(|p| std::fs::metadata(p).ok()).and_then(|m| Some((m.modified().ok()?, m.len())));
    match (one(path()), one(host_path())) {
        (Some(a), Some(b)) => Some((a.0.max(b.0), a.1 + b.1)),
        (a, b) => a.or(b),
    }
}

/// Read the file again, because another window changed it: the aliases that are new or changed, and the names that went.
pub fn reload() -> (Vec<(String, String)>, Vec<String>) {
    let before = user();
    *cache().lock().unwrap_or_else(|e| e.into_inner()) = None;
    let after = user();
    let changed = after.iter().filter(|a| !before.contains(a)).cloned().collect();
    let gone = before.iter().filter(|(n, _)| !after.iter().any(|(m, _)| m == n)).map(|(n, _)| n.clone()).collect();
    (changed, gone)
}

/// The aliases as the shell is given them, ahead of a command (`fish`: its own way).
pub fn definitions(fish: bool) -> String {
    all().iter().map(|(n, c)| if fish { format!("alias {n} {}; ", quote(c)) } else { format!("alias {n}={}; ", quote(c)) }).collect()
}

/// The line that makes a shell that is already running know `name`.
pub fn line(name: &str, command: &str) -> String {
    format!("alias {name}={}", quote(command))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn history(of: &[&str]) -> Vec<String> {
        of.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn often_and_long() {
        let h = history(&["git status -sb", "ls", "git status -sb", "git status -sb", "git status -sb"]);
        assert!(wanted(&h, "git status -sb"));
        assert!(!wanted(&h[..4], "git status -sb"), "three times is not enough");
        assert!(!wanted(&history(&["ls -la"; 6]), "ls -la"), "short");
        assert!(!wanted(&history(&["cd /usr/local/share"; 6]), "cd /usr/local/share"));
        assert!(!wanted(&history(&["brash-watch cargo test"; 6]), "brash-watch cargo test"));
        assert!(!wanted(&history(&["echo `date` and more"; 6]), "echo `date` and more"));
    }

    #[test]
    fn names() {
        let free = |_: &str| false;
        assert_eq!(name_for("git status -sb", &free), "gs");
        assert_eq!(name_for("docker compose up -d", &free), "dcu");
        assert_eq!(name_for("cargo test --locked", &free), "ct");
        // taken: more letters, then numbers
        assert_eq!(name_for("git status -sb", &|n| n == "gs"), "gsta");
        assert_eq!(name_for("git status -sb", &|n| n == "gs" || n == "gsta"), "gs2");
        assert!(valid_name("gs") && valid_name("g-s.1") && !valid_name("-x") && !valid_name("a b") && !valid_name(""));
    }

    #[test]
    fn the_file_reads_back() {
        let text = "# c\nalias gs='git status -sb'\nalias it='echo '\\''hi'\\'''\nbad line\nalias -x='no'\n";
        assert_eq!(parse(text), vec![("gs".to_string(), "git status -sb".to_string()), ("it".to_string(), "echo 'hi'".to_string())]);
        assert_eq!(quote("echo 'hi'"), "'echo '\\''hi'\\'''");
        assert_eq!(unquote(&quote("a 'b' c")), "a 'b' c");
        assert_eq!(line("gs", "git status -sb"), "alias gs='git status -sb'");
    }
}

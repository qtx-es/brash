//! `brash-session`: where you were (directory, variables you exported, the last commands) kept under a
//! name, to come back to it.
//!
//! ```text
//! cwd<TAB>/home/me/work/api
//! env<TAB>AWS_PROFILE<TAB>staging
//! cmd<TAB>cargo test
//! ```

use std::path::PathBuf;

#[derive(Debug, Default, PartialEq)]
pub struct Session {
    pub cwd: String,
    pub env: Vec<(String, String)>,
    pub cmds: Vec<String>,
}

/// How many of the last commands are kept.
pub const COMMANDS: usize = 20;

/// Variables that change by themselves and mean nothing to keep.
const SKIP: &[&str] = &["PWD", "OLDPWD", "SHLVL", "_", "COLUMNS", "LINES", "TERM_SESSION_ID"];

pub fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 40 && name.chars().all(|c| c.is_ascii_alphanumeric() || "_-.".contains(c)) && !name.starts_with('.')
}

fn dir() -> Option<PathBuf> {
    Some(crate::config::config_dir()?.join("sessions"))
}

/// The variables that are not the ones brash started with: what you exported since.
pub fn changed(start: &[(String, String)], now: &[(String, String)]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = now.iter().filter(|(k, v)| !SKIP.contains(&k.as_str()) && !v.contains(['\n', '\t']) && !start.iter().any(|(k2, v2)| k2 == k && v2 == v)).cloned().collect();
    out.sort();
    out
}

pub fn render(s: &Session) -> String {
    let mut text = format!("cwd\t{}\n", s.cwd);
    for (k, v) in &s.env {
        text.push_str(&format!("env\t{k}\t{v}\n"));
    }
    for c in s.cmds.iter().filter(|c| !c.contains('\n')) {
        text.push_str(&format!("cmd\t{c}\n"));
    }
    text
}

pub fn parse(text: &str) -> Session {
    let mut s = Session::default();
    for line in text.lines() {
        let mut f = line.splitn(3, '\t');
        match (f.next(), f.next(), f.next()) {
            (Some("cwd"), Some(d), _) => s.cwd = d.to_string(),
            (Some("env"), Some(k), Some(v)) if !k.is_empty() && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') => s.env.push((k.to_string(), v.to_string())),
            (Some("cmd"), Some(c), rest) => s.cmds.push(match rest {
                Some(r) => format!("{c}\t{r}"),
                None => c.to_string(),
            }),
            _ => {}
        }
    }
    s
}

pub fn save(name: &str, s: &Session) -> std::io::Result<()> {
    let Some(dir) = dir() else { return Err(std::io::Error::other("there is no directory for the configuration")) };
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join(name), render(s))
}

pub fn load(name: &str) -> Option<Session> {
    std::fs::read_to_string(dir()?.join(name)).ok().map(|t| parse(&t))
}

pub fn remove(name: &str) -> bool {
    dir().is_some_and(|d| std::fs::remove_file(d.join(name)).is_ok())
}

/// The names that are kept, with their directory.
pub fn list() -> Vec<(String, String)> {
    let Some(dir) = dir() else { return Vec::new() };
    let mut out: Vec<(String, String)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| Some((e.file_name().to_str()?.to_string(), parse(&std::fs::read_to_string(e.path()).ok()?).cwd)))
        .collect();
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_goes_and_comes_back() {
        let s = Session { cwd: "/w/api".into(), env: vec![("AWS_PROFILE".into(), "staging".into())], cmds: vec!["cargo test".into(), "git status\t-s".into()] };
        assert_eq!(parse(&render(&s)), s);
    }

    #[test]
    fn only_what_changed_is_kept() {
        let v = |a: &[(&str, &str)]| a.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<Vec<_>>();
        let start = v(&[("A", "1"), ("PATH", "/bin")]);
        let now = v(&[("A", "1"), ("PATH", "/bin:/x"), ("B", "2"), ("PWD", "/z"), ("C", "a\nb")]);
        assert_eq!(changed(&start, &now), v(&[("B", "2"), ("PATH", "/bin:/x")]));
    }

    #[test]
    fn names() {
        assert!(valid_name("work-1") && !valid_name("../x") && !valid_name("") && !valid_name(".hidden"));
    }
}

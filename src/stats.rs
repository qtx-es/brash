//! `brash-stats`: what the history of runs says of how you use the shell.

use crate::recall::Run;
use std::collections::HashMap;

/// The program a command runs (`sudo` and variables before it do not count).
fn program(command: &str) -> Option<String> {
    let mut words = command.split_whitespace().filter(|w| !w.contains('=') || w.starts_with('/'));
    let first = words.next()?;
    let first = if matches!(first, "sudo" | "time" | "nohup" | "env") { words.next()? } else { first };
    Some(first.rsplit('/').next().unwrap_or(first).to_string())
}

fn span(ms: u64) -> String {
    let s = ms / 1000;
    if s >= 3600 { format!("{}h{:02}m", s / 3600, s % 3600 / 60) } else if s >= 60 { format!("{}m{:02}s", s / 60, s % 60) } else { format!("{:.1}s", ms as f64 / 1000.0) }
}

pub fn report(runs: &[Run]) -> Vec<String> {
    if runs.is_empty() {
        return vec!["no runs yet: they are counted as you run commands".to_string()];
    }
    let mut by: HashMap<String, (usize, usize, u64)> = HashMap::new();
    let mut exact: HashMap<&str, usize> = HashMap::new();
    for r in runs {
        if let Some(p) = program(&r.command) {
            let e = by.entry(p).or_default();
            e.0 += 1;
            e.1 += usize::from(r.code != 0);
            e.2 += r.ms;
        }
        *exact.entry(r.command.trim()).or_default() += 1;
    }
    let total: u64 = runs.iter().map(|r| r.ms).sum();
    let failed = runs.iter().filter(|r| r.code != 0).count();
    let mut out = vec![format!("{} commands · {} failed ({}%) · {} running", runs.len(), failed, failed * 100 / runs.len(), span(total))];
    let top = |mut v: Vec<(String, usize, String)>, title: &str, out: &mut Vec<String>| {
        v.truncate(5);
        if !v.is_empty() {
            out.push(String::new());
            out.push(title.to_string());
            out.extend(v.into_iter().map(|(n, c, extra)| format!("  {c:>5}  {n}{extra}")));
        }
    };
    let mut used: Vec<_> = by.iter().map(|(n, v)| (n.clone(), v.0, String::new())).collect();
    used.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    top(used, "most used", &mut out);
    let mut fails: Vec<_> = by.iter().filter(|(_, v)| v.0 >= 3 && v.1 > 0).map(|(n, v)| (n.clone(), v.1, format!("  of {}", v.0))).collect();
    fails.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    top(fails, "fail most", &mut out);
    let mut time: Vec<_> = by.iter().filter(|(_, v)| v.2 >= 1000).map(|(n, v)| (n.clone(), v.2 as usize, String::new())).collect();
    time.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let time: Vec<_> = time.into_iter().map(|(n, ms, _)| (n, 0, span(ms as u64))).collect();
    if !time.is_empty() {
        out.push(String::new());
        out.push("most time".to_string());
        out.extend(time.into_iter().take(5).map(|(n, _, t)| format!("  {t:>7}  {n}")));
    }
    let mut again: Vec<_> = exact.iter().filter(|(c, n)| **n >= 5 && c.len() >= 14 && !c.contains('\n')).map(|(c, n)| (c.to_string(), *n, String::new())).collect();
    again.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    if !again.is_empty() {
        out.push(String::new());
        out.push("typed again and again (a brash-alias or a recipe would save it)".to_string());
        again.truncate(5);
        out.extend(again.into_iter().map(|(c, n, _)| format!("  {n:>5}  {c}")));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(command: &str, code: i32, ms: u64) -> Run {
        Run { at: 0, code, ms, branch: String::new(), cwd: String::new(), command: command.to_string() }
    }

    #[test]
    fn it_tells_how_the_shell_is_used() {
        let mut runs: Vec<Run> = (0..6).map(|_| run("git status --short --branch", 0, 100)).collect();
        runs.extend([run("sudo cargo build", 1, 90_000), run("cargo build", 1, 5000), run("FOO=1 cargo build", 0, 2000), run("ls", 0, 5)]);
        let text = report(&runs).join("\n");
        assert!(text.contains("10 commands · 2 failed (20%)"), "{text}");
        assert!(text.contains("6  git") && text.contains("3  cargo"), "{text}");
        assert!(text.contains("2  cargo  of 3"), "{text}");
        assert!(text.contains("1m37s  cargo") || text.contains("1m36s  cargo"), "{text}");
        assert!(text.contains("6  git status --short --branch"), "{text}");
        assert_eq!(report(&[]).len(), 1);
    }
}

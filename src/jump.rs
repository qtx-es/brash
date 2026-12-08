//! `z words`: go to the directory you use the most among those whose path has the words, in order,
//! with the last one in its name (`z bra` for `~/repos/brash`). It comes from where your commands
//! have run. A `z` of your own (zoxide's, say) wins over this one.

use std::collections::HashMap;
use std::path::Path;

use crate::recall::Run;

fn matches(dir: &str, words: &[&str]) -> bool {
    // lower case matches any case; an upper case letter asks for it
    let exact = words.iter().any(|w| w.chars().any(char::is_uppercase));
    let dir = if exact { dir.to_string() } else { dir.to_lowercase() };
    let Some((last, before)) = words.split_last() else { return false };
    let name = dir.trim_end_matches('/').rfind('/').map_or(0, |i| i + 1);
    // the last word as far to the right as it goes, and in the name
    let Some(at) = dir.rfind(last).filter(|&i| i + last.len() > name) else { return false };
    let mut rest = &dir[..at];
    before.iter().all(|w| match rest.find(w) {
        Some(i) => {
            rest = &rest[i + w.len()..];
            true
        }
        None => false,
    })
}

/// The directory for `words`: the one with the most runs, the newer counting more; never `cwd`.
pub fn best(words: &[&str], runs: &[Run], cwd: &str) -> Option<String> {
    let mut scores: HashMap<&str, f64> = HashMap::new();
    for (age, run) in runs.iter().rev().enumerate() {
        *scores.entry(run.cwd.as_str()).or_insert(0.0) += 1.0 / (1.0 + age as f64 / 50.0);
    }
    let mut found: Vec<(&str, f64)> = scores.into_iter().filter(|(d, _)| *d != cwd && matches(d, words)).collect();
    // (the shorter of two used the same)
    found.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.len().cmp(&b.0.len())).then(a.0.cmp(b.0)));
    found.into_iter().map(|f| f.0).find(|d| Path::new(d).is_dir()).map(String::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_in_order_and_the_last_in_the_name() {
        assert!(matches("/home/me/repos/brash", &["bra"]));
        assert!(matches("/home/me/repos/brash", &["rep", "bra"]));
        assert!(matches("/home/me/Repos/Brash", &["bra"]));
        assert!(!matches("/home/me/repos/brash", &["Bra"]));
        assert!(!matches("/home/me/repos/brash/src", &["bra"]));
        assert!(!matches("/home/me/repos/brash", &["bra", "rep"]));
        assert!(matches("/a/b/c", &["b/c"]));
    }

    #[test]
    fn the_most_used_that_exists() {
        let d = std::env::temp_dir().join(format!("brash-jump-{}", std::process::id()));
        let (one, two) = (d.join("one/proj"), d.join("two/proj"));
        std::fs::create_dir_all(&one).unwrap();
        std::fs::create_dir_all(&two).unwrap();
        let (one, two) = (one.to_string_lossy().to_string(), two.to_string_lossy().to_string());
        let run = |cwd: &str| Run { at: 0, code: 0, ms: 0, branch: String::new(), cwd: cwd.into(), command: "x".into() };
        let runs = [run(&one), run(&one), run("/gone/proj"), run("/gone/proj"), run("/gone/proj"), run(&two)];
        assert_eq!(best(&["proj"], &runs, "/"), Some(one.clone()));
        assert_eq!(best(&["proj"], &runs, &one), Some(two));
        assert_eq!(best(&["nothing"], &runs, "/"), None);
        let _ = std::fs::remove_dir_all(&d);
    }
}

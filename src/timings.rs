//! How long what brash asks others took the last time, for `brash-doctor`: when something is slow, it says what.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

static TOOK: Mutex<BTreeMap<String, Duration>> = Mutex::new(BTreeMap::new());

pub fn note(what: &str, took: Duration) {
    TOOK.lock().unwrap_or_else(|e| e.into_inner()).insert(what.to_string(), took);
}

/// Do `work` and note how long it took.
pub fn of<T>(what: &str, work: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    let done = work();
    note(what, start.elapsed());
    done
}

/// What is noted, by kind (`shell`, `git`, `tab`, `segment NAME`).
fn all() -> BTreeMap<String, Duration> {
    TOOK.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

pub fn known(what: &str) -> bool {
    TOOK.lock().unwrap_or_else(|e| e.into_inner()).contains_key(what)
}

/// What is said of each: its name, from when it is slow, and what to do about it.
fn about(what: &str) -> (String, u64, &'static str) {
    match what {
        "shell" => ("your shell, to start".into(), 500, "a slow startup file: try `time bash -ic exit` (or zsh)"),
        "git" => ("git status of this directory".into(), 300, "a big repository: `git config core.fsmonitor true` helps"),
        "tab" => ("Tab, to ask fish or bash".into(), 200, "it does not stop you; completion_from = none asks nobody"),
        _ => (what.to_string(), 1000, "it runs apart: the bar shows its last result meanwhile"),
    }
}

pub fn report() -> Vec<String> {
    lines(&all())
}

fn lines(took: &BTreeMap<String, Duration>) -> Vec<String> {
    let mut slowest: Vec<_> = took.iter().collect();
    slowest.sort_by_key(|(_, d)| std::cmp::Reverse(**d));
    slowest
        .into_iter()
        .enumerate()
        .map(|(i, (what, d))| {
            let (name, limit, advice) = about(what);
            let advice = if d.as_millis() as u64 >= limit { format!("  ← slow: {advice}") } else { String::new() };
            format!("{} {:>7}  {name}{advice}", if i == 0 { "took:      " } else { "           " }, crate::prompt::format_duration(d.as_millis()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_slowest_first_and_what_to_do_about_it() {
        let took = [("tab", 40), ("shell", 900), ("segment kube", 1200)].map(|(k, ms)| (k.to_string(), Duration::from_millis(ms))).into();
        let said = lines(&took);
        assert!(said[0].starts_with("took:") && said[0].contains("segment kube") && said[0].contains("slow"), "{said:?}");
        assert!(said[1].contains("your shell") && said[1].contains("startup file"), "{said:?}");
        assert!(said[2].contains("40") && !said[2].contains("slow"), "{said:?}");
        assert!(lines(&BTreeMap::new()).is_empty());
    }
}

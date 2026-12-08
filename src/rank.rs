//! The order of the completions: first what you have used in this directory, then what you have used
//! anywhere (the more often and the more lately, the higher), then the rest as they were.

use std::collections::HashMap;

use crate::recall::Run;

/// How far back it looks.
const REACH: usize = 5000;

/// How much each word has been used in `commands` (the newest first): as the name of a command if
/// `command`, else as an argument. A directory counts what was used inside it.
fn scores<'a>(command: bool, commands: impl Iterator<Item = &'a str>) -> HashMap<&'a str, f64> {
    let mut out = HashMap::new();
    for (age, line) in commands.take(REACH).enumerate() {
        let weight = 1.0 / (1.0 + age as f64 / 10.0);
        let mut name_next = true;
        for token in line.split_whitespace() {
            if matches!(token, "|" | "&&" | "||" | ";" | "&") {
                name_next = true;
                continue;
            }
            let word = token.trim_end_matches(';');
            let is_name = name_next;
            // after `sudo` or `VAR=1` comes the command; after `a;` another one does
            name_next = word.len() < token.len() || (is_name && (matches!(word, "sudo" | "doas") || word.contains('=')));
            if is_name != command {
                continue;
            }
            *out.entry(word.trim_end_matches('/')).or_insert(0.0) += weight;
            for (i, _) in word.trim_end_matches('/').match_indices('/') {
                *out.entry(&word[..i]).or_insert(0.0) += weight;
            }
        }
    }
    out
}

/// Sort `found` by use. `command`: they stand where the name of a command goes.
pub fn order(found: &mut Vec<String>, command: bool, history: &[String], runs: &[Run], cwd: &str) {
    let here = scores(command, runs.iter().rev().filter(|r| r.cwd == cwd).map(|r| r.command.as_str()));
    let anywhere = scores(command, history.iter().rev().map(String::as_str));
    let mut scored: Vec<(f64, f64, String)> = std::mem::take(found)
        .into_iter()
        .map(|c| {
            let key = c.trim_end_matches('/');
            (here.get(key).copied().unwrap_or(0.0), anywhere.get(key).copied().unwrap_or(0.0), c)
        })
        .collect();
    // (a stable sort: what was never used keeps its order)
    scored.sort_by(|a, b| b.0.total_cmp(&a.0).then(b.1.total_cmp(&a.1)));
    found.extend(scored.into_iter().map(|s| s.2));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(cwd: &str, command: &str) -> Run {
        Run { at: 0, code: 0, ms: 0, branch: String::new(), cwd: cwd.into(), command: command.into() }
    }

    fn ordered(found: &[&str], command: bool, history: &[&str], runs: &[Run]) -> Vec<String> {
        let mut found: Vec<String> = found.iter().map(|s| s.to_string()).collect();
        let history: Vec<String> = history.iter().map(|s| s.to_string()).collect();
        order(&mut found, command, &history, runs, "/here");
        found
    }

    #[test]
    fn what_is_used_comes_first_and_what_was_used_here_before_that() {
        let found = ["cal", "caramba", "cargo", "cat"];
        assert_eq!(ordered(&found, true, &[], &[]), found);
        assert_eq!(ordered(&found, true, &["cat x", "cargo build"], &[]), ["cargo", "cat", "cal", "caramba"]);
        // often beats once, even if the once is a little newer
        assert_eq!(ordered(&found, true, &["cat a", "cat b", "cargo build"], &[]), ["cat", "cargo", "cal", "caramba"]);
        assert_eq!(ordered(&found, true, &["cargo build"], &[run("/here", "cal"), run("/there", "cat x")]), ["cal", "cargo", "caramba", "cat"]);
    }

    #[test]
    fn names_of_commands_and_arguments_are_apart() {
        let history = ["sudo cat zeta | cargo run", "A=1 caramba x; cal"];
        assert_eq!(ordered(&["cat", "zeta"], true, &history, &[]), ["cat", "zeta"]);
        assert_eq!(ordered(&["cat", "zeta"], false, &history, &[]), ["zeta", "cat"]);
        assert_eq!(ordered(&["aaa", "cargo", "caramba", "cal"], true, &history, &[]), ["caramba", "cal", "cargo", "aaa"]);
    }

    #[test]
    fn a_directory_counts_what_was_used_inside_it() {
        assert_eq!(ordered(&["docs/", "src/"], false, &["vim src/main.rs"], &[]), ["src/", "docs/"]);
        assert_eq!(ordered(&["src/a.rs", "src/b.rs"], false, &["vim src/b.rs"], &[]), ["src/b.rs", "src/a.rs"]);
    }
}

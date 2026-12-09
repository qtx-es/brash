//! A long command run again and again with one word changed: it is offered as a recipe, with a
//! hole where the word was.

/// How many different words have been in that place for it to be offered.
const TIMES: usize = 3;
/// How far back in the history it looks.
const BACK: usize = 400;

/// `command`, with a hole where it changes, and a name for it: if `history` (which has it at its
/// end) has it with different words in one place.
pub fn proposal(history: &[String], command: &str) -> Option<(String, String)> {
    let words: Vec<&str> = command.split(' ').filter(|w| !w.is_empty()).collect();
    if words.len() < 3 || command.len() < 18 || command.contains('\n') || command.contains("{{") || command.starts_with("recipe ") {
        return None;
    }
    let others: Vec<Vec<&str>> = history
        .iter()
        .rev()
        .take(BACK)
        .map(|c| c.split(' ').filter(|w| !w.is_empty()).collect::<Vec<_>>())
        .filter(|w| w.len() == words.len())
        .collect();
    // (not the program, nor anything quoted: half a quoted text is not a hole)
    let at = (1..words.len()).filter(|&i| !words[i].contains(['"', '\''])).find(|&i| {
        let mut seen: Vec<&str> = others.iter().filter(|o| (0..words.len()).all(|k| k == i || o[k] == words[k])).map(|o| o[i]).collect();
        seen.sort_unstable();
        seen.dedup();
        seen.len() >= TIMES
    })?;
    let hole = if words[at].starts_with('-') { return None } else { "{{value}}" };
    let template = words.iter().enumerate().map(|(i, w)| if i == at { hole } else { w }).collect::<Vec<_>>().join(" ");
    let plain = |w: &&str| !w.is_empty() && w.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') && !w.starts_with('-');
    let name = words.iter().enumerate().filter(|(i, w)| *i != at && plain(w)).take(2).map(|(_, w)| *w).collect::<Vec<_>>().join("-");
    Some((if name.is_empty() { "mine".to_string() } else { name }, template))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn history(of: &[&str]) -> Vec<String> {
        of.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn one_word_that_changes() {
        let h = history(&["docker exec -it web bash", "ls", "docker exec -it db bash", "docker exec -it api bash"]);
        assert_eq!(proposal(&h, "docker exec -it api bash"), Some(("docker-exec".into(), "docker exec -it {{value}} bash".into())));
        // twice is not enough, nor a short one
        assert_eq!(proposal(&h[..3], "docker exec -it db bash"), None);
        assert_eq!(proposal(&history(&["cat a b", "cat a c", "cat a d"]), "cat a d"), None);
        // the options of a program are not holes
        let h = history(&["cargo build --release --locked", "cargo build --verbose --locked", "cargo build --quiet --locked"]);
        assert_eq!(proposal(&h, "cargo build --quiet --locked"), None);
    }
}

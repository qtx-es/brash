//! `Alt+E`: the places a command speaks of (`src/ui.rs:42:7`), to go through them in the editor.

use std::path::PathBuf;
use std::sync::OnceLock;

use regex::Regex;

use crate::links::Link;

#[derive(Debug, PartialEq)]
pub struct Place {
    pub path: PathBuf,
    pub line: u32,
    pub column: Option<u32>,
    /// as it was written
    pub said: String,
}

/// The places of `output` that are lines of files that exist, seen from `cwd`, each once.
pub fn places(output: &str, cwd: &str) -> Vec<Place> {
    static OTHERS: OnceLock<Option<[Regex; 2]>> = OnceLock::new();
    let others = OTHERS.get_or_init(|| {
        // Python's traceback, and `file.ts(3,4)` of tsc and the like
        Some([Regex::new(r#"File "([^"]+)", line (\d+)"#).ok()?, Regex::new(r"([^\s()]+)\((\d+),(\d+)\)").ok()?])
    });
    let mut out: Vec<Place> = Vec::new();
    let mut add = |link: Option<Link>, said: &str| {
        let Some(Link::File { path, line: Some(line), column }) = link else { return };
        if !out.iter().any(|p| p.path == path && p.line == line) {
            out.push(Place { path, line, column, said: said.to_string() });
        }
    };
    for text in output.lines() {
        let other = others.iter().flatten().find_map(|r| r.captures(text));
        match other {
            Some(c) => {
                let column = c.get(3).map(|m| format!(":{}", m.as_str())).unwrap_or_default();
                let word = format!("{}:{}{column}", &c[1], &c[2]);
                add(crate::links::read(&word, cwd), &word);
            }
            None => {
                for word in text.split_whitespace().filter(|w| w.contains(':')) {
                    add(crate::links::read(word, cwd), word.trim_end_matches([':', ',', ')']));
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_places_of_compilers_and_tracebacks() {
        let d = std::env::temp_dir().join(format!("brash-errors-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        for f in ["a.rs", "b.py", "c.ts"] {
            std::fs::write(d.join(f), "").unwrap();
        }
        let output = "error\n  --> a.rs:3:5\n  File \"b.py\", line 7, in <module>\nc.ts(2,9): error\na.rs:3: again\nno.rs:1 a.rs at 10:30";
        let found: Vec<(String, u32, Option<u32>)> = places(output, &d.to_string_lossy())
            .into_iter()
            .map(|p| (p.path.file_name().unwrap().to_string_lossy().into_owned(), p.line, p.column))
            .collect();
        assert_eq!(found, [("a.rs".to_string(), 3, Some(5)), ("b.py".into(), 7, None), ("c.ts".into(), 2, Some(9))]);
        let _ = std::fs::remove_dir_all(&d);
    }
}

//! Recipes: commands you keep with holes to fill (`docker exec -it {{container}} bash`). On the
//! line a hole is `‹container›`: what you type takes its place and `Tab` goes to the next.
//!
//! They are in the file `recipes` next to `brash.conf`, one `name = command` per line.

use std::path::{Path, PathBuf};

pub const OPEN: char = '‹';
pub const CLOSE: char = '›';

#[derive(Debug, PartialEq)]
pub struct Recipe {
    pub name: String,
    pub command: String,
}

pub fn path() -> Option<PathBuf> {
    Some(crate::config::config_dir()?.join("recipes"))
}

pub fn parse(text: &str) -> Vec<Recipe> {
    text.lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .filter_map(|l| {
            let (name, command) = l.split_once('=')?;
            let (name, command) = (name.trim(), command.trim());
            (!name.is_empty() && !command.is_empty()).then(|| Recipe { name: name.into(), command: command.into() })
        })
        .collect()
}

pub fn load(path: &Path) -> Vec<Recipe> {
    std::fs::read_to_string(path).map(|t| parse(&t)).unwrap_or_default()
}

/// Keep `command` as `name`, or forget `name` (`None`). The other lines of the file stay.
/// False if there was nothing to forget.
pub fn save(path: &Path, name: &str, command: Option<&str>) -> std::io::Result<bool> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    let is_it = |l: &str| !l.trim_start().starts_with('#') && l.split_once('=').is_some_and(|(n, _)| n.trim() == name);
    let was = text.lines().any(is_it);
    let mut lines: Vec<String> = text.lines().filter(|l| !is_it(l)).map(String::from).collect();
    if let Some(command) = command {
        lines.push(format!("{name} = {command}"));
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, lines.iter().map(|l| format!("{l}\n")).collect::<String>())?;
    Ok(was)
}

/// `command` as it goes on the line: `{{name}}` as `‹name›`. (Only a plain name makes a hole, so
/// that the `{{.Name}}` of docker and the like stay.)
pub fn with_holes(command: &str) -> String {
    let mut out = String::new();
    let mut rest = command;
    while let Some(i) = rest.find("{{") {
        let after = &rest[i + 2..];
        let name = after.find("}}").map(|j| &after[..j]).filter(|n| !n.is_empty() && n.chars().all(|c| c.is_alphanumeric() || "_- ".contains(c)));
        match name {
            Some(name) => {
                out.push_str(&rest[..i]);
                out.push(OPEN);
                out.push_str(name);
                out.push(CLOSE);
                rest = &after[name.len() + 2..];
            }
            None => {
                out.push_str(&rest[..i + 1]);
                rest = &rest[i + 1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// The holes of `line`: from where to where (the end not included).
pub fn holes(line: &[char]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut open = None;
    for (i, &c) in line.iter().enumerate() {
        match c {
            OPEN => open = Some(i),
            CLOSE => out.extend(open.take().map(|from| (from, i + 1))),
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn holes_are_made_and_found() {
        assert_eq!(with_holes("a {{x}} b {{my y}}"), "a ‹x› b ‹my y›");
        assert_eq!(with_holes("docker inspect -f '{{.Name}}' {{id}}"), "docker inspect -f '{{.Name}}' ‹id›");
        assert_eq!(with_holes("{{{x}}}"), "{‹x›}");
        assert_eq!(with_holes("a {{ b"), "a {{ b");
        let line: Vec<char> = "a ‹x› b ‹y›".chars().collect();
        assert_eq!(holes(&line), [(2, 5), (8, 11)]);
    }

    #[test]
    fn they_are_kept_in_a_file() {
        let d = std::env::temp_dir().join(format!("brash-recipes-{}", std::process::id()));
        let file = d.join("recipes");
        assert!(!save(&file, "a", Some("one {{x}}")).unwrap());
        std::fs::write(&file, format!("# mine\n{}", std::fs::read_to_string(&file).unwrap())).unwrap();
        save(&file, "b", Some("x = y")).unwrap();
        assert!(save(&file, "a", Some("two")).unwrap());
        assert_eq!(load(&file), [Recipe { name: "b".into(), command: "x = y".into() }, Recipe { name: "a".into(), command: "two".into() }]);
        assert!(save(&file, "b", None).unwrap());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "# mine\na = two\n");
        let _ = std::fs::remove_dir_all(&d);
    }
}

//! `Ctrl`+click on the output: what is under the pointer, a web address or a file (`src/ui.rs:42`),
//! and how to open it.

use std::path::{Path, PathBuf};

#[derive(Debug, PartialEq)]
pub enum Link {
    Url(String),
    File { path: PathBuf, line: Option<u32>, column: Option<u32> },
}

/// Where the word at column `col` of a row (the text of its cells) begins and ends: at the spaces.
fn span(cells: &[String], col: usize) -> Option<(usize, usize)> {
    // (the second cell of a wide character is empty: part of the word)
    let apart = |c: &String| !c.is_empty() && c.chars().all(|c| c.is_whitespace() || c == '│' || c == '▎');
    if cells.get(col).is_none_or(apart) {
        return None;
    }
    let start = cells[..col].iter().rposition(apart).map_or(0, |i| i + 1);
    let end = cells[col..].iter().position(apart).map_or(cells.len(), |i| col + i);
    Some((start, end))
}

/// The word at `col` of row `row`, going on to the rows around if it reaches the edge of the screen
/// (a long address takes several).
pub fn word_at(rows: &[Vec<String>], row: usize, col: usize) -> Option<String> {
    let (start, end) = span(rows.get(row)?, col)?;
    let mut word = rows[row][start..end].concat();
    let (mut at, mut from) = (row, start);
    while from == 0 && at > 0 {
        let above = &rows[at - 1];
        let Some((a, b)) = above.len().checked_sub(1).and_then(|last| span(above, last)) else { break };
        word.insert_str(0, &above[a..b].concat());
        (at, from) = (at - 1, a);
    }
    let (mut at, mut to) = (row, end);
    while to == rows[at].len() && at + 1 < rows.len() {
        let Some((a, b)) = span(&rows[at + 1], 0) else { break };
        word.push_str(&rows[at + 1][a..b].concat());
        (at, to) = (at + 1, b);
    }
    Some(word)
}

/// `src/ui.rs:42:7` as the file, the line and the column.
fn split_position(s: &str) -> (&str, Option<u32>, Option<u32>) {
    let number = |s: &str| s.parse::<u32>().ok();
    let mut parts = s.splitn(2, ':');
    let name = parts.next().unwrap_or(s);
    let mut rest = parts.next().unwrap_or("").split(':');
    let line = rest.next().and_then(number);
    let column = line.and(rest.next().and_then(number));
    (name, line, column)
}

/// What `word` points to, seen from the directory `cwd`. Only files that exist count.
pub fn read(word: &str, cwd: &str) -> Option<Link> {
    // the punctuation around it is of the sentence
    let around = |c: char| "\"'`()[]{}<>,;".contains(c);
    let word = word.trim_start_matches(around).trim_end_matches(|c| around(c) || c == '.' || c == ':');
    if let Some(i) = word.find("://") {
        // back to the start of the scheme (`see=https://...`)
        let start = word[..i].rfind(|c: char| !c.is_ascii_alphanumeric() && !"+-.".contains(c)).map_or(0, |k| k + 1);
        return (start < i && word.len() > i + 3).then(|| Link::Url(word[start..].to_string()));
    }
    let (name, line, column) = split_position(word);
    let find = |name: &str| {
        let path = match (name.strip_prefix("~/"), dirs::home_dir()) {
            (Some(rest), Some(home)) => home.join(rest),
            _ => Path::new(cwd).join(name),
        };
        (!name.is_empty() && path.is_file()).then_some(path)
    };
    // (`a/` and `b/` are what git puts before the names in a diff)
    let path = find(name).or_else(|| find(name.strip_prefix("a/").or_else(|| name.strip_prefix("b/"))?))?;
    Some(Link::File { path, line, column })
}

/// The command that opens `path` in `editor` (as `$VISUAL` or `$EDITOR` have it) at the line.
pub fn editor_command(editor: &str, path: &Path, line: Option<u32>, column: Option<u32>) -> String {
    let file = crate::executor::shell_quote(&path.to_string_lossy());
    let name = editor.split_whitespace().next().map_or("", |p| p.rsplit('/').next().unwrap_or(p));
    let Some(line) = line else { return format!("{editor} {file}") };
    let column = column.map(|c| format!(":{c}")).unwrap_or_default();
    match name {
        "code" | "codium" | "code-insiders" | "cursor" => format!("{editor} -g {file}:{line}{column}"),
        "hx" | "helix" | "subl" | "zed" => format!("{editor} {file}:{line}{column}"),
        // vi, vim, nvim, nano, emacs, micro, kak, joe...
        _ => format!("{editor} +{line} {file}"),
    }
}

/// Is there a desktop here that a program can open a browser on? Not over `ssh`.
pub fn can_open() -> bool {
    let set = |k: &str| std::env::var_os(k).is_some_and(|v| !v.is_empty());
    !set("SSH_CONNECTION") && (cfg!(target_os = "macos") || set("DISPLAY") || set("WAYLAND_DISPLAY"))
}

/// Open `url` with the program of the system, on its own. False if it could not be started.
pub fn open(url: &str) -> bool {
    use std::process::{Command, Stdio};
    let mut c = Command::new(if cfg!(target_os = "macos") { "open" } else { "xdg-open" });
    c.arg(url).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    match crate::executor::detach_from_tty(&mut c).spawn() {
        Ok(mut child) => {
            std::thread::spawn(move || child.wait());
            true
        }
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cells(s: &str) -> Vec<String> {
        s.chars().map(String::from).collect()
    }

    #[test]
    fn the_word_under_the_pointer() {
        let rows = [cells("  --> src/ui.rs:4:2 here")];
        assert_eq!(word_at(&rows, 0, 8).as_deref(), Some("src/ui.rs:4:2"));
        assert_eq!(word_at(&rows, 0, 6).as_deref(), Some("src/ui.rs:4:2"));
        assert_eq!(word_at(&rows, 0, 1), None);
        assert_eq!(word_at(&rows, 0, 99), None);
        assert_eq!(word_at(&rows, 3, 0), None);
    }

    #[test]
    fn a_long_address_is_whole_from_any_of_its_rows() {
        let rows = [cells("see http"), cells("://x.org"), cells("/a ok   ")];
        for (row, col) in [(0, 5), (1, 3), (2, 0)] {
            assert_eq!(word_at(&rows, row, col).as_deref(), Some("http://x.org/a"));
        }
        assert_eq!(word_at(&rows, 2, 3).as_deref(), Some("ok"));
    }

    #[test]
    fn addresses_and_files_that_exist() {
        let d = std::env::temp_dir().join(format!("brash-links-{}", std::process::id()));
        std::fs::create_dir_all(d.join("src")).unwrap();
        std::fs::write(d.join("src/x.rs"), "").unwrap();
        let cwd = d.to_string_lossy().to_string();
        let file = |line, column| Some(Link::File { path: d.join("src/x.rs"), line, column });
        assert_eq!(read("src/x.rs", &cwd), file(None, None));
        assert_eq!(read("src/x.rs:42:7:", &cwd), file(Some(42), Some(7)));
        assert_eq!(read("(src/x.rs:3),", &cwd), file(Some(3), None));
        assert_eq!(read("b/src/x.rs", &cwd), file(None, None));
        assert_eq!(read("src/no.rs:1", &cwd), None);
        assert_eq!(read("src", &cwd), None); // a directory
        assert_eq!(read("<https://x.org/a?b=1>.", &cwd), Some(Link::Url("https://x.org/a?b=1".into())));
        assert_eq!(read("see=http://x.org", &cwd), Some(Link::Url("http://x.org".into())));
        assert_eq!(read("://", &cwd), None);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn each_editor_is_told_the_line_its_way() {
        let p = Path::new("/a b/x");
        assert_eq!(editor_command("vim", p, Some(3), Some(2)), "vim +3 '/a b/x'");
        assert_eq!(editor_command("/usr/bin/code --wait", p, Some(3), Some(2)), "/usr/bin/code --wait -g '/a b/x':3:2");
        assert_eq!(editor_command("hx", p, Some(3), None), "hx '/a b/x':3");
        assert_eq!(editor_command("emacs -nw", p, None, None), "emacs -nw '/a b/x'");
    }
}

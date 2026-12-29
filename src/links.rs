//! `Ctrl`+click on the output: what is under the pointer, a web address or a file (`src/ui.rs:42`),
//! and how to open it.

use std::path::{Path, PathBuf};

use crate::there::What;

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
    read_with(word, cwd, &look)
}

/// What there is at a path, looked at now.
fn look(path: &Path) -> What {
    match std::fs::metadata(path) {
        Err(_) => What::Nothing,
        Ok(m) if m.is_dir() => What::Dir,
        Ok(m) if m.is_file() => What::File,
        Ok(_) => What::Other,
    }
}

/// `read`, with who says what there is at a path.
fn read_with(word: &str, cwd: &str, at: &dyn Fn(&Path) -> What) -> Option<Link> {
    // the punctuation around it is of the sentence
    let around = |c: char| "\"'`()[]{}<>,;".contains(c);
    let word = word.trim_start_matches(around).trim_end_matches(|c| around(c) || c == '.' || c == ':');
    if let Some(i) = word.find("://") {
        // back to the start of the scheme (`see=https://...`)
        // (after the character before it, whatever its size in bytes)
        let start = word[..i].char_indices().rev().find(|(_, c)| !c.is_ascii_alphanumeric() && !"+-.".contains(*c)).map_or(0, |(k, c)| k + c.len_utf8());
        // a real address: a scheme of letters, then a host of letters, digits, dots and dashes
        let scheme = &word[start..i];
        let url: String = word[start..].chars().take_while(|c| c.is_ascii_graphic()).collect();
        let rest = url.get(i - start + 3..).unwrap_or("");
        let host = rest.split(['/', '?', '#']).next().unwrap_or("");
        let host = host.rsplit('@').next().unwrap_or(host);
        let host = host.split(':').next().unwrap_or(host);
        let ok = scheme.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
            && scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
            && host.chars().next().is_some_and(|c| c.is_ascii_alphanumeric() || c == '[')
            && host.chars().all(|c| c.is_ascii_alphanumeric() || "-._[]:".contains(c));
        return (ok && url.len() == word.len() - start).then_some(Link::Url(url));
    }
    let (name, line, column) = split_position(word);
    let find = |name: &str| {
        let path = match (name.strip_prefix("~/"), dirs::home_dir()) {
            (Some(rest), Some(home)) => home.join(rest),
            _ => Path::new(cwd).join(name),
        };
        (!name.is_empty() && at(&path).is_file()).then_some(path)
    };
    // (`a/` and `b/` are what git puts before the names in a diff)
    let path = find(name).or_else(|| find(name.strip_prefix("a/").or_else(|| name.strip_prefix("b/"))?))?;
    Some(Link::File { path, line, column })
}

/// What a click on `word` copies, if it is something that is copied (a web address, a path that
/// exists, an e-mail, an IP address, a UUID or a commit hash), as it is written.
pub fn copyable(word: &str, cwd: &str) -> Option<String> {
    copyable_with(word, cwd, &look)
}

fn copyable_with(word: &str, cwd: &str, at: &dyn Fn(&Path) -> What) -> Option<String> {
    let around = |c: char| "\"'`()[]{}<>,;".contains(c);
    let word = word.trim_start_matches(around).trim_end_matches(|c| around(c) || c == '.' || c == ':');
    if word.is_empty() {
        return None;
    }
    if let Some(Link::Url(url)) = word.contains("://").then(|| read_with(word, cwd, at)).flatten() {
        return Some(url);
    }
    // a path, with or without the `:line:column` that follows it
    let (name, ..) = split_position(word);
    let path = match (name.strip_prefix("~/"), dirs::home_dir()) {
        (Some(rest), Some(home)) => home.join(rest),
        _ => Path::new(cwd).join(name),
    };
    let there = if name.is_empty() { What::Nothing } else { at(&path) };
    if there == What::Dir || there.exists() && name.contains(['/', '.']) {
        return Some(word.to_string());
    }
    let hex = |s: &str| s.chars().all(|c| c.is_ascii_hexdigit());
    let is_uuid = word.len() == 36 && word.split('-').map(str::len).eq([8, 4, 4, 4, 12]) && word.split('-').all(hex);
    let is_hash = (7..=64).contains(&word.len()) && hex(word) && word.chars().any(|c| c.is_ascii_digit()) && word.chars().any(|c| c.is_ascii_alphabetic());
    let is_ip = {
        let host = word.split_once(':').map_or(word, |(h, _)| h);
        host.split('.').count() == 4 && host.split('.').all(|p| p.parse::<u8>().is_ok())
    };
    let is_mail = word.split_once('@').is_some_and(|(user, host)| {
        let tld = host.rsplit('.').next().unwrap_or("");
        !user.is_empty()
            && user.chars().all(|c| c.is_ascii_alphanumeric() || "._%+-".contains(c))
            && host.split('.').count() >= 2
            && host.split('.').all(|l| !l.is_empty() && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
            && tld.len() >= 2
            && tld.chars().all(|c| c.is_ascii_alphabetic())
    });
    (is_uuid || is_hash || is_ip || is_mail).then(|| word.to_string())
}

thread_local! {
    /// What `copyable` said of each word, for a few seconds (a path is looked for on disk).
    static SEEN: std::cell::RefCell<std::collections::HashMap<(String, String), (std::time::Instant, bool)>> = std::cell::RefCell::new(std::collections::HashMap::new());
}

/// `copyable`, remembered for 3 seconds: it is asked of every word on the screen, again and again.
fn is_copyable(word: &str, cwd: &str) -> bool {
    const KEPT: std::time::Duration = std::time::Duration::from_secs(3);
    SEEN.with(|seen| {
        let mut seen = seen.borrow_mut();
        let key = (word.to_string(), cwd.to_string());
        if let Some((at, yes)) = seen.get(&key) {
            if at.elapsed() < KEPT {
                return *yes;
            }
        }
        if seen.len() > 4000 {
            seen.clear();
        }
        // (what is not known yet is no file for now, and is asked again when the output is painted again)
        let unknown = std::cell::Cell::new(false);
        let at = |path: &Path| {
            crate::there::what(path).unwrap_or_else(|| {
                unknown.set(true);
                What::Nothing
            })
        };
        let yes = copyable_with(word, cwd, &at).is_some();
        if !unknown.get() {
            seen.insert(key, (std::time::Instant::now(), yes));
        }
        yes
    })
}

/// Give `color` to what a click on row `y` of `buf` would copy, where the text has no color of its
/// own (what a program colored stays as it is).
pub fn mark(buf: &mut ratatui::buffer::Buffer, y: u16, cwd: &str, color: ratatui::style::Color) {
    let apart = |s: &str| s.chars().all(|c| c.is_whitespace() || c == '│' || c == '▎');
    let mut cells: Vec<(u16, String)> = Vec::new();
    let mut skip = 0;
    for x in 0..buf.area.width {
        if skip > 0 {
            skip -= 1;
            continue;
        }
        let symbol = buf[(x, y)].symbol().to_string();
        skip = ratatui::text::Span::raw(symbol.as_str()).width().saturating_sub(1);
        cells.push((x, symbol));
    }
    let around = |c: char| "\"'`()[]{}<>,;".contains(c);
    let mut i = 0;
    while i < cells.len() {
        if apart(&cells[i].1) {
            i += 1;
            continue;
        }
        let start = i;
        while i < cells.len() && !apart(&cells[i].1) {
            i += 1;
        }
        let chars: Vec<char> = cells[start..i].iter().filter_map(|c| c.1.chars().next()).collect();
        // (without the punctuation of the sentence around it)
        let a = chars.iter().position(|&c| !around(c)).unwrap_or(chars.len());
        let b = chars.iter().rposition(|&c| !(around(c) || c == '.' || c == ':')).map_or(a, |p| p + 1);
        if b <= a + 2 {
            continue;
        }
        let word: String = chars[a..b].iter().collect();
        if is_copyable(&word, cwd) {
            for (x, _) in &cells[start + a..start + b] {
                let cell = &mut buf[(*x, y)];
                if cell.fg == ratatui::style::Color::Reset {
                    cell.set_fg(color);
                }
            }
        }
    }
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

    #[test]
    fn what_a_click_copies() {
        let cwd = std::env::temp_dir().to_string_lossy().into_owned();
        let c = |w: &str| copyable(w, &cwd);
        assert_eq!(c("(https://example.com/a?b=1)."), Some("https://example.com/a?b=1".to_string()));
        assert_eq!(c("/usr"), Some("/usr".to_string()));
        assert_eq!(c("/usr/bin,"), Some("/usr/bin".to_string()));
        assert_eq!(c("/no/such/path"), None);
        assert_eq!(c("me@example.com"), Some("me@example.com".to_string()));
        assert_eq!(c("10.0.0.1:8080"), Some("10.0.0.1:8080".to_string()));
        assert_eq!(c("999.0.0.1"), None);
        assert_eq!(c("550e8400-e29b-41d4-a716-446655440000"), Some("550e8400-e29b-41d4-a716-446655440000".to_string()));
        assert_eq!(c("3f2a9c1"), Some("3f2a9c1".to_string()));
        // plain words and numbers are not
        assert_eq!(c("hello"), None);
        assert_eq!(c("1234567"), None);
        assert_eq!(c("deadbeef"), None);
        assert_eq!(c("a@b"), None);
        assert_eq!(c(""), None);
    }

    #[test]
    fn what_a_click_copies_is_colored() {
        use ratatui::{buffer::Buffer, layout::Rect, style::Color};
        let mut buf = Buffer::empty(Rect::new(0, 0, 40, 1));
        buf.set_string(0, 0, "see https://x.com/a, me@x.org ok", ratatui::style::Style::default());
        // (a word of its own color is left as it is)
        buf.set_string(21, 0, "me@x.org", ratatui::style::Style::default().fg(Color::Green));
        buf.set_string(30, 0, "ok", ratatui::style::Style::default().fg(Color::Red));
        mark(&mut buf, 0, "/", Color::Cyan);
        let fg = |x: u16| buf[(x, 0)].fg;
        assert_eq!((fg(0), fg(2)), (Color::Reset, Color::Reset));
        assert_eq!((fg(4), fg(18)), (Color::Cyan, Color::Cyan));
        // not the comma that follows it
        assert_eq!(fg(19), Color::Reset);
        assert_eq!(fg(23), Color::Green);
        assert_eq!(fg(30), Color::Red);
    }

    #[test]
    fn random_bytes_are_not_copyable() {
        let mut x: u64 = 0x2545F4914F6CDD1D;
        let mut next = || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x
        };
        let mut found = Vec::new();
        for _ in 0..20000 {
            let bytes: Vec<u8> = (0..(next() % 40 + 1)).map(|_| next() as u8).collect();
            let text = String::from_utf8_lossy(&bytes).replace(char::is_whitespace, "_");
            if let Some(c) = copyable(&text, "/tmp") {
                found.push(c);
            }
        }
        assert!(found.len() <= 2, "{} words of noise look copyable: {:?}", found.len(), &found[..found.len().min(5)]);
    }

    #[test]
    fn strange_text_does_not_break_it() {
        use ratatui::{buffer::Buffer, layout::Rect, style::Color};
        // a character of several bytes right before the `://`
        assert_eq!(read("é://abc", "/"), None);
        assert_eq!(copyable("\u{fffd}\u{fffd}://x.y", "/"), None);
        assert_eq!(read("日本https://x.y/z", "/"), Some(Link::Url("https://x.y/z".to_string())));
        // whatever the output has, coloring it does not panic
        let mut seed = 0x2545_f491_4f6c_dd1du64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let alphabet: Vec<char> = "ab1:/.@-_ é\u{fffd}日://%~[(,xyzABC09".chars().collect();
        for _ in 0..300 {
            let mut buf = Buffer::empty(Rect::new(0, 0, 60, 1));
            let text: String = (0..80).map(|_| alphabet[(next() % alphabet.len() as u64) as usize]).collect();
            buf.set_string(0, 0, &text, ratatui::style::Style::default());
            mark(&mut buf, 0, "/", Color::Cyan);
            let _ = copyable(&text, "/");
            for word in text.split(' ') {
                let _ = read(word, "/");
            }
        }
    }
}

/// Is `hash` a commit of the repository of `cwd`? (A word that only looks like one is not offered `git show`.)
pub fn git_hash_exists(hash: &str, cwd: &str) -> bool {
    std::process::Command::new("git").args(["cat-file", "-e", &format!("{hash}^{{commit}}")]).current_dir(cwd).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().is_ok_and(|s| s.success())
}

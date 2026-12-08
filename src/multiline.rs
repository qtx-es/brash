//! A command of several lines: when `Enter` goes to the next line instead of running it, moving
//! up and down in it, and how it is written where only one line fits.

use std::process::{Command, Stdio};

/// How a line break is written in the history file, which has a command on each line.
const KEPT: char = '\u{2028}';

pub fn kept(command: &str) -> String {
    command.replace('\n', &KEPT.to_string())
}

pub fn restored(line: &str) -> String {
    line.replace(KEPT, "\n")
}

/// Where only one line fits (as long as it was, so that positions in it still hold).
pub fn one_line(command: &str) -> String {
    command.replace('\n', "↵")
}

/// Is `command` unfinished: an open quote or block, a `|` or `&&` at the end, a `\` at the end, a
/// here document without its end? bash is asked to read it, without running anything; and zsh,
/// if it is your shell, which takes things bash does not (`{ ls }`).
pub fn unfinished(command: &str) -> bool {
    let slashes = command.chars().rev().take_while(|&c| c == '\\').count();
    if slashes % 2 == 1 {
        return true;
    }
    // (looked for here: the bash of macOS says nothing of it)
    if open_here_document(command) {
        return true;
    }
    let mut bash = Command::new("bash");
    bash.args(["--norc", "--noprofile", "-n", "-c", command]).env_remove("BASH_ENV").env("LC_ALL", "C").stdin(Stdio::null()).stdout(Stdio::null());
    let Ok(out) = bash.output() else { return false };
    let said = String::from_utf8_lossy(&out.stderr);
    let open = ["unexpected end of file", "unexpected EOF"].iter().any(|s| said.contains(s));
    open && !(crate::executor::shell().ends_with("zsh") && zsh_takes(command))
}

/// Is there a `<<WORD` without the line with `WORD` that ends it?
fn open_here_document(command: &str) -> bool {
    // those still waiting for their end, and whether tabs before it are allowed (`<<-`)
    let mut waiting: std::collections::VecDeque<(String, bool)> = Default::default();
    let mut quote: Option<char> = None;
    for line in command.split('\n') {
        if let Some((word, tabs)) = waiting.front() {
            if word == if *tabs { line.trim_start_matches('\t') } else { line } {
                waiting.pop_front();
            }
            continue;
        }
        let c: Vec<char> = line.chars().collect();
        let mut i = 0;
        while i < c.len() {
            match (quote, c[i]) {
                (None | Some('"'), '\\') => i += 1,
                (Some(q), x) if x == q => quote = None,
                (None, '"' | '\'') => quote = Some(c[i]),
                (None, '#') if i == 0 || c[i - 1].is_whitespace() => break,
                // (`<<<` is something else, and inside `((` it shifts bits)
                (None, '<') if c.get(i + 1) == Some(&'<') => {
                    let mut at = i + 2;
                    if c.get(at) == Some(&'<') || c[..i].windows(2).any(|w| w == ['(', '(']) {
                        i = at;
                    } else {
                        let tabs = c.get(at) == Some(&'-');
                        at += tabs as usize;
                        while c.get(at) == Some(&' ') {
                            at += 1;
                        }
                        let word: String = c[at..].iter().take_while(|&&x| !x.is_whitespace() && !";|&<>()".contains(x)).collect();
                        let plain = word.trim_matches(['"', '\'']).trim_start_matches('\\').to_string();
                        if plain.starts_with(|x: char| x.is_alphabetic() || x == '_') {
                            waiting.push_back((plain, tabs));
                        }
                        i = at + word.chars().count();
                        continue;
                    }
                }
                _ => {}
            }
            i += 1;
        }
    }
    !waiting.is_empty()
}

fn zsh_takes(command: &str) -> bool {
    let mut zsh = Command::new(crate::executor::shell());
    zsh.args(["-f", "-n", "-c", command]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    zsh.status().is_ok_and(|s| s.success())
}

/// Where the line of `at` starts and ends (the end is its line break, or the end of all).
pub fn bounds(text: &[char], at: usize) -> (usize, usize) {
    let start = text[..at].iter().rposition(|&c| c == '\n').map_or(0, |i| i + 1);
    let end = text[at..].iter().position(|&c| c == '\n').map_or(text.len(), |i| at + i);
    (start, end)
}

/// The position one line up or down from `at`, as far along the line. `None` if there is no line.
pub fn step(text: &[char], at: usize, up: bool) -> Option<usize> {
    let (start, end) = bounds(text, at);
    let column = at - start;
    let (from, to) = if up {
        bounds(text, start.checked_sub(1)?)
    } else if end < text.len() {
        bounds(text, end + 1)
    } else {
        return None;
    };
    Some((from + column).min(to))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_not_finished() {
        for c in ["for i in 1 2; do", "if true; then", "echo 'a", "echo \"a", "echo $(ls", "a |", "a &&", "f() {", "echo a \\", "cat <<EOF\nx"] {
            assert!(unfinished(c), "{c}");
        }
        for c in ["ls", "echo )", "echo a \\\\", "for i in 1; do\necho $i\ndone", "cat <<EOF\nx\nEOF", "echo 'a\nb'"] {
            assert!(!unfinished(c), "{c}");
        }
    }

    #[test]
    fn here_documents() {
        for c in ["cat <<EOF", "cat <<-'END' > x\n a", "cat <<A <<B\n1\nA"] {
            assert!(open_here_document(c), "{c}");
        }
        for c in ["cat <<EOF\nx\nEOF", "cat <<-E\n\tE", "cat <<<word", "echo '<<EOF'", "echo $((1<<n))", "ls # <<EOF", "cat <<A <<B\nA\nB"] {
            assert!(!open_here_document(c), "{c}");
        }
    }

    #[test]
    fn up_and_down() {
        let t: Vec<char> = "abcd\nx\nlonger".chars().collect();
        assert_eq!(bounds(&t, 3), (0, 4));
        assert_eq!(bounds(&t, 4), (0, 4));
        assert_eq!(step(&t, 3, false), Some(6));
        assert_eq!(step(&t, 6, false), Some(8));
        assert_eq!(step(&t, 12, true), Some(6));
        assert_eq!(step(&t, 2, true), None);
        assert_eq!(step(&t, 9, false), None);
        assert_eq!(restored(&kept("a\nb")), "a\nb");
        assert_eq!(one_line("a\nb"), "a↵b");
    }
}

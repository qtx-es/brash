//! `[style] highlight`: the colors of the line as you type it. The command in one color, or in the
//! error color if there is no such thing; options, strings, variables and files that exist apart.

use std::cell::RefCell;
use std::path::Path;
use std::time::{Duration, Instant};

use crate::there::What;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Plain,
    Command,
    Unknown,
    Option,
    Text,
    Variable,
    /// a file or directory that is there
    Path,
    Operator,
    Comment,
}

/// What the shell knows without looking anywhere.
const SHELL_WORDS: &[&str] = &[
    "!", ".", ":", "[", "[[", "{", "}", "alias", "bg", "bind", "break", "builtin", "case", "cd", "command", "compgen", "complete", "continue",
    "declare", "dirs", "disown", "do", "done", "echo", "elif", "else", "enable", "esac", "eval", "exec", "exit", "export", "false", "fc", "fg",
    "fi", "for", "function", "getopts", "hash", "help", "history", "if", "in", "jobs", "kill", "let", "local", "logout", "popd", "printf",
    "pushd", "pwd", "read", "readonly", "return", "select", "set", "shift", "shopt", "source", "suspend", "test", "then", "time", "times",
    "trap", "true", "type", "typeset", "ulimit", "umask", "unalias", "unset", "until", "wait", "while", "quit", "clear", "z",
    "recipe",
];

/// After these, another command comes.
const BEFORE_A_COMMAND: &[&str] = &["sudo", "doas", "env", "time", "nohup", "exec", "command", "builtin", "then", "do", "else", "elif", "if", "while", "until", "!", "{"];

/// Is there a command `name`? `Some(true)` yes, `Some(false)` no, `None`: not yet, but what is
/// being typed may become one.
pub type Lookup<'a> = dyn Fn(&str, bool) -> Option<bool> + 'a;

/// See `Lookup`; `typing`: the cursor is at the end of the word. `known` are the names of the
/// aliases and functions, `programs` what is in `PATH` (empty: not read yet).
pub fn look_up(name: &str, typing: bool, cwd: &str, known: &dyn Fn(&str) -> bool, programs: &[String]) -> Option<bool> {
    if SHELL_WORDS.contains(&name) || crate::builtins::NAMES.contains(&name) || known(name) {
        return Some(true);
    }
    if name.contains('/') || name.starts_with('~') {
        // (not known yet: it has no color until it is)
        return match crate::there::what(&expand(name, cwd))? {
            What::Dir | What::Program => Some(true),
            _ if typing => None,
            _ => Some(false),
        };
    }
    if programs.is_empty() || programs.iter().any(|p| p == name) {
        return Some(true);
    }
    // installed since the list was made
    let mut unknown = false;
    for dir in std::env::var_os("PATH").iter().flat_map(std::env::split_paths) {
        match crate::there::what(&dir.join(name)) {
            Some(What::Program) => return Some(true),
            Some(_) => {}
            None => unknown = true,
        }
    }
    let begins = typing && (programs.iter().any(|p| p.starts_with(name)) || SHELL_WORDS.iter().chain(crate::builtins::NAMES).any(|w| w.starts_with(name)));
    if begins || unknown {
        None
    } else {
        Some(false)
    }
}

fn exists(word: &str, cwd: &str) -> bool {
    crate::there::what(&expand(word, cwd)).is_some_and(What::exists)
}

fn expand(word: &str, cwd: &str) -> std::path::PathBuf {
    match (word.strip_prefix('~'), std::env::var("HOME")) {
        (Some(rest), Ok(home)) if rest.is_empty() || rest.starts_with('/') => std::path::PathBuf::from(home + rest),
        _ => Path::new(cwd).join(word),
    }
}

/// The kind of each character of `line`. `cursor`: where you are typing.
pub fn kinds(line: &[char], cursor: usize, cwd: &str, lookup: &Lookup) -> Vec<Kind> {
    let mut out = vec![Kind::Plain; line.len()];
    let operator = |c: char| matches!(c, '|' | ';' | '&' | '(' | ')' | '<' | '>');
    let (mut i, mut command_next, mut target_next) = (0, true, false);
    while i < line.len() {
        let c = line[i];
        if c == '\n' {
            (command_next, target_next) = (true, false);
        }
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if c == '#' {
            let end = line[i..].iter().position(|&c| c == '\n').map_or(line.len(), |n| i + n);
            out[i..end].fill(Kind::Comment);
            i = end;
            continue;
        }
        if operator(c) {
            out[i] = Kind::Operator;
            // after `>` comes a file; after the others, a command
            target_next = matches!(c, '<' | '>') || (target_next && c == '&');
            if !target_next {
                command_next = c != ')';
            }
            i += 1;
            continue;
        }

        // a word: `plain` is what the shell would read of it
        let start = i;
        let mut plain = String::new();
        let (mut quoted, mut variable) = (false, false);
        let mut quote: Option<char> = None;
        while i < line.len() {
            let c = line[i];
            if quote.is_none() && (c.is_whitespace() || operator(c)) {
                break;
            }
            if c == '\\' && quote != Some('\'') && i + 1 < line.len() {
                if quote.is_some() {
                    out[i..i + 2].fill(Kind::Text);
                }
                plain.push(line[i + 1]);
                i += 2;
                continue;
            }
            if c == '$' && quote != Some('\'') {
                let mut end = i + 1;
                if line.get(end) == Some(&'{') {
                    end += line[end..].iter().position(|&c| c == '}').map_or(line.len() - end, |p| p + 1);
                } else if line.get(end).is_some_and(|c| c.is_ascii_digit() || "?$!#@*-".contains(*c)) {
                    end += 1;
                } else {
                    while line.get(end).is_some_and(|c| c.is_alphanumeric() || *c == '_') {
                        end += 1;
                    }
                }
                if end > i + 1 {
                    out[i..end].fill(Kind::Variable);
                    variable = true;
                    i = end;
                    continue;
                }
            }
            match quote {
                Some(q) => {
                    out[i] = Kind::Text;
                    if c == q {
                        quote = None;
                    } else {
                        plain.push(c);
                    }
                }
                None if c == '"' || c == '\'' => {
                    out[i] = Kind::Text;
                    quote = Some(c);
                    quoted = true;
                }
                None => plain.push(c),
            }
            i += 1;
        }

        let paint = |out: &mut [Kind], kind: Kind| out[start..i].iter_mut().filter(|k| **k == Kind::Plain).for_each(|k| *k = kind);
        let assignment = plain.split_once('=').is_some_and(|(n, _)| !n.is_empty() && n.trim_end_matches('+').chars().all(|c| c.is_alphanumeric() || c == '_'));
        if target_next {
            target_next = false;
            if exists(&plain, cwd) {
                paint(&mut out, Kind::Path);
            }
        } else if command_next && assignment {
            // `A=1 command`
        } else if command_next && !plain.starts_with('-') {
            command_next = BEFORE_A_COMMAND.contains(&plain.as_str());
            // what a variable or a quote will give cannot be known
            if !variable && !quoted && !plain.is_empty() {
                match lookup(&plain, cursor == i) {
                    Some(true) => paint(&mut out, Kind::Command),
                    Some(false) => paint(&mut out, Kind::Unknown),
                    None => {}
                }
            }
        } else if plain.starts_with('-') {
            paint(&mut out, Kind::Option);
        } else if !variable && !plain.is_empty() && exists(&plain, cwd) {
            paint(&mut out, Kind::Path);
        }
    }
    out
}

/// What `kinds` was asked for the last time, and what it said.
struct Last {
    at: Instant,
    late: u64,
    line: Vec<char>,
    cursor: usize,
    cwd: String,
    kinds: Vec<Kind>,
}

/// `kinds`, that is asked several times for the same line each time the bar is looked at. (For a second: a program may be
/// installed, or a file made.)
pub fn kept_kinds(line: &[char], cursor: usize, cwd: &str, lookup: &Lookup) -> Vec<Kind> {
    thread_local! {
        static LAST: RefCell<Option<Last>> = const { RefCell::new(None) };
    }
    let late = crate::there::late();
    LAST.with(|last| {
        let mut last = last.borrow_mut();
        if let Some(l) = last.as_ref().filter(|l| l.at.elapsed() < Duration::from_secs(1) && (l.late, l.cursor) == (late, cursor) && l.line == line && l.cwd == cwd) {
            return l.kinds.clone();
        }
        let kinds = kinds(line, cursor, cwd, lookup);
        *last = Some(Last { at: Instant::now(), late, line: line.to_vec(), cursor, cwd: cwd.to_string(), kinds: kinds.clone() });
        kinds
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The kinds as letters, under the line.
    fn painted(line: &str, cursor: Option<usize>) -> String {
        let chars: Vec<char> = line.chars().collect();
        let programs: Vec<String> = ["git", "grep", "ls"].map(String::from).into();
        let lookup = |name: &str, typing: bool| look_up(name, typing, "/", &|n| n == "mine", &programs);
        kinds(&chars, cursor.unwrap_or(chars.len()), "/", &lookup)
            .iter()
            .map(|k| match k {
                Kind::Plain => ' ',
                Kind::Command => 'c',
                Kind::Unknown => 'u',
                Kind::Option => 'o',
                Kind::Text => 't',
                Kind::Variable => 'v',
                Kind::Path => 'p',
                Kind::Operator => '|',
                Kind::Comment => '#',
            })
            .collect()
    }

    #[test]
    fn every_command_of_brash_is_known() {
        let programs = ["ls".to_string()];
        for name in crate::builtins::NAMES {
            assert_eq!(look_up(name, false, "/", &|_| false, &programs), Some(true), "{name}");
        }
    }

    #[test]
    fn commands_options_strings_and_the_rest() {
        assert_eq!(painted("git log -p | grep \"a $b\"", None), "ccc     oo | cccc tttvvt");
        assert_eq!(painted("A=1 sudo ls /tmp > out # hi", None), "    cccc cc pppp |     ####");
        assert_eq!(painted("mine; nothing x", None), "cccc| uuuuuuu  ");
        assert_eq!(painted("$EDITOR 'a b' ${x}y", None), "vvvvvvv ttttt vvvv ");
        assert_eq!(painted("ls 2>&1 && ls", None), "cc  ||  || cc");
    }

    #[test]
    fn each_line_has_its_command() {
        assert_eq!(painted("ls # a\nnothing x", None), "cc ### uuuuuuu  ");
    }

    #[test]
    fn what_is_being_typed_is_not_wrong_yet() {
        assert_eq!(painted("gi", None), "  ");
        // the cursor has left it
        assert_eq!(painted("gi x", None), "uu  ");
        assert_eq!(painted("zzq", None), "uuu");
        assert_eq!(painted("/bin/s", None), "      ");
    }
}

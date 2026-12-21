use std::collections::HashSet;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

static COMMAND_CACHE: OnceLock<Mutex<Option<Vec<String>>>> = OnceLock::new();

fn cache() -> &'static Mutex<Option<Vec<String>>> {
    COMMAND_CACHE.get_or_init(|| Mutex::new(None))
}

/// Is `name`, in a command position, a command? (See `highlight::Lookup`.)
pub fn look_up(name: &str, typing: bool, cwd: &str) -> Option<bool> {
    let known = |n: &str| crate::executor::is_alias(n) || crate::session::has_name(n);
    let guard = cache().lock().unwrap_or_else(|e| e.into_inner());
    crate::highlight::look_up(name, typing, cwd, &known, guard.as_deref().unwrap_or_default())
}

/// The programs, aliases and functions there are.
pub fn command_names() -> Vec<String> {
    let mut names = cache().lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_default();
    names.extend(crate::session::all_names());
    names
}

/// Is there a program `name` in `PATH`?
pub fn on_path(name: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(name).is_file()))
}

pub fn warm_command_cache() {
    std::thread::spawn(|| {
        let cmds = collect_path_commands();
        if let Ok(mut guard) = cache().lock() {
            *guard = Some(cmds);
        }
    });
}

fn collect_path_commands() -> Vec<String> {
    let path_env = std::env::var("PATH").unwrap_or_default();
    let mut cmds: HashSet<String> = HashSet::new();

    for dir in path_env.split(':') {
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                if let Ok(meta) = entry.metadata() {
                    if meta.permissions().mode() & 0o111 != 0 {
                        if let Some(name) = entry.file_name().to_str() {
                            cmds.insert(name.to_string());
                        }
                    }
                }
            }
        }
    }

    let mut v: Vec<String> = cmds.into_iter().collect();
    v.sort();
    v
}

/// Where the word under the cursor starts: after the last space, or operator of the shell (`a|b`,
/// `>file`, `$(cmd`), that is not escaped (`a\ b`) and not inside quotes (`"a b`).
pub fn get_word_boundary(chars: &[char], cursor: usize) -> usize {
    let mut start = 0;
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for (i, &c) in chars[..cursor.min(chars.len())].iter().enumerate() {
        if escaped {
            escaped = false;
        } else if c == '\\' && quote != Some('\'') {
            escaped = true;
        } else if let Some(q) = quote {
            if c == q {
                quote = None;
            }
        } else if c == '\'' || c == '"' {
            quote = Some(c);
        } else if matches!(c, ' ' | '\t' | '\n' | '|' | '&' | ';' | '<' | '>' | '(' | ')' | '`') {
            start = i + 1;
        }
    }
    start
}

/// Does the name of a command go after `before` (what is on the line up to the word)? At the beginning, after
/// `|`, `&&`, `;`, `$(`..., and after `sudo` or `VAR=1`.
pub fn command_goes(before: &str) -> bool {
    let command = crate::external::last_command(before);
    // (`> file`: after a redirection comes a file, wherever it is)
    if before.trim_end().ends_with(['<', '>']) {
        return false;
    }
    command.split_whitespace().all(|w| {
        matches!(w, "sudo" | "doas" | "env" | "time" | "nohup" | "exec" | "command" | "then" | "do" | "else" | "if" | "while" | "until" | "!" | "{")
            || w.split_once('=').is_some_and(|(name, _)| !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
    })
}

/// What of `word` is no part of the path to complete: `--file=` or `of=`. (Not of a path that has a `=`
/// further on.)
fn before_the_path(word: &str) -> &str {
    word.find('=').filter(|&i| !word[..i].contains('/')).map_or("", |i| &word[..=i])
}

/// The variable a path begins with (`$HOME/x`, `${HOME}/x`): as it is written, and what it says.
pub(crate) fn variable_at(word: &str) -> Option<(&str, String)> {
    let end = word.find('/')?;
    let name = word[..end].strip_prefix('$')?;
    let name = name.strip_prefix('{').map_or(Some(name), |n| n.strip_suffix('}'))?;
    let fine = !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    let says = std::env::var(name).ok().filter(|v| fine && !v.is_empty())?;
    Some((&word[..end], says))
}

/// The word as the program will see it (quotes and backslashes taken out), and the quote it is
/// still inside, if any.
fn unquote(raw: &str) -> (String, Option<char>) {
    let (mut out, mut quote, mut escaped) = (String::new(), None::<char>, false);
    for c in raw.chars() {
        if escaped {
            out.push(c);
            escaped = false;
        } else if c == '\\' && quote != Some('\'') {
            escaped = true;
        } else if let Some(q) = quote {
            if c == q { quote = None } else { out.push(c) }
        } else if c == '\'' || c == '"' {
            quote = Some(c);
        } else {
            out.push(c);
        }
    }
    (out, quote)
}

/// A single directory ends with `/`, to go on into it. When there is nothing to go on to (for
/// `cd`: no directory inside; for the rest: nothing at all) it is left as the name it is.
pub fn bare_if_nothing_inside(found: Vec<String>, before: &str, cwd: &str) -> Vec<String> {
    let [only] = found.as_slice() else { return found };
    let Some(shown) = only.strip_suffix('/').filter(|d| !d.is_empty() && *d != "~") else { return found };
    let (path, _) = unquote(shown);
    let path = match path.strip_prefix("~/") {
        Some(rest) => dirs::home_dir().map(|h| h.join(rest)).unwrap_or_default(),
        None => Path::new(cwd).join(&path),
    };
    let only_directories = matches!(crate::explain::words(before).first(), Some(&("cd" | "pushd")));
    let Ok(entries) = fs::read_dir(&path) else { return found };
    let goes_on = entries.flatten().filter(|e| !e.file_name().to_string_lossy().starts_with('.')).any(|e| !only_directories || fs::metadata(e.path()).is_ok_and(|m| m.is_dir()));
    if goes_on {
        found
    } else {
        vec![shown.to_string()]
    }
}

/// A file name written so the shell reads it back as the same name.
fn escape_name(name: &str) -> String {
    let mut out = String::new();
    for (i, c) in name.chars().enumerate() {
        let special = " \t\n\\'\"`$&;|<>()*?[]{}!".contains(c) || (i == 0 && (c == '#' || c == '~'));
        if special {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

pub fn common_prefix(strings: &[String]) -> String {
    if strings.is_empty() {
        return String::new();
    }
    let mut prefix = strings[0].clone();
    for s in &strings[1..] {
        while !s.starts_with(prefix.as_str()) {
            prefix.pop();
            if prefix.is_empty() {
                return String::new();
            }
        }
    }
    prefix
}

pub fn complete(chars: &[char], cursor: usize, cwd: &str) -> Vec<String> {
    complete_with(chars, cursor, cwd, false)
}

/// Does `name` complete what is written, `part`? It begins with it, or (`anywhere`) has it inside;
/// there small letters stand for capitals too.
fn fits(name: &str, part: &str, anywhere: bool) -> bool {
    if !anywhere {
        return name.starts_with(part);
    }
    if part.chars().any(char::is_uppercase) {
        name.contains(part)
    } else {
        name.to_lowercase().contains(part)
    }
}

/// `anywhere` (`completion_anywhere`): if nothing begins with the word, what has it inside.
pub fn complete_with(chars: &[char], cursor: usize, cwd: &str, anywhere: bool) -> Vec<String> {
    // each line of a command of several is completed on its own
    let from = chars[..cursor].iter().rposition(|&c| c == '\n').map_or(0, |i| i + 1);
    let (chars, cursor) = (&chars[from..], cursor - from);
    let input: String = chars[..cursor].iter().collect();
    let start = get_word_boundary(chars, cursor);
    let before: String = chars[..start].iter().collect();
    let is_first = command_goes(&before);
    // with fish as the configured shell, its own completions (subcommands, options, branches...)
    if is_fish(&crate::executor::shell()) {
        if let Some(mut found) = fish_complete(&input, cwd) {
            if !found.is_empty() {
                // fish knows nothing of the commands brash runs itself
                if is_first {
                    for name in builtin_matches(&chars[start..cursor].iter().collect::<String>(), false) {
                        if !found.contains(&name) {
                            found.push(name);
                        }
                    }
                    found.sort();
                }
                return found;
            }
        }
    }
    let raw: String = chars[start..cursor].iter().collect();
    let (word, quote) = unquote(&raw);

    // (in single quotes a `$` is only a `$`)
    let variable = if quote == Some('\'') || raw.starts_with('\\') { None } else { variable_at(&word) };
    let head = if is_first || variable.is_some() { "" } else { before_the_path(&word) };
    let search = |anywhere| match &variable {
        Some((name, says)) => complete_file_path(&format!("{says}{}", &word[name.len()..]), cwd, is_first, anywhere).into_iter().filter_map(|f| f.strip_prefix(says.as_str()).map(String::from)).collect(),
        None if is_first => complete_first_token(&word, cwd, anywhere),
        None => complete_file_path(&word, cwd, false, anywhere),
    };
    let mut found = search(false);
    if found.is_empty() && anywhere {
        found = search(true);
    }
    // `--file=src/m`, `of=/dev/s`: the path after the `=`
    let head = if found.is_empty() { head } else { "" };
    if !head.is_empty() {
        found = complete_file_path(&word[head.len()..], cwd, false, false);
    }
    // `cd` and the like only go into directories: a file is no use to them
    if !is_first {
        let words: Vec<&str> = crate::external::last_command(&before).split_whitespace().collect();
        if crate::kinds::only_directories(&words) {
            found.retain(|f| f.ends_with('/'));
        }
    }
    // a program has the files it is for first (`evince`: the PDFs), then the directories, then the rest
    if !is_first {
        let words: Vec<&str> = crate::external::last_command(&before).split_whitespace().collect();
        if let Some(kind) = crate::kinds::kind_of(&words) {
            crate::kinds::sort(&mut found, &kind, &|_| false);
        }
    }
    // each candidate replaces the word as typed: quoted the way it was begun, or with backslashes
    found
        .into_iter()
        .map(|f| match (quote, &variable) {
            (Some(q), Some((name, _))) => format!("{q}{name}{f}"),
            (None, Some((name, _))) => format!("{name}{}", escape_path(&f)),
            (Some(q), None) => format!("{q}{head}{f}"),
            (None, None) => format!("{head}{}", escape_path(&f)),
        })
        .collect()
}

/// Is another program asked what goes there (which can take its time)?
pub fn asks_others(chars: &[char], cursor: usize, from: crate::external::Source) -> bool {
    if is_fish(&crate::executor::shell()) {
        return true;
    }
    let start = get_word_boundary(chars, cursor);
    from != crate::external::Source::None && !command_goes(&chars[..start].iter().collect::<String>()) && !chars[start..cursor].starts_with(&['"']) && !chars[start..cursor].starts_with(&['\'']) && !chars[start..cursor].starts_with(&['~'])
}

/// The files alone, for while the others do not answer (none if it is fish who knows of files too).
pub fn files_meanwhile(chars: &[char], cursor: usize, cwd: &str, anywhere: bool) -> Vec<String> {
    if is_fish(&crate::executor::shell()) {
        return Vec::new();
    }
    complete_with(chars, cursor, cwd, anywhere)
}

/// What `Tab` offers: the arguments of a program as `from` knows them (with what each one is),
/// and where it knows nothing, or for the name of a command, what `complete_with` finds.
pub fn complete_for_tab(chars: &[char], cursor: usize, cwd: &str, anywhere: bool, from: crate::external::Source) -> (Vec<String>, std::collections::HashMap<String, String>) {
    let line_start = chars[..cursor].iter().rposition(|&c| c == '\n').map_or(0, |i| i + 1);
    let (chars, cursor) = (&chars[line_start..], cursor - line_start);
    let start = get_word_boundary(chars, cursor);
    let word: String = chars[start..cursor].iter().collect();
    let is_first = command_goes(&chars[..start].iter().collect::<String>());
    // (a word begun with a quote, or in the home directory, is a file name: brash writes those)
    if !is_first && !word.starts_with(['"', '\'', '~']) {
        let line: String = chars[..cursor].iter().collect();
        // the hosts of `ssh`, `scp`...: yours, which the programs do not always know
        if let Some(colon) = crate::hosts::wanted(&line) {
            let found = crate::hosts::candidates(&word, colon, &crate::hosts::known());
            if !found.is_empty() {
                let notes = found.iter().filter(|c| !c.1.is_empty()).cloned().collect();
                return (found.into_iter().map(|c| c.0).collect(), notes);
            }
        }
        // the settings of `brash-config`
        let before: Vec<&str> = line.split_whitespace().collect();
        let second = before.len() == 1 && line.ends_with(' ') || before.len() == 2 && !line.ends_with(' ');
        if before.first() == Some(&"brash-config") && second {
            let found: Vec<(String, String)> = crate::settings::completions().into_iter().filter(|c| c.0.starts_with(&word)).collect();
            if !found.is_empty() {
                let notes = found.iter().cloned().collect();
                return (found.into_iter().map(|c| c.0).collect(), notes);
            }
        }
        if before.first() == Some(&"brash-config") && before.get(1) == Some(&"doctor") && (before.len() == 2 && line.ends_with(' ') || before.len() == 3 && !line.ends_with(' ')) && "fix".starts_with(&word) {
            return (vec!["fix".to_string()], [("fix".to_string(), "repair what it can".to_string())].into());
        }
        let found = crate::external::ask(from, &line, &word, cwd);
        if !found.is_empty() {
            let notes = found.iter().filter(|c| !c.note.is_empty()).map(|c| (c.word.clone(), c.note.clone())).collect();
            let mut words: Vec<String> = found.into_iter().map(|c| c.word).collect();
            // the files that the program is for first (what the program offers is not always in that order)
            let before: Vec<&str> = line.split_whitespace().collect();
            if crate::kinds::only_directories(&before) {
                words.retain(|w| w.ends_with('/') || Path::new(cwd).join(w).is_dir());
            }
            if let Some(kind) = crate::kinds::kind_of(&before) {
                crate::kinds::sort(&mut words, &kind, &|w| Path::new(cwd).join(w).is_dir());
            }
            if !words.is_empty() {
                return (words, notes);
            }
        }
    }
    (complete_with(chars, cursor, cwd, anywhere), Default::default())
}

/// The commands brash runs itself (`cd`, `brash-update`...) that complete `word`.
fn builtin_matches(word: &str, anywhere: bool) -> Vec<String> {
    crate::builtins::NAMES.iter().filter(|n| !word.is_empty() && fits(n, word, anywhere)).map(|n| n.to_string()).collect()
}

/// A path written so the shell reads it back as the same path (a leading `~/` is kept: it is the
/// shell that turns it into the home directory).
pub(crate) fn escape_path(path: &str) -> String {
    let (head, rest) = match path.strip_prefix("~/") {
        Some(r) => ("~/", r),
        None => ("", path),
    };
    let mut out = head.to_string();
    // the name of each part: a `#` or `~` is only special at the start of a word
    let mut first = head.is_empty();
    for part in rest.split_inclusive('/') {
        let escaped = escape_name(part);
        out.push_str(&if first { escaped } else { escaped.replacen("\\#", "#", 1).replacen("\\~", "~", 1) });
        first = false;
    }
    out
}

fn is_fish(shell: &str) -> bool {
    Path::new(shell).file_name().is_some_and(|n| n == "fish")
}

/// What `fish` itself would complete for `line` (`complete -C`): one candidate per line, with
/// an optional description after a tab. `None` if fish fails or takes too long.
fn fish_complete(line: &str, cwd: &str) -> Option<Vec<String>> {
    let mut c = std::process::Command::new(crate::executor::shell());
    c.args(["-c", "complete -C $argv[1]", line]);
    crate::external::kept_fish(&crate::executor::shell(), line, cwd).or_else(|| crate::external::output_of(c, cwd)).map(|out| parse_fish_output(&out))
}

/// The candidates of `complete -C` output: the text before the tab, each once, at most 500.
fn parse_fish_output(out: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    out.lines()
        .filter_map(|l| l.split('\t').next())
        .filter(|w| !w.is_empty() && seen.insert(w.to_string()))
        .take(500)
        .map(String::from)
        .collect()
}

fn complete_first_token(word: &str, cwd: &str, anywhere: bool) -> Vec<String> {
    if word.starts_with('.') || word.starts_with('/') || word.starts_with('~') {
        return complete_file_path(word, cwd, true, anywhere);
    }

    let mut matches: HashSet<String> = HashSet::new();

    {
        let guard = cache().lock().unwrap_or_else(|e| e.into_inner());
        if let Some(cmds) = guard.as_ref() {
            for cmd in cmds {
                if fits(cmd, word, anywhere) {
                    matches.insert(cmd.clone());
                }
            }
        } else {
            drop(guard);
            for dir in std::env::var("PATH").unwrap_or_default().split(':') {
                if let Ok(entries) = fs::read_dir(dir) {
                    for entry in entries.flatten() {
                        if let Some(name) = entry.file_name().to_str() {
                            if fits(name, word, anywhere) {
                                if let Ok(meta) = entry.metadata() {
                                    if meta.permissions().mode() & 0o111 != 0 {
                                        matches.insert(name.to_string());
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    for p in complete_file_path(word, cwd, true, anywhere) {
        matches.insert(p);
    }
    // the aliases (and, in the shell that stays, its functions): oh-my-zsh is made of them
    if !word.is_empty() {
        for name in crate::executor::alias_names().into_iter().chain(crate::session::all_names()) {
            if fits(&name, word, anywhere) {
                matches.insert(name);
            }
        }
    }
    matches.extend(builtin_matches(word, anywhere));

    let mut v: Vec<String> = matches.into_iter().collect();
    v.sort();
    v
}

fn complete_file_path(word: &str, cwd: &str, executable_only: bool, anywhere: bool) -> Vec<String> {
    let home = dirs::home_dir().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();

    // what is typed up to the last `/` stays as it is in what is offered (`~/`, `./`, `../`)
    let (typed_dir, base_part) = match word.rfind('/') {
        Some(i) => (&word[..=i], &word[i + 1..]),
        None => ("", word),
    };
    let dir_part = if word == "~" {
        format!("{}/", home)
    } else if let Some(rest) = typed_dir.strip_prefix("~/") {
        format!("{}/{}", home, rest)
    } else {
        typed_dir.to_string()
    };
    // `~` alone is a directory to complete into
    if word == "~" {
        return vec!["~/".to_string()];
    }

    let resolved_dir: PathBuf = if dir_part.is_empty() {
        PathBuf::from(cwd)
    } else if Path::new(&dir_part).is_absolute() {
        PathBuf::from(&dir_part)
    } else {
        Path::new(cwd).join(&dir_part)
    };

    let Ok(entries) = fs::read_dir(&resolved_dir) else { return vec![] };

    let mut matches = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name_s = name.to_string_lossy();

        if !fits(&name_s, base_part, anywhere) {
            continue;
        }
        // hidden files are offered only to whoever started typing a dot
        if name_s.starts_with('.') && !base_part.starts_with('.') {
            continue;
        }
        // metadata follows links: a link to a directory is a directory; a broken one is a file
        let meta = entry.metadata().ok().and_then(|m| if m.file_type().is_symlink() { fs::metadata(entry.path()).ok().or(Some(m)) } else { Some(m) });
        let Some(meta) = meta else { continue };
        let is_dir = meta.is_dir();
        if executable_only && !is_dir && meta.permissions().mode() & 0o111 == 0 {
            continue;
        }
        matches.push(format!("{}{}{}", typed_dir, name_s, if is_dir { "/" } else { "" }));
    }

    matches.sort();
    matches
}

#[cfg(test)]
mod anywhere_tests {
    use super::*;

    #[test]
    fn brash_config_offers_its_settings_and_ways() {
        let chars: Vec<char> = "brash-config idle_".chars().collect();
        let (found, notes) = complete_for_tab(&chars, chars.len(), "/", false, crate::external::Source::None);
        assert!(found.contains(&"idle_fx".to_string()) && found.contains(&"idle_lock".to_string()), "{found:?}");
        assert!(notes.contains_key("idle_fx"));
        let chars: Vec<char> = "brash-config ".chars().collect();
        let (found, _) = complete_for_tab(&chars, chars.len(), "/", false, crate::external::Source::None);
        assert!(["export", "import", "doctor", "effects"].iter().all(|w| found.contains(&w.to_string())), "{found:?}");
        let chars: Vec<char> = "brash-config doctor f".chars().collect();
        assert_eq!(complete_for_tab(&chars, chars.len(), "/", false, crate::external::Source::None).0, vec!["fix"]);
    }


    #[test]
    fn the_middle_of_a_name_only_when_nothing_begins_like_that() {
        let d = std::env::temp_dir().join(format!("brash-anywhere-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        for name in ["docker-Compose.yml", "composer.json", "my-comp", ".hidden-comp"] {
            std::fs::write(d.join(name), "").unwrap();
        }
        let of = |line: &str, anywhere| {
            let chars: Vec<char> = line.chars().collect();
            complete_with(&chars, chars.len(), &d.to_string_lossy(), anywhere)
        };
        assert_eq!(of("ls comp", true), ["composer.json"]);
        assert_eq!(of("ls ompose", false), Vec::<String>::new());
        assert_eq!(of("ls ompose", true), ["composer.json", "docker-Compose.yml"]);
        assert_eq!(of("ls Compose", true), ["docker-Compose.yml"]);
        assert_eq!(of("ls -comp", true), ["docker-Compose.yml", "my-comp"]);
        let _ = std::fs::remove_dir_all(&d);
    }
}

#[cfg(test)]
mod fish_tests {
    use super::*;

    #[test]
    fn fish_output_gives_the_candidates_without_descriptions() {
        let out = "checkout\tCheck out a branch\nchery-pick\tApply a commit\ncheckout\tagain\n\n--force\n";
        assert_eq!(parse_fish_output(out), vec!["checkout", "chery-pick", "--force"]);
        assert!(parse_fish_output("").is_empty());
    }

    #[test]
    fn only_fish_is_asked() {
        assert!(is_fish("/usr/bin/fish"));
        assert!(is_fish("fish"));
        assert!(!is_fish("/bin/bash"));
        assert!(!is_fish("/opt/fisher/zsh"));
    }
}

#[cfg(test)]
mod path_tests {
    use super::*;

    fn tree(tag: &str) -> (PathBuf, String) {
        let d = std::env::temp_dir().join(format!("brash-compl-{}-{}", tag, std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("dir with space")).unwrap();
        fs::create_dir_all(d.join("src")).unwrap();
        for f in ["my file.txt", "my other.txt", "plain.txt", ".hidden", ".hid2", "it's.txt", "a$b", "#hash", "src/main.rs"] {
            fs::write(d.join(f), "x").unwrap();
        }
        let cwd = d.to_string_lossy().to_string();
        (d, cwd)
    }
    fn at(line: &str, cwd: &str) -> Vec<String> {
        let chars: Vec<char> = line.chars().collect();
        complete(&chars, chars.len(), cwd)
    }

    #[test]
    fn the_word_starts_after_an_unescaped_unquoted_space() {
        let b = |s: &str| get_word_boundary(&s.chars().collect::<Vec<_>>(), s.chars().count());
        assert_eq!(b("ls fo"), 3);
        assert_eq!(b("ls "), 3);
        assert_eq!(b("ls my\\ fi"), 3);
        assert_eq!(b("ls \"my fi"), 3);
        assert_eq!(b("ls 'my fi"), 3);
        assert_eq!(b("ls \"a b\" c"), 9);
        assert_eq!(b("é ñ"), 2);
    }

    #[test]
    fn names_with_spaces_and_symbols_come_back_escaped() {
        let (d, cwd) = tree("t1");
        assert_eq!(at("cat my", &cwd), vec!["my\\ file.txt", "my\\ other.txt"]);
        assert_eq!(at("cat my\\ f", &cwd), vec!["my\\ file.txt"]);
        assert_eq!(at("cat it", &cwd), vec!["it\\'s.txt"]);
        assert_eq!(at("cat a", &cwd), vec!["a\\$b"]);
        assert_eq!(at("cat #", &cwd), vec!["\\#hash"]);
        assert_eq!(at("cat dir", &cwd), vec!["dir\\ with\\ space/"]);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn inside_quotes_nothing_is_escaped() {
        let (d, cwd) = tree("t2");
        assert_eq!(at("cat \"my f", &cwd), vec!["\"my file.txt"]);
        assert_eq!(at("cat 'dir w", &cwd), vec!["'dir with space/"]);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn hidden_files_only_for_whoever_types_a_dot() {
        let (d, cwd) = tree("t3");
        let all = at("ls ", &cwd);
        assert!(all.iter().all(|f| !f.starts_with('.')), "{all:?}");
        assert!(all.contains(&"plain.txt".to_string()));
        assert_eq!(at("ls .h", &cwd), vec![".hid2", ".hidden"]);
        assert!(at("ls .", &cwd).contains(&".hidden".to_string()));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn the_directory_that_was_typed_is_kept() {
        let (d, cwd) = tree("t4");
        assert_eq!(at("cat src/m", &cwd), vec!["src/main.rs"]);
        assert_eq!(at("cat ./pl", &cwd), vec!["./plain.txt"]);
        assert!(at("cat ../", &format!("{}/src", cwd)).len() > 3);
        // an absolute path is not given a second slash
        assert_eq!(at(&format!("cat {}/sr", cwd), &cwd), vec![format!("{}/src/", cwd)]);
        assert_eq!(at("cat /us", "/").iter().filter(|f| f.starts_with("//")).count(), 0);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn the_tilde_stays_a_tilde() {
        let home = dirs::home_dir().unwrap();
        let name = fs::read_dir(&home).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string())
            .find(|n| !n.starts_with('.') && !n.contains([' ', '\'', '"', '$', '#']));
        let Some(name) = name else { return };
        let got = at(&format!("ls ~/{}", &name[..1]), "/");
        assert!(got.iter().all(|g| g.starts_with("~/")), "{got:?}");
        assert!(got.iter().any(|g| g.trim_end_matches('/') == format!("~/{}", name)), "{got:?}");
        assert_eq!(at("ls ~", "/"), vec!["~/"]);
    }

    #[test]
    fn what_comes_back_is_read_back_by_the_shell_as_the_same_file() {
        let (d, cwd) = tree("t5");
        // the proof: ask a real shell to print what each candidate stands for
        for f in at("cat ", &cwd) {
            let out = std::process::Command::new("sh").args(["-c", &format!("ls -d {}", f)]).current_dir(&d).output().unwrap();
            assert!(out.status.success(), "the shell does not find {f:?}");
            assert_eq!(String::from_utf8_lossy(&out.stdout).trim_end_matches('\n').trim_end_matches('/'), unquote(&f).0.trim_end_matches('/'));
        }
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_directory_with_nothing_to_go_on_to_has_no_slash() {
        let dir = std::env::temp_dir().join(format!("brash-bare-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        for d in ["leaf", "files", "nested/inner", "empty"] {
            fs::create_dir_all(dir.join(d)).unwrap();
        }
        fs::write(dir.join("files/a.txt"), "").unwrap();
        fs::write(dir.join("leaf/.hidden"), "").unwrap();
        let cwd = dir.to_string_lossy().into_owned();
        let one = |name: &str, line: &str| bare_if_nothing_inside(vec![format!("{name}/")], line, &cwd);
        // `cd`: only a directory inside is something to go on to
        assert_eq!(one("leaf", "cd "), ["leaf"]);
        assert_eq!(one("files", "cd "), ["files"]);
        assert_eq!(one("nested", "cd "), ["nested/"]);
        assert_eq!(one("files", "pushd "), ["files"]);
        // the rest: anything inside is
        assert_eq!(one("files", "ls "), ["files/"]);
        assert_eq!(one("empty", "ls -l "), ["empty"]);
        assert_eq!(one("nested", "sudo ls "), ["nested/"]);
        // several, files, and what cannot be read are left as they are
        assert_eq!(bare_if_nothing_inside(vec!["leaf/".into(), "files/".into()], "cd ", &cwd).len(), 2);
        assert_eq!(bare_if_nothing_inside(vec!["a.txt".into()], "cat ", &cwd), ["a.txt"]);
        assert_eq!(one("missing", "cd "), ["missing/"]);
        let _ = fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod place_tests {
    use super::*;

    #[test]
    fn where_the_name_of_a_command_goes() {
        for yes in ["", "  ", "ls | ", "ls |", "true && ", "a; ", "echo $(", "echo \"$(", "sudo ", "A=1 ", "ls 2>&1 | ", "if ", "(", "a\n", "x & "] {
            assert!(command_goes(yes), "{yes:?}");
        }
        for no in ["ls ", "ls | grep ", "cat <", "echo a > ", "ls 2>&1 ", "ls &> ", "sudo ls ", "echo 'a; ", "echo \"a | ", "ls 2>& ", "> ", "a=b/c d "] {
            assert!(!command_goes(no), "{no:?}");
        }
    }

    #[test]
    fn what_goes_before_a_path_stays_and_the_path_is_completed() {
        let d = fs::canonicalize(std::env::temp_dir()).unwrap().join(format!("brash-place-{}", std::process::id()));
        fs::create_dir_all(d.join("some dir")).unwrap();
        fs::write(d.join("notes.txt"), "").unwrap();
        let cwd = d.to_string_lossy().into_owned();
        std::env::set_var("BRASH_T_PLACE", &cwd);
        // the line as it is once the only match takes the place of the word
        let line = |typed: &str| {
            let chars: Vec<char> = typed.chars().collect();
            let found = complete_for_tab(&chars, chars.len(), &cwd, false, crate::external::Source::None).0;
            assert_eq!(found.len(), 1, "{typed}: {found:?}");
            chars[..get_word_boundary(&chars, chars.len())].iter().collect::<String>() + &found[0]
        };
        assert_eq!(line("cat <no"), "cat <notes.txt");
        assert_eq!(line("echo a >>no"), "echo a >>notes.txt");
        assert_eq!(line("ls 2>&1 >no"), "ls 2>&1 >notes.txt");
        assert_eq!(line("tool --file=no"), "tool --file=notes.txt");
        assert_eq!(line("dd of=some"), "dd of=some\\ dir/");
        assert_eq!(line("ls $BRASH_T_PLACE/no"), "ls $BRASH_T_PLACE/notes.txt");
        assert_eq!(line("ls ${BRASH_T_PLACE}/so"), "ls ${BRASH_T_PLACE}/some\\ dir/");
        assert_eq!(line("ls \"$BRASH_T_PLACE/so"), "ls \"$BRASH_T_PLACE/some dir/");
        // in single quotes a `$` is only that
        let chars: Vec<char> = "ls '$BRASH_T_PLACE/no".chars().collect();
        assert!(complete(&chars, chars.len(), &cwd).is_empty());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn commands_are_offered_after_a_pipe_and_the_like() {
        for typed in ["true | brash-upd", "true;brash-upd", "true && brash-upd", "echo $(brash-upd", "sudo brash-upd", "A=1 brash-upd"] {
            let chars: Vec<char> = typed.chars().collect();
            assert_eq!(complete(&chars, chars.len(), "/"), ["brash-update"], "{typed}");
        }
    }
}

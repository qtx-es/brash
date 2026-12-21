//! The arguments of programs (options, subcommands, branches, packages...), asked to what already
//! knows them: fish, or bash with bash-completion. The shell brash runs commands with stays the one
//! it is: this one is only asked.

use std::collections::HashSet;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

/// `[style] completion_from`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Source {
    /// fish if it is installed, else bash-completion
    #[default]
    Auto,
    Fish,
    Bash,
    None,
}

impl Source {
    pub fn parse(s: &str) -> Option<Source> {
        match s.to_lowercase().as_str() {
            "auto" => Some(Source::Auto),
            "fish" => Some(Source::Fish),
            "bash" => Some(Source::Bash),
            "none" | "0" => Some(Source::None),
            _ => None,
        }
    }
}

/// Something that completes a word, and what it is (only fish says).
#[derive(Debug, PartialEq)]
pub struct Candidate {
    pub word: String,
    pub note: String,
}

/// The most that are taken.
const MOST: usize = 2000;
/// (Nobody waits for it: `Tab` is asked apart, see `App::find`.)
const TIMEOUT: Duration = Duration::from_secs(5);

/// Run in bash: load the completion of the command of `$1` (a line), call it as bash would, and
/// print what it offers. `$2` is bash-completion itself.
const BASH: &str = r#"
line=$1
source "$2" >/dev/null 2>&1 || exit 0
read -ra words <<<"$line"
# bash also breaks words at `=` and `:`, which are words of their own
COMP_WORDS=()
for word in "${words[@]}"; do
    while [[ $word == *[=:]* ]]; do
        before=${word%%[=:]*}
        [[ $before ]] && COMP_WORDS+=("$before")
        COMP_WORDS+=("${word:${#before}:1}")
        word=${word:${#before}+1}
    done
    [[ $word ]] && COMP_WORDS+=("$word")
done
[[ $line == *[[:space:]] ]] && COMP_WORDS+=("")
COMP_CWORD=$((${#COMP_WORDS[@]} - 1))
((COMP_CWORD > 0)) || exit 0
COMP_LINE=$line COMP_POINT=${#line} COMP_TYPE=9 COMP_KEY=9
cmd=${COMP_WORDS[0]}
if declare -F _comp_load >/dev/null; then _comp_load "$cmd"; else __load_completion "$cmd"; fi >/dev/null 2>&1
read -ra spec <<<"$(complete -p -- "$cmd" 2>/dev/null)"
for ((i = 0; i < ${#spec[@]}; i++)); do [[ ${spec[i]} == -F ]] && func=${spec[i + 1]}; done
[[ ${func-} ]] || exit 0
cur=${COMP_WORDS[COMP_CWORD]}
[[ $cur == [=:] ]] && cur=
"$func" "$cmd" "$cur" "${COMP_WORDS[COMP_CWORD - 1]}" >/dev/null 2>&1
((${#COMPREPLY[@]})) && printf '%s\n' "${COMPREPLY[@]}"
"#;

/// `[style] completion_keep` (default 1): the fish that `Tab` asks stays for the next time.
static KEEP_FISH: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_keep_fish(on: bool) {
    KEEP_FISH.store(on, std::sync::atomic::Ordering::Relaxed);
}

fn keep_fish() -> bool {
    KEEP_FISH.load(std::sync::atomic::Ordering::Relaxed)
}

/// What the fish that stays says, if there is one to ask.
pub(crate) fn kept_fish(program: &str, line: &str, cwd: &str) -> Option<String> {
    keep_fish().then(|| crate::fish::complete(program, line, cwd, TIMEOUT)).flatten()
}

/// Something is being written: the fish that will be asked gets ready, if there is one to ask.
pub fn get_ready(source: Source) {
    static DONE: std::sync::Once = std::sync::Once::new();
    if keep_fish() {
        DONE.call_once(|| {
            let shell = crate::executor::shell();
            if shell.ends_with("/fish") {
                crate::fish::warm(shell);
            } else if matches!(source, Source::Auto | Source::Fish) && on_path("fish") {
                crate::fish::warm("fish".to_string());
            }
        });
    }
}

fn on_path(program: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(program).is_file()))
}

/// Where bash-completion is, if it is installed (`BRASH_BASH_COMPLETION` says another place).
fn bash_completion() -> Option<String> {
    if let Ok(own) = std::env::var("BRASH_BASH_COMPLETION") {
        return Path::new(&own).is_file().then_some(own);
    }
    ["/usr/share/bash-completion/bash_completion", "/usr/local/share/bash-completion/bash_completion", "/opt/homebrew/share/bash-completion/bash_completion", "/etc/bash_completion"]
        .into_iter()
        .find(|p| Path::new(p).is_file())
        .map(String::from)
}

/// What a program prints, if it ends in time.
pub(crate) fn output_of(mut command: Command, cwd: &str) -> Option<String> {
    command.current_dir(cwd).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    let (_, out) = crate::executor::output_within(&mut command, TIMEOUT)?;
    Some(String::from_utf8_lossy(&out[..out.len().min(1 << 20)]).into_owned())
}

/// The command the cursor is in: what is after the last `;`, `|` or `&` outside quotes.
pub(crate) fn last_command(line: &str) -> &str {
    let (mut from, mut quote, mut escaped) = (0, None, false);
    for (i, c) in line.char_indices() {
        // `2>&1`, `&>file`, `>|file`: redirections, not the end of a command
        let redirects = c == '&' && (line[..i].ends_with(['<', '>']) || line[i + 1..].starts_with('>')) || c == '|' && line[..i].ends_with('>');
        match (quote, c) {
            _ if escaped => escaped = false,
            (None | Some('"'), '\\') => escaped = true,
            (None, '"' | '\'') => quote = Some(c),
            (Some(q), c) if c == q => quote = None,
            (None | Some('"'), '(') if line[..i].ends_with('$') => (from, quote) = (i + 1, None),
            (None, ';' | '|' | '&' | '(' | '`' | '\n') if !redirects => from = i + 1,
            _ => {}
        }
    }
    line[from..].trim_start()
}

/// What the shells print, made ready to take the place of `word` on the line.
fn read(output: &str, word: &str, cwd: &str) -> Vec<Candidate> {
    // bash offers what comes after the `=` of `--color=au` (or after a `:`)
    let head = word.rfind(['=', ':']).map_or("", |i| &word[..=i]);
    let mut seen = HashSet::new();
    let mut found: Vec<Candidate> = output
        .lines()
        .filter_map(|line| {
            let (name, note) = line.split_once('\t').unwrap_or((line, ""));
            let name = name.trim_end_matches(' ');
            if name.is_empty() || name.chars().any(char::is_control) {
                return None;
            }
            let mut name = if name.starts_with(head) { name.to_string() } else { format!("{head}{name}") };
            let path = (!name.starts_with('-')).then(|| Path::new(cwd).join(&name));
            if path.as_ref().is_some_and(|p| p.is_dir()) && !name.ends_with('/') {
                name.push('/');
            }
            // written so that the shell reads it back (unless it comes written that way already)
            let special = |c: char| c.is_whitespace() || "\"'$&;|<>()`*?[]{}!".contains(c);
            // (the variable that a path begins with stays one)
            let kept = crate::completion::variable_at(&name).map_or(0, |(variable, _)| variable.len());
            if name[kept..].contains(special) && !name.contains('\\') {
                name = format!("{}{}", &name[..kept], crate::completion::escape_path(&name[kept..]));
            }
            let note: String = note.chars().filter(|c| !c.is_control()).collect();
            seen.insert(name.clone()).then(|| Candidate { word: name, note: note.trim().to_string() })
        })
        .take(MOST)
        .collect();
    // those that go on from the word, if any does (fish also offers what only resembles it)
    if found.iter().any(|c| c.word.starts_with(word)) {
        found.retain(|c| c.word.starts_with(word));
    }
    found
}

/// What completes `word`, the last of `line` (the line up to the cursor). Empty if nobody knows.
pub fn ask(source: Source, line: &str, word: &str, cwd: &str) -> Vec<Candidate> {
    let start = std::time::Instant::now();
    let fish = || {
        if let Some(said) = kept_fish("fish", line, cwd) {
            return Some(said);
        }
        let mut c = Command::new("fish");
        c.args(["-c", "complete -C $argv[1]", line]);
        output_of(c, cwd)
    };
    let bash = || {
        let script = bash_completion()?;
        let mut c = Command::new("bash");
        c.args(["--norc", "--noprofile", "-c", BASH, "brash-completion", last_command(line), &script]);
        output_of(c, cwd)
    };
    let output = match source {
        Source::None => None,
        Source::Fish => fish(),
        Source::Bash => bash(),
        Source::Auto if on_path("fish") => fish(),
        Source::Auto => bash(),
    };
    if output.is_some() || source != Source::None {
        crate::timings::note("tab", start.elapsed());
    }
    output.map_or_else(Vec::new, |o| read(&o, word, cwd))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(found: &[Candidate]) -> Vec<&str> {
        found.iter().map(|c| c.word.as_str()).collect()
    }

    #[test]
    fn only_the_command_the_cursor_is_in() {
        assert_eq!(last_command("a | b && git che"), "git che");
        assert_eq!(last_command("echo 'a;b' \"c|d\" e\\;f x"), "echo 'a;b' \"c|d\" e\\;f x");
        assert_eq!(last_command("ls; "), "");
        // a redirection is not the end of it, and `$(` begins another even inside quotes
        assert_eq!(last_command("make 2>&1 al"), "make 2>&1 al");
        assert_eq!(last_command("make &>log al"), "make &>log al");
        assert_eq!(last_command("make 2>&1 | gr"), "gr");
        assert_eq!(last_command("echo \"$(git che"), "git che");
    }

    #[test]
    fn what_is_printed_is_made_ready_for_the_line() {
        let d = std::env::temp_dir().join(format!("brash-external-{}", std::process::id()));
        std::fs::create_dir_all(d.join("sub dir")).unwrap();
        std::fs::write(d.join("my file"), "").unwrap();
        let cwd = d.to_string_lossy().to_string();
        let found = read("checkout\tSwitch branches\ncherry\ncherry\n\n", "che", &cwd);
        assert_eq!(words(&found), ["checkout", "cherry"]);
        assert_eq!(found[0].note, "Switch branches");
        assert_eq!(words(&read("my file\nsub dir\n", "", &cwd)), ["my\\ file", "sub\\ dir/"]);
        assert_eq!(words(&read("auto\nalways\n", "--color=a", &cwd)), ["--color=auto", "--color=always"]);
        assert_eq!(words(&read("--color=auto\n", "--color=a", &cwd)), ["--color=auto"]);
        assert_eq!(words(&read("commit \nnot-this\n", "com", &cwd)), ["commit"]);
        assert_eq!(words(&read("Makefile\n", "make", &cwd)), ["Makefile"]);
        // the variable that a path begins with stays one (fish gives it back as it was written)
        std::env::set_var("BRASH_T_READ", &cwd);
        assert_eq!(words(&read("$BRASH_T_READ/my file\n", "$BRASH_T_READ/my", "/")), ["$BRASH_T_READ/my\\ file"]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn bash_is_asked_as_it_asks_itself() {
        // a stand-in for bash-completion: the two things brash uses of it
        let d = std::env::temp_dir().join(format!("brash-bashc-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let script = d.join("bash_completion");
        std::fs::write(&script, "_mine() { COMPREPLY=(\"$1:$2:$3:$COMP_CWORD\" \"two\"); }\n_comp_load() { complete -F _mine \"$1\"; }\n").unwrap();
        let mut c = Command::new("bash");
        c.args(["--norc", "--noprofile", "-c", BASH, "brash-completion", "prog -x ab", &script.to_string_lossy()]);
        assert_eq!(output_of(c, "/").as_deref(), Some("prog:ab:-x:2\ntwo\n"));
        let mut c = Command::new("bash");
        c.args(["--norc", "--noprofile", "-c", BASH, "brash-completion", "prog --color=au", &script.to_string_lossy()]);
        assert_eq!(output_of(c, "/").as_deref(), Some("prog:au:=:3\ntwo\n"));
        let _ = std::fs::remove_dir_all(&d);
    }
}

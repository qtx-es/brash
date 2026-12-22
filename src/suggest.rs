//! After a command that failed, what you may have meant: the name of the program or subcommand
//! that was mistyped, or the same with `sudo` if it was not allowed. It is offered as the faint
//! text of the empty line: `→` takes it.

/// How many letters have to be changed, added, removed or swapped to make `a` into `b`.
fn distance(a: &[char], b: &[char]) -> usize {
    let mut d = vec![vec![0; b.len() + 1]; a.len() + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    d[0] = (0..=b.len()).collect();
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let same = (a[i - 1] != b[j - 1]) as usize;
            d[i][j] = (d[i - 1][j] + 1).min(d[i][j - 1] + 1).min(d[i - 1][j - 1] + same);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                d[i][j] = d[i][j].min(d[i - 2][j - 2] + 1);
            }
        }
    }
    d[a.len()][b.len()]
}

/// The name among `names` that `typed` was most likely meant to be. `used`: the commands of the
/// history, the newest last, to choose among those as close.
fn closest(typed: &str, names: &[String], used: &[String]) -> Option<String> {
    let t: Vec<char> = typed.chars().collect();
    if t.len() < 2 {
        return None;
    }
    // a short word may be one letter off; a longer one, two
    let most = if t.len() < 5 { 1 } else { 2 };
    let uses = |name: &str| used.iter().filter(|line| line.split_whitespace().next() == Some(name)).count();
    names
        .iter()
        .filter(|n| n.chars().count().abs_diff(t.len()) <= most && n.as_str() != typed)
        .filter_map(|n| {
            let c: Vec<char> = n.chars().collect();
            let d = distance(&t, &c);
            // the same letters in another order is a likelier slip than a letter changed
            let mut sorted = (t.clone(), c);
            sorted.0.sort_unstable();
            sorted.1.sort_unstable();
            (d <= most).then(|| (d, std::cmp::Reverse(uses(n)), sorted.0 != sorted.1, n.clone()))
        })
        .min()
        .map(|found| found.3)
}

/// What `git` or `cargo` say they think you meant.
fn from_output(output: &str) -> Option<(String, String)> {
    let mut lines = output.lines();
    // git: 'comit' is not a git command. ... The most similar command is\n\tcommit
    if let Some(wrong) = output.lines().find_map(|l| l.strip_prefix("git: '")?.split_once("' is not a git command").map(|p| p.0)) {
        lines.by_ref().find(|l| l.starts_with("The most similar command"))?;
        return Some((wrong.to_string(), lines.next()?.trim().to_string()));
    }
    // cargo: error: no such command: `biuld` ... a command with a similar name exists: `build`
    let quoted = |l: &str| l.split_once('`')?.1.split_once('`').map(|p| p.0.to_string());
    let wrong = output.lines().find(|l| l.contains("no such command")).and_then(quoted)?;
    let right = output.lines().find(|l| l.contains("similar name exists")).and_then(quoted)?;
    Some((wrong, right))
}

fn not_allowed(output: &str) -> bool {
    let output = output.to_lowercase();
    // (ssh's is about keys, which root does not have either)
    if output.contains("permission denied (publickey") {
        return false;
    }
    ["permission denied", "operation not permitted", "are you root", "must be root", "must be run as root", "requires root", "requires superuser", "unless you are root", "se necesita ser superusuario", "permiso denegado"]
        .iter()
        .any(|s| output.contains(s))
}

/// How each AI agent says to resume a session: what goes before the id.
const RESUME: &[&str] = &[
    "claude --resume ", "codex resume ", "qwen --resume ", "agy --conversation=", "gemini --resume ", "opencode -s ", "opencode --session ", "opencode2 -s ", "opencode2 --session ", "copilot --resume=",
    "cursor-agent --resume=", "cursor-agent --resume ", "kimi -r ", "droid --resume ", "amp threads continue ",
];

/// The command that a program printed to resume its session. It is only taken if it is one of
/// `RESUME` with an id that ends the line: what a program prints must not put any other command
/// on the line.
pub fn resume(output: &str) -> Option<String> {
    output.lines().rev().find_map(|line| {
        // (it may come in a box, between backticks or ending a sentence)
        let line = line.trim_end_matches(|c: char| c.is_whitespace() || "│┃|`.".contains(c));
        RESUME.iter().find_map(|start| {
            let (program, how) = start.split_once(' ')?;
            let at = line.rfind(how)?;
            let from = program_at(line[..at].strip_suffix(' ')?, program)?;
            // an id (they have digits), or a name in quotes with nothing in it that the shell would read
            let id = &line[at + how.len()..];
            let fine = match id.strip_prefix('"').and_then(|rest| rest.strip_suffix('"')) {
                Some(name) => !name.is_empty() && !name.chars().any(|c| "\"$`\\!".contains(c) || c.is_control()),
                None => !id.starts_with('-') && id.chars().any(|c| c.is_ascii_digit()) && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'),
            };
            fine.then(|| line[from..].to_string())
        })
    })
}

/// Where `program` is named in `head`, what comes before the flag that resumes: nothing but its
/// options may be in between (`claude --allow-dangerously-skip-permissions --resume …`).
fn program_at(head: &str, program: &str) -> Option<usize> {
    let apart = |c: char| c.is_whitespace() || "`:│┃|".contains(c);
    let (from, _) = head.rmatch_indices(program).find(|(i, _)| head[..*i].chars().next_back().is_none_or(apart) && head[i + program.len()..].chars().next().is_none_or(|c| c == ' '))?;
    // (a word without `-` is only the value of the option before it)
    let mut option = false;
    let fine = head[from + program.len()..].split_whitespace().all(|w| {
        let value = option && !w.starts_with('-');
        option = w.starts_with('-') && !w.contains('=');
        (value || w.starts_with('-')) && w.chars().all(|c| c.is_ascii_alphanumeric() || "-_=./:,".contains(c))
    });
    fine.then_some(from)
}

/// The command to resume (`hint`) written with the alias that was used to start the program, so
/// its options are not lost. `says`: what the alias stands for. `None` if it is not that program
/// with options only, or one of them would get in the way of resuming.
pub fn resume_with(hint: &str, alias: &str, says: &str) -> Option<String> {
    const IN_THE_WAY: &[&str] = &["--resume", "-r", "--continue", "-c", "--conversation", "--session", "-s", "--print", "-p"];
    let (program, how) = hint.split_once(' ')?;
    let mut words = says.split_whitespace().skip_while(|w| w.contains('=') && !w.starts_with('-'));
    if words.next() != Some(program) || says.contains(['|', ';', '&', '<', '>', '`', '$']) {
        return None;
    }
    let options: Vec<&str> = words.collect();
    let fine = options.first().is_none_or(|w| w.starts_with('-')) && !options.iter().any(|w| IN_THE_WAY.contains(&w.split('=').next().unwrap_or(w)));
    // what the program printed of the alias is not written twice
    let mut how: Vec<&str> = how.split_whitespace().collect();
    for (i, option) in options.iter().enumerate().filter(|(_, w)| w.starts_with('-')) {
        if let Some(at) = how.iter().position(|w| w == option) {
            let value = options.get(i + 1).filter(|v| !v.starts_with('-') && how.get(at + 1) == Some(*v));
            how.drain(at..at + 1 + usize::from(value.is_some()));
        }
    }
    fine.then(|| format!("{alias} {}", how.join(" ")))
}

/// What to offer after `command` ended with `code` having printed `output`. `names`: the commands
/// there are.
pub fn after(command: &str, code: i32, output: &str, names: &[String], used: &[String]) -> Option<String> {
    if code == 0 || code >= 128 {
        return None;
    }
    if let Some((wrong, right)) = from_output(output) {
        return Some(command.replacen(&wrong, &right, 1)).filter(|c| c != command);
    }
    let first = command.split_whitespace().next()?;
    if code == 127 {
        let name = closest(first, names, used)?;
        return Some(command.replacen(first, &name, 1));
    }
    if matches!(first, "sudo" | "doas") || !not_allowed(output) {
        return None;
    }
    // with a pipe or a redirection, all of it has to run as root
    Some(if command.contains(['|', '>', ';', '&']) {
        format!("sudo sh -c {}", crate::executor::shell_quote(command))
    } else {
        format!("sudo {command}")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names() -> Vec<String> {
        ["git", "gtk", "grep", "cargo", "ls", "systemctl", "pacman"].map(String::from).into()
    }

    #[test]
    fn how_to_resume_a_session() {
        let said = "Resume this session with:\n  claude --resume 1b2c-3d4e\n";
        assert_eq!(resume(said), Some("claude --resume 1b2c-3d4e".into()));
        assert_eq!(resume("To continue this session, run codex resume abc123"), Some("codex resume abc123".into()));
        assert_eq!(resume("To continue this session, run qwen --resume 5f-9a"), Some("qwen --resume 5f-9a".into()));
        assert_eq!(resume("Resume with -c (or command below):\nagy --conversation=77-ab\n"), Some("agy --conversation=77-ab".into()));
        assert_eq!(resume("│ opencode -s ses_01ab    │"), Some("opencode -s ses_01ab".into()));
        assert_eq!(resume("by running qwen --continue or qwen --resume."), None);
        assert_eq!(resume("run claude --resume later"), None);
        assert_eq!(resume("xclaude --resume 12"), None);
        assert_eq!(resume("claude --resume \"fix the list\""), Some("claude --resume \"fix the list\"".into()));
        assert_eq!(resume("claude --resume \"$(reboot)\""), None);
        assert_eq!(resume("claude --resume x; rm -rf /"), None);
        assert_eq!(resume("claude --resume --dangerously-skip-permissions"), None);
        assert_eq!(resume("rm -rf /"), None);
    }

    #[test]
    fn a_resume_line_with_options_before_the_flag() {
        let line = "claude --allow-dangerously-skip-permissions --resume 73f8e2c6-26";
        assert_eq!(resume(&format!("Resume this session with:\n{line}")).as_deref(), Some(line));
        assert_eq!(resume("qwen -y --model a/b --resume 12").as_deref(), Some("qwen -y --model a/b --resume 12"));
        assert_eq!(resume("claude can --resume 12"), None);
        assert_eq!(resume("claude --x $(rm) --resume 12"), None);
        assert_eq!(resume_with(line, "claude!", "claude --allow-dangerously-skip-permissions").as_deref(), Some("claude! --resume 73f8e2c6-26"));
        assert_eq!(resume_with("claude --model opus --resume 12", "cc", "claude --model opus").as_deref(), Some("cc --resume 12"));
        assert_eq!(resume_with("claude --verbose --resume 12", "cc", "claude").as_deref(), Some("cc --verbose --resume 12"));
    }

    #[test]
    fn resumed_with_the_alias_that_started_it() {
        let t = |says| resume_with("claude --resume 12", "cc", says);
        assert_eq!(t("claude --dangerously-skip-permissions --model opus"), Some("cc --resume 12".into()));
        assert_eq!(t("IS_SANDBOX=1 claude"), Some("cc --resume 12".into()));
        assert_eq!(t("claude --continue"), None);
        assert_eq!(t("claude mcp list"), None);
        assert_eq!(t("claude; rm x"), None);
        assert_eq!(t("qwen"), None);
    }

    #[test]
    fn a_mistyped_program() {
        let t = |c| after(c, 127, "", &names(), &[]);
        assert_eq!(t("gti status"), Some("git status".into()));
        assert_eq!(t("grpe -r gti"), Some("grep -r gti".into()));
        assert_eq!(t("systemclt status"), Some("systemctl status".into()));
        assert_eq!(t("xyzzy"), None);
        assert_eq!(t("q"), None);
    }

    #[test]
    fn what_git_and_cargo_say() {
        let git = "git: 'comit' is not a git command. See 'git --help'.\n\nThe most similar command is\n\tcommit";
        assert_eq!(after("git comit -m x", 1, git, &names(), &[]), Some("git commit -m x".into()));
        let cargo = "error: no such command: `biuld`\n\nhelp: a command with a similar name exists: `build`";
        assert_eq!(after("cargo biuld", 101, cargo, &names(), &[]), Some("cargo build".into()));
    }

    #[test]
    fn what_was_not_allowed() {
        let t = |c, out| after(c, 1, out, &names(), &[]);
        assert_eq!(t("pacman -Syu", "error: you cannot perform this operation unless you are root."), Some("sudo pacman -Syu".into()));
        assert_eq!(t("echo 1 > /etc/x", "bash: /etc/x: Permission denied"), Some("sudo sh -c 'echo 1 > /etc/x'".into()));
        assert_eq!(t("sudo ls /x", "Permission denied"), None);
        assert_eq!(t("ssh h", "me@h: Permission denied (publickey)."), None);
        assert_eq!(t("ls /nope", "No such file or directory"), None);
        assert_eq!(after("ls", 0, "permission denied", &names(), &[]), None);
    }
}

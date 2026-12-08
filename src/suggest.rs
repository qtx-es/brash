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

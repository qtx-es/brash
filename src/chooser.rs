//! `Tab` where a branch, a process or a container goes: a list of them with what is known of each,
//! to find by any of it.

use std::process::Command;

#[derive(Debug, PartialEq)]
pub enum Kind {
    Branch,
    Process,
    /// `all`: also those that are not running
    Container { program: &'static str, all: bool },
}

/// What goes after `before` (the line up to the word being written), if it is one of these.
pub fn kind(before: &str) -> Option<Kind> {
    let words = crate::explain::words(before);
    let (program, rest) = words.split_first()?;
    // the words after the subcommand that are not options
    let given = |rest: &[&str]| rest.iter().any(|w| !w.starts_with('-'));
    match *program {
        "kill" if !rest.iter().any(|w| matches!(*w, "-l" | "-L") || w.starts_with('%')) && rest.last() != Some(&"-s") => Some(Kind::Process),
        "git" => {
            let (sub, rest) = rest.split_first()?;
            // (a new branch has a name of its own, and after `--` come files)
            if rest.iter().any(|w| matches!(*w, "-c" | "-C" | "-b" | "-B" | "--")) {
                return None;
            }
            match *sub {
                "switch" | "checkout" | "merge" | "rebase" if !given(rest) => Some(Kind::Branch),
                "branch" if rest.iter().any(|w| matches!(*w, "-d" | "-D" | "--delete")) => Some(Kind::Branch),
                _ => None,
            }
        }
        "docker" | "podman" => {
            let program = if *program == "docker" { "docker" } else { "podman" };
            let (sub, rest) = rest.split_first()?;
            match *sub {
                "exec" | "attach" if !given(rest) => Some(Kind::Container { program, all: false }),
                "stop" | "restart" | "kill" => Some(Kind::Container { program, all: false }),
                "logs" | "inspect" if !given(rest) => Some(Kind::Container { program, all: true }),
                "rm" | "start" => Some(Kind::Container { program, all: true }),
                _ => None,
            }
        }
        _ => None,
    }
}

/// What there is, each as what goes on the line and what is known of it.
pub fn list(kind: &Kind, cwd: &str) -> Vec<(String, String)> {
    let command = match kind {
        Kind::Branch => {
            let mut c = Command::new("git");
            c.args(["for-each-ref", "--sort=-committerdate", "--format=%(HEAD)\t%(refname:short)\t%(committerdate:relative)\t%(subject)", "refs/heads", "refs/remotes"]);
            c
        }
        Kind::Process => {
            let mut c = Command::new("ps");
            c.args(["x", "-o", "pid=,pcpu=,etime=,args="]);
            c
        }
        Kind::Container { program, all } => {
            let mut c = Command::new(program);
            c.args(["ps", "--format", "{{.Names}}\t{{.Image}}\t{{.Status}}"]);
            if *all {
                c.arg("-a");
            }
            c
        }
    };
    let Some(output) = crate::external::output_of(command, cwd) else { return Vec::new() };
    read(kind, &output, std::process::id())
}

fn read(kind: &Kind, output: &str, own: u32) -> Vec<(String, String)> {
    let clean = |s: &str| s.chars().filter(|c| !c.is_control()).collect::<String>();
    output
        .lines()
        .filter_map(|line| match kind {
            Kind::Branch => {
                let mut f = line.splitn(4, '\t');
                let (head, name, when, subject) = (f.next()?, f.next()?, f.next()?, f.next().unwrap_or(""));
                // (not the one you are on, nor the `HEAD` of a remote)
                (head != "*" && !name.is_empty() && !name.ends_with("/HEAD") && name.chars().all(|c| !c.is_whitespace())).then(|| (name.to_string(), clean(&format!("{when} · {subject}"))))
            }
            Kind::Process => {
                let mut f = line.split_whitespace();
                let (pid, cpu, time) = (f.next()?, f.next()?, f.next()?);
                let args = f.collect::<Vec<_>>().join(" ");
                // (not brash itself, nor the `ps` that was asked)
                (pid.parse::<u32>().ok()? != own && !args.starts_with("ps x -o")).then(|| (pid.to_string(), clean(&format!("{cpu:>5}% {time:>8}  {args}"))))
            }
            Kind::Container { .. } => {
                let mut f = line.split('\t');
                let name = f.next().filter(|n| !n.is_empty())?;
                Some((clean(name), clean(&f.collect::<Vec<_>>().join(" · "))))
            }
        })
        .take(1000)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn where_each_goes() {
        for line in ["git switch ", "git checkout ", "ls && git merge --no-ff ", "git branch -d "] {
            assert_eq!(kind(line), Some(Kind::Branch), "{line}");
        }
        assert_eq!(kind("kill -9 "), Some(Kind::Process));
        assert_eq!(kind("sudo kill "), Some(Kind::Process));
        assert_eq!(kind("docker exec -it "), Some(Kind::Container { program: "docker", all: false }));
        assert_eq!(kind("podman rm a "), Some(Kind::Container { program: "podman", all: true }));
        for line in ["git switch -c ", "git checkout main ", "git checkout -- ", "git add ", "docker exec -it web ", "kill -s ", "kill %", "ls ", ""] {
            assert_eq!(kind(line), None, "{line}");
        }
    }

    #[test]
    fn what_there_is() {
        let branches = "*\tmain\t2 days ago\tone\n \tfeature/x\t1 hour ago\ttwo\n \torigin/HEAD\tx\ty\n";
        assert_eq!(read(&Kind::Branch, branches, 1), [("feature/x".to_string(), "1 hour ago · two".to_string())]);
        let ps = "    7  0.0 01:02 vim a b\n   1 0 0 me\n";
        assert_eq!(read(&Kind::Process, ps, 1), [("7".to_string(), "  0.0%    01:02  vim a b".to_string())]);
        let docker = "web\tnginx\tUp 2 hours\n";
        assert_eq!(read(&Kind::Container { program: "docker", all: false }, docker, 1), [("web".to_string(), "nginx · Up 2 hours".to_string())]);
    }
}

/// The environment variables as `(` + `$NAME`, what they hold)`, by name. What looks like a
/// secret is not shown.
pub fn variables() -> Vec<(String, String)> {
    let mut all: Vec<(String, String)> = std::env::vars().filter(|(k, _)| !k.is_empty() && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')).collect();
    all.sort();
    all.into_iter().map(|(name, value)| (format!("${name}"), shown_value(&name, &value))).collect()
}

fn shown_value(name: &str, value: &str) -> String {
    let upper = name.to_ascii_uppercase();
    let by_name = ["TOKEN", "SECRET", "PASSWORD", "PASSWD", "PASS", "CREDENTIAL", "AUTH", "COOKIE", "PRIVATE", "API_KEY", "APIKEY", "ACCESS_KEY"].iter().any(|w| upper.contains(w));
    let mut hider = crate::secrets::Hider::new(true);
    hider.text(&format!("{name}={value}"));
    if by_name || hider.hidden > 0 {
        return "••••••".to_string();
    }
    let one: String = value.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    if one.chars().count() > 70 {
        one.chars().take(69).collect::<String>() + "…"
    } else {
        one
    }
}

#[cfg(test)]
mod variables_tests {
    use super::*;

    #[test]
    fn secrets_are_not_shown() {
        assert_eq!(shown_value("GITHUB_TOKEN", "abc"), "••••••");
        assert_eq!(shown_value("DB_PASSWORD", "x"), "••••••");
        assert_eq!(shown_value("HOME", "/home/me"), "/home/me");
        assert_eq!(shown_value("LONG", &"a".repeat(100)).chars().count(), 70);
        assert_eq!(shown_value("MULTI", "a\nb"), "a b");
    }

    #[test]
    fn they_are_listed_by_name() {
        std::env::set_var("BRASH_TEST_VARIABLE", "yes");
        let all = variables();
        assert!(all.contains(&("$BRASH_TEST_VARIABLE".to_string(), "yes".to_string())));
        assert!(all.windows(2).all(|w| w[0].0 <= w[1].0));
    }
}

//! `Alt+H`: what each option on the line does, as the manual of the program says, or else its
//! `--help`.

use std::process::Command;

/// An option: its names (`-x`, `--extract`) and what it does.
#[derive(Debug, PartialEq)]
struct Opt {
    names: Vec<String>,
    does: String,
}

#[derive(Debug)]
pub struct Explain {
    /// what was explained: the program, and its subcommand if it has them
    pub of: String,
    options: Vec<Opt>,
}

/// Programs whose subcommands have options of their own.
const WITH_SUBCOMMANDS: &[&str] = &["git", "docker", "podman", "cargo", "kubectl", "systemctl", "npm", "pip", "apt", "gh", "go"];

/// Never run, not even to ask them for help.
const NOT_RUN: &[&str] = &["reboot", "shutdown", "halt", "poweroff", "init", "telinit"];

/// The words of the command the end of `line` is in, without `sudo` and the like.
pub fn words(line: &str) -> Vec<&str> {
    let command = line.rsplit([';', '|', '&', '\n']).next().unwrap_or(line);
    command.split_whitespace().skip_while(|w| matches!(*w, "sudo" | "doas" | "env" | "time" | "nice" | "nohup") || w.contains('=')).collect()
}

/// The program of the line, and its subcommand if it is one of those that have them.
pub fn subject(line: &str) -> Option<(String, Option<String>)> {
    let words = words(line);
    let program = *words.first()?;
    let sub = words.get(1).filter(|w| WITH_SUBCOMMANDS.contains(&program) && w.chars().next().is_some_and(char::is_alphabetic));
    Some((program.to_string(), sub.map(|s| s.to_string())))
}

/// Without the escape sequences and the over-strikes of a manual.
fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            '\u{8}' => {
                out.pop();
            }
            '\u{1b}' => match chars.next() {
                // colors: up to the letter that ends them
                Some('[') => {
                    for c in chars.by_ref() {
                        if c.is_ascii_alphabetic() {
                            break;
                        }
                    }
                }
                // links (GNU's help has them): up to BEL or `ESC \`
                Some(']') => {
                    while let Some(c) = chars.next() {
                        if c == '\u{7}' || (c == '\u{1b}' && chars.next().is_some()) {
                            break;
                        }
                    }
                }
                _ => {}
            },
            c => out.push(c),
        }
    }
    out.replace('\t', "        ")
}

fn indent(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// The options a manual or a `--help` lists.
fn options(text: &str) -> Vec<Opt> {
    let text = plain(text);
    let lines: Vec<&str> = text.lines().collect();
    let mut out: Vec<Opt> = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if !trimmed.starts_with('-') || indent(line) > 12 {
            continue;
        }
        let (flags, said) = trimmed.split_once("  ").unwrap_or((trimmed, ""));
        let names: Vec<String> = flags
            // (git's `--[no-]amend` is `--amend`)
            .replace("[no-]", "")
            .split([' ', ',', '|'])
            .filter(|w| w.starts_with('-'))
            .map(|w| w.split(['=', '[', '<', '(']).next().unwrap_or(w).to_string())
            .filter(|w| w.len() > 1 && w != "--")
            .collect();
        if names.is_empty() {
            continue;
        }
        let mut does = said.trim().to_string();
        if does.is_empty() {
            // it is on the lines under, further in
            does = lines[i + 1..]
                .iter()
                .take_while(|l| !l.trim().is_empty() && indent(l) > indent(line) && !l.trim().starts_with('-'))
                .take(2)
                .map(|l| l.trim())
                .collect::<Vec<_>>()
                .join(" ");
        }
        if !does.is_empty() && !out.iter().any(|o| o.names == names) {
            out.push(Opt { names, does });
        }
    }
    out
}

/// Where the programs of the system are: only these are run to ask for their help (a script of
/// your own might not know `--help`, and do its work).
fn of_the_system(program: &str) -> bool {
    if program.contains('/') || NOT_RUN.contains(&program) {
        return false;
    }
    let found = std::env::var_os("PATH").and_then(|p| std::env::split_paths(&p).map(|d| d.join(program)).find(|f| f.is_file()));
    let cargo = dirs::home_dir().map(|h| h.join(".cargo/bin"));
    found.is_some_and(|f| ["/usr", "/bin", "/sbin", "/opt", "/nix", "/home/linuxbrew"].iter().any(|d| f.starts_with(d)) || cargo.is_some_and(|c| f.starts_with(c)))
}

impl Explain {
    /// Ask about the program of `line`.
    pub fn new(line: &str, cwd: &str) -> Result<Explain, String> {
        let (program, sub) = subject(line).ok_or("write a command first")?;
        if !program.chars().all(|c| c.is_ascii_alphanumeric() || "-_.+/".contains(c)) {
            return Err(format!("nothing is known of {program}"));
        }
        let manual = |page: &str| {
            let mut c = Command::new("man");
            c.args(["-P", "cat", "--", page]).env("MANWIDTH", "200").env("MANPAGER", "cat").env("PAGER", "cat");
            crate::external::output_of(c, cwd).map(|t| options(&t)).filter(|o| !o.is_empty())
        };
        let help = |sub: Option<&str>| {
            if !of_the_system(&program) {
                return None;
            }
            let mut c = Command::new("sh");
            // (some write their help to the error output)
            c.args(["-c", "exec \"$@\" 2>&1", "sh", &program]).env("PAGER", "cat").env("GIT_PAGER", "cat");
            // (`git commit --help` would open the manual)
            c.args(sub).arg(if program == "git" && sub.is_some() { "-h" } else { "--help" });
            crate::external::output_of(c, cwd).map(|t| options(&t)).filter(|o| !o.is_empty())
        };
        let of_sub = sub.as_deref().and_then(|s| manual(&format!("{program}-{s}")).or_else(|| help(Some(s))).map(|o| (format!("{program} {s}"), o)));
        let (of, options) = match of_sub {
            Some(found) => found,
            None => (program.clone(), manual(&program).or_else(|| help(None)).ok_or_else(|| format!("{program} says nothing of its options"))?),
        };
        Ok(Explain { of, options })
    }

    fn find(&self, name: &str) -> Option<&Opt> {
        self.options.iter().find(|o| o.names.iter().any(|n| n == name))
    }

    /// What to show for `line`: each option written on it and what it does; while one is being
    /// written, those that begin like it; with none, the first ones.
    pub fn rows(&self, line: &str) -> Vec<(String, String)> {
        let words = words(line);
        let skip = 1 + self.of.contains(' ') as usize;
        let entry = |o: &Opt| (o.names.join(", "), o.does.clone());
        let writing = words.last().filter(|w| !line.ends_with(' ') && w.starts_with('-') && words.len() > skip);
        let mut out: Vec<(String, String)> = Vec::new();
        for (k, word) in words.iter().enumerate().skip(skip) {
            let word = word.split('=').next().unwrap_or(word);
            // (`tar xzf`: its first word are options without the dash)
            let bare_tar = k == 1 && self.of == "tar" && !word.starts_with('-');
            if !word.starts_with('-') && !bare_tar {
                continue;
            }
            if let Some(o) = self.find(word) {
                out.push(entry(o));
            } else if !word.starts_with("--") {
                // `-xzf`: one by one
                for c in word.trim_start_matches('-').chars().filter(char::is_ascii_alphanumeric) {
                    let name = format!("-{c}");
                    match self.find(&name) {
                        Some(o) => out.push(entry(o)),
                        None => out.push((name, "(not in its help)".to_string())),
                    }
                }
            } else if writing != Some(&word) {
                out.push((word.to_string(), "(not in its help)".to_string()));
            }
        }
        if let Some(begun) = writing.filter(|w| self.find(w).is_none() && (w.starts_with("--") || w.len() == 1)) {
            out.retain(|r| r.0 != *begun);
            out.extend(self.options.iter().filter(|o| o.names.iter().any(|n| n.starts_with(begun))).map(entry));
        }
        if out.is_empty() {
            out = self.options.iter().map(entry).collect();
        }
        out.dedup();
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HELP: &str = "Usage: tar [OPTION...]\n\n  -x, --extract, --get       extract files\n  -z, --gzip\n                             filter through gzip\n  -f, --file=ARCHIVE         use archive file\n      --verify               check it\n -- end\n";

    #[test]
    fn the_options_of_a_help_and_of_a_manual() {
        let o = options(HELP);
        assert_eq!(o.len(), 4);
        assert_eq!((o[1].names.join(" "), o[1].does.as_str()), ("-z --gzip".to_string(), "filter through gzip"));
        assert_eq!(o[2].names, ["-f", "--file"]);
        let man = options("       -\u{8}-a\u{8}al\u{8}ll\u{8}l\n              Do not ignore entries.\n");
        assert_eq!(man[0].does, "Do not ignore entries.");
        let linked = options("  \u{1b}]8;;https://x.org/sort-r\u{1b}\\\u{1b}[1m-r, --reverse\u{1b}[0m\u{1b}]8;;\u{7}\n         reverse the result\n");
        assert_eq!((linked[0].names.join(" "), linked[0].does.as_str()), ("-r --reverse".to_string(), "reverse the result"));
    }

    #[test]
    fn what_is_on_the_line_is_explained() {
        let e = Explain { of: "tar".into(), options: options(HELP) };
        let names = |line: &str| e.rows(line).into_iter().map(|r| r.0).collect::<Vec<_>>();
        assert_eq!(names("sudo tar -xzf a.tgz"), ["-x, --extract, --get", "-z, --gzip", "-f, --file"]);
        assert_eq!(names("tar xf a.tar"), ["-x, --extract, --get", "-f, --file"]);
        assert_eq!(names("tar -q "), ["-q"]);
        assert_eq!(names("tar --ver"), ["--verify"]);
        assert_eq!(names("tar ").len(), 4);
        assert_eq!(subject("ls | git commit -m x"), Some(("git".into(), Some("commit".into()))));
        assert_eq!(subject("FOO=1 tar -x"), Some(("tar".into(), None)));
    }

    #[test]
    fn the_help_of_git() {
        let e = Explain { of: "git commit".into(), options: options("    -m, --[no-]message <message>\n                          commit message\n    --[no-]amend          amend previous commit\n") };
        assert_eq!(e.rows("git commit --am"), [("--amend".to_string(), "amend previous commit".to_string())]);
        assert_eq!(e.rows("git commit -m x")[0].0, "-m, --message");
    }

    #[test]
    fn a_script_of_your_own_is_not_run() {
        assert!(!of_the_system("./x"));
        assert!(!of_the_system("reboot"));
        assert!(!of_the_system("no-such-program-at-all"));
    }
}

//! The hosts `Tab` offers after `ssh`, `scp`, `sftp`, `rsync` and `mosh`: those of
//! `~/.ssh/config` (with their user and port) and of `~/.ssh/known_hosts`.

/// The programs that take a host, and whether they write it as `host:path` (`true`) or alone.
const PROGRAMS: &[(&str, bool)] = &[("ssh", false), ("mosh", false), ("sftp", false), ("ssh-copy-id", false), ("scp", true), ("rsync", true)];

/// Options of these programs that take the word after them: what follows is not a host.
const WITH_VALUE: &[&str] = &["-i", "-p", "-P", "-l", "-o", "-F", "-J", "-L", "-R", "-D", "-b", "-c", "-e", "-m", "-O", "-S", "-w", "-W", "-E", "-B", "-I", "-Q", "-s", "-t", "-u", "--rsh", "--port", "--exclude", "--include"];

/// The names of `Host` lines of an ssh config file, each with what is known of it
/// (`user@host:port`). Patterns (`*`, `?`, `!`) are not hosts.
pub fn parse_config(text: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut current: Vec<usize> = Vec::new();
    let mut details: Vec<(Option<String>, Option<String>, Option<String>)> = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, value) = match line.split_once(|c: char| c.is_whitespace() || c == '=') {
            Some((k, v)) => (k.to_ascii_lowercase(), v.trim().trim_start_matches('=').trim().trim_matches('"').to_string()),
            None => continue,
        };
        match key.as_str() {
            "host" => {
                current.clear();
                for name in value.split_whitespace() {
                    if name.contains(['*', '?', '!']) || out.iter().any(|(n, _)| n == name) {
                        continue;
                    }
                    current.push(out.len());
                    out.push((name.to_string(), String::new()));
                    details.push((None, None, None));
                }
            }
            "match" => current.clear(),
            "hostname" => current.iter().for_each(|&i| details[i].0 = Some(value.clone())),
            "user" => current.iter().for_each(|&i| details[i].1 = Some(value.clone())),
            "port" => current.iter().for_each(|&i| details[i].2 = Some(value.clone())),
            _ => {}
        }
    }
    for (i, (host, user, port)) in details.into_iter().enumerate() {
        let mut about = String::new();
        if let Some(u) = user {
            about.push_str(&u);
            about.push('@');
        }
        about.push_str(&host.unwrap_or_else(|| out[i].0.clone()));
        if let Some(p) = port {
            about.push(':');
            about.push_str(&p);
        }
        out[i].1 = about;
    }
    out
}

/// The hosts of a `known_hosts` file (the hashed ones cannot be read).
pub fn parse_known_hosts(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in text.lines() {
        let first = line.split_whitespace().next().unwrap_or("");
        if first.is_empty() || first.starts_with(['#', '|', '@']) {
            continue;
        }
        for name in first.split(',') {
            // `[host]:port`
            let name = name.strip_prefix('[').and_then(|n| n.split_once(']')).map_or(name, |(h, _)| h);
            if !name.is_empty() && !name.contains(['*', '?', '!']) && !out.iter().any(|n| n == name) {
                out.push(name.to_string());
            }
        }
    }
    out
}

/// The host a command of the history connected to, without its `user@`.
fn host_of(command: &str) -> Option<String> {
    let words: Vec<&str> = command.split_whitespace().collect();
    let program = words.first()?.rsplit('/').next()?;
    let &(_, with_colon) = PROGRAMS.iter().find(|(p, _)| *p == program)?;
    let mut skip = false;
    for w in &words[1..] {
        if skip {
            skip = false;
        } else if WITH_VALUE.contains(w) {
            skip = true;
        } else if with_colon {
            // `host:path`, not a path of the disk
            if let Some((host, _)) = w.split_once(':').filter(|(h, _)| !h.is_empty() && !h.contains('/') && !h.starts_with(['.', '~', '-'])) {
                return Some(host.rsplit('@').next()?.to_string());
            }
        } else if !w.starts_with('-') {
            return Some(w.rsplit('@').next()?.to_string());
        }
    }
    None
}

/// When each host was last connected to, from the runs of the history (seconds since 1970).
pub fn last_used(runs: &[crate::recall::Run]) -> std::collections::HashMap<String, u64> {
    let mut out = std::collections::HashMap::new();
    for r in runs.iter().filter(|r| r.code == 0 || r.code == 255 || r.code == 1) {
        if let Some(host) = host_of(&r.command) {
            let at = out.entry(host).or_insert(0);
            *at = (*at).max(r.at);
        }
    }
    out
}

/// `3h ago`, `2d ago`.
fn ago(seconds: u64) -> String {
    match seconds {
        0..=59 => "just now".to_string(),
        60..=3599 => format!("{}m ago", seconds / 60),
        3600..=86399 => format!("{}h ago", seconds / 3600),
        _ => format!("{}d ago", seconds / 86400),
    }
}

/// The hosts that were used, the latest first, and then the rest as they were; what was used says when.
pub fn by_use(hosts: Vec<(String, String)>, used: &std::collections::HashMap<String, u64>, now: u64) -> Vec<(String, String)> {
    let mut hosts: Vec<(String, String)> = hosts
        .into_iter()
        .map(|(name, about)| match used.get(&name).filter(|&&at| at > 0) {
            Some(&at) => {
                let when = ago(now.saturating_sub(at));
                (name, if about.is_empty() { when } else { format!("{about} · {when}") })
            }
            None => (name, about),
        })
        .collect();
    hosts.sort_by_key(|(name, _)| std::cmp::Reverse(used.get(name).copied().unwrap_or(0)));
    hosts
}

/// All the hosts: the ones used first (the latest first), then the config, then the ones known.
pub fn known() -> Vec<(String, String)> {
    let runs: Vec<crate::recall::Run> = crate::history::Store::new(None, None).meta().load().iter().filter_map(|l| crate::recall::Run::parse(l)).collect();
    by_use(known_unsorted(), &last_used(&runs), crate::recall::now())
}

fn known_unsorted() -> Vec<(String, String)> {
    let Some(home) = std::env::var_os("HOME") else { return Vec::new() };
    let ssh = std::path::Path::new(&home).join(".ssh");
    let mut hosts = std::fs::read_to_string(ssh.join("config")).map(|t| parse_config(&t)).unwrap_or_default();
    if let Ok(text) = std::fs::read_to_string(ssh.join("known_hosts")) {
        for name in parse_known_hosts(&text) {
            if !hosts.iter().any(|(n, _)| *n == name) {
                hosts.push((name, "known".to_string()));
            }
        }
    }
    hosts.truncate(1000);
    hosts
}

/// If the word at the end of `line` (up to the cursor) is a host: how it is completed
/// (`true`: with a `:` after it, the way `scp` and `rsync` write the host of a path).
pub fn wanted(line: &str) -> Option<bool> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let typing = !line.ends_with(char::is_whitespace);
    let program = words.first()?.rsplit('/').next()?;
    let &(_, with_colon) = PROGRAMS.iter().find(|(p, _)| *p == program)?;
    let word = if typing { words.last().copied().filter(|_| words.len() > 1)? } else { "" };
    let before = &words[1..words.len() - usize::from(typing)];
    // the value of an option is no host
    if before.last().is_some_and(|w| WITH_VALUE.contains(w)) {
        return None;
    }
    let mut free = 0;
    let mut skip = false;
    for w in before {
        if skip {
            skip = false;
        } else if WITH_VALUE.contains(w) {
            skip = true;
        } else if !w.starts_with('-') {
            free += 1;
        }
    }
    if word.starts_with('-') {
        return None;
    }
    if with_colon {
        // what has a path in it is a file
        if word.contains(['/', ':']) || word.starts_with(['.', '~']) {
            return None;
        }
    } else if free > 0 {
        return None; // what comes after the host is the command to run there
    }
    Some(with_colon)
}

/// What completes `word` (which may begin with `user@`) among `hosts`.
pub fn candidates(word: &str, with_colon: bool, hosts: &[(String, String)]) -> Vec<(String, String)> {
    let (user, part) = word.rsplit_once('@').map_or(("", word), |(u, h)| (&word[..u.len() + 1], h));
    let part = part.to_lowercase();
    hosts
        .iter()
        .filter(|(name, _)| name.to_lowercase().starts_with(&part))
        .map(|(name, about)| (format!("{user}{name}{}", if with_colon { ":" } else { "" }), about.clone()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONFIG: &str = "# mine\nHost web db\n    HostName 10.0.0.5\n    User deploy\n    Port 2222\n\nHost *\n    ForwardAgent yes\nHost github.com\n  User git\nHost bastion-*\nMatch host x\n  User nobody\n";

    #[test]
    fn the_config_gives_hosts_with_what_is_known_of_them() {
        let h = parse_config(CONFIG);
        assert_eq!(h, vec![("web".to_string(), "deploy@10.0.0.5:2222".to_string()), ("db".to_string(), "deploy@10.0.0.5:2222".to_string()), ("github.com".to_string(), "git@github.com".to_string())]);
    }

    #[test]
    fn the_hosts_used_go_first_and_say_when() {
        let run = |at, command: &str| crate::recall::Run { at, code: 0, ms: 1, branch: String::new(), cwd: "/".into(), command: command.into() };
        let runs = [run(100, "ssh -p 2222 deploy@db uptime"), run(500, "scp file.txt web:/tmp/"), run(300, "ssh web"), run(50, "ls web"), run(60, "scp ./a:b c")];
        let used = last_used(&runs);
        assert_eq!(used.get("db"), Some(&100));
        assert_eq!(used.get("web"), Some(&500));
        assert_eq!(used.len(), 2);
        let hosts = vec![("a".to_string(), "known".to_string()), ("db".to_string(), "deploy@10.0.0.5:2222".to_string()), ("web".to_string(), String::new())];
        let sorted = by_use(hosts, &used, 500 + 2 * 86400);
        assert_eq!(sorted[0], ("web".to_string(), "2d ago".to_string()));
        assert_eq!(sorted[1].0, "db");
        assert!(sorted[1].1.ends_with("· 2d ago"), "{:?}", sorted[1]);
        assert_eq!(sorted[2], ("a".to_string(), "known".to_string()));
    }

    #[test]
    fn known_hosts_without_the_hashed_ones() {
        let t = "|1|abc=|def= ssh-rsa AAA\nexample.com,93.184.216.34 ssh-ed25519 AAA\n[host.lan]:2200 ssh-rsa AAA\n@cert-authority *.x ssh-rsa A\n# c\n";
        assert_eq!(parse_known_hosts(t), vec!["example.com", "93.184.216.34", "host.lan"]);
    }

    #[test]
    fn where_a_host_is_expected() {
        assert_eq!(wanted("ssh "), Some(false));
        assert_eq!(wanted("ssh we"), Some(false));
        assert_eq!(wanted("ssh -p 22 we"), Some(false));
        assert_eq!(wanted("ssh -i "), None); // a key file
        assert_eq!(wanted("ssh -i key we"), Some(false));
        assert_eq!(wanted("ssh web ls "), None); // the command that runs there
        assert_eq!(wanted("ssh -"), None);
        assert_eq!(wanted("ls we"), None);
        assert_eq!(wanted("ssh"), None);
        assert_eq!(wanted("/usr/bin/ssh we"), Some(false));
        assert_eq!(wanted("scp file we"), Some(true));
        assert_eq!(wanted("scp file ./we"), None);
        assert_eq!(wanted("scp web:/tmp/a we"), Some(true));
        assert_eq!(wanted("scp web:/tm"), None);
        assert_eq!(wanted("rsync -avz src/ "), Some(true));
    }

    #[test]
    fn what_completes_the_word() {
        let hosts = vec![("web".to_string(), "deploy@web".to_string()), ("Wiki".to_string(), "known".to_string()), ("db".to_string(), "known".to_string())];
        let names = |w: &str, colon: bool| candidates(w, colon, &hosts).into_iter().map(|c| c.0).collect::<Vec<_>>();
        assert_eq!(names("w", false), vec!["web", "Wiki"]);
        assert_eq!(names("root@w", false), vec!["root@web", "root@Wiki"]);
        assert_eq!(names("d", true), vec!["db:"]);
        assert_eq!(names("", false).len(), 3);
        assert!(names("zz", false).is_empty());
    }
}

use std::path::Path;

/// What follows a `cd` in `cd dir && command` or `cd dir; command`.
pub struct Then {
    /// the rest of the line, to be run by the shell in the new directory
    pub rest: String,
    /// `&&`: only if the `cd` worked; `;`: whatever happened to it
    pub only_if_ok: bool,
}

pub enum BuiltinResult {
    Cwd { new_cwd: String, error: Option<String>, then: Option<Then> },
    Exit(i32),
    Clear,
    /// `export` / `unset` / `NAME=value` applied to brash's own environment.
    Env { error: Option<String>, output: Vec<String> },
    None,
}

/// Split `cd ARGS && REST` / `cd ARGS ; REST` at the first `&&` or `;` that is not quoted:
/// `(cd ARGS, only_if_ok, REST)`. None if the line has no such separator before anything else
/// the shell must deal with (a pipe, `&`, a redirection, `$(...)`, a backquote, a newline).
fn split_chain(cmd: &str) -> Option<(&str, bool, &str)> {
    let b = cmd.as_bytes();
    let mut i = 0;
    let mut quote: Option<u8> = None;
    while i < b.len() {
        let c = b[i];
        match quote {
            Some(q) => {
                if c == b'\\' && q == b'"' {
                    i += 1; // an escaped character inside double quotes
                } else if c == q {
                    quote = None;
                } else if q == b'"' && (c == b'`' || (c == b'$' && b.get(i + 1) == Some(&b'('))) {
                    return None;
                }
            }
            None => match c {
                b'\'' | b'"' => quote = Some(c),
                b'\\' => i += 1,
                b'&' if b.get(i + 1) == Some(&b'&') => return Some((&cmd[..i], true, &cmd[i + 2..])),
                b';' => return Some((&cmd[..i], false, &cmd[i + 1..])),
                b'|' | b'&' | b'<' | b'>' | b'`' | b'\n' | b'(' | b')' => return None,
                b'$' if b.get(i + 1) == Some(&b'(') => return None,
                _ => {}
            },
        }
        i += 1;
    }
    None
}

/// `cd`, `exit`, `clear`, `export`...: what brash does itself. `oldpwd` is where `cd -` goes.
pub fn handle_builtin(command: &str, cwd: &str, oldpwd: Option<&str>) -> BuiltinResult {
    if let Some(r) = handle_env(command) {
        return r;
    }
    let first = command.split_whitespace().next().unwrap_or("");
    if first == "cd" {
        // `cd dir && command`: change directory here, and let the shell run the rest there
        let (head, then) = match split_chain(command) {
            Some((head, only_if_ok, rest)) if !rest.trim().is_empty() => {
                (head, Some(Then { rest: rest.trim().to_string(), only_if_ok }))
            }
            Some((head, _, _)) => (head, None),
            None => (command, None),
        };
        // quotes, escapes and $VAR in the directory; anything else (`cd $(pwd)`, `cd x | y`) is
        // not for us: the shell runs it (the directory will not change, but nothing is lost)
        let Some(words) = split_words(head) else { return BuiltinResult::None };
        return cd(&words[1..], cwd, oldpwd, then);
    }
    let parts: Vec<&str> = command.split_whitespace().collect();
    let cmd = match parts.first() {
        Some(c) => *c,
        None => return BuiltinResult::None,
    };

    match cmd {
        "exit" | "quit" => {
            let code = parts.get(1).and_then(|s| s.parse::<i32>().ok()).unwrap_or(0);
            BuiltinResult::Exit(code)
        }
        "clear" => BuiltinResult::Clear,
        _ => BuiltinResult::None,
    }
}

fn cd(args: &[String], cwd: &str, oldpwd: Option<&str>, then: Option<Then>) -> BuiltinResult {
    let fail = |msg: String, then| BuiltinResult::Cwd { new_cwd: cwd.to_string(), error: Some(msg), then };
    // options that only say how to treat symbolic links (`-L`, `-P`), and `--`
    let mut args = args;
    while let Some(a) = args.first() {
        match a.as_str() {
            "-L" | "-P" | "-e" | "-@" | "--" => args = &args[1..],
            _ => break,
        }
    }
    let home = dirs::home_dir().map(|p| p.to_string_lossy().to_string()).unwrap_or_else(|| ".".to_string());
    let raw: String = match args {
        [] => "~".to_string(),
        [one] => one.clone(),
        _ => return fail("cd: too many arguments".to_string(), then),
    };
    let expanded = if raw == "-" {
        match oldpwd {
            Some(p) => p.to_string(),
            None => return fail("cd: OLDPWD not set".to_string(), then),
        }
    } else if raw == "~" {
        home.clone()
    } else if let Some(rest) = raw.strip_prefix("~/") {
        format!("{}/{}", home, rest)
    } else {
        raw.clone()
    };
    let resolved = if expanded.is_empty() {
        cwd.to_string() // `cd ""` stays where it is
    } else if Path::new(&expanded).is_absolute() {
        expanded
    } else {
        format!("{}/{}", cwd, expanded)
    };
    match std::fs::canonicalize(&resolved) {
        Ok(p) if p.is_dir() => BuiltinResult::Cwd { new_cwd: p.to_string_lossy().to_string(), error: None, then },
        Ok(_) => fail(format!("cd: not a directory: {}", raw), then),
        Err(_) => fail(format!("cd: no such file or directory: {}", raw), then),
    }
}

// ── export / unset / NAME=value ─────────────────────────────────────────────

fn is_ident(s: &str) -> bool {
    let mut c = s.chars();
    matches!(c.next(), Some(f) if f.is_ascii_alphabetic() || f == '_')
        && c.all(|x| x.is_ascii_alphanumeric() || x == '_')
}

/// Expand `$VAR` / `${VAR}` from the environment.
fn expand_vars(s: &str) -> String {
    let ch: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < ch.len() {
        if ch[i] == '$' && i + 1 < ch.len() {
            if ch[i + 1] == '{' {
                if let Some(end) = ch[i + 2..].iter().position(|&c| c == '}') {
                    let name: String = ch[i + 2..i + 2 + end].iter().collect();
                    out.push_str(&std::env::var(&name).unwrap_or_default());
                    i += end + 3;
                    continue;
                }
            } else if ch[i + 1].is_ascii_alphabetic() || ch[i + 1] == '_' {
                let name: String = ch[i + 1..]
                    .iter()
                    .take_while(|c| c.is_ascii_alphanumeric() || **c == '_')
                    .collect();
                i += 1 + name.len();
                out.push_str(&std::env::var(&name).unwrap_or_default());
                continue;
            }
        }
        out.push(ch[i]);
        i += 1;
    }
    out
}

/// Split like a (very) small POSIX shell: single quotes are literal, double quotes
/// allow `\" \\ \$ \``, a backslash outside quotes escapes the next char, and `$VAR`
/// is expanded outside single quotes. Returns None if the line uses shell syntax
/// we do not handle (pipes, `;`, `&&`, redirections, `$(...)`, backticks), so the
/// real shell can deal with it.
fn split_words(s: &str) -> Option<Vec<String>> {
    let ch: Vec<char> = s.chars().collect();
    let mut words: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut in_word = false;
    let mut i = 0;
    while i < ch.len() {
        match ch[i] {
            c if c.is_whitespace() => {
                if in_word { words.push(std::mem::take(&mut cur)); in_word = false; }
                i += 1;
            }
            '\'' => {
                in_word = true;
                i += 1;
                while i < ch.len() && ch[i] != '\'' { cur.push(ch[i]); i += 1; }
                if i >= ch.len() { return None; }
                i += 1;
            }
            '"' => {
                in_word = true;
                i += 1;
                let mut seg = String::new();
                while i < ch.len() && ch[i] != '"' {
                    if ch[i] == '\\' && i + 1 < ch.len() && "\"\\$`".contains(ch[i + 1]) {
                        // keep \$ escaped from the var expansion below
                        if ch[i + 1] == '$' { seg.push('\u{1}'); } else { seg.push(ch[i + 1]); }
                        i += 2;
                    } else if ch[i] == '`' || (ch[i] == '$' && ch.get(i + 1) == Some(&'(')) {
                        return None;
                    } else {
                        seg.push(ch[i]);
                        i += 1;
                    }
                }
                if i >= ch.len() { return None; }
                i += 1;
                cur.push_str(&expand_vars(&seg).replace('\u{1}', "$"));
            }
            '\\' => {
                in_word = true;
                if i + 1 < ch.len() { cur.push(ch[i + 1]); }
                i += 2;
            }
            ';' | '&' | '|' | '<' | '>' | '`' | '\n' | '(' | ')' => return None,
            '$' if ch.get(i + 1) == Some(&'(') => return None,
            _ => {
                in_word = true;
                let start = i;
                while i < ch.len() && !ch[i].is_whitespace() && !"'\"\\;&|<>`\n()".contains(ch[i]) {
                    i += 1;
                }
                let raw: String = ch[start..i].iter().collect();
                cur.push_str(&expand_vars(&raw));
            }
        }
    }
    if in_word { words.push(cur); }
    Some(words)
}

fn handle_env(command: &str) -> Option<BuiltinResult> {
    let first = command.split_whitespace().next()?;
    let is_assign = first.split_once('=').is_some_and(|(n, _)| is_ident(n));
    if first != "export" && first != "unset" && !is_assign {
        return None;
    }
    let words = split_words(command)?;
    let mut err: Option<String> = None;
    let mut output = Vec::new();

    match words.first().map(String::as_str) {
        Some("export") => {
            let args = &words[1..];
            if args.is_empty() {
                let mut vars: Vec<(String, String)> = std::env::vars().collect();
                vars.sort();
                output = vars.into_iter().map(|(k, v)| format!("export {}='{}'", k, v)).collect();
            }
            for a in args {
                let (name, val) = match a.split_once('=') {
                    Some((n, v)) => (n, Some(v)),
                    None => (a.as_str(), None),
                };
                if !is_ident(name) {
                    err = Some(format!("export: `{}': not a valid identifier", a));
                } else if let Some(v) = val {
                    std::env::set_var(name, v);
                }
            }
        }
        Some("unset") => {
            for a in &words[1..] {
                if is_ident(a) {
                    std::env::remove_var(a);
                } else {
                    err = Some(format!("unset: `{}': not a valid identifier", a));
                }
            }
        }
        // bare `NAME=value` (one or more assignments, no command)
        _ => {
            for a in &words {
                match a.split_once('=') {
                    Some((n, v)) if is_ident(n) => std::env::set_var(n, v),
                    _ => return None, // `FOO=1 cmd`: let the shell run it
                }
            }
        }
    }
    Some(BuiltinResult::Env { error: err, output })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chain(c: &str) -> Option<(&str, bool, &str)> {
        split_chain(c)
    }

    #[test]
    fn a_cd_chain_is_split_at_the_first_separator() {
        assert_eq!(chain("cd /usr && ls"), Some(("cd /usr ", true, " ls")));
        assert_eq!(chain("cd /usr; ls -l"), Some(("cd /usr", false, " ls -l")));
        assert_eq!(chain("cd 'a;b' && x"), Some(("cd 'a;b' ", true, " x")));
        assert_eq!(chain(r#"cd "a && b"; x"#), Some((r#"cd "a && b""#, false, " x")));
        assert_eq!(chain(r"cd a\;b && x"), Some((r"cd a\;b ", true, " x")));
        // the first one wins, the rest is the shell's
        assert_eq!(chain("cd a && b && c"), Some(("cd a ", true, " b && c")));
    }

    #[test]
    fn what_the_shell_must_see_is_not_split() {
        for c in ["cd a", "cd a | wc", "cd a || b", "cd a & b", "cd a > f; x", "cd $(pwd); x", "cd `pwd` && x", "cd \"$(pwd)\" && x", "cd (a)", "cd a\nb"] {
            assert_eq!(chain(c), None, "{c}");
        }
    }

    /// A directory tree for `cd` to walk: <tmp>/<tag>/{a, "with space", file}
    fn tree(tag: &str) -> String {
        let d = std::env::temp_dir().join(format!("brash-cd-{}-{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("a")).unwrap();
        std::fs::create_dir_all(d.join("with space")).unwrap();
        std::fs::write(d.join("file"), "").unwrap();
        d.canonicalize().unwrap().to_string_lossy().to_string()
    }

    fn cd_to(cmd: &str, cwd: &str, old: Option<&str>) -> (String, Option<String>, Option<(String, bool)>) {
        match handle_builtin(cmd, cwd, old) {
            BuiltinResult::Cwd { new_cwd, error, then } => (new_cwd, error, then.map(|t| (t.rest, t.only_if_ok))),
            _ => panic!("`{cmd}` is not a cd"),
        }
    }

    #[test]
    fn cd_goes_where_it_is_told() {
        let t = tree("go");
        assert_eq!(cd_to("cd a", &t, None).0, format!("{t}/a"));
        assert_eq!(cd_to("cd ./a/..", &t, None).0, t);
        assert_eq!(cd_to(&format!("cd {t}/a"), "/", None).0, format!("{t}/a"));
        // quotes and escapes
        assert_eq!(cd_to("cd 'with space'", &t, None).0, format!("{t}/with space"));
        assert_eq!(cd_to("cd \"with space\"", &t, None).0, format!("{t}/with space"));
        assert_eq!(cd_to(r"cd with\ space", &t, None).0, format!("{t}/with space"));
        // variables, and the options that only talk about symbolic links
        std::env::set_var("BRASH_CD_TEST", "a");
        assert_eq!(cd_to("cd $BRASH_CD_TEST", &t, None).0, format!("{t}/a"));
        assert_eq!(cd_to("cd -P -- a", &t, None).0, format!("{t}/a"));
        // no argument: home; `cd -`: where it was
        let home = dirs::home_dir().unwrap().canonicalize().unwrap().to_string_lossy().to_string();
        assert_eq!(cd_to("cd", &t, None).0, home);
        assert_eq!(cd_to("cd ~", &t, None).0, home);
        assert_eq!(cd_to("cd -", &t, Some(&format!("{t}/a"))).0, format!("{t}/a"));
        assert_eq!(cd_to("cd \"\"", &t, None).0, t);
    }

    #[test]
    fn cd_says_what_went_wrong() {
        let t = tree("err");
        let (cwd, err, _) = cd_to("cd nowhere", &t, None);
        assert_eq!((cwd.as_str(), err.as_deref()), (t.as_str(), Some("cd: no such file or directory: nowhere")));
        assert_eq!(cd_to("cd file", &t, None).1.as_deref(), Some("cd: not a directory: file"));
        assert_eq!(cd_to("cd a b", &t, None).1.as_deref(), Some("cd: too many arguments"));
        assert_eq!(cd_to("cd -", &t, None).1.as_deref(), Some("cd: OLDPWD not set"));
        // a quoted name with a space is one argument, not two
        assert!(cd_to("cd 'with space'", &t, None).1.is_none());
    }

    #[test]
    fn what_follows_a_cd_is_kept_for_the_shell() {
        let t = tree("then");
        let (cwd, err, then) = cd_to("cd a && echo hi there", &t, None);
        assert_eq!((cwd.as_str(), err), (format!("{t}/a").as_str(), None));
        assert_eq!(then, Some(("echo hi there".to_string(), true)));
        assert_eq!(cd_to("cd a; ls", &t, None).2, Some(("ls".to_string(), false)));
        // a failed cd still reports what was to follow, and how
        let (cwd, err, then) = cd_to("cd nowhere && ls", &t, None);
        assert_eq!((cwd.as_str(), err.is_some(), then), (t.as_str(), true, Some(("ls".to_string(), true))));
        // nothing after the separator: a plain cd
        assert_eq!(cd_to("cd a;", &t, None).2, None);
        assert_eq!(cd_to("cd a &&  ", &t, None).2, None);
    }

    #[test]
    fn what_cd_cannot_do_is_left_to_the_shell() {
        let t = tree("shell");
        for c in ["cd $(pwd)", "cd a | cat", "cd a > f", "cd a &"] {
            assert!(matches!(handle_builtin(c, &t, None), BuiltinResult::None), "{c}");
        }
        // and other commands that merely mention cd are not touched
        assert!(matches!(handle_builtin("echo a && cd b", &t, None), BuiltinResult::None));
        assert!(matches!(handle_builtin("cdrecord x", &t, None), BuiltinResult::None));
    }
}

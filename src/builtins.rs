use std::path::Path;

pub enum BuiltinResult {
    Cwd { new_cwd: String, error: Option<String> },
    Exit(i32),
    Clear,
    /// `export` / `unset` / `NAME=value` applied to brash's own environment.
    Env { error: Option<String>, output: Vec<String> },
    None,
}

pub fn handle_builtin(command: &str, cwd: &str) -> BuiltinResult {
    if let Some(r) = handle_env(command) {
        return r;
    }
    let parts: Vec<&str> = command.split_whitespace().collect();
    let cmd = match parts.first() {
        Some(c) => *c,
        None => return BuiltinResult::None,
    };

    match cmd {
        "cd" => {
            let home = dirs::home_dir()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_else(|| ".".to_string());

            let raw = parts.get(1).copied().unwrap_or("~");

            let expanded = if raw == "~" {
                home.clone()
            } else if let Some(rest) = raw.strip_prefix("~/") {
                format!("{}/{}", home, rest)
            } else {
                raw.to_string()
            };

            let resolved = if Path::new(&expanded).is_absolute() {
                expanded
            } else {
                format!("{}/{}", cwd, expanded)
            };

            match std::fs::canonicalize(&resolved) {
                Ok(p) if p.is_dir() => BuiltinResult::Cwd {
                    new_cwd: p.to_string_lossy().to_string(),
                    error: None,
                },
                Ok(_) => BuiltinResult::Cwd {
                    new_cwd: cwd.to_string(),
                    error: Some(format!("cd: not a directory: {}", raw)),
                },
                Err(_) => BuiltinResult::Cwd {
                    new_cwd: cwd.to_string(),
                    error: Some(format!("cd: no such file or directory: {}", raw)),
                },
            }
        }
        "exit" | "quit" => {
            let code = parts.get(1).and_then(|s| s.parse::<i32>().ok()).unwrap_or(0);
            BuiltinResult::Exit(code)
        }
        "clear" => BuiltinResult::Clear,
        _ => BuiltinResult::None,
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

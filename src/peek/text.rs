//! Files that are read: text and code, tables, JSON, YAML and TOML, Markdown and logs.

use super::*;

/// The lines of the beginning of a file, without the one that may be cut in half.
fn first_lines(head: &[u8], whole: u64) -> Vec<String> {
    let text = decoded(head);
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    if (head.len() as u64) < whole && lines.len() > 1 {
        lines.pop();
    }
    lines
}

/// How many lines it has, if that can be known soon.
fn how_many(ask: &Ask, file: &std::fs::File, whole: u64) -> (usize, bool) {
    let (mut n, mut from, mut last) = (0, 0u64, b'\n');
    let start = Instant::now();
    while from < whole {
        let b = at(file, from, 1 << 20);
        let Some(l) = b.last() else { break };
        last = *l;
        n += b.iter().filter(|c| **c == b'\n').count();
        from += b.len() as u64;
        if start.elapsed() > Duration::from_millis(300) || (ask.stop)() {
            return (n, from >= whole);
        }
    }
    (n + usize::from(last != b'\n'), true)
}

fn lines_text((n, all): (usize, bool)) -> String {
    if all { many(n, "line") } else { format!("over {}", many(n, "line")) }
}

fn sizes(ask: &Ask, file: &std::fs::File, whole: u64) -> String {
    format!("{} · {}", lines_text(how_many(ask, file, whole)), crate::impact::bytes(whole))
}

/// What a language looks like: its name, how a comment begins, and its words.
struct Lang {
    name: &'static str,
    comment: &'static [&'static str],
    block: Option<(&'static str, &'static str)>,
    words: &'static str,
}

const C_LIKE: &str = "abstract as async await auto bool boolean break byte case catch char class const constexpr continue default defer delete do double dyn else enum explicit export extends extern false final finally float fn for from func function go goto if impl implements import in inline instanceof int interface internal is let long loop match mod move mut namespace new nil null nullptr override package private protected pub public range readonly ref register return select self short signed sizeof static struct super switch template this throw throws trait true try type typedef typename typeof undefined union unsafe unsigned use using var virtual void volatile where while yield";
const SCRIPT: &str = "and as assert async await begin break case class continue def del do done elif else elsif end ensure esac except exit export false False fi finally for from function global if import in is lambda let local module next nil None nonlocal not or pass raise require rescue return self set shift source then true True try unless until when while with yield";
const SQL: &str = "add all alter and as asc begin between by case check column commit constraint create cross default delete desc distinct drop else end exists foreign from full group having if in index inner insert into is join key left like limit not null offset on or order outer primary references right rollback select set table then union unique update using values view when where with";

const LANGS: &[(&[&str], Lang)] = &[
    (&["rs"], Lang { name: "Rust", comment: &["//"], block: Some(("/*", "*/")), words: C_LIKE }),
    (&["c", "h"], Lang { name: "C", comment: &["//"], block: Some(("/*", "*/")), words: C_LIKE }),
    (&["cpp", "cc", "cxx", "hpp", "hh"], Lang { name: "C++", comment: &["//"], block: Some(("/*", "*/")), words: C_LIKE }),
    (&["go"], Lang { name: "Go", comment: &["//"], block: Some(("/*", "*/")), words: C_LIKE }),
    (&["js", "mjs", "cjs", "jsx"], Lang { name: "JavaScript", comment: &["//"], block: Some(("/*", "*/")), words: C_LIKE }),
    (&["ts", "tsx", "mts", "cts"], Lang { name: "TypeScript", comment: &["//"], block: Some(("/*", "*/")), words: C_LIKE }),
    (&["java", "kt", "kts", "scala", "groovy", "gradle"], Lang { name: "Java", comment: &["//"], block: Some(("/*", "*/")), words: C_LIKE }),
    (&["cs"], Lang { name: "C#", comment: &["//"], block: Some(("/*", "*/")), words: C_LIKE }),
    (&["swift", "dart", "zig", "v", "proto", "php"], Lang { name: "", comment: &["//"], block: Some(("/*", "*/")), words: C_LIKE }),
    (&["css", "scss", "less"], Lang { name: "CSS", comment: &["//"], block: Some(("/*", "*/")), words: "" }),
    (&["py", "pyi"], Lang { name: "Python", comment: &["#"], block: None, words: SCRIPT }),
    (&["rb"], Lang { name: "Ruby", comment: &["#"], block: None, words: SCRIPT }),
    (&["sh", "bash", "zsh", "fish", "ksh"], Lang { name: "shell", comment: &["#"], block: None, words: SCRIPT }),
    (&["pl", "pm", "r", "jl", "ex", "exs", "nix", "tcl", "awk"], Lang { name: "", comment: &["#"], block: None, words: SCRIPT }),
    (&["lua"], Lang { name: "Lua", comment: &["--"], block: None, words: SCRIPT }),
    (&["sql"], Lang { name: "SQL", comment: &["--"], block: Some(("/*", "*/")), words: SQL }),
    (&["hs", "elm"], Lang { name: "Haskell", comment: &["--"], block: Some(("{-", "-}")), words: "case class data deriving do else if import in infix instance let module newtype of then type where" }),
    (&["el", "lisp", "clj", "scm"], Lang { name: "Lisp", comment: &[";"], block: None, words: "def defn defun defvar defmacro if let lambda cond progn setq when unless" }),
    (&["html", "htm", "xml", "vue", "svelte", "xhtml", "svg"], Lang { name: "HTML", comment: &[], block: Some(("<!--", "-->")), words: "" }),
    (&["yaml", "yml", "toml"], Lang { name: "", comment: &["#"], block: None, words: "true false null yes no on off" }),
    (&["ini", "cfg", "conf", "desktop", "service", "timer", "socket", "properties", "editorconfig"], Lang { name: "", comment: &["#", ";"], block: None, words: "true false yes no on off" }),
    (&["json", "jsonl", "jsonc"], Lang { name: "JSON", comment: &["//"], block: None, words: "true false null" }),
    (&["mk", "cmake", "dockerfile", "tf", "hcl"], Lang { name: "", comment: &["#"], block: None, words: "FROM RUN COPY ADD CMD ENTRYPOINT ENV ARG WORKDIR EXPOSE USER VOLUME LABEL AS ifeq ifdef ifndef else endif include export define endef resource variable output module data provider if for in set function endfunction foreach endforeach" }),
];

fn lang_of(path: &Path, first: &str) -> Option<&'static Lang> {
    let name = path.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    let ext = match name.as_str() {
        "makefile" | "gnumakefile" | "justfile" => "mk".into(),
        "cmakelists.txt" => "cmake".into(),
        n if n == "containerfile" || n.starts_with("dockerfile") => "dockerfile".into(),
        ".bashrc" | ".zshrc" | ".profile" | ".bash_profile" | ".zshenv" | ".bash_aliases" | "pkgbuild" => "sh".into(),
        ".gitconfig" | ".gitignore" | ".dockerignore" => "conf".into(),
        _ => extension(&name),
    };
    let by = |e: &str| LANGS.iter().find(|(all, _)| all.contains(&e)).map(|l| &l.1);
    by(&ext).or_else(|| {
        let program = first.strip_prefix("#!")?;
        ["python", "ruby", "perl", "node", "lua"].iter().zip(["py", "rb", "pl", "js", "lua"]).find(|(p, _)| program.contains(*p)).map_or_else(|| program.contains("sh").then(|| by("sh")).flatten(), |(_, e)| by(e))
    })
}

/// A line of code in its colors. `inside`: it begins within a comment of several lines.
fn painted(line: &str, lang: &Lang, inside: &mut bool) -> Line<'static> {
    let th = crate::theme::colors();
    let (text, number, word) = (Style::default().fg(th.success), Style::default().fg(th.warn), Style::default().fg(th.accent));
    let c: Vec<char> = line.chars().collect();
    let mut spans: Vec<Span<'static>> = Vec::new();
    let mut plain = String::new();
    let starts = |i: usize, s: &str| s.chars().enumerate().all(|(k, x)| c.get(i + k) == Some(&x));
    fn put(spans: &mut Vec<Span<'static>>, plain: &mut String, s: String, style: Style) {
        if !plain.is_empty() {
            spans.push(Span::raw(std::mem::take(plain)));
        }
        spans.push(Span::styled(s, style));
    }
    let mut i = 0;
    while i < c.len() {
        if let Some((open, close)) = lang.block {
            if *inside || starts(i, open) {
                let from = i;
                i += if *inside { 0 } else { open.chars().count() };
                *inside = true;
                while i < c.len() && !starts(i, close) {
                    i += 1;
                }
                if i < c.len() {
                    i += close.chars().count();
                    *inside = false;
                }
                put(&mut spans, &mut plain, c[from..i].iter().collect(), faint());
                continue;
            }
        }
        // (`#` in the middle of a word, `${x#y}`, is no comment)
        if lang.comment.iter().any(|m| starts(i, m) && (m.len() > 1 || i == 0 || c[i - 1].is_whitespace())) {
            put(&mut spans, &mut plain, c[i..].iter().collect(), faint());
            break;
        }
        let x = c[i];
        // (the ' of a lifetime, or of `don't`, closes nowhere near)
        if x == '"' || x == '`' || (x == '\'' && (i == 0 || !c[i - 1].is_alphanumeric())) {
            let mut k = i + 1;
            while k < c.len() && c[k] != x {
                k += if c[k] == '\\' { 2 } else { 1 };
            }
            if k < c.len() || x == '"' {
                let k = (k + 1).min(c.len());
                put(&mut spans, &mut plain, c[i..k].iter().collect(), text);
                i = k;
                continue;
            }
        }
        if x.is_alphanumeric() || x == '_' {
            let mut k = i;
            while k < c.len() && (c[k].is_alphanumeric() || c[k] == '_' || (x.is_ascii_digit() && c[k] == '.')) {
                k += 1;
            }
            let w: String = c[i..k].iter().collect();
            let known = |w: &str| lang.words.split(' ').any(|k| k == w);
            if x.is_ascii_digit() {
                put(&mut spans, &mut plain, w, number);
            } else if known(&w) || (std::ptr::eq(lang.words, SQL) && known(&w.to_ascii_lowercase())) {
                put(&mut spans, &mut plain, w, word);
            } else {
                plain.push_str(&w);
            }
            i = k;
            continue;
        }
        plain.push(x);
        i += 1;
    }
    if !plain.is_empty() {
        spans.push(Span::raw(plain));
    }
    Line::from(spans)
}

/// `key: value` and `key = value`, the key in its color.
fn with_key(line: &str, lang: &Lang) -> Line<'static> {
    let indent = line.len() - line.trim_start().len();
    let body = &line[indent..];
    let dash = if body.starts_with("- ") { 2 } else { 0 };
    let end = body[dash..].char_indices().find(|(i, c)| *c == '=' || (*c == ':' && body[dash + i + 1..].chars().next().is_none_or(char::is_whitespace))).map(|(i, _)| dash + i);
    let mut inside = false;
    if body.starts_with('[') {
        return Line::from(Span::styled(line.to_string(), accent().add_modifier(Modifier::BOLD)));
    }
    match end {
        Some(e) if !body.starts_with(['#', ';', '"', '\'']) => {
            let mut spans = vec![Span::raw(line[..indent + dash].to_string()), Span::styled(body[dash..e].to_string(), Style::default().fg(crate::theme::colors().path))];
            spans.extend(painted(&body[e..], lang, &mut inside).spans);
            Line::from(spans)
        }
        _ => painted(line, lang, &mut inside),
    }
}

fn has_keys(path: &Path) -> bool {
    matches!(extension(&path.to_string_lossy()).as_str(), "yaml" | "yml" | "toml" | "ini" | "cfg" | "conf" | "desktop" | "service" | "timer" | "socket" | "properties")
}

/// Lines of a file as they look, and with its passwords covered.
fn shown(ask: &Ask, lines: &[String]) -> Vec<Line<'static>> {
    let lang = lang_of(ask.path, lines.first().map_or("", |l| l.as_str()));
    let keys = has_keys(ask.path);
    let mut hider = crate::secrets::Hider::new(!ask.secrets);
    let mut inside = false;
    let most = if ask.full { MOST_LINES } else { ask.rows };
    lines
        .iter()
        .take(most)
        .map(|l| {
            // (a file of one line may be all of it: what is not seen is not painted)
            let l: String = l.chars().take(if ask.full { 2000 } else { ask.cols + 80 }).collect();
            let l = clean(&hider.text(&l));
            match lang {
                Some(g) if keys => with_key(&l, g),
                Some(g) => painted(&l, g, &mut inside),
                None => Line::from(l),
            }
        })
        .collect()
}

pub fn plain(ask: &Ask, file: &std::fs::File, head: &[u8], whole: u64) -> Found {
    let mut head = head.to_vec();
    if ask.full && whole > head.len() as u64 {
        head = at(file, 0, 4 << 20);
    }
    let mut lines = first_lines(&head, whole);
    // blank lines at the top say nothing
    if !ask.full {
        let blank = lines.iter().take_while(|l| l.trim().is_empty()).count();
        lines.drain(..blank.min(lines.len().saturating_sub(1)));
    }
    let name = lang_of(ask.path, lines.first().map_or("", |l| l.as_str())).map_or("", |l| l.name);
    let about = sizes(ask, file, whole);
    Found::lines(shown(ask, &lines), if name.is_empty() { about } else { format!("{name} · {about}") })
}

// ── tables ──────────────────────────────────────────────────────────────────

pub fn table(ask: &Ask, file: &std::fs::File, head: &[u8], whole: u64) -> Found {
    let text = first_lines(head, whole);
    let taste: Vec<&str> = text.iter().map(String::as_str).filter(|l| !l.trim().is_empty()).take(if ask.full { MOST_LINES } else { ask.rows + 40 }).collect();
    let Some(rows) = crate::table::separated(&taste) else { return plain(ask, file, head, whole) };
    let n = rows[0].len();
    let mut hider = crate::secrets::Hider::new(!ask.secrets);
    let rows: Vec<Vec<String>> = rows.into_iter().take(if ask.full { MOST_LINES } else { ask.rows.saturating_sub(1).max(2) }).map(|r| r.iter().map(|c| clean(&hider.text(c))).collect()).collect();
    let most = if ask.full { 60 } else { 24 };
    let widths: Vec<usize> = (0..n).map(|k| rows.iter().map(|r| width(&r[k])).max().unwrap_or(0).clamp(1, most)).collect();
    let is_number = |s: &str| !s.is_empty() && s.chars().any(|c| c.is_ascii_digit()) && s.chars().all(|c| c.is_ascii_digit() || "+-.,%eE$€ ".contains(c));
    let numbers: Vec<bool> = (0..n).map(|k| rows.len() > 1 && rows.iter().skip(1).all(|r| r[k].is_empty() || is_number(&r[k])) && rows.iter().skip(1).any(|r| !r[k].is_empty())).collect();
    let mut lines: Vec<Line<'static>> = rows
        .iter()
        .enumerate()
        .map(|(y, r)| {
            let mut spans = Vec::new();
            for (k, c) in r.iter().enumerate() {
                let c = cut(c, widths[k]);
                let pad = " ".repeat(widths[k].saturating_sub(width(&c)));
                let style = if y == 0 { accent().add_modifier(Modifier::BOLD) } else if numbers[k] { careful() } else { Style::default() };
                spans.push(Span::styled(if numbers[k] { format!("{pad}{c}  ") } else { format!("{c}{pad}  ") }, style));
            }
            Line::from(spans)
        })
        .collect();
    let line = widths.iter().sum::<usize>() + 2 * (n - 1);
    lines.insert(1, Line::from(Span::styled("─".repeat(line.min(ask.cols)), faint())));
    let (all, known) = how_many(ask, file, whole);
    let about = format!("{}{} · {} · {}", if known { "" } else { "over " }, many(all.saturating_sub(1), "row"), many(n, "column"), crate::impact::bytes(whole));
    Found::lines(lines, about)
}

// ── JSON, YAML, TOML ────────────────────────────────────────────────────────

pub fn data(ask: &Ask, file: &std::fs::File, head: &[u8], whole: u64) -> Found {
    let ext = extension(&ask.path.to_string_lossy());
    if matches!(ext.as_str(), "yaml" | "yml" | "toml") {
        return outline(ask, file, head, whole);
    }
    // (to know what is in it all of it has to be read)
    if whole > 8 << 20 {
        return plain(ask, file, head, whole);
    }
    let text = decoded(&at(file, 0, whole as usize));
    let Some(root) = text.trim_start().starts_with(['{', '[']).then(|| crate::json::parse(&text)).flatten() else { return plain(ask, file, head, whole) };
    let rows = root.outline(if ask.full { MOST_LINES } else { ask.rows }, ask.full);
    let mut hider = crate::secrets::Hider::new(!ask.secrets);
    let key = Style::default().fg(crate::theme::colors().path);
    let lines = rows
        .into_iter()
        .map(|r| {
            let mut spans = vec![Span::raw("  ".repeat(r.depth))];
            if let Some(k) = &r.key {
                spans.push(Span::styled(clean(k), key));
                spans.push(Span::styled(": ", faint()));
            }
            // (the name is what tells a password: they are looked at together)
            let whole = format!("{}: {}", r.key.as_deref().unwrap_or(""), r.value);
            let seen = hider.text(&whole);
            let value: String = seen.chars().skip(r.key.as_deref().unwrap_or("").chars().count() + 2).take(400).collect();
            spans.push(Span::styled(
                clean(&value),
                match value.chars().next() {
                    _ if r.holds => faint(),
                    Some('"') => good(),
                    _ => careful(),
                },
            ));
            Line::from(spans)
        })
        .collect();
    Found::lines(lines, format!("JSON · {} · {}", root.how_many(), crate::impact::bytes(whole)))
}

/// YAML and TOML: the outer keys, and as much of what is inside as there is room for.
fn outline(ask: &Ask, file: &std::fs::File, head: &[u8], whole: u64) -> Found {
    if ask.full {
        return plain(ask, file, head, whole);
    }
    let all: Vec<String> = first_lines(head, whole).into_iter().filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#') && l.trim() != "---").collect();
    let toml = extension(&ask.path.to_string_lossy()) == "toml";
    let mut in_part = false;
    let depth: Vec<usize> = all
        .iter()
        .map(|l| {
            if toml && l.starts_with('[') {
                in_part = true;
                return 0;
            }
            l.len() - l.trim_start().len() + usize::from(toml && in_part)
        })
        .collect();
    let mut steps = depth.clone();
    steps.sort_unstable();
    steps.dedup();
    let deep = steps.iter().copied().take_while(|d| depth.iter().filter(|x| *x <= d).count() <= ask.rows).last().unwrap_or(steps.first().copied().unwrap_or(0));
    // the rows that are left go to what is one step further in, from the top
    let next = steps.iter().copied().find(|d| *d > deep);
    let mut left = ask.rows.saturating_sub(depth.iter().filter(|d| **d <= deep).count());
    let kept: Vec<String> = all
        .into_iter()
        .zip(&depth)
        .filter(|(_, d)| {
            let in_room = **d <= deep || (Some(**d) == next && left > 0);
            left -= usize::from(in_room && **d > deep);
            in_room
        })
        .map(|(l, _)| l)
        .collect();
    Found::lines(shown(ask, &kept), format!("{} · {}", if toml { "TOML" } else { "YAML" }, sizes(ask, file, whole)))
}

// ── Markdown ────────────────────────────────────────────────────────────────

/// `**this**`, `` `this` `` and `[this](there)` as they are meant to look.
fn inline(s: &str, base: Style) -> Vec<Span<'static>> {
    let c: Vec<char> = s.chars().collect();
    let find = |from: usize, what: &str| -> Option<usize> {
        let w: Vec<char> = what.chars().collect();
        (from..=c.len().checked_sub(w.len())?).find(|&i| c[i..i + w.len()] == w[..])
    };
    let of = |a: usize, b: usize| c[a..b].iter().collect::<String>();
    let mut out: Vec<Span<'static>> = Vec::new();
    let mut plain = String::new();
    let mut i = 0;
    while i < c.len() {
        let step = match c[i] {
            // (the marks of HTML are not for reading)
            '<' if c.get(i + 1).is_some_and(|x| x.is_ascii_alphabetic() || *x == '/') && !of(i + 1, (i + 8).min(c.len())).contains(':') => find(i + 1, ">").map(|e| (e + 1, String::new(), base)),
            '`' => find(i + 1, "`").map(|e| (e + 1, of(i + 1, e), careful())),
            '*' if c.get(i + 1) == Some(&'*') => find(i + 2, "**").filter(|e| *e > i + 2).map(|e| (e + 2, of(i + 2, e), base.add_modifier(Modifier::BOLD))),
            '*' if c.get(i + 1).is_some_and(|x| !x.is_whitespace()) => find(i + 1, "*").map(|e| (e + 1, of(i + 1, e), base.add_modifier(Modifier::ITALIC))),
            '!' if c.get(i + 1) == Some(&'[') => find(i + 2, "](").and_then(|e| Some((find(e, ")")? + 1, format!("[{}]", of(i + 2, e)), faint()))),
            // (a badge is a picture in a link)
            '[' if c.get(i + 1) != Some(&'!') => find(i + 1, "](").filter(|e| !c[i + 1..*e].contains(&'[')).and_then(|e| Some((find(e, ")")? + 1, of(i + 1, e), accent().add_modifier(Modifier::UNDERLINED)))),
            _ => None,
        };
        match step {
            Some((next, text, style)) => {
                if !plain.is_empty() {
                    out.push(Span::styled(std::mem::take(&mut plain), base));
                }
                out.push(Span::styled(text, style));
                i = next;
            }
            None => {
                plain.push(c[i]);
                i += 1;
            }
        }
    }
    if !plain.is_empty() {
        out.push(Span::styled(plain, base));
    }
    out
}

/// Spans in lines of at most `room` columns, cut between words. `first` and `rest` go before.
fn wrapped(spans: Vec<Span<'static>>, room: usize, first: Span<'static>, rest: &str) -> Vec<Line<'static>> {
    let mut lines = vec![vec![first.clone()]];
    let mut used = width(&first.content);
    for s in spans {
        for word in s.content.split_inclusive(' ') {
            let w = width(word.trim_end());
            if used + w > room && used > width(rest) {
                lines.push(vec![Span::raw(rest.to_string())]);
                used = width(rest);
            }
            used += width(word);
            if let Some(line) = lines.last_mut() {
                line.push(Span::styled(word.to_string(), s.style));
            }
        }
    }
    lines.into_iter().map(Line::from).collect()
}

pub fn markdown(ask: &Ask, head: &[u8], whole: u64) -> Found {
    let source = first_lines(head, whole);
    let hider = crate::secrets::Hider::new(!ask.secrets);
    let out = marked(&source, hider, ask.cols, if ask.full { MOST_LINES } else { ask.rows });
    if out.is_empty() {
        return Found::lines(shown(ask, &source), crate::impact::bytes(whole));
    }
    let words = decoded(head).split_whitespace().count();
    let about = if head.len() as u64 >= whole { format!("Markdown · {} · {}", many(words, "word"), crate::impact::bytes(whole)) } else { format!("Markdown · {}", crate::impact::bytes(whole)) };
    Found::lines(out, about)
}

/// Markdown as it is meant to look, in `room` columns and about `most` rows.
pub fn marked(source: &[String], mut hider: crate::secrets::Hider, room: usize, most: usize) -> Vec<Line<'static>> {
    let mut out: Vec<Line<'static>> = Vec::new();
    let mut code: Option<&'static Lang> = None;
    let (mut fenced, mut inside, mut hidden) = (false, false, false);
    // what is being read, and what goes before it (the dot of a list) in its first line and in the others
    let mut paragraph = (String::new(), Span::raw(""), String::new());
    let end = |out: &mut Vec<Line<'static>>, p: &mut (String, Span<'static>, String)| {
        let (text, first, rest) = std::mem::replace(p, (String::new(), Span::raw(""), String::new()));
        if !text.is_empty() {
            out.extend(wrapped(inline(&text, Style::default()), room, first, &rest));
        }
    };
    let gap = |out: &mut Vec<Line<'static>>| {
        if out.last().is_some_and(|l| l.width() > 0) {
            out.push(Line::default());
        }
    };
    // (what is before the first --- is for programs)
    let skip = if source.first().is_some_and(|l| l == "---") { source.iter().skip(1).position(|l| l == "---").map_or(0, |i| i + 2) } else { 0 };
    for line in source.iter().skip(skip) {
        if out.len() > most {
            break;
        }
        let line = clean(&hider.text(line));
        let t = line.trim();
        if t.starts_with("```") || t.starts_with("~~~") {
            end(&mut out, &mut paragraph);
            fenced = !fenced;
            inside = false;
            code = fenced.then(|| lang_of(Path::new(&format!("x.{}", t.trim_matches(['`', '~', ' ']).to_lowercase())), "")).flatten();
            continue;
        }
        if fenced {
            let mut l = code.map_or_else(|| Line::from(Span::styled(line.clone(), careful())), |g| painted(&line, g, &mut inside));
            l.spans.insert(0, Span::styled("▏ ", faint()));
            out.push(l);
            continue;
        }
        if hidden || t.starts_with("<!--") {
            hidden = !t.contains("-->");
            continue;
        }
        // (a line that is only marks of HTML)
        if t.starts_with('<') && t.ends_with('>') {
            continue;
        }
        let level = t.chars().take_while(|c| *c == '#').count();
        let item = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")).or_else(|| t.strip_prefix("+ "));
        let number = t.split_once(". ").filter(|(n, _)| !n.is_empty() && n.len() < 4 && n.chars().all(|c| c.is_ascii_digit()));
        let indent = " ".repeat((line.len() - line.trim_start().len()).min(12));
        if t.is_empty() {
            end(&mut out, &mut paragraph);
            gap(&mut out);
        } else if (1..=6).contains(&level) && t[level..].starts_with(' ') {
            end(&mut out, &mut paragraph);
            gap(&mut out);
            let style = accent().add_modifier(Modifier::BOLD);
            let title = t[level..].trim().trim_end_matches('#').trim_end();
            out.extend(wrapped(inline(title, if level > 2 { accent() } else { style }), room, Span::raw(""), ""));
            if level == 1 {
                let w = out.last().map_or(0, Line::width);
                out.push(Line::from(Span::styled("─".repeat(w.min(room)), faint())));
            }
        } else if t.len() >= 3 && t.chars().all(|c| "-*_ ".contains(c)) {
            end(&mut out, &mut paragraph);
            out.push(Line::from(Span::styled("─".repeat(room.min(40)), faint())));
        } else if let Some(text) = item {
            end(&mut out, &mut paragraph);
            let (sign, text) = match (text.strip_prefix("[ ] "), text.strip_prefix("[x] ").or_else(|| text.strip_prefix("[X] "))) {
                (Some(t), _) => ("☐ ", t),
                (_, Some(t)) => ("☑ ", t),
                _ => ("• ", text),
            };
            paragraph = (text.to_string(), Span::styled(format!("{indent}{sign}"), accent()), format!("{indent}  "));
        } else if let Some((n, text)) = number {
            end(&mut out, &mut paragraph);
            paragraph = (text.to_string(), Span::styled(format!("{indent}{n}. "), accent()), format!("{indent}{}", " ".repeat(n.len() + 2)));
        } else if let Some(text) = t.strip_prefix('>') {
            end(&mut out, &mut paragraph);
            out.extend(wrapped(inline(text.trim(), Style::default().add_modifier(Modifier::ITALIC)), room, Span::styled("▎ ", accent()), "  "));
        } else if t.starts_with('|') {
            end(&mut out, &mut paragraph);
            let rule = t.chars().all(|c| "|-: ".contains(c));
            out.push(if rule { Line::from(Span::styled("─".repeat(room.min(40)), faint())) } else { Line::from(inline(&t.trim_matches('|').replace('|', "│"), Style::default())) });
        } else {
            // the lines of a paragraph are one
            if !paragraph.0.is_empty() {
                paragraph.0.push(' ');
            }
            paragraph.0.push_str(t);
        }
    }
    end(&mut out, &mut paragraph);
    while out.last().is_some_and(|l| l.width() == 0) {
        out.pop();
    }
    out
}

// ── logs ────────────────────────────────────────────────────────────────────

pub fn log(ask: &Ask, file: &std::fs::File, whole: u64) -> Found {
    /// What is read of a long one, from its end.
    const END: u64 = 8 << 20;
    let from = whole.saturating_sub(END);
    let text = decoded(&at(file, from, (whole - from) as usize));
    let lines: Vec<String> = text.lines().skip(usize::from(from > 0)).map(crate::ui::strip_ansi).collect();
    let (mut errors, mut warnings) = (0, 0);
    let mut of = Vec::with_capacity(lines.len());
    for l in &lines {
        let t = crate::look::trouble(l);
        errors += usize::from(t == Some(true));
        warnings += usize::from(t == Some(false));
        of.push(t);
    }
    let most = if ask.full { MOST_LINES } else { ask.rows };
    let first = lines.len().saturating_sub(most);
    let mut hider = crate::secrets::Hider::new(!ask.secrets);
    let shown = lines[first..]
        .iter()
        .zip(&of[first..])
        .map(|(l, t)| {
            let style = match t {
                Some(true) => bad(),
                Some(false) => careful(),
                None => Style::default(),
            };
            Line::from(Span::styled(clean(&hider.text(&l.chars().take(2000).collect::<String>())), style))
        })
        .collect();
    let mut about = vec![if from > 0 { format!("the last {}", many(lines.len(), "line")) } else { many(lines.len(), "line") }];
    if errors > 0 {
        about.push(many(errors, "error"));
    }
    if warnings > 0 {
        about.push(many(warnings, "warning"));
    }
    about.push(crate::impact::bytes(whole));
    Found::lines(shown, about.join(" · "))
}

//! What compilers and the programs that call them print (make, cmake, ninja, gcc, clang, ld, go, javac...), in colors that
//! say what each piece is: where, how bad, the source, the commands, how far (`build_colors`).
//!
//! A line is read for its form, never for a word in it: `-Werror`, `error_handler.o` or `0 errors` are not errors. What a
//! program colored itself keeps it. The forms that could be anything (`-- done`, `  CC x.o`, a row of `^`) are only read
//! once it is known that this is a build: by the command, or by a line that is nothing else.

use std::ops::Range;

use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;

/// A line longer than this is left as it is.
const LONGEST: usize = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Sev {
    Error,
    Warn,
    Note,
}

/// What a piece of a line is.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Is {
    /// the word that says how bad it is, and what goes with it
    Sev(Sev),
    /// the same, without the weight: the marks under the source, a long message
    Soft(Sev),
    /// a file, with its line and column
    Place,
    Good,
    /// what is being done
    Step,
    /// a name in a message, a source in a command
    Name,
    /// there if you want to read it
    Faint,
}

type Parts = Vec<(Range<usize>, Is)>;

/// What is known of the output of the command that runs.
#[derive(Debug, Default)]
pub struct Build {
    on: bool,
    /// the last thing that was said, for the source and the marks under it
    last: Option<Sev>,
    /// lines since then that were nothing known
    since: u8,
    /// inside a message of CMake, that takes several lines
    body: Option<Sev>,
}

/// What came of a line.
pub struct Seen {
    pub line: Line<'static>,
    /// it was a line of a build: nothing else has to look for colors in it
    pub known: bool,
    /// it is source or a command: its numbers are not sizes nor times
    pub code: bool,
}

const TOOLS: [&str; 34] = [
    "make", "gmake", "mingw32-make", "nmake", "cmake", "ctest", "cpack", "ninja", "samu", "meson", "scons", "bazel", "bear", "autoreconf", "configure", "libtool", "cargo", "mvn", "mvnw",
    "gradle", "gradlew", "ant", "sbt", "dotnet", "msbuild", "xcodebuild", "makepkg", "dpkg-buildpackage", "rpmbuild", "dune", "cabal", "stack", "conan", "xmake",
];
const COMPILERS: [&str; 46] = [
    "cc", "c++", "gcc", "g++", "cpp", "clang", "clang++", "clang-cl", "tcc", "icx", "icpx", "nvcc", "emcc", "em++", "ld", "ld.lld", "ld.bfd", "ld.gold", "lld", "mold", "ar", "ranlib", "as", "nasm", "yasm", "strip",
    "objcopy", "windres", "gfortran", "javac", "kotlinc", "rustc", "go", "swiftc", "ghc", "ocamlc", "ocamlopt", "zig", "dmd", "ldc2", "gdc", "gnatmake", "fpc", "tsc", "moc", "protoc",
];
/// Those that go before the command that matters.
const BEFORE: [&str; 13] = ["sudo", "doas", "time", "nice", "ionice", "env", "exec", "command", "nohup", "ccache", "sccache", "distcc", "unbuffer"];
const SOURCES: [&str; 32] = [
    "c", "cc", "cpp", "cxx", "c++", "C", "m", "mm", "s", "S", "asm", "h", "hh", "hpp", "cu", "f", "f90", "f95", "F90", "java", "kt", "rs", "go", "swift", "hs", "ml", "zig", "d", "adb", "pas", "ts", "proto",
];

const WORDS: [(&str, Sev); 25] = [
    ("fatal error", Sev::Error),
    ("internal compiler error", Sev::Error),
    ("runtime error", Sev::Error),
    ("error fatal", Sev::Error),
    ("fatal", Sev::Error),
    ("error", Sev::Error),
    ("Error", Sev::Error),
    ("ERROR", Sev::Error),
    ("warning", Sev::Warn),
    ("Warning", Sev::Warn),
    ("WARNING", Sev::Warn),
    ("note", Sev::Note),
    ("Note", Sev::Note),
    ("remark", Sev::Note),
    ("info", Sev::Note),
    ("help", Sev::Note),
    // (gcc and ld speak the language of the system)
    ("aviso", Sev::Warn),
    ("advertencia", Sev::Warn),
    ("nota", Sev::Note),
    ("erreur", Sev::Error),
    ("avertissement", Sev::Warn),
    ("attention", Sev::Warn),
    ("Fehler", Sev::Error),
    ("Warnung", Sev::Warn),
    ("Anmerkung", Sev::Note),
];

fn base(program: &str) -> &str {
    program.rsplit('/').next().unwrap_or(program)
}

/// Is `word` a compiler, a linker...? Also `/usr/bin/arm-none-eabi-gcc` and `clang++-18`.
fn compiler(word: &str) -> bool {
    let name = base(word);
    let name = match name.rsplit_once('-') {
        Some((n, v)) if !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit() || b == b'.') => n,
        _ => name,
    };
    COMPILERS.contains(&name) || name.split_once('-').is_some() && name.rsplit('-').next().is_some_and(|n| matches!(n, "gcc" | "g++" | "cc" | "c++" | "clang" | "ld" | "ar" | "as" | "ranlib" | "gfortran" | "strip" | "objcopy"))
}

/// Does `command` build something, by the names of the programs in it?
fn builds(command: &str) -> bool {
    command.split(['|', ';', '&', '\n', '(']).any(|part| {
        let program = part.split_whitespace().find(|w| !(w.starts_with('-') || w.contains('=') || w.bytes().all(|b| b.is_ascii_digit()) || BEFORE.contains(&base(w))));
        program.is_some_and(|p| TOOLS.contains(&base(p)) || compiler(p))
    })
}

fn digits(s: &str) -> usize {
    s.bytes().take_while(u8::is_ascii_digit).count()
}

/// The place at the start of `s`: `a.c:3:4`, `a.c:3`, `a.cs(3,4)`. How long it is; what follows is `:`, `,` or ` - `.
fn place(s: &str) -> Option<usize> {
    let word = s.find(char::is_whitespace).unwrap_or(s.len());
    let named = |p: &str| p.bytes().any(|b| b.is_ascii_alphabetic()) && (p.contains(['.', '/', '\\', '<']) || p.ends_with("akefile"));
    for (i, c) in s[..word].char_indices().filter(|c| matches!(c.1, ':' | '(')) {
        let n = digits(&s[i + 1..]);
        if n == 0 || !named(&s[..i]) {
            continue;
        }
        let mut end = i + 1 + n;
        let sep = if c == ':' { ':' } else { ',' };
        if let Some(rest) = s[end..].strip_prefix(sep) {
            let m = digits(rest);
            if m > 0 {
                end += 1 + m;
            }
        }
        if c == '(' {
            if !s[end..].starts_with("):") {
                continue;
            }
            end += 1;
        }
        // (`a.c:3:4-9:`, as GHC and others write a range)
        if let Some(rest) = s[end..].strip_prefix('-') {
            end += 1 + digits(rest);
        }
        if s[end..].starts_with([':', ',']) || s[end..].starts_with(" - ") {
            return Some(end);
        }
    }
    None
}

/// `error:`, `error[E0432]:`, `error TS2322:` at the start of `s`: how bad, and how long without the `:`.
fn severity(s: &str) -> Option<(Sev, usize)> {
    let (word, sev) = WORDS.iter().find(|w| s.strip_prefix(w.0).is_some_and(|r| r.starts_with([':', '[', ' '])))?;
    let rest = &s[word.len()..];
    let code = match rest.as_bytes().first()? {
        b'[' => rest.find(']')? + 1,
        b' ' => {
            // the code of Microsoft and TypeScript: letters and then digits
            let code = &rest[1..rest.find(':')?];
            let letters = code.bytes().take_while(u8::is_ascii_uppercase).count();
            if letters == 0 || digits(&code[letters..]) == 0 || letters + digits(&code[letters..]) != code.len() {
                return None;
            }
            1 + code.len()
        }
        _ => 0,
    };
    rest[code..].starts_with(':').then_some((*sev, word.len() + code))
}

/// The names between quotes of `text`, from `from` on.
fn names(text: &str, from: usize, out: &mut Parts) {
    let mut at = from;
    while let Some((i, open)) = text[at..].char_indices().find(|c| matches!(c.1, '\'' | '`' | '‘' | '“' | '«')).map(|(i, c)| (at + i, c)) {
        let begin = i + open.len_utf8();
        at = begin;
        // (the one of `don't` opens nothing)
        if open == '\'' && text[..i].ends_with(char::is_alphanumeric) {
            continue;
        }
        let close = |c: char| match open {
            '‘' => c == '’',
            '“' => c == '”',
            '«' => c == '»',
            '`' => c == '\'' || c == '`',
            _ => c == '\'',
        };
        let Some(end) = text[begin..].char_indices().find(|(k, c)| close(*c) && !text[begin + k + c.len_utf8()..].starts_with(char::is_alphanumeric)).map(|(k, _)| begin + k) else { continue };
        out.push((begin..end, Is::Name));
        at = end + text[end..].chars().next().map_or(0, char::len_utf8);
    }
}

/// `make: ` or `make[2]: ` at the start: how long.
fn of_make(s: &str) -> Option<usize> {
    let name = ["make", "gmake", "mingw32-make"].iter().find(|n| s.starts_with(**n))?;
    let mut rest = &s[name.len()..];
    if let Some(r) = rest.strip_prefix('[') {
        rest = r[digits(r)..].strip_prefix(']')?;
    }
    rest.starts_with(": ").then(|| s.len() - rest.len() + 1)
}

/// `[ 16%]` or `[3/10]` at the start: how long.
fn how_far(s: &str) -> Option<usize> {
    let end = s.strip_prefix('[')?.find(']')? + 1;
    let inside = s[1..end].trim_start();
    let n = digits(inside);
    let rest = &inside[n..];
    let good = n > 0 && (rest == "%" || rest.strip_prefix('/').is_some_and(|t| !t.is_empty() && digits(t) == t.len()));
    (good && s[end + 1..].starts_with(' ')).then_some(end + 1)
}

impl Build {
    pub fn new(command: &str) -> Self {
        Build { on: builds(command), ..Default::default() }
    }

    /// Is this a build, as far as is known?
    pub fn on(&self) -> bool {
        self.on
    }

    /// `line` with its colors.
    pub fn paint(&mut self, line: Line<'static>) -> Seen {
        let plain = crate::look::text_of(&line);
        let read = if plain.len() > LONGEST { None } else { self.read(plain.trim_end()) };
        drop(plain);
        match read {
            Some((parts, code)) => Seen { line: dress(line, &parts), known: true, code },
            None => Seen { line, known: false, code: false },
        }
    }

    /// The pieces of `t` (where they overlap, the last one counts), and whether it is code. None: nothing known.
    fn read(&mut self, t: &str) -> Option<(Parts, bool)> {
        let blank = t.trim().is_empty();
        if let Some(sev) = self.body {
            if blank {
                return None;
            }
            if t.starts_with(' ') {
                let is = if t.trim_start().starts_with("CMakeLists.txt:") || t.contains(".cmake:") { Is::Faint } else { Is::Soft(sev) };
                return Some((vec![(0..t.len(), is)], false));
            }
            if t.starts_with("Call Stack (") {
                return Some((vec![(0..t.len(), Is::Faint)], false));
            }
            self.body = None;
        }
        if blank {
            return None;
        }
        let strong = self.strong(t);
        if strong.is_some() {
            self.on = true;
        }
        let found = strong.or_else(|| if self.on { self.weak(t) } else { None });
        match found {
            Some(_) => self.since = 0,
            None => {
                self.since = self.since.saturating_add(1);
                if self.since > 2 {
                    self.last = None;
                }
            }
        }
        found
    }

    fn say(&mut self, sev: Sev) -> Is {
        self.last = Some(sev);
        Is::Sev(sev)
    }

    /// What is only printed by a build, whatever the command is.
    fn strong(&mut self, t: &str) -> Option<(Parts, bool)> {
        let mut p: Parts = Vec::new();
        // a.c:3:4: error: ...
        let lead = t.len() - t.trim_start().len();
        if let Some(n) = place(&t[lead..]) {
            let end = lead + n;
            let after = t[end..].trim_start_matches([':', ' ', '-', ',']);
            let at = t.len() - after.len();
            if let Some((sev, len)) = severity(after) {
                p.push((lead..end, Is::Place));
                let is = self.say(sev);
                p.push((at..at + len, is));
                message(t, at + len, sev, &mut p);
                return Some((p, false));
            }
            if after.starts_with("*** ") {
                p.push((lead..end, Is::Place));
                p.push((at..t.len(), Is::Sev(Sev::Error)));
                return Some((p, false));
            }
        }
        if let Some(n) = of_make(t) {
            let rest = t[n..].trim_start();
            let at = t.len() - rest.len();
            p.push((0..n, Is::Faint));
            if let Some((sev, len)) = severity(rest) {
                p.push((at..at + len, Is::Sev(sev)));
                names(t, at + len, &mut p);
            } else if rest.ends_with("(ignored)") || rest.starts_with("Circular ") || rest.starts_with("Target ") && rest.contains("not remade") {
                p.push((at..t.len(), Is::Soft(Sev::Warn)));
            } else if rest.starts_with("*** Waiting") {
                p.push((at..t.len(), Is::Faint));
            } else if rest.starts_with("*** ") || rest.ends_with("ommand not found") || rest.ends_with("No such file or directory") {
                p.push((at..t.len(), Is::Sev(Sev::Error)));
            } else {
                p.push((at..t.len(), Is::Faint));
            }
            return Some((p, false));
        }
        for (word, sev) in [("CMake Error", Sev::Error), ("CMake Warning", Sev::Warn), ("CMake Deprecation Warning", Sev::Warn)] {
            let Some(rest) = t.strip_prefix(word) else { continue };
            if !(rest.starts_with([':', ' ']) && t.contains(':')) {
                continue;
            }
            p.push((0..word.len(), Is::Sev(sev)));
            if let Some(i) = rest.find(" at ").or_else(|| rest.find(" in ")) {
                let from = word.len() + i + 4;
                let to = t[from..].find(" (").map_or(t.trim_end_matches(':').len(), |n| from + n);
                p.push((from..to.max(from), Is::Place));
            }
            // (`CMake Error: ...` says it all in its line)
            self.body = t.ends_with(':').then_some(sev);
            return Some((p, false));
        }
        if let Some(n) = how_far(t) {
            const STEPS: [&str; 13] =
                ["Building ", "Linking ", "Built target ", "Generating ", "Compiling ", "Automatic ", "Performing ", "Creating ", "Running ", "Installing ", "Scanning ", "Re-running ", "Completed "];
            let at = n + 1;
            let rest = &t[at..];
            let known = STEPS.iter().any(|s| rest.starts_with(s));
            if !known && !self.on {
                return None;
            }
            p.push((0..n, Is::Step));
            if let Some(target) = rest.strip_prefix("Built target ") {
                p.push((at..t.len(), Is::Good));
                p.push((t.len() - target.len()..t.len(), Is::Name));
            } else if known {
                // up to what it is done to: `Building CXX object`, `Linking CXX executable`
                let to = [" object ", " executable ", " library ", " module "].iter().find_map(|w| rest.find(w).map(|i| i + w.len() - 1)).or_else(|| rest.find(' ')).unwrap_or(rest.len());
                p.push((at..at + to, Is::Good));
            } else {
                command(t, at, &mut p);
            }
            return Some((p, false));
        }
        None
    }

    /// What is read only in a build.
    fn weak(&mut self, t: &str) -> Option<(Parts, bool)> {
        let mut p: Parts = Vec::new();
        let trimmed = t.trim_start();
        let lead = t.len() - trimmed.len();
        let all = 0..t.len();
        let one = |is: Is| Some((vec![(0..t.len(), is)], false));

        if let Some(parts) = linker(t) {
            self.last = None;
            return Some((parts, false));
        }
        // `error: ...`, `collect2: error: ...`, `/usr/bin/ld: x.o: warning: ...`
        let mut at = lead;
        for _ in 0..3 {
            if let Some((sev, len)) = severity(&t[at..]) {
                p.push((0..at, Is::Faint));
                let is = self.say(sev);
                p.push((at..at + len, is));
                message(t, at + len, sev, &mut p);
                return Some((p, false));
            }
            match t[at..].find(": ") {
                Some(n) if !t[at..at + n].contains(char::is_whitespace) => at += n + 2,
                _ => break,
            }
        }
        // the source, and the marks under it
        if let Some(sev) = self.last {
            let n = digits(trimmed);
            let bar = trimmed[n..].trim_start();
            if bar.starts_with('|') && (n > 0 || lead > 0) {
                let end = t.len() - bar.len() + 1;
                p.push((0..end, Is::Faint));
                if n == 0 {
                    p.push((end..t.len(), Is::Soft(sev)));
                }
                return Some((p, true));
            }
            if trimmed.contains('^') && trimmed.bytes().all(|b| matches!(b, b'^' | b'~' | b' ' | b'-')) {
                return Some((vec![(all, Is::Soft(sev))], true));
            }
            // rustc: `--> a.rs:3:5`, `= note: ...`
            for arrow in ["--> ", "::: "] {
                if trimmed.starts_with(arrow) {
                    return Some((vec![(0..lead + 3, Is::Faint), (lead + 4..t.len(), Is::Place)], false));
                }
            }
            if let Some((s, len)) = trimmed.strip_prefix("= ").and_then(severity) {
                return Some((vec![(0..lead + 2, Is::Faint), (lead + 2..lead + 2 + len, Is::Sev(s))], false));
            }
        }
        // where it was: `In file included from a.h:3,`, `a.cpp: In function 'f':`, `a.cpp:3:4:   required from here`
        for from in ["In file included from ", "from ", "En el fichero incluido desde "] {
            if let Some(rest) = trimmed.strip_prefix(from).filter(|_| from != "from " || lead > 8) {
                let begin = t.len() - rest.len();
                let end = begin + rest.trim_end_matches([':', ',']).len();
                return Some((vec![(all, Is::Faint), (begin..end, Is::Place)], false));
            }
        }
        if let Some(n) = place(trimmed) {
            let end = lead + n;
            p.push((lead..end, Is::Place));
            let after = t[end..].trim_start_matches([':', ' ']);
            let file = &trimmed[..n];
            if lead == 0 && file.contains(".go:") && !after.is_empty() {
                // (go says no `error`)
                p.push((t.len() - after.len()..t.len(), Is::Soft(Sev::Error)));
            } else if after.contains("required from") || after.contains("required by") || after.ends_with(':') {
                p.push((end..t.len(), Is::Faint));
                names(t, end, &mut p);
            }
            return Some((p, false));
        }
        if let Some((file, rest)) = t.split_once(": ").filter(|(f, r)| r.ends_with(':') && f.contains('.') && !f.contains(' ')) {
            if ["In ", "At ", "En ", "Assembler messages"].iter().any(|w| rest.starts_with(w)) {
                p.push((0..file.len(), Is::Place));
                p.push((file.len()..t.len(), Is::Faint));
                names(t, file.len(), &mut p);
                return Some((p, false));
            }
        }
        if let Some(parts) = configures(t).or_else(|| tests(t)) {
            return Some((parts, false));
        }
        // `  CC      a.o`, as the kernel and automake say it; `   Compiling x v0.1` of cargo
        if lead > 0 {
            let verb = trimmed.split_whitespace().next().unwrap_or("");
            let end = lead + verb.len();
            const QUIET: [&str; 31] = [
                "CC", "CXX", "CPP", "LD", "AR", "AS", "CCLD", "CXXLD", "FC", "FCLD", "GEN", "LINK", "HOSTCC", "HOSTCXX", "HOSTLD", "MODPOST", "OBJCOPY", "OBJC", "NM", "STRIP", "RUSTC", "JAVAC", "UPD", "CHK", "WRAP", "CALL",
                "DESCEND", "YACC", "LEX", "SYMLINK", "INSTALL",
            ];
            const CARGO: [&str; 9] = ["Compiling", "Checking", "Finished", "Running", "Building", "Fresh", "Downloaded", "Downloading", "Documenting"];
            if QUIET.contains(&verb) && t[end..].starts_with(' ') {
                return Some((vec![(lead..end, if verb.ends_with("LD") || verb == "LINK" { Is::Good } else { Is::Step })], false));
            }
            if CARGO.contains(&verb) && lead + verb.len() == 12 {
                return Some((vec![(lead..end, Is::Good)], false));
            }
        }
        // how it ended
        if let Some(rest) = t.strip_prefix("ninja: ") {
            return one(if rest.starts_with("build stopped") { Is::Sev(Sev::Error) } else { Is::Faint });
        }
        if t.starts_with("FAILED: ") {
            return Some((vec![(0..7, Is::Sev(Sev::Error)), (8..t.len(), Is::Name)], false));
        }
        if t.starts_with("BUILD SUCCESS") {
            return one(Is::Good);
        }
        if t.starts_with("BUILD FAILED") || t.starts_with("FAILURE: ") || t.starts_with("> Task ") && t.ends_with(" FAILED") {
            return one(Is::Sev(Sev::Error));
        }
        if t.starts_with("> Task ") || t == "compilation terminated." {
            return one(Is::Faint);
        }
        if let Some(sev) = count(t) {
            return one(Is::Soft(sev));
        }
        command(t, 0, &mut p).then_some((p, true))
    }
}

/// What goes after `error`: the names in it, and the option that turns it on or off (`[-Wunused]`).
fn message(t: &str, from: usize, sev: Sev, p: &mut Parts) {
    names(t, from, p);
    if let Some(i) = t.rfind(" [-").filter(|&i| i >= from && t.ends_with(']')) {
        p.push((i + 1..t.len(), Is::Soft(sev)));
    }
}

/// What the linker does not find, or finds twice.
fn linker(t: &str) -> Option<Parts> {
    // (the last ones, as binutils says them in Spanish)
    const WRONG: [&str; 9] = [
        "undefined reference to ", "multiple definition of ", "cannot find -l", "undefined symbol: ", "duplicate symbol: ", "Undefined symbols for architecture ", "symbol(s) not found", "referencia a ", "definiciones múltiples de ",
    ];
    let ld = |s: &str| s.split_once(": ").is_some_and(|(w, _)| !w.contains(' ') && (base(w) == "ld" || base(w).starts_with("ld.") || w.ends_with("-ld")));
    if let Some(i) = WRONG.iter().find_map(|w| t.find(w)) {
        // (at the start, or after who says it: not in the middle of a sentence)
        if i == 0 || t[..i].ends_with(": ") {
            let mut p = vec![(0..i, Is::Faint), (i..t.len(), Is::Soft(Sev::Error))];
            names(t, i, &mut p);
            return Some(p);
        }
    }
    if t.starts_with(">>> ") {
        return Some(vec![(0..t.len(), Is::Faint)]);
    }
    if t.ends_with(':') && (t.contains(": in function `") || t.contains(": en la función ")) {
        let mut p = vec![(0..t.len(), Is::Faint)];
        names(t, 0, &mut p);
        return Some(p);
    }
    (ld(t) && t.contains(": cannot ")).then(|| {
        let i = t.find(": cannot ").map_or(0, |i| i + 2);
        vec![(0..i, Is::Faint), (i..t.len(), Is::Soft(Sev::Error))]
    })
}

/// What cmake, configure and meson find out before the build.
fn configures(t: &str) -> Option<Parts> {
    let end = t.len();
    if let Some(said) = t.strip_prefix("-- ") {
        let mut p = vec![(0..2, Is::Faint)];
        let step = ["Detecting ", "Check for ", "Checking ", "Looking for ", "Performing Test ", "The "].iter().any(|s| said.starts_with(s));
        if step {
            p.push((0..end, Is::Faint));
        }
        if said.starts_with("Configuring incomplete") {
            p.push((3..end, Is::Sev(Sev::Error)));
        } else if said.starts_with("Could NOT find") || said.starts_with("Could not find") {
            p.push((3..end, Is::Soft(Sev::Warn)));
        } else if said.starts_with("Found ") {
            p.push((3..8, Is::Good));
        } else if let Some(n) = ["Configuring done", "Generating done", "Build files have been written to:"].iter().find(|s| said.starts_with(**s)).map(|s| s.len()) {
            p.push((3..3 + n, Is::Good));
        } else if let Some(i) = t.rfind(" - ").filter(|_| step) {
            if matches!(&t[i + 3..], "done" | "yes" | "found" | "works" | "Success") {
                p.push((i + 3..end, Is::Good));
            }
        }
        return Some(p);
    }
    let result = if t.starts_with("checking ") {
        t.rfind("... ").map(|i| i + 4)
    } else if ["Program ", "Run-time dependency ", "Dependency ", "Library ", "Compiler for ", "Has header ", "Checking "].iter().any(|s| t.starts_with(s)) {
        [": YES", ": NO"].iter().find_map(|w| t.rfind(w)).map(|i| i + 2)
    } else {
        None
    }?;
    let is = match t[result..].split_whitespace().next().unwrap_or("") {
        "no" | "NO" => Is::Faint,
        "yes" | "YES" => Is::Good,
        _ => Is::Name,
    };
    Some(vec![(0..result, Is::Faint), (result..end, is)])
}

/// How the tests went: ctest, automake, googletest, go.
fn tests(t: &str) -> Option<Parts> {
    let (good, bad) = (Is::Good, Is::Sev(Sev::Error));
    let trimmed = t.trim_start();
    // ` 1/3 Test  #1: name .....   Passed    0.01 sec`
    if digits(trimmed) > 0 && trimmed.contains(" Test ") && trimmed.contains('#') && t.ends_with(" sec") {
        if let Some(i) = t.rfind(" Passed ") {
            return Some(vec![(i + 1..i + 7, good)]);
        }
        let i = t.find("***")?;
        let to = t[i..].find("  ").map_or(t.len(), |n| i + n);
        return Some(vec![(i..to, bad)]);
    }
    if trimmed.contains("% tests passed, ") && digits(trimmed) > 0 {
        return Some(vec![(0..t.len(), if trimmed.contains(", 0 tests failed") { good } else { bad })]);
    }
    if t.starts_with("The following tests FAILED:") || t.starts_with("Errors while running CTest") {
        return Some(vec![(0..t.len(), bad)]);
    }
    for (word, is) in [
        ("[       OK ]", good), ("[  PASSED  ]", good), ("[  FAILED  ]", bad), ("[ RUN      ]", Is::Faint), ("[----------]", Is::Faint), ("[==========]", Is::Faint),
        ("--- FAIL:", bad), ("--- PASS:", good), ("--- SKIP:", Is::Soft(Sev::Warn)), ("=== RUN ", Is::Faint),
        ("PASS:", good), ("XFAIL:", good), ("FAIL:", bad), ("XPASS:", bad), ("ERROR:", bad), ("SKIP:", Is::Soft(Sev::Warn)),
        ("ok    ", good), ("FAIL    ", bad),
    ] {
        if trimmed.starts_with(word) {
            let lead = t.len() - trimmed.len();
            return Some(vec![(lead..lead + word.trim_end().len(), is)]);
        }
    }
    match t {
        "PASS" => Some(vec![(0..4, good)]),
        "FAIL" => Some(vec![(0..4, bad)]),
        _ => None,
    }
}

/// `2 errors`, `1 warning and 2 errors generated.`: how bad. Not `0 errors`.
fn count(t: &str) -> Option<Sev> {
    let mut worst = None;
    let words: Vec<&str> = t.trim_end_matches('.').split_whitespace().collect();
    if words.is_empty() || words.len() > 6 {
        return None;
    }
    let mut i = 0;
    while i < words.len() {
        match (words[i], words.get(i + 1)) {
            ("and" | "generated", _) if i > 0 => i += 1,
            (n, Some(what)) if digits(n) == n.len() => {
                let sev = match *what {
                    "error" | "errors" => Sev::Error,
                    "warning" | "warnings" => Sev::Warn,
                    _ => return None,
                };
                if n != "0" && worst != Some(Sev::Error) {
                    worst = Some(sev);
                }
                i += 2;
            }
            _ => return None,
        }
    }
    worst
}

/// The words of `t` from `from` on, with what is between quotes in one.
fn words(t: &str, from: usize) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let (mut begin, mut quote, mut skip) = (None, None, false);
    for (i, c) in t[from..].char_indices().map(|(i, c)| (from + i, c)) {
        if std::mem::take(&mut skip) {
            continue;
        }
        if c.is_whitespace() && quote.is_none() {
            if let Some(b) = begin.take() {
                out.push(b..i);
            }
            continue;
        }
        begin.get_or_insert(i);
        match c {
            '\\' => skip = quote != Some('\''),
            '"' | '\'' if quote.is_none() => quote = Some(c),
            c if quote == Some(c) => quote = None,
            _ => {}
        }
    }
    out.extend(begin.map(|b| b..t.len()));
    out
}

/// A command that make shows before it runs it: the compiler, what is compiled and what comes out are seen, the options are
/// faint. False if it is not one.
fn command(t: &str, from: usize, p: &mut Parts) -> bool {
    // (almost no line is one: seen by its first word before anything else)
    let first = base(t[from..].split_whitespace().next().unwrap_or(""));
    if !(compiler(first) || BEFORE.contains(&first) || matches!(first, "cd" | "cmake" | "make" | "gmake" | "libtool:" | "sh" | "bash" | "libtool")) {
        return false;
    }
    let all = words(t, from);
    let has = |r: &Range<usize>, list: &[&str]| t[r.clone()].trim_matches(['"', '\'']).rsplit_once('.').is_some_and(|(_, e)| list.contains(&e));
    let ends = |r: &Range<usize>| matches!(&t[r.clone()], "&&" | "||" | ";" | "|") || t[r.clone()].ends_with(';');
    let mut found = Vec::new();
    let mut known = false;
    for part in all.split_inclusive(ends) {
        let whole = part[0].start..part[part.len() - 1].end;
        found.push((whole, Is::Faint));
        // the compiler: the first word, or after `ccache`, `libtool: compile:`, `/bin/sh ./libtool --mode=link`
        let libtool = part.iter().take(3).any(|r| base(&t[r.clone()]).starts_with("libtool"));
        let is = part.iter().position(|r| {
            let w = &t[r.clone()];
            !(BEFORE.contains(&base(w)) || w.contains('=') || libtool && !compiler(w))
        });
        let Some(k) = is else { continue };
        let program = &t[part[k].clone()];
        let args = &part[k + 1..];
        // what cmake and make tell themselves
        if matches!(base(program), "cmake" | "make" | "gmake") {
            known |= args.iter().any(|r| t[r.clone()].starts_with('-'));
            continue;
        }
        let go = base(program) != "go" || args.first().is_some_and(|r| matches!(&t[r.clone()], "build" | "test" | "vet" | "install" | "generate" | "run"));
        if !compiler(program) || !go || !(base(program) == "go" || args.iter().any(|r| t[r.clone()].starts_with('-') || has(r, &SOURCES) || has(r, &["o", "a", "so"]))) {
            continue;
        }
        known = true;
        found.push((part[k].clone(), Is::Step));
        let mut before = "";
        for r in args.iter().filter(|r| !ends(r)) {
            let w = &t[r.clone()];
            if before == "-o" {
                found.push((r.clone(), Is::Good));
            } else if !w.starts_with('-') && !matches!(before, "-MF" | "-MT" | "-MQ" | "-I" | "-D" | "-isystem" | "-include" | "-L" | "-x" | "-arch") && has(r, &SOURCES) {
                found.push((r.clone(), Is::Name));
            }
            before = w;
        }
    }
    if known {
        p.extend(found);
    }
    known
}

fn style(is: Is) -> Style {
    let th = crate::theme::colors();
    let sev = |s: Sev| match s {
        Sev::Error => th.error,
        Sev::Warn => th.warn,
        Sev::Note => th.accent,
    };
    let of = |c: Color| Style::default().fg(c);
    match is {
        Is::Sev(s) => of(sev(s)).add_modifier(Modifier::BOLD),
        Is::Soft(s) => of(sev(s)),
        Is::Place => of(th.path),
        Is::Good => of(th.success),
        Is::Step => of(th.accent),
        Is::Name => Style::default().add_modifier(Modifier::BOLD),
        Is::Faint => Style::default().add_modifier(Modifier::DIM),
    }
}

/// `line` with its pieces in their styles, but for what has a color of its own.
fn dress(line: Line<'static>, parts: &Parts) -> Line<'static> {
    let len: usize = line.spans.iter().map(|s| s.content.len()).sum();
    let mut what: Vec<Option<Is>> = vec![None; len];
    for (r, is) in parts {
        // (a name in a message in color keeps the color, and is bold)
        what[r.start.min(len)..r.end.min(len)].iter_mut().for_each(|w| {
            *w = match (*w, *is) {
                (Some(Is::Soft(s)), Is::Name) => Some(Is::Sev(s)),
                (_, is) => Some(is),
            }
        });
    }
    let mut at = 0;
    for s in &line.spans {
        // (what comes after an `ESC [ 0 m` has the color of the terminal: none)
        if s.style.fg.is_some_and(|c| c != Color::Reset) {
            what[at..at + s.content.len()].fill(None);
        }
        at += s.content.len();
    }
    let mut runs: Vec<(Range<usize>, Style)> = Vec::new();
    let mut from = 0;
    while from < len {
        let n = what[from..].iter().position(|w| *w != what[from]).unwrap_or(len - from);
        if let Some(is) = what[from] {
            runs.push((from..from + n, style(is)));
        }
        from += n;
    }
    crate::heat::over(line, runs.into_iter())
}

#[cfg(test)]
mod tests_of_builds {
    use super::*;
    use ratatui::text::Span;

    const E: Is = Is::Sev(Sev::Error);
    const W: Is = Is::Sev(Sev::Warn);

    /// What each piece of the last of `lines` is.
    fn pieces(command: &str, lines: &[&str]) -> Vec<(String, Is)> {
        let mut b = Build::new(command);
        let mut out = None;
        for l in lines {
            out = b.read(l);
        }
        let t = lines[lines.len() - 1];
        let mut what: Vec<Option<Is>> = vec![None; t.len()];
        for (r, is) in out.map(|o| o.0).unwrap_or_default() {
            assert!(t.is_char_boundary(r.start) && t.is_char_boundary(r.end), "{t}: {r:?}");
            what[r].fill(Some(is));
        }
        let mut all: Vec<(String, Is)> = Vec::new();
        let mut before = None;
        for (i, c) in t.char_indices() {
            match what[i] {
                Some(is) if before == Some(is) => all.last_mut().unwrap().0.push(c),
                Some(is) => all.push((c.to_string(), is)),
                None => {}
            }
            before = what[i];
        }
        all
    }

    fn has(command: &str, lines: &[&str], piece: &str, is: Is) {
        let p = pieces(command, lines);
        assert!(p.iter().any(|x| x.0.trim() == piece && x.1 == is), "{piece:?} is not {is:?} in {p:?}");
    }

    #[test]
    fn which_commands_build() {
        for yes in ["make -j8", "cd b && cmake ..", "sudo make install", "CC=clang make", "nice -n 10 ninja", "make 2>&1 | tee log", "./configure --prefix=/usr", "arm-none-eabi-gcc-13 -c a.c", "/usr/bin/clang++-18 a.cc", "time g++ a.cpp", "go build ./..."] {
            assert!(builds(yes), "{yes}");
        }
        for no in ["ls make", "vim Makefile", "echo gcc", "git commit -m make", "cat build.log", ""] {
            assert!(!builds(no), "{no}");
        }
    }

    #[test]
    fn what_compilers_say() {
        let l = "/a/bad.cpp:5:68: error: 'undeclared' was not declared in this scope";
        has("ls", &[l], "/a/bad.cpp:5:68", Is::Place);
        has("ls", &[l], "error", E);
        has("ls", &[l], "undeclared", Is::Name);
        let l = "main.cpp:4:17: warning: unused variable ‘x’ [-Wunused-variable]";
        has("make", &[l], "warning", W);
        has("make", &[l], "x", Is::Name);
        has("make", &[l], "[-Wunused-variable]", Is::Soft(Sev::Warn));
        for (l, word, is) in [
            ("a.c:1:10: fatal error: no.h: No such file", "fatal error", E),
            ("A.java:5: error: ';' expected", "error", E),
            ("Program.cs(5,9): error CS0103: The name 'x'", "error CS0103", E),
            ("a.ts:3:4 - error TS2322: Type", "error TS2322", E),
            ("a.c:3:4: aviso: variable sin usar", "aviso", W),
            ("a.s:3: Error: no such instruction", "Error", E),
            ("a.h:3:4: note: declared here", "note", Is::Sev(Sev::Note)),
            ("Makefile:3: *** missing separator.  Stop.", "*** missing separator.  Stop.", E),
        ] {
            has("sh build.sh", &[l], word, is);
        }
        has("make", &["error[E0432]: unresolved import"], "error[E0432]", E);
        has("make", &["collect2: error: ld returned 1 exit status"], "error", E);
        has("make", &["# x", "./main.go:5:2: undefined: y"], "undefined: y", Is::Soft(Sev::Error));
        has("make", &["In file included from /usr/include/a.h:63,"], "/usr/include/a.h:63", Is::Place);
        has("make", &["a.cpp: In function 'int main()':"], "int main()", Is::Name);
        has("make", &["a.cpp:5:63:   required from here"], "a.cpp:5:63", Is::Place);
    }

    #[test]
    fn the_marks_have_the_color_of_what_they_are_of() {
        let (w, e, src, mark) = ("a.c:3:4: warning: x", "a.c:3:4: error: x", "    4 | int main(){ int x; }", "      |                 ^~~");
        has("make", &[w, src, mark], "^~~", Is::Soft(Sev::Warn));
        has("make", &[e, src, mark], "^~~", Is::Soft(Sev::Error));
        assert_eq!(pieces("make", &[e, src]), [("    4 |".to_string(), Is::Faint)]);
        // without a bar, as javac
        has("javac A.java", &["A.java:5: error: x", "    int a = 1", "             ^"], "^", Is::Soft(Sev::Error));
        // a table that has nothing to do with it
        assert!(pieces("make", &["    4 | four"]).is_empty());
        assert!(pieces("make", &[e, "a", "b", "c", "    4 | four"]).is_empty());
    }

    #[test]
    fn make_cmake_and_the_linker() {
        has("ls", &["make[2]: *** [a.make:102: app] Error 1"], "*** [a.make:102: app] Error 1", E);
        has("ls", &["make: [Makefile:3: clean] Error 1 (ignored)"], "[Makefile:3: clean] Error 1 (ignored)", Is::Soft(Sev::Warn));
        assert_eq!(pieces("make", &["make[1]: Entering directory '/x/error'"]).iter().filter(|p| p.1 != Is::Faint).count(), 0);
        has("ls", &["[ 16%] Building C object CMakeFiles/util.dir/error.c.o"], "[ 16%]", Is::Step);
        has("ls", &["[3/10] Linking CXX executable app"], "Linking CXX executable", Is::Good);
        has("cmake .", &["-- Detecting C compile features - done"], "done", Is::Good);
        has("cmake .", &["-- Could NOT find ZLIB (missing: ZLIB_LIBRARY)"], "Could NOT find ZLIB (missing: ZLIB_LIBRARY)", Is::Soft(Sev::Warn));
        has("cmake .", &["-- Configuring incomplete, errors occurred!"], "Configuring incomplete, errors occurred!", E);
        let at = "CMake Error at CMakeLists.txt:4 (message):";
        has("cmake .", &[at], "CMakeLists.txt:4", Is::Place);
        has("cmake .", &[at, "  be careful"], "be careful", Is::Soft(Sev::Error));
        has("cmake .", &[at, "  be careful", "", "-- Generating done (0.0s)"], "Generating done", Is::Good);
        let l = "main.cpp:(.text+0x4a): undefined reference to `nolink()'";
        has("make", &[l], "nolink()", Is::Name);
        has("make", &[l], "undefined reference to `", Is::Soft(Sev::Error));
        has("make", &["/usr/bin/ld: cannot find -lfoo: No such file or directory"], "cannot find -lfoo: No such file or directory", Is::Soft(Sev::Error));
        has("make", &["  CC      kernel/fork.o"], "CC", Is::Step);
        has("make", &["checking for gcc... yes"], "yes", Is::Good);
        has("ctest", &["1/2 Test #1: a ................   Passed    0.01 sec"], "Passed", Is::Good);
        has("ctest", &["2/2 Test #2: b ................***Failed    0.01 sec"], "***Failed", E);
        // (a tab has become spaces by the time it is read)
        let tabbed = crate::look::text_of(&crate::ui::ansi_line("ok  \tx/y\t0.01s")).into_owned();
        has("go test ./...", &[&tabbed], "ok", Is::Good);
        let tabbed = crate::look::text_of(&crate::ui::ansi_line("FAIL\tx/y\t0.01s")).into_owned();
        has("go test ./...", &[&tabbed], "FAIL", E);
        has("ctest", &["50% tests passed, 1 tests failed out of 2"], "50% tests passed, 1 tests failed out of 2", E);
    }

    #[test]
    fn a_command_shows_what_it_compiles() {
        let l = "/usr/bin/c++   -Wall -Werror -DX=\"a b\" -MF x.d -o error.o -c /p/main.cpp";
        has("make", &[l], "/usr/bin/c++", Is::Step);
        has("make", &[l], "error.o", Is::Good);
        has("make", &[l], "/p/main.cpp", Is::Name);
        assert!(!pieces("make", &[l]).iter().any(|p| matches!(p.1, Is::Sev(_) | Is::Soft(_))));
        has("make", &["cd /x && ccache gcc -O2 -c a.c"], "gcc", Is::Step);
        has("make", &["libtool: compile:  gcc -g -c a.c -o a.o"], "a.o", Is::Good);
        for no in ["go away", "as you see, it works", "ar is a program", "cc: someone", "cd is not enough"] {
            assert!(pieces("make run", &[no]).is_empty(), "{no}");
        }
    }

    #[test]
    fn what_is_not_a_build_is_left_alone() {
        for no in ["-- a comment", "error: x", "  CC      a.o", "checking for x... yes", "12:30:45: error: x", "[3/10] foo", "2 errors", "gcc -c a.c", "make the bed", "see a.c:3: it is there", "ñ:3", "PASS"] {
            assert!(pieces("cat x", &[no]).is_empty(), "{no}");
        }
        for no in ["0 errors", "no errors found", "this warning: is mine", "a sentence with an undefined reference to nothing", "Building the future", "", "   "] {
            assert!(pieces("make", &[no]).is_empty(), "{no}");
        }
    }

    #[test]
    fn the_text_and_its_own_colors_stay() {
        let own = Style::default().fg(Color::Magenta);
        let l = Line::from(vec![Span::raw("a.c:3:4: "), Span::styled("warning: ", own), Span::raw("unused ‘ñ’")]);
        let out = Build::new("make").paint(l.clone());
        assert_eq!(crate::look::text_of(&out.line), crate::look::text_of(&l));
        assert!(out.known && out.line.spans.contains(&Span::styled("warning: ", own)));
        assert_eq!(out.line.spans[0].style.fg, Some(crate::theme::colors().path));
    }

    #[test]
    fn what_goes_after_a_reset_has_no_color_of_its_own() {
        let mut b = Build::new("make");
        // as gcc writes it on a terminal
        let out = b.paint(crate::ui::ansi_line("\x1b[01m\x1b[Ka.c:3:4:\x1b[m\x1b[K \x1b[01;35m\x1b[Kwarning: \x1b[m\x1b[Kunused [\x1b[01;35m\x1b[K-Wx\x1b[m\x1b[K]")).line;
        let of = |t: &str| out.spans.iter().find(|s| s.content.contains(t)).and_then(|s| s.style.fg);
        assert_eq!((of("a.c:3:4"), of("warning")), (Some(crate::theme::colors().path), Some(Color::Magenta)));
        let out = b.paint(crate::ui::ansi_line("\x1b[0m-- Configuring done (0.6s)")).line;
        assert!(out.spans.iter().any(|s| s.content == "Configuring done" && s.style.fg == Some(crate::theme::colors().success)));
    }

    #[test]
    fn nothing_that_is_printed_breaks_it() {
        let bits = ["a.c", ":3", ":", "(4,5)", " ", "error", ": ", "[", "]", "'", "`", "‘", "ñ", "|", "^", "make", "[1]", "*** ", "-- ", " - ", "gcc ", "-o ", "\"", "\\", "CMake Error", " at ", " (", "%", "3/4", "checking ", "... ", "\t", "***", " Test #", " sec", "日本"];
        let mut n: usize = 7;
        for _ in 0..40_000 {
            let mut t = String::new();
            for _ in 0..n % 9 + 1 {
                n = n.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                t.push_str(bits[(n >> 33) % bits.len()]);
            }
            let mut b = Build::new("make");
            b.read("a.c:1:1: error: x");
            let out = b.paint(Line::from(t.clone()));
            assert_eq!(crate::look::text_of(&out.line), t);
        }
    }
}

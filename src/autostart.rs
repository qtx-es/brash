//! `brash --autostart` / `--no-autostart`: the lines of the shells' startup files that start brash,
//! for a brash that was not installed with `install.sh` (cargo, a package, from source).
//!
//! It does what `install.sh` does (same shells, files, conditions and marks), so `uninstall.sh`
//! removes these lines too, and neither adds them twice. `tests/cli.rs` checks that both write
//! the same code.

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

const BEGIN_MARK: &str = "# >>> brash >>>";
const END_MARK: &str = "# <<< brash <<<";

const SHELLS: &[&str] = &["bash", "zsh", "fish", "tcsh", "csh", "nu", "xonsh", "elvish", "pwsh"];

/// Where the startup files are.
struct Dirs {
    home: PathBuf,
    config: PathBuf,
    zdot: PathBuf,
    xdg_set: bool,
    macos: bool,
}

impl Dirs {
    fn from_env() -> Option<Dirs> {
        let var = |n| std::env::var_os(n).filter(|v| !v.is_empty()).map(PathBuf::from);
        let home = var("HOME")?;
        let xdg = var("XDG_CONFIG_HOME");
        Some(Dirs {
            xdg_set: xdg.is_some(),
            config: xdg.unwrap_or_else(|| home.join(".config")),
            zdot: var("ZDOTDIR").unwrap_or_else(|| home.clone()),
            macos: cfg!(target_os = "macos"),
            home,
        })
    }

    /// The startup file of a shell: where an interactive session reads its settings.
    fn rc_file(&self, shell: &str) -> PathBuf {
        match shell {
            "bash" => self.home.join(if self.macos { ".bash_profile" } else { ".bashrc" }),
            "zsh" => self.zdot.join(".zshrc"),
            "fish" => self.config.join("fish/config.fish"),
            "tcsh" => self.home.join(".tcshrc"),
            "csh" => self.home.join(".cshrc"),
            "nu" if self.macos && !self.xdg_set => self.home.join("Library/Application Support/nushell/config.nu"),
            "nu" => self.config.join("nushell/config.nu"),
            "xonsh" => self.home.join(".xonshrc"),
            "elvish" => self.config.join("elvish/rc.elv"),
            _ => self.config.join("powershell/Microsoft.PowerShell_profile.ps1"),
        }
    }

    /// Every file that may have the lines, for any system and shell.
    fn all_rc_files(&self) -> Vec<PathBuf> {
        let mut files: Vec<PathBuf> = SHELLS.iter().map(|s| self.rc_file(s)).collect();
        for other in [".bashrc", ".bash_profile", "Library/Application Support/nushell/config.nu"] {
            files.push(self.home.join(other));
        }
        files.push(self.config.join("nushell/config.nu"));
        files.sort();
        files.dedup();
        files
    }
}

/// The lines that start brash: only in a terminal, not inside brash, and only if it is there.
fn block(shell: &str, bin: &str) -> String {
    let code = match shell {
        "bash" => r#"if [[ $- == *i* ]] && [ -t 0 ] && [ -t 1 ] && [ -z "$BRASH" ] && [ -x "@" ]; then
    exec "@"
fi"#,
        "zsh" => r#"if [[ -o interactive && -t 0 && -t 1 && -z "$BRASH" && -x "@" ]]; then
    exec "@"
fi"#,
        "fish" => r#"if status is-interactive; and isatty stdin; and isatty stdout; and test -z "$BRASH"; and test -x "@"
    exec "@"
end"#,
        "tcsh" | "csh" => r#"if ($?prompt && ! $?BRASH && -x "@") then
    exec "@"
endif"#,
        "nu" => r#"if ($env.BRASH? | is-empty) and (is-terminal --stdin) and (is-terminal --stdout) and ("@" | path exists) {
    exec "@"
}"#,
        "xonsh" => r#"import os as _os, sys as _sys
if _sys.stdin.isatty() and _sys.stdout.isatty() and not _os.environ.get("BRASH") and _os.access("@", _os.X_OK):
    _os.execv("@", ["@"])"#,
        "elvish" => r#"if (and (not (has-env BRASH)) ?(test -t 0) ?(test -t 1) ?(test -x "@")) {
    exec "@"
}"#,
        _ => r#"if (-not $env:BRASH -and -not [Console]::IsInputRedirected -and -not [Console]::IsOutputRedirected -and (Test-Path "@")) {
    & "@"
    exit
}"#,
    };
    format!(
        "{BEGIN_MARK}\n\
         # Added by brash --autostart: start brash, and leave this shell when you leave brash.\n\
         # Remove these lines (or run brash --no-autostart) to stop.\n\
         {}\n{END_MARK}\n",
        code.replace('@', bin)
    )
}

/// `text` without the blocks (and the blank line before each), and whether there was any.
/// `Err` when a block is not closed: removing it would take everything after it.
fn without_block(text: &[u8]) -> Result<Option<Vec<u8>>, ()> {
    let mut out: Vec<&[u8]> = Vec::new();
    let (mut inside, mut found) = (false, false);
    for line in text.split_inclusive(|&b| b == b'\n') {
        let bare = line.strip_suffix(b"\n").unwrap_or(line);
        if bare == BEGIN_MARK.as_bytes() {
            if out.last() == Some(&&b"\n"[..]) {
                out.pop();
            }
            inside = true;
            found = true;
        }
        if !inside {
            out.push(line);
        }
        if bare == END_MARK.as_bytes() {
            inside = false;
        }
    }
    if inside {
        return Err(());
    }
    Ok(found.then(|| out.concat()))
}

fn in_path(name: &str) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|d| d.join(name))
        .find(|p| p.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0))
}

/// The path the startup files will run: the `brash` of the `PATH` when it is this one (a link
/// such as Homebrew's stays valid after an update, what it points to does not), else this binary.
fn own_path() -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| format!("cannot tell where brash is: {e}"))?;
    let same = |p: &Path| p.is_absolute() && p.canonicalize().ok() == exe.canonicalize().ok();
    let path = in_path("brash").filter(|p| same(p)).unwrap_or(exe);
    match path.to_str() {
        // it goes between double quotes in nine languages
        Some(s) if !s.contains(['"', '$', '`', '\\', '\n']) => Ok(s.to_string()),
        _ => Err(format!("the path of brash ({}) has characters that cannot go in a startup file", path.display())),
    }
}

fn add(dirs: &Dirs, shell: &str, bin: &str) -> std::io::Result<()> {
    let rc = dirs.rc_file(shell);
    let old = match std::fs::read(&rc) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e),
    };
    if old.split(|&b| b == b'\n').any(|l| l == BEGIN_MARK.as_bytes()) {
        println!("  {shell}: {} already starts brash", rc.display());
        return Ok(());
    }
    if let Some(parent) = rc.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut file = std::fs::OpenOptions::new().create(true).append(true).open(&rc)?;
    let gap = if old.is_empty() { "" } else { "\n" };
    file.write_all(format!("{gap}{}", block(shell, bin)).as_bytes())?;
    println!("  {shell}: added to {}", rc.display());
    Ok(())
}

fn ask(question: &str) -> bool {
    print!("{question} [y/N] ");
    let _ = std::io::stdout().flush();
    let mut answer = String::new();
    if std::io::stdin().lock().read_line(&mut answer).is_err() {
        return false;
    }
    matches!(answer.trim().to_lowercase().as_str(), "y" | "yes" | "s" | "si" | "sí")
}

/// `brash --autostart [SHELL...]`: with names, add the lines for those; without, ask for each
/// shell found. Gives the exit status.
pub fn enable(names: &[String]) -> i32 {
    let Some(dirs) = Dirs::from_env() else {
        eprintln!("brash: HOME is not set");
        return 1;
    };
    if let Some(bad) = names.iter().find(|n| !SHELLS.contains(&n.as_str())) {
        eprintln!("brash: --autostart does not know the shell \"{bad}\" (it knows: {})", SHELLS.join(" "));
        return 2;
    }
    let bin = match own_path() {
        Ok(b) => b,
        Err(e) => {
            eprintln!("brash: {e}");
            return 1;
        }
    };
    let chosen: Vec<String> = if !names.is_empty() {
        names.to_vec()
    } else {
        // csh is tcsh on macOS and some Linux systems: offer one of them
        let found: Vec<&str> = SHELLS
            .iter()
            .copied()
            .filter(|s| in_path(s).is_some() && !(*s == "csh" && in_path("tcsh").is_some()))
            .collect();
        if found.is_empty() {
            println!("no known shell found in the PATH");
            return 0;
        }
        if !crate::cli::is_tty(0) {
            eprintln!("brash: no terminal to ask on: name the shells, as in brash --autostart {}", found.join(" "));
            return 2;
        }
        println!("Shells found: {}", found.join(" "));
        println!("brash can start by itself in them: a few lines at the end of the shell's startup file");
        println!("run {bin} instead of the shell, so leaving brash ends the session too.");
        found
            .into_iter()
            .filter(|s| ask(&format!("Start brash from {s} ({})?", dirs.rc_file(s).display())))
            .map(str::to_string)
            .collect()
    };
    if chosen.is_empty() {
        println!("nothing changed");
        return 0;
    }
    let mut status = 0;
    for shell in &chosen {
        if let Err(e) = add(&dirs, shell, &bin) {
            eprintln!("brash: {}: {e}", dirs.rc_file(shell).display());
            status = 1;
        }
    }
    if status == 0 {
        println!("Open a new terminal to see it. Undo it with: brash --no-autostart");
    }
    status
}

/// `brash --no-autostart`: take the lines out of every startup file that has them.
pub fn disable() -> i32 {
    let Some(dirs) = Dirs::from_env() else {
        eprintln!("brash: HOME is not set");
        return 1;
    };
    let (mut status, mut removed) = (0, false);
    for rc in dirs.all_rc_files() {
        let Ok(old) = std::fs::read(&rc) else { continue };
        match without_block(&old) {
            Ok(None) => {}
            // written in place: the file keeps its permissions, and a link stays a link
            Ok(Some(new)) => match std::fs::write(&rc, new) {
                Ok(()) => {
                    println!("Removed the brash lines from {}", rc.display());
                    removed = true;
                }
                Err(e) => {
                    eprintln!("brash: {}: {e}", rc.display());
                    status = 1;
                }
            },
            Err(()) => {
                eprintln!("brash: left {} as it is: it has \"{BEGIN_MARK}\" but no \"{END_MARK}\" after it", rc.display());
                status = 1;
            }
        }
    }
    if !removed && status == 0 {
        println!("no startup file starts brash");
    }
    status
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_block_is_removed_with_the_blank_line_before_it_and_nothing_else() {
        let before = b"alias a=b\n";
        let with = [&before[..], b"\n", block("bash", "/x/brash").as_bytes(), b"after\n"].concat();
        assert_eq!(without_block(&with), Ok(Some(b"alias a=b\nafter\n".to_vec())));
        assert_eq!(without_block(before), Ok(None));
        // a line that only mentions the mark is not one; bytes that are not UTF-8 stay
        assert_eq!(without_block(b"echo '# >>> brash >>>'\n\xff\n"), Ok(None));
        assert_eq!(without_block(b"# >>> brash >>>\nexec brash\nmy own lines\n"), Err(()));
    }
}

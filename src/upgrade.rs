//! `brash-update` and the check at startup: look for a newer release and install it.
//!
//! The newest release is found by asking GitHub where `releases/latest` leads (no API, no
//! token). It is installed by the `install.sh` of that same release, which checks the sha256 of
//! the download, so there is a single way to install and it is the one that is tested. The
//! binary is replaced in the directory it runs from; the running brash keeps going, and the new
//! one is used from the next start.
//!
//! Only a brash that came from a release by itself (`install.sh`) replaces itself. One that was
//! built from source (`cargo install`...) or installed by a package manager belongs to whoever
//! installed it: nothing is installed at startup, and `brash-update` only says what is new.
//!
//! A brash that is not going to install it (one of those, or `auto_upgrade = 0`) only says, faintly
//! and for a few seconds, that there is a new one (`start_check`, off with `update_notice = 0`).
//!
//! Two ways in: at startup (`start_auto`, in the background, told at the right of the bar), and
//! `brash-update` (`interactive`, which runs in the real terminal: it prints what is new and asks).

use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const CURRENT: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Debug, PartialEq)]
enum State {
    Idle,
    Installing(String),
    Installed(String),
    Failed(String),
}

static STATE: Mutex<(State, Option<Instant>)> = Mutex::new((State::Idle, None));

/// The newer release found at startup, and when: only to say it, nothing installs it.
static AVAILABLE: Mutex<Option<(String, Instant)>> = Mutex::new(None);

/// How long that is said for.
const SAY_FOR: Duration = Duration::from_secs(15);

fn set(s: State) {
    *STATE.lock().unwrap() = (s, Some(Instant::now()));
}

/// Set by the release workflow, and by nothing else, when it builds the published binaries.
const RELEASE_BUILD: bool = option_env!("BRASH_SELF_UPDATE").is_some();

/// Whether a binary at `exe` may replace itself: a release binary outside the places that a
/// package manager owns (the .deb and pacman packages carry the release binary in /usr/bin).
fn may_replace(release_build: bool, exe: &Path) -> bool {
    let owned = ["/usr/bin", "/usr/sbin", "/bin", "/sbin"].iter().any(|d| exe.parent() == Some(Path::new(d)));
    let path = exe.to_string_lossy();
    let managed = ["/nix/store/", "/Cellar/", "/mise/installs/", "/.cargo/bin/"].iter().any(|d| path.contains(d));
    release_build && !owned && !managed
}

pub fn self_updates() -> bool {
    std::env::current_exe().is_ok_and(|exe| may_replace(RELEASE_BUILD, &exe.canonicalize().unwrap_or(exe)))
}

/// What the bar says about the upgrade, if anything: it goes at the right of the command line.
pub fn notice() -> Option<String> {
    let (state, since) = STATE.lock().unwrap().clone();
    let age = since.map_or(Duration::ZERO, |t| t.elapsed());
    match state {
        State::Idle => None,
        State::Installing(v) => Some(format!("installing brash {v}…")),
        State::Installed(v) => Some(format!("brash {v} installed: restart to use it")),
        State::Failed(e) if age < Duration::from_secs(30) => Some(format!("upgrade failed: {e}")),
        _ => None,
    }
}

/// What the bar says, faintly, about a release that is not going to be installed by itself.
pub fn available() -> Option<String> {
    let found = AVAILABLE.lock().unwrap();
    let (tag, since) = found.as_ref()?;
    (since.elapsed() < SAY_FOR).then(|| format!("brash {} available: brash-update", tag.trim_start_matches('v')))
}

/// `BRASH_NO_UPGRADE` (not empty): nothing is looked for at startup.
fn turned_off() -> bool {
    std::env::var_os("BRASH_NO_UPGRADE").is_some_and(|v| !v.is_empty())
}

/// At startup, when nothing will be installed: look, and remember a newer release to say it.
pub fn start_check() {
    if turned_off() {
        return;
    }
    std::thread::spawn(|| {
        // being offline is not worth a word
        if let Ok(tag) = latest_tag() {
            if is_newer(&tag, CURRENT) {
                *AVAILABLE.lock().unwrap() = Some((tag, Instant::now()));
            }
        }
    });
}

/// `1.2.3` / `v1.2.3` as numbers; anything else is not a version.
fn parse_version(v: &str) -> Option<Vec<u64>> {
    let v = v.trim().trim_start_matches('v');
    let core = v.split(['-', '+']).next()?;
    let nums: Option<Vec<u64>> = core.split('.').map(|p| p.parse().ok()).collect();
    nums.filter(|n| !n.is_empty())
}

fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version(current)) {
        (Some(mut a), Some(mut b)) => {
            let n = a.len().max(b.len());
            a.resize(n, 0);
            b.resize(n, 0);
            a > b
        }
        _ => false,
    }
}

fn repo() -> String {
    std::env::var("BRASH_REPO").ok().filter(|r| !r.is_empty()).unwrap_or_else(|| "qtx-es/brash".into())
}

fn have(tool: &str) -> bool {
    Command::new(tool).arg("--version").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok()
}

/// The tag of the newest release (`v0.2.0`): where `releases/latest` redirects to.
fn latest_tag() -> Result<String, String> {
    let url = format!("https://github.com/{}/releases/latest", repo());
    let text = if have("curl") {
        let o = Command::new("curl")
            .args(["-fsSIL", "-m", "15", "--proto-redir", "=https", "-o", "/dev/null", "-w", "%{url_effective}", &url])
            .stdin(Stdio::null())
            .output()
            .map_err(|e| e.to_string())?;
        if !o.status.success() {
            return Err("could not reach GitHub".into());
        }
        String::from_utf8_lossy(&o.stdout).to_string()
    } else if have("wget") {
        let o = Command::new("wget")
            .args(["-q", "-T", "15", "--spider", "--max-redirect=0", "-S", &url])
            .stdin(Stdio::null())
            .output()
            .map_err(|e| e.to_string())?;
        String::from_utf8_lossy(&o.stderr).lines().find(|l| l.trim_start().to_ascii_lowercase().starts_with("location:")).unwrap_or("").to_string()
    } else {
        return Err("curl or wget is needed".into());
    };
    let tag = text.rsplit("/tag/").next().filter(|_| text.contains("/tag/")).unwrap_or("").trim();
    if parse_version(tag).is_some() {
        Ok(tag.to_string())
    } else {
        Err("no release found".into())
    }
}

/// Download the installer of release `tag` and run it for the directory this brash lives in.
fn install(tag: &str) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = exe.parent().ok_or("no directory for the binary")?;
    let url = format!("https://raw.githubusercontent.com/{}/{}/install.sh", repo(), tag);
    let get = if have("curl") { r#"curl -fsSL --proto-redir '=https' "$1" -o "$t""# } else { r#"wget -q "$1" -O "$t""# };
    let script = format!(
        r#"t=$(mktemp) || exit 1; {get} && sh "$t" --version "$2" --dir "$3" --no-config --no-autostart >"$t.log" 2>&1; rc=$?; [ $rc -eq 0 ] || tail -n 3 "$t.log" >&2; rm -f "$t" "$t.log"; exit $rc"#
    );
    let o = Command::new("sh")
        .args(["-c", &script, "brash-update", &url, tag])
        .arg(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .output()
        .map_err(|e| e.to_string())?;
    if o.status.success() {
        return Ok(());
    }
    let err = String::from_utf8_lossy(&o.stderr);
    let last = err.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("the installer failed");
    Err(last.trim_start_matches("install.sh: ").to_string())
}

/// The text at `url`, with curl or wget.
fn fetch(url: &str) -> Result<String, String> {
    let o = if have("curl") {
        Command::new("curl").args(["-fsSL", "-m", "15", "--proto-redir", "=https", url]).stdin(Stdio::null()).output()
    } else if have("wget") {
        Command::new("wget").args(["-q", "-T", "15", "-O", "-", url]).stdin(Stdio::null()).output()
    } else {
        return Err("curl or wget is needed".into());
    };
    let o = o.map_err(|e| e.to_string())?;
    if o.status.success() {
        Ok(String::from_utf8_lossy(&o.stdout).to_string())
    } else {
        Err("could not download it".into())
    }
}

/// The sections of a `CHANGELOG.md` (`## 0.1.5`, `## [0.1.5] - date`, `## v0.1.5`) for the
/// versions after `current`, up to `latest`, newest first, as the file has them.
fn changelog_since(text: &str, current: &str, latest: &str) -> String {
    let mut out = String::new();
    let mut keep = false;
    for line in text.lines() {
        if let Some(head) = line.strip_prefix("## ") {
            let version = head.trim().trim_start_matches('[').split([']', ' ']).next().unwrap_or("");
            keep = parse_version(version).is_some() && is_newer(version, current) && !is_newer(version, latest);
            if keep {
                out.push_str(&format!("{}\n", head.trim()));
            }
        } else if keep {
            out.push_str(line);
            out.push('\n');
        }
    }
    out.trim_end().to_string()
}

/// Ask a yes/no question on the terminal; Enter means yes.
fn confirm(question: &str) -> bool {
    use std::io::Write;
    print!("{question} [Y/n] ");
    let _ = std::io::stdout().flush();
    let mut answer = String::new();
    if std::io::stdin().read_line(&mut answer).is_err() {
        return false;
    }
    matches!(answer.trim().to_lowercase().as_str(), "" | "y" | "yes" | "s" | "si" | "sí")
}

/// `brash-update` (and `brash --update`): look for a new release, say what is new, and offer to
/// install it. It talks on the terminal, and gives the exit status of the command.
pub fn interactive() -> i32 {
    println!("brash {CURRENT}: looking for a new version…");
    let tag = match latest_tag() {
        Ok(t) => t,
        Err(e) => {
            eprintln!("brash-update: {e}");
            return 1;
        }
    };
    if !is_newer(&tag, CURRENT) {
        println!("brash {CURRENT} is the latest version");
        return 0;
    }
    println!("brash {} is available (this is {CURRENT})", tag.trim_start_matches('v'));
    let url = format!("https://raw.githubusercontent.com/{}/{}/CHANGELOG.md", repo(), tag);
    match fetch(&url) {
        Ok(text) => {
            let news = changelog_since(&text, CURRENT, &tag);
            if !news.is_empty() {
                println!("\n{news}\n");
            }
        }
        Err(_) => println!("(the changelog could not be read: https://github.com/{}/releases/tag/{})", repo(), tag),
    }
    if !self_updates() {
        println!("this brash does not update itself (only one installed with install.sh, by curl, does):");
        println!("update it the way you installed it");
        println!("(cargo install brash-cli, your package manager, or the package of the new release:");
        println!(" https://github.com/{}/releases/tag/{})", repo(), tag);
        return 0;
    }
    if !confirm(&format!("Update to brash {}?", tag.trim_start_matches('v'))) {
        println!("not updated");
        return 0;
    }
    println!("installing brash {}…", tag.trim_start_matches('v'));
    match install(&tag) {
        Ok(()) => {
            println!("brash {} installed: restart brash to use it", tag.trim_start_matches('v'));
            0
        }
        Err(e) => {
            eprintln!("brash-update: {e}");
            1
        }
    }
}

/// The check at startup: quiet unless there is something to install.
fn run() {
    if turned_off() {
        return;
    }
    // being offline is not worth a word
    let Ok(tag) = latest_tag() else { return };
    if !is_newer(&tag, CURRENT) {
        return;
    }
    set(State::Installing(tag.clone()));
    match install(&tag) {
        Ok(()) => set(State::Installed(tag)),
        Err(e) => set(State::Failed(e)),
    }
}

/// Said at startup when `brash.conf` asks (line `line`) for an update that cannot be.
pub fn cannot_update(line: usize) -> String {
    format!("brash.conf: line {line}: auto_upgrade = 1 has no effect: only a brash installed with install.sh (the curl command of the README) updates itself")
}

/// At startup (`[system] auto_upgrade`, on by default): look, and install if there is a new one.
pub fn start_auto() {
    if turned_off() {
        return;
    }
    std::thread::spawn(run);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_release_binary_of_its_own_replaces_itself() {
        let may = |release, exe: &str| may_replace(release, Path::new(exe));
        assert!(may(true, "/home/u/.local/bin/brash"));
        assert!(may(true, "/usr/local/bin/brash"));
        // built from source, wherever it is
        assert!(!may(false, "/home/u/.local/bin/brash"));
        // owned by a package manager
        assert!(!may(true, "/usr/bin/brash"));
        assert!(!may(true, "/opt/homebrew/Cellar/brash/0.1.10/bin/brash"));
        assert!(!may(true, "/nix/store/abc-brash/bin/brash"));
        assert!(!may(true, "/home/u/.cargo/bin/brash"));
    }

    #[test]
    fn versions_are_compared_as_numbers() {
        assert!(is_newer("v0.1.5", "0.1.4"));
        assert!(is_newer("0.10.0", "0.9.9"));
        assert!(is_newer("1.0", "0.9.9"));
        assert!(!is_newer("v0.1.4", "0.1.4"));
        assert!(!is_newer("0.1.3", "0.1.4"));
        assert!(!is_newer("nonsense", "0.1.4"));
    }

    #[test]
    fn the_changelog_gives_what_is_new_and_nothing_else() {
        let text = "# Changelog\n\n## Unreleased\n- later\n\n## [0.1.6] - 2026-12-10\n- six\n\n## 0.1.5\n- five\n- more\n\n## v0.1.4\n- four\n";
        let got = changelog_since(text, "0.1.4", "v0.1.6");
        assert_eq!(got, "[0.1.6] - 2026-12-10\n- six\n\n0.1.5\n- five\n- more");
        // not past the release being installed
        assert_eq!(changelog_since(text, "0.1.4", "0.1.5"), "0.1.5\n- five\n- more");
        assert_eq!(changelog_since(text, "0.1.6", "0.1.6"), "");
    }
}

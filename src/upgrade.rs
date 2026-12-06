//! `brash-upgrade` and the check at startup: look for a newer release and install it.
//!
//! The newest release is found by asking GitHub where `releases/latest` leads (no API, no
//! token). It is installed by the `install.sh` of that same release, which checks the sha256 of
//! the download, so there is a single way to install and it is the one that is tested. The
//! binary is replaced in the directory it runs from; the running brash keeps going, and the new
//! one is used from the next start.

use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const CURRENT: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Debug, PartialEq)]
enum State {
    Idle,
    Checking,
    Installing(String),
    Installed(String),
    UpToDate,
    Failed(String),
}

static STATE: Mutex<(State, Option<Instant>)> = Mutex::new((State::Idle, None));

fn set(s: State) {
    *STATE.lock().unwrap() = (s, Some(Instant::now()));
}

/// What the bar says about the upgrade, if anything: it goes at the right of the command line.
pub fn notice() -> Option<String> {
    let (state, since) = STATE.lock().unwrap().clone();
    let age = since.map_or(Duration::ZERO, |t| t.elapsed());
    match state {
        State::Idle => None,
        State::Checking => Some("looking for a new version…".into()),
        State::Installing(v) => Some(format!("installing brash {v}…")),
        State::Installed(v) => Some(format!("brash {v} installed: restart to use it")),
        State::UpToDate if age < Duration::from_secs(8) => Some(format!("brash {CURRENT} is the latest version")),
        State::Failed(e) if age < Duration::from_secs(30) => Some(format!("upgrade failed: {e}")),
        _ => None,
    }
}

fn busy() -> bool {
    matches!(STATE.lock().unwrap().0, State::Checking | State::Installing(_))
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
    std::env::var("BRASH_REPO").ok().filter(|r| !r.is_empty()).unwrap_or_else(|| "s-brue/brash".into())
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
        .args(["-c", &script, "brash-upgrade", &url, tag])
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

fn run(manual: bool) {
    if !manual && std::env::var_os("BRASH_NO_UPGRADE").is_some() {
        return;
    }
    let tag = match latest_tag() {
        Ok(t) => t,
        // at startup, being offline is not worth a word
        Err(e) if !manual => {
            let _ = e;
            set(State::Idle);
            return;
        }
        Err(e) => return set(State::Failed(e)),
    };
    if !is_newer(&tag, CURRENT) {
        return set(if manual { State::UpToDate } else { State::Idle });
    }
    set(State::Installing(tag.clone()));
    match install(&tag) {
        Ok(()) => set(State::Installed(tag)),
        Err(e) => set(State::Failed(e)),
    }
}

/// `brash-upgrade`: in the background (the bar keeps working); the bar tells how it goes.
/// False if one is already going.
pub fn start_manual() -> bool {
    if busy() {
        return false;
    }
    set(State::Checking);
    std::thread::spawn(|| run(true));
    true
}

/// At startup (`[system] auto_upgrade`, on by default): look, and install if there is a new one.
pub fn start_auto() {
    if std::env::var_os("BRASH_NO_UPGRADE").is_some() {
        return;
    }
    std::thread::spawn(|| run(false));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_compared_as_numbers() {
        assert!(is_newer("v0.1.5", "0.1.4"));
        assert!(is_newer("0.10.0", "0.9.9"));
        assert!(is_newer("1.0", "0.9.9"));
        assert!(!is_newer("v0.1.4", "0.1.4"));
        assert!(!is_newer("0.1.3", "0.1.4"));
        assert!(!is_newer("nonsense", "0.1.4"));
    }
}

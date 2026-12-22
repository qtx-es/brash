//! `brash-rehearse COMMAND` (`Alt+Z`): the command runs for real, but in a copy of the folder that nobody else sees, and
//! what it would have changed is shown. Then it is kept, all of it or some, or thrown away.
//!
//! On Linux the folder is an overlay in namespaces of its own (no root is needed): what is written goes to another place, the
//! rest of the disk cannot be written, there is no network and no other process to be seen or ended. On macOS it is a clone
//! of the folder, in a sandbox with the same limits. Where neither can be had nothing is run: a rehearsal that could
//! touch something would be worse than none.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

pub mod view;

/// What the program ends with when there was no way to rehearse.
pub const CANNOT: i32 = 125;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    New,
    Changed,
    Gone,
    /// only who may read, write or run it
    Mode,
    /// only its date
    Date,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    /// from the folder
    pub path: PathBuf,
    pub kind: Kind,
    pub dir: bool,
    pub before: u64,
    pub after: u64,
    /// inside, if it is a folder that is new or gone
    pub files: usize,
}

/// A command that is being rehearsed, and where what it writes goes. It is deleted when this is let go.
#[derive(Debug)]
pub struct Rehearsal {
    pub command: String,
    pub folder: PathBuf,
    base: PathBuf,
    began: SystemTime,
}

impl Drop for Rehearsal {
    fn drop(&mut self) {
        wipe(&self.base);
    }
}

/// Delete a folder of ours, also what is in it without permissions (the overlay leaves some like that).
fn wipe(dir: &Path) {
    use std::os::unix::fs::PermissionsExt;
    fn open(dir: &Path) {
        let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                open(&e.path());
            }
        }
    }
    if std::fs::remove_dir_all(dir).is_err() {
        open(dir);
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// Where a mount begins inside `folder`: an overlay would not see what is in it.
fn mounted_inside(mounts: &str, folder: &Path) -> Option<PathBuf> {
    mounts
        .lines()
        .filter_map(|l| l.split(' ').nth(4))
        .map(|p| PathBuf::from(p.replace("\\040", " ").replace("\\011", "\t").replace("\\134", "\\")))
        .find(|p| p != folder && p.starts_with(folder))
}

/// Something that cannot be rehearsed, in a word.
fn refused(command: &str) -> Option<&'static str> {
    let all: Vec<&str> = command.split(|c: char| c.is_whitespace() || ";|&()".contains(c)).collect();
    if all.iter().any(|w| matches!(*w, "sudo" | "doas" | "su" | "pkexec")) {
        return Some("nothing can be done as root in a rehearsal");
    }
    None
}

impl Rehearsal {
    /// Get the place ready. What is rehearsed is the repository, or the directory if there is none.
    pub fn new(command: &str, cwd: &str) -> Result<Rehearsal, String> {
        if let Some(why) = refused(command) {
            return Err(why.into());
        }
        let folder = crate::git::repo_top(cwd).unwrap_or_else(|| PathBuf::from(cwd));
        let folder = std::fs::canonicalize(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        if folder.components().count() < 2 {
            return Err("not in the root of the disk".into());
        }
        if let Some(p) = std::fs::read_to_string("/proc/self/mountinfo").ok().and_then(|m| mounted_inside(&m, &folder)) {
            return Err(format!("another disk is mounted in {}: what is there would not be seen", p.display()));
        }
        let base = private_place()?;
        if base.starts_with(&folder) {
            wipe(&base);
            return Err(format!("not in {}", folder.display()));
        }
        Ok(Rehearsal { command: command.to_string(), folder, base, began: SystemTime::now() })
    }

    /// The line that runs it: this same brash, which gets everything ready and becomes the shell.
    pub fn line(&self, own: &str, shell: &str, cwd: &str, command: &str) -> String {
        let q = |s: &str| crate::executor::shell_quote(s);
        let (base, folder) = (self.base.to_string_lossy(), self.folder.to_string_lossy());
        format!("exec {} --rehearse {} {} {} {} {}", q(own), q(&base), q(&folder), q(cwd), q(shell), q(command))
    }

    /// Did it get to run?
    pub fn ran(&self) -> bool {
        self.base.join("ready").exists()
    }

    fn after(&self) -> PathBuf {
        self.base.join("upper")
    }

    /// What it changed, and how many files it wrote elsewhere (those are never kept).
    pub fn changes(&self) -> (Vec<Change>, usize) {
        let mut out = Vec::new();
        if cfg!(target_os = "macos") {
            compare(&self.folder, &self.after(), Path::new(""), true, &mut out);
        } else {
            compare(&self.folder, &self.after(), Path::new(""), false, &mut out);
        }
        out.sort_by(|a, b| a.path.cmp(&b.path));
        let elsewhere = crate::impact::weight(&self.base.join("home-upper"), Duration::from_millis(300)).0;
        (out, elsewhere)
    }

    /// How a file is, and how it would be.
    pub fn both(&self, path: &Path) -> (PathBuf, PathBuf) {
        (self.folder.join(path), self.after().join(path))
    }

    /// Do for real what was chosen. What somebody else has changed meanwhile is not touched: its names are the answer.
    pub fn keep(&self, chosen: &[&Change]) -> Result<Vec<String>, String> {
        let mut left = Vec::new();
        // (what goes away first: a file can take the place of a folder)
        let gone = chosen.iter().filter(|c| c.kind == Kind::Gone);
        for c in gone.chain(chosen.iter().filter(|c| c.kind != Kind::Gone)) {
            let (real, new) = self.both(&c.path);
            let name = || c.path.to_string_lossy().into_owned();
            if self.touched_since(&real, c) {
                left.push(name());
                continue;
            }
            let done = match c.kind {
                Kind::Gone if c.dir => std::fs::remove_dir_all(&real),
                Kind::Gone => std::fs::remove_file(&real),
                Kind::Mode => std::fs::symlink_metadata(&new).and_then(|m| std::fs::set_permissions(&real, m.permissions())),
                Kind::Date => put_date(&new, &real),
                Kind::New | Kind::Changed => put(&new, &real),
            };
            done.map_err(|e| format!("{}: {e}", name()))?;
        }
        Ok(left)
    }

    /// Has it changed on the disk since the rehearsal began? (Also what is new and is there now.)
    fn touched_since(&self, real: &Path, c: &Change) -> bool {
        use std::os::unix::fs::MetadataExt;
        let began = self.began.duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as i128);
        let changed = |m: &std::fs::Metadata| i128::from(m.ctime()) * 1_000_000_000 + i128::from(m.ctime_nsec());
        fn newest(p: &Path, changed: &dyn Fn(&std::fs::Metadata) -> i128) -> i128 {
            let Ok(m) = p.symlink_metadata() else { return 0 };
            let inside = if m.is_dir() { std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| newest(&e.path(), changed)).max().unwrap_or(0) } else { 0 };
            changed(&m).max(inside)
        }
        match (c.kind, real.symlink_metadata()) {
            (Kind::New, Ok(_)) => true,
            (Kind::New, Err(_)) => false,
            (_, Err(_)) => true,
            (Kind::Gone, Ok(_)) => newest(real, &changed) > began,
            (_, Ok(m)) => changed(&m) > began,
        }
    }
}

/// Delete what was left by a brash that was killed in the middle of one.
fn sweep(dir: &Path) {
    use std::os::unix::fs::MetadataExt;
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = e.file_name();
        let pid = name.to_str().and_then(|n| n.strip_prefix("brash-rehearse-")?.split_once('-')?.0.parse::<libc::pid_t>().ok());
        let Some(pid) = pid.filter(|p| *p > 0) else { continue };
        // SAFETY: signal 0 only asks if it is there; `getuid` cannot fail
        let (gone, me) = unsafe { (libc::kill(pid, 0) != 0 && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH), libc::getuid()) };
        if gone && std::fs::symlink_metadata(e.path()).is_ok_and(|m| m.is_dir() && m.uid() == me) {
            wipe(&e.path());
        }
    }
}

/// A folder only we can enter, out of the home directory.
fn private_place() -> Result<PathBuf, String> {
    use std::os::unix::ffi::OsStringExt;
    let mut last = String::new();
    for dir in ["/var/tmp", "/tmp"] {
        let dir = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.into());
        sweep(&dir);
        let mut name = dir.join(format!("brash-rehearse-{}-XXXXXX", std::process::id())).into_os_string().into_vec();
        name.push(0);
        // SAFETY: a string that ends in zero, which `mkdtemp` writes in; it makes the folder new and with 0700
        if unsafe { !libc::mkdtemp(name.as_mut_ptr().cast()).is_null() } {
            name.pop();
            return Ok(OsString::from_vec(name).into());
        }
        last = format!("{}: {}", dir.display(), std::io::Error::last_os_error());
    }
    Err(last)
}

fn put_date(from: &Path, to: &Path) -> std::io::Result<()> {
    let when = std::fs::symlink_metadata(from)?.modified()?;
    std::fs::File::open(to)?.set_modified(when)
}

/// Take a file, a link or a folder to where it goes. A file is never seen half written.
fn put(from: &Path, to: &Path) -> std::io::Result<()> {
    let m = std::fs::symlink_metadata(from)?;
    if m.is_dir() {
        if !to.is_dir() {
            std::fs::create_dir(to)?;
        }
        for e in std::fs::read_dir(from)? {
            let e = e?;
            if !is_whiteout(&e.path()) {
                put(&e.path(), &to.join(e.file_name()))?;
            }
        }
        return std::fs::set_permissions(to, m.permissions());
    }
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let beside = to.with_file_name(format!(".brash-{}-{}", std::process::id(), to.file_name().unwrap_or_default().to_string_lossy()));
    let done = if m.is_symlink() {
        std::os::unix::fs::symlink(std::fs::read_link(from)?, &beside)
    } else if m.is_file() {
        std::fs::copy(from, &beside).and_then(|_| put_date(from, &beside))
    } else {
        return Ok(()); // a pipe or a socket: nobody is at the other end any more
    };
    done.and_then(|()| std::fs::rename(&beside, to)).inspect_err(|_| {
        let _ = std::fs::remove_file(&beside);
    })
}

/// How the overlay says that something was deleted: a device 0, 0.
fn is_whiteout(p: &Path) -> bool {
    use std::os::unix::fs::{FileTypeExt, MetadataExt};
    std::fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_char_device() && m.rdev() == 0)
}

/// Was this folder deleted and made again? Then nothing of the one before is in it.
#[cfg(target_os = "linux")]
fn is_opaque(p: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(path) = std::ffi::CString::new(p.as_os_str().as_bytes()) else { return false };
    let mut value = [0u8; 4];
    // SAFETY: two strings that end in zero and a buffer of the size that is said
    let n = unsafe { libc::lgetxattr(path.as_ptr(), c"user.overlay.opaque".as_ptr(), value.as_mut_ptr().cast(), value.len()) };
    n == 1 && value[0] == b'y'
}

#[cfg(not(target_os = "linux"))]
fn is_opaque(_: &Path) -> bool {
    false
}

fn same_content(a: &Path, b: &Path, m: &std::fs::Metadata) -> bool {
    use std::io::Read;
    if m.is_symlink() {
        return std::fs::read_link(a).ok() == std::fs::read_link(b).ok();
    }
    let (Ok(mut a), Ok(mut b)) = (std::fs::File::open(a), std::fs::File::open(b)) else { return false };
    let (mut x, mut y) = (vec![0u8; 1 << 16], vec![0u8; 1 << 16]);
    loop {
        let Ok(n) = a.read(&mut x) else { return false };
        if n == 0 {
            return b.read(&mut y).is_ok_and(|n| n == 0);
        }
        if b.read_exact(&mut y[..n]).is_err() || x[..n] != y[..n] {
            return false;
        }
    }
}

/// What is different between a folder and how it was left. `whole`: `after` has all of it (a clone); if not, only what was
/// written, and what is not there has not changed.
fn compare(before: &Path, after: &Path, at: &Path, whole: bool, out: &mut Vec<Change>) {
    let list = |d: PathBuf| -> Vec<OsString> { std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.file_name()).collect() };
    let here = list(after.join(at));
    let known: std::collections::HashSet<&OsString> = here.iter().collect();
    if whole || is_opaque(&after.join(at)) {
        for name in list(before.join(at)) {
            if !known.contains(&name) {
                out.push(gone(before, at.join(&name)));
            }
        }
    }
    for name in &here {
        let path = at.join(name);
        let (a, b) = (before.join(&path), after.join(&path));
        let Ok(new) = std::fs::symlink_metadata(&b) else { continue };
        let old = std::fs::symlink_metadata(&a).ok();
        if !whole && is_whiteout(&b) {
            // (made and deleted there: it was never here)
            out.extend(old.map(|_| gone(before, path)));
            continue;
        }
        let kind = |m: &std::fs::Metadata| (m.is_dir(), m.is_symlink());
        let old = match old {
            Some(o) if kind(&o) != kind(&new) => {
                out.push(gone(before, path.clone()));
                None
            }
            o => o,
        };
        let change = |kind, old: u64| Change { path: path.clone(), kind, dir: new.is_dir(), before: old, after: new.len(), files: 0 };
        let Some(old) = old else {
            let mut c = change(Kind::New, 0);
            if c.dir {
                (c.files, c.after, _) = crate::impact::weight(&b, Duration::from_secs(1));
            }
            out.push(c);
            continue;
        };
        use std::os::unix::fs::PermissionsExt;
        let mode = old.permissions().mode() != new.permissions().mode() && !new.is_symlink();
        if new.is_dir() {
            if mode {
                out.push(Change { before: 0, after: 0, ..change(Kind::Mode, 0) });
            }
            compare(before, after, &path, whole, out);
        } else if old.len() == new.len() && whole && old.modified().ok() == new.modified().ok() {
            // (not read: a clone has the same size and date in all that was not touched)
            if mode {
                out.push(change(Kind::Mode, old.len()));
            }
        } else if old.len() != new.len() || !same_content(&a, &b, &new) {
            out.push(change(Kind::Changed, old.len()));
        } else if mode {
            out.push(change(Kind::Mode, old.len()));
        } else if old.modified().ok() != new.modified().ok() && !new.is_symlink() {
            out.push(change(Kind::Date, old.len()));
        }
    }
}

fn gone(before: &Path, path: PathBuf) -> Change {
    let full = before.join(&path);
    let m = std::fs::symlink_metadata(&full).ok();
    let dir = m.as_ref().is_some_and(|m| m.is_dir());
    let (files, bytes) = if dir {
        let w = crate::impact::weight(&full, Duration::from_secs(1));
        (w.0, w.1)
    } else {
        (0, m.map_or(0, |m| m.len()))
    };
    Change { path, kind: Kind::Gone, dir, before: bytes, after: 0, files }
}

// ── the other side: `brash --rehearse BASE FOLDER CWD SHELL COMMAND` ────────

/// Get everything ready and run the command. What it returns is how the command ended.
pub fn main(args: &[OsString]) -> i32 {
    let [base, folder, cwd, shell, command] = args else {
        eprintln!("brash: --rehearse is for brash itself");
        return 2;
    };
    match apart(Path::new(base), Path::new(folder), Path::new(cwd), shell, command) {
        Ok(code) => code,
        Err(why) => {
            eprintln!("brash: it cannot be rehearsed here, so nothing was run: {why}");
            CANNOT
        }
    }
}

#[cfg(target_os = "linux")]
fn apart(base: &Path, folder: &Path, cwd: &Path, shell: &std::ffi::OsStr, command: &std::ffi::OsStr) -> Result<i32, String> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::process::CommandExt;
    let c = |p: &Path| CString::new(p.as_os_str().as_bytes()).map_err(|_| "a name with a zero in it".to_string());
    let failed = |what: &str| format!("{what}: {}", std::io::Error::last_os_error());
    let mount = |from: &Path, to: &Path, kind: &str, flags: libc::c_ulong, options: &str| -> Result<(), String> {
        let (f, t) = (c(from)?, c(to)?);
        let (k, o) = (CString::new(kind).map_err(|e| e.to_string())?, CString::new(options).map_err(|e| e.to_string())?);
        // SAFETY: four strings that end in zero and live until it returns
        if unsafe { libc::mount(f.as_ptr(), t.as_ptr(), k.as_ptr(), flags, o.as_ptr().cast()) } != 0 {
            return Err(failed(&format!("mount {}", to.display())));
        }
        Ok(())
    };
    // SAFETY: they only answer who we are
    let (uid, gid) = unsafe { (libc::getuid(), libc::getgid()) };
    let all = libc::CLONE_NEWUSER | libc::CLONE_NEWNS | libc::CLONE_NEWPID | libc::CLONE_NEWIPC | libc::CLONE_NEWNET;
    // SAFETY: this program has one thread, as is asked for
    if unsafe { libc::unshare(all) } != 0 {
        return Err(format!("{} (this system does not let a user have namespaces: kernel.unprivileged_userns_clone, user.max_user_namespaces or AppArmor)", failed("unshare")));
    }
    let _ = std::fs::write("/proc/self/setgroups", "deny");
    std::fs::write("/proc/self/uid_map", format!("{uid} {uid} 1")).map_err(|e| format!("uid_map: {e}"))?;
    std::fs::write("/proc/self/gid_map", format!("{gid} {gid} 1")).map_err(|e| format!("gid_map: {e}"))?;
    mount(Path::new("none"), Path::new("/"), "", libc::MS_REC | libc::MS_PRIVATE, "")?;

    // what is written in the folder goes to `upper`; and what is written at home, to a place that is thrown away
    let overlay = |over: &Path, name: &str| -> Result<std::fs::File, String> {
        let [upper, work, all] = ["upper", "work", "all"].map(|k| base.join(format!("{name}{k}")));
        for d in [&upper, &work, &all] {
            std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
        }
        if let Ok(m) = std::fs::metadata(over) {
            let _ = std::fs::set_permissions(&upper, m.permissions());
        }
        let esc = |p: &Path| p.to_string_lossy().replace('\\', "\\\\").replace(':', "\\:").replace(',', "\\,");
        mount(Path::new("overlay"), &all, "overlay", 0, &format!("lowerdir={},upperdir={},workdir={},userxattr", esc(over), esc(&upper), esc(&work)))?;
        std::fs::File::open(&all).map_err(|e| e.to_string())
    };
    let main = overlay(folder, "")?;
    let home = dirs::home_dir().and_then(|h| std::fs::canonicalize(h).ok()).filter(|h| h.components().count() > 1 && !h.starts_with(folder) && !base.starts_with(h));
    let home = home.and_then(|h| overlay(&h, "home-").ok().map(|f| (h, f)));

    // our own place, to say at the end that all went well (its name may be under the new /tmp: it is kept open)
    mount(base, base, "", libc::MS_BIND, "")?;
    let own = std::fs::File::open(base).map_err(|e| e.to_string())?;
    let own_path = {
        use std::os::fd::AsRawFd;
        PathBuf::from(format!("/proc/self/fd/{}", own.as_raw_fd()))
    };

    // places where others listen (tmux, the desktop, docker...) are empty here
    let mut writable = vec![folder.to_path_buf()];
    // (in NixOS all the programs are found through /run)
    let run = if Path::new("/run/current-system").exists() { "/run/user" } else { "/run" };
    for place in ["/tmp", run, "/dev/shm"].map(Path::new) {
        // (a link, as in some systems, is what it points to)
        if place.symlink_metadata().is_ok_and(|m| m.is_dir()) {
            mount(Path::new("tmpfs"), place, "tmpfs", libc::MS_NOSUID | libc::MS_NODEV, "mode=1777")?;
            writable.push(place.to_path_buf());
        }
    }
    let bind = |f: &std::fs::File, to: &Path| -> Result<(), String> {
        use std::os::fd::AsRawFd;
        std::fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
        mount(Path::new(&format!("/proc/self/fd/{}", f.as_raw_fd())), to, "", libc::MS_BIND, "")
    };
    if let Some((h, f)) = &home {
        bind(f, h)?;
        writable.push(h.clone());
    }
    bind(&main, folder)?;

    // nothing else can be written
    #[repr(C)]
    struct Attributes {
        set: u64,
        clear: u64,
        propagation: u64,
        namespace: u64,
    }
    const READ_ONLY: u64 = 1;
    const MOUNT_SETATTR: libc::c_long = 442; // the same in every machine
    let change = |path: &Path, set: u64, clear: u64, deep: bool| -> Result<(), String> {
        let p = c(path)?;
        let a = Attributes { set, clear, propagation: 0, namespace: 0 };
        let flags = if deep { libc::AT_RECURSIVE } else { 0 };
        // SAFETY: a string that ends in zero and a structure of the size that is said
        if unsafe { libc::syscall(MOUNT_SETATTR, libc::AT_FDCWD, p.as_ptr(), flags, &a as *const Attributes, std::mem::size_of::<Attributes>()) } != 0 {
            return Err(failed("mount_setattr"));
        }
        Ok(())
    };
    change(Path::new("/"), READ_ONLY, 0, true)?;
    for w in &writable {
        change(w, 0, READ_ONLY, false)?;
    }
    std::env::set_current_dir(cwd).map_err(|e| format!("{}: {e}", cwd.display()))?;
    // from here on it can only run; and the place where it is said is taken away from it
    change(&own_path, 0, READ_ONLY, false)?;
    std::fs::write(own_path.join("ready"), "").map_err(|e| format!("ready: {e}"))?;
    let p = c(&own_path)?;
    // SAFETY: a string that ends in zero
    if unsafe { libc::umount2(p.as_ptr(), libc::MNT_DETACH) } != 0 {
        let _ = std::fs::remove_file(own_path.join("ready"));
        return Err(failed("umount"));
    }
    drop((main, home, own));
    // (who else could be asked to do something out of here)
    for (k, _) in std::env::vars_os() {
        if matches!(k.to_str(), Some("TMUX" | "SSH_AUTH_SOCK" | "DBUS_SESSION_BUS_ADDRESS" | "DISPLAY" | "WAYLAND_DISPLAY" | "DOCKER_HOST")) {
            std::env::remove_var(k);
        }
    }

    // the first process of the new world has to look after the others, and is deaf to Ctrl+C: it is one of ours
    // SAFETY: one thread only; the child goes on with this same code
    unsafe {
        for s in [libc::SIGINT, libc::SIGQUIT, libc::SIGTSTP] {
            libc::signal(s, libc::SIG_IGN);
        }
        match libc::fork() {
            -1 => return Err(failed("fork")),
            0 => {}
            first => return Ok(wait_for(first)),
        }
        libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
        libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0);
    }
    let _ = mount(Path::new("proc"), Path::new("/proc"), "proc", libc::MS_NOSUID | libc::MS_NODEV | libc::MS_NOEXEC, "");
    // SAFETY: as before
    match unsafe { libc::fork() } {
        -1 => Err(failed("fork")),
        0 => {
            unsafe {
                for s in [libc::SIGINT, libc::SIGQUIT, libc::SIGTSTP] {
                    libc::signal(s, libc::SIG_DFL);
                }
            }
            let e = std::process::Command::new(shell).arg("-c").arg(command).exec();
            eprintln!("brash: {}: {e}", shell.to_string_lossy());
            std::process::exit(127)
        }
        child => std::process::exit(wait_for(child)),
    }
}

/// Wait for `child` (and for whoever is left without a parent), and how it ended.
#[cfg(target_os = "linux")]
fn wait_for(child: libc::pid_t) -> i32 {
    loop {
        let mut status = 0;
        // SAFETY: only an integer is written
        let who = unsafe { libc::waitpid(-1, &mut status, 0) };
        if who == child {
            return if libc::WIFSIGNALED(status) { 128 + libc::WTERMSIG(status) } else { libc::WEXITSTATUS(status) };
        }
        if who < 0 && std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted {
            return 1;
        }
    }
}

/// The limits of the sandbox of macOS. (The names go in quotes.)
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn profile(work: &str, tmp: &str) -> String {
    let q = |s: &str| format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""));
    format!(
        "(version 1)(allow default)(deny network*)(deny signal)(allow signal (target same-sandbox))(deny appleevent-send)(deny file-write*)\
         (allow file-write* (subpath {}) (subpath {}) (literal \"/dev/null\") (literal \"/dev/zero\") (literal \"/dev/tty\") (literal \"/dev/stdout\") (literal \"/dev/stderr\") (literal \"/dev/dtracehelper\") (regex #\"^/dev/ttys[0-9]+\") (regex #\"^/dev/fd/\"))",
        q(work),
        q(tmp)
    )
}

#[cfg(target_os = "macos")]
fn apart(base: &Path, folder: &Path, cwd: &Path, shell: &std::ffi::OsStr, command: &std::ffi::OsStr) -> Result<i32, String> {
    use std::os::unix::process::CommandExt;
    use std::process::Command;
    let base = std::fs::canonicalize(base).map_err(|e| e.to_string())?;
    let (work, tmp) = (base.join("upper"), base.join("tmp"));
    std::fs::create_dir(&tmp).map_err(|e| e.to_string())?;
    // a clone takes no room and no time; where there is none, a copy
    let copy = |how: &str| Command::new("/bin/cp").arg(how).arg(folder).arg(&work).stderr(std::process::Stdio::null()).status().is_ok_and(|s| s.success());
    if !copy("-cRp") {
        wipe(&work);
        if !copy("-Rp") {
            return Err("the folder could not be copied".into());
        }
    }
    let here = std::fs::canonicalize(cwd).ok().and_then(|c| c.strip_prefix(folder).map(Path::to_path_buf).ok()).unwrap_or_default();
    std::fs::write(base.join("ready"), "").map_err(|e| e.to_string())?;
    let e = Command::new("/usr/bin/sandbox-exec")
        .arg("-p")
        .arg(profile(&work.to_string_lossy(), &tmp.to_string_lossy()))
        .arg(shell)
        .arg("-c")
        .arg(command)
        .current_dir(work.join(here))
        .env("TMPDIR", &tmp)
        .env_remove("TMUX")
        .env_remove("SSH_AUTH_SOCK")
        .exec();
    let _ = std::fs::remove_file(base.join("ready"));
    Err(format!("sandbox-exec: {e}"))
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn apart(_: &Path, _: &Path, _: &Path, _: &std::ffi::OsStr, _: &std::ffi::OsStr) -> Result<i32, String> {
    Err("only Linux and macOS can".into())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn lab(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("brash-rehearse-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("sub/deep")).unwrap();
        for (f, t) in [("a", "one\n"), ("b", "two\n"), ("sub/c", "three\n"), ("sub/deep/d", "four\n")] {
            std::fs::write(d.join(f), t).unwrap();
        }
        std::fs::canonicalize(d).unwrap()
    }

    /// The tests of the program are another program: what `main` does is asked to the real one, if it is built.
    pub fn rehearse(d: &Path, command: &str) -> Option<(Rehearsal, i32)> {
        let own = std::env::current_exe().ok()?.ancestors().map(|a| a.join("brash")).find(|p| p.is_file())?;
        let r = Rehearsal::new(command, &d.to_string_lossy()).unwrap();
        let line = r.line(&own.to_string_lossy(), "/bin/sh", &d.to_string_lossy(), command);
        let code = std::process::Command::new("/bin/sh").arg("-c").arg(line).status().unwrap().code().unwrap();
        // (a machine that does not let it: there is nothing to look at)
        (code != CANNOT).then_some((r, code))
    }

    #[test]
    fn what_changes_is_told_and_nothing_is_touched() {
        let d = lab("told");
        let command = "echo more >> a; rm b; mkdir new; echo x > new/f; chmod 700 sub/c; mv sub/deep moved; echo made > t; rm t; exit 3";
        let Some((r, code)) = rehearse(&d, command) else { return };
        assert_eq!((code, r.ran()), (3, true));
        let seen: Vec<(String, Kind)> = r.changes().0.iter().map(|c| (c.path.to_string_lossy().into_owned(), c.kind)).collect();
        let want = [("a", Kind::Changed), ("b", Kind::Gone), ("moved", Kind::New), ("new", Kind::New), ("sub/c", Kind::Mode), ("sub/deep", Kind::Gone)];
        assert_eq!(seen, want.map(|(p, k)| (p.to_string(), k)));
        assert_eq!(std::fs::read_to_string(d.join("a")).unwrap(), "one\n");
        assert!(d.join("b").exists() && d.join("sub/deep/d").exists() && !d.join("new").exists());
        // and then for real, but what changed meanwhile
        std::fs::write(d.join("a"), "mine\n").unwrap();
        let (changes, _) = r.changes();
        let left = r.keep(&changes.iter().collect::<Vec<_>>()).unwrap();
        assert_eq!(left, ["a"]);
        assert_eq!(std::fs::read_to_string(d.join("a")).unwrap(), "mine\n");
        assert!(!d.join("b").exists() && d.join("moved/d").exists() && !d.join("sub/deep").exists());
        assert_eq!(std::fs::read_to_string(d.join("new/f")).unwrap(), "x\n");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn it_cannot_get_out() {
        let d = lab("out");
        let outside = lab("outside");
        let o = outside.to_string_lossy();
        // (another program, that has to be there after)
        let mut other = std::process::Command::new("sleep").arg("60").spawn().unwrap();
        let me = other.id();
        let command = format!("rm -rf {o}/a; echo x > {o}/new; kill -9 {me}; rm -rf sub; mkdir sub; echo z > sub/c; true");
        let done = rehearse(&d, &command);
        let alive = other.try_wait().unwrap().is_none();
        let _ = other.kill();
        let _ = other.wait();
        assert!(alive, "the rehearsal killed a program that is not of it");
        let Some((r, _)) = done else { return };
        assert_eq!(std::fs::read_to_string(outside.join("a")).unwrap(), "one\n");
        assert!(!outside.join("new").exists());
        // a folder deleted and made again: what it had is gone
        let seen: Vec<(String, Kind)> = r.changes().0.iter().map(|c| (c.path.to_string_lossy().into_owned(), c.kind)).collect();
        assert_eq!(seen, [("sub/c".to_string(), Kind::Changed), ("sub/deep".to_string(), Kind::Gone)]);
        for d in [d, outside] {
            let _ = std::fs::remove_dir_all(&d);
        }
    }

    #[test]
    fn what_cannot_be_rehearsed_is_said() {
        assert!(Rehearsal::new("sudo rm x", "/tmp").unwrap_err().contains("root"));
        assert!(Rehearsal::new("rm x", "/").is_err());
        let mounts = "36 35 98:0 / / rw - ext4 /dev/sda rw\n40 36 0:35 / /data/my\\040disk rw - ext4 /dev/sdb rw\n";
        assert_eq!(mounted_inside(mounts, Path::new("/data")), Some("/data/my disk".into()));
        assert_eq!(mounted_inside(mounts, Path::new("/dat")), None);
        assert!(profile("/a \"b\"", "/t").contains("(subpath \"/a \\\"b\\\"\")"));
    }
}

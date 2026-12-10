//! The password of the lock (`idle_lock`): it is asked of the user brash runs as, and checked by `unix_chkpwd`, the
//! helper that PAM itself uses for `/etc/shadow` (it needs no privileges to check your own password). Where it is not
//! there the lock cannot ask for a password, and Enter takes it away.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

/// Where the helper is.
pub fn helper() -> Option<PathBuf> {
    ["/usr/bin/unix_chkpwd", "/usr/sbin/unix_chkpwd", "/sbin/unix_chkpwd", "/bin/unix_chkpwd"].iter().map(PathBuf::from).find(|p| p.is_file())
}

/// Can a password be checked here?
pub fn available() -> bool {
    helper().is_some()
}

/// The name of the user brash runs as.
pub fn user() -> Option<String> {
    // SAFETY: getpwuid returns a pointer to static data, read at once
    unsafe {
        let pw = libc::getpwuid(libc::getuid());
        if pw.is_null() {
            return None;
        }
        Some(std::ffi::CStr::from_ptr((*pw).pw_name).to_string_lossy().into_owned())
    }
}

/// Is `password` the one of `user`? (False if it cannot be told.)
pub fn check(user: &str, password: &str) -> bool {
    let Some(helper) = helper() else { return false };
    if user.is_empty() || user.contains(char::is_whitespace) {
        return false;
    }
    // the password goes in through the input of the helper, ended by a NUL: not in an argument, where others can read it
    let Ok(mut child) = Command::new(helper).args([user, "nullok"]).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() else { return false };
    if let Some(mut input) = child.stdin.take() {
        let mut bytes = password.as_bytes().to_vec();
        bytes.push(0);
        let _ = input.write_all(&bytes);
        bytes.fill(0);
    }
    child.wait().is_ok_and(|s| s.success())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wrong_password_is_not_accepted() {
        let Some(user) = user() else { return };
        if !available() {
            return;
        }
        assert!(!check(&user, "this is surely not the password of anybody 9f3a"));
        assert!(!check(&user, ""));
        assert!(!check("a name with spaces", "x"));
    }
}

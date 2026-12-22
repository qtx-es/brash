//! Who is listening on each port of the machine (`brash-ports`).

use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Port {
    pub number: u16,
    /// `tcp` or `udp`
    pub kind: &'static str,
    /// listening for this machine only
    pub local: bool,
    /// `None`: it is of another user
    pub pid: Option<i32>,
    pub program: String,
    pub cwd: String,
}

/// The ports in a table of `/proc/net` that wait for somebody: (port, only for this machine, inode).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn table(text: &str, udp: bool) -> Vec<(u16, bool, u64)> {
    text.lines()
        .skip(1)
        .filter_map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            let (address, port) = f.get(1)?.split_once(':')?;
            // (0A: listening; 07: a UDP socket that is not connected to anybody)
            let waits = if udp { f.get(3) == Some(&"07") && f.get(2)?.ends_with(":0000") } else { f.get(3) == Some(&"0A") };
            let local = match address.len() {
                8 => address.ends_with("7F"),
                _ => address == "00000000000000000000000001000000" || address.ends_with("7F") && address.starts_with("0000000000000000FFFF0000"),
            };
            let port = u16::from_str_radix(port, 16).ok()?;
            waits.then_some((port, local, f.get(9)?.parse().ok()?))
        })
        .collect()
}

#[cfg(target_os = "linux")]
pub fn list() -> Vec<Port> {
    // whose each socket is
    let mut owner: HashMap<u64, i32> = HashMap::new();
    for e in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
        let Some(pid) = e.file_name().to_str().and_then(|n| n.parse::<i32>().ok()) else { continue };
        for fd in std::fs::read_dir(e.path().join("fd")).into_iter().flatten().flatten() {
            let Ok(to) = std::fs::read_link(fd.path()) else { continue };
            if let Some(inode) = to.to_str().and_then(|t| t.strip_prefix("socket:[")?.strip_suffix(']')?.parse().ok()) {
                // (several processes may share it: the first is the one that opened it)
                owner.entry(inode).and_modify(|p| *p = pid.min(*p)).or_insert(pid);
            }
        }
    }
    let mut found = Vec::new();
    for (file, kind) in [("tcp", "tcp"), ("tcp6", "tcp"), ("udp", "udp"), ("udp6", "udp")] {
        let text = std::fs::read_to_string(format!("/proc/net/{file}")).unwrap_or_default();
        for (number, local, inode) in table(&text, kind == "udp") {
            let pid = owner.get(&inode).copied();
            let read = |what: &str| pid.and_then(|p| std::fs::read(format!("/proc/{p}/{what}")).ok()).unwrap_or_default();
            let program = String::from_utf8_lossy(&read("cmdline")).split('\0').filter(|a| !a.is_empty()).collect::<Vec<_>>().join(" ");
            let cwd = pid.and_then(|p| std::fs::read_link(format!("/proc/{p}/cwd")).ok()).map(|c| c.to_string_lossy().into_owned()).unwrap_or_default();
            found.push(Port { number, kind, local, pid, program, cwd });
        }
    }
    tidy(found)
}

#[cfg(not(target_os = "linux"))]
pub fn list() -> Vec<Port> {
    let mut found = Vec::new();
    for (args, kind) in [(["-nP", "-iTCP", "-sTCP:LISTEN", "-FpcnT"], "tcp"), (["-nP", "-iUDP", "-FpcnT", "-w"], "udp")] {
        let mut c = std::process::Command::new("lsof");
        c.args(args).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null());
        if let Some((_, out)) = crate::executor::output_within(&mut c, std::time::Duration::from_secs(4)) {
            found.extend(lsof(&String::from_utf8_lossy(&out), kind));
        }
    }
    tidy(found)
}

/// What `lsof -F` says: a line for each thing, the process first.
#[cfg_attr(target_os = "linux", allow(dead_code))]
fn lsof(text: &str, kind: &'static str) -> Vec<Port> {
    let (mut pid, mut program, mut out) = (None, String::new(), Vec::new());
    for line in text.lines() {
        match line.split_at_checked(1) {
            Some(("p", n)) => pid = n.parse().ok(),
            Some(("c", n)) => program = n.to_string(),
            Some(("n", n)) if !n.contains("->") => {
                let Some((address, port)) = n.rsplit_once(':') else { continue };
                let Ok(number) = port.parse() else { continue };
                out.push(Port { number, kind, local: address.starts_with("127.") || address == "[::1]" || address == "localhost", pid, program: program.clone(), cwd: String::new() });
            }
            _ => {}
        }
    }
    out
}

/// By number, one for each program (that of IPv4 and that of IPv6 are the same for whoever looks).
fn tidy(found: Vec<Port>) -> Vec<Port> {
    let mut one: HashMap<(u16, &'static str, Option<i32>), Port> = HashMap::new();
    for p in found {
        one.entry((p.number, p.kind, p.pid)).and_modify(|q| q.local &= p.local).or_insert(p);
    }
    let mut all: Vec<Port> = one.into_values().collect();
    // yours first, and TCP before UDP
    all.sort_by_key(|p| (p.pid.is_none(), p.kind, p.number, p.pid));
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tables_are_read() {
        let tcp = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n   0: 0100007F:1F90 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 12345 1\n   1: 00000000:0016 00000000:0000 0A 0:0 00:0 0 0 0 99 1\n   2: 0100007F:9999 0100007F:0016 01 0:0 00:0 0 0 0 98 1\n";
        assert_eq!(table(tcp, false), [(8080, true, 12345), (22, false, 99)]);
        let six = "h\n 0: 00000000000000000000000001000000:0BB8 00000000000000000000000000000000:0000 0A 0:0 0:0 0 1 0 7 1\n";
        assert_eq!(table(six, false), [(3000, true, 7)]);
        let found = lsof("p42\ncnode\nf12\nn*:3000\nf13\nn127.0.0.1:9229\nn1.2.3.4:5->6.7.8.9:10\n", "tcp");
        assert_eq!(found.iter().map(|p| (p.number, p.local, p.pid)).collect::<Vec<_>>(), [(3000, false, Some(42)), (9229, true, Some(42))]);
    }

    #[test]
    fn one_opened_here_is_found() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let n = l.local_addr().unwrap().port();
        if cfg!(target_os = "linux") {
            let p = list().into_iter().find(|p| p.number == n && p.kind == "tcp").unwrap();
            assert_eq!((p.pid, p.local), (Some(std::process::id() as i32), true));
        }
    }
}

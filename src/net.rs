//! IP addresses for the `\i` (private) and `\I` (public) prompt tokens.

use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream, ToSocketAddrs, UdpSocket};
use std::sync::Mutex;
use std::time::{Duration, Instant};

// ── private (local network) address ─────────────────────────────────────────

/// The local address the system would use to reach the internet. Nothing is sent: a UDP
/// "connect" only asks the kernel to pick a route.
fn route_ip() -> Option<IpAddr> {
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.0.2.1:9").ok()?; // TEST-NET-1: never routed anywhere
    let ip = s.local_addr().ok()?.ip();
    (!ip.is_unspecified() && !ip.is_loopback()).then_some(ip)
}

/// With no route at all: the first non-loopback IPv4 address of any interface.
fn interface_ip() -> Option<IpAddr> {
    unsafe {
        let mut list: *mut libc::ifaddrs = std::ptr::null_mut();
        if libc::getifaddrs(&mut list) != 0 {
            return None;
        }
        let mut found = None;
        let mut cur = list;
        while !cur.is_null() {
            let ifa = &*cur;
            if !ifa.ifa_addr.is_null() && (*ifa.ifa_addr).sa_family as i32 == libc::AF_INET {
                let sin = &*(ifa.ifa_addr as *const libc::sockaddr_in);
                let ip = Ipv4Addr::from(u32::from_be(sin.sin_addr.s_addr));
                if !ip.is_loopback() && !ip.is_unspecified() {
                    found = Some(IpAddr::V4(ip));
                    break;
                }
            }
            cur = ifa.ifa_next;
        }
        libc::freeifaddrs(list);
        found
    }
}

/// What the machine's network looks like: every interface that is up with its addresses (a VPN
/// adds a `tun0`, `wg0`, `utun3`... with its own address) and the address the default route
/// uses. When it changes, the network changed (a VPN went up or down, wifi to cable...), and the
/// public address is no longer the one that was fetched.
fn fingerprint() -> String {
    let mut parts: Vec<String> = Vec::new();
    unsafe {
        let mut list: *mut libc::ifaddrs = std::ptr::null_mut();
        if libc::getifaddrs(&mut list) == 0 {
            let mut cur = list;
            while !cur.is_null() {
                let ifa = &*cur;
                let up = ifa.ifa_flags & libc::IFF_UP as libc::c_uint != 0;
                if up && !ifa.ifa_addr.is_null() && ifa.ifa_flags & libc::IFF_LOOPBACK as libc::c_uint == 0 {
                    let name = std::ffi::CStr::from_ptr(ifa.ifa_name).to_string_lossy();
                    match (*ifa.ifa_addr).sa_family as i32 {
                        libc::AF_INET => {
                            let sin = &*(ifa.ifa_addr as *const libc::sockaddr_in);
                            parts.push(format!("{name}={}", Ipv4Addr::from(u32::from_be(sin.sin_addr.s_addr))));
                        }
                        libc::AF_INET6 => {
                            let sin6 = &*(ifa.ifa_addr as *const libc::sockaddr_in6);
                            let ip = std::net::Ipv6Addr::from(sin6.sin6_addr.s6_addr);
                            // link-local addresses come and go on their own: they say nothing
                            if (ip.segments()[0] & 0xffc0) != 0xfe80 {
                                parts.push(format!("{name}={ip}"));
                            }
                        }
                        _ => {}
                    }
                }
                cur = ifa.ifa_next;
            }
            libc::freeifaddrs(list);
        }
    }
    parts.sort();
    let route = route_ip().map(|ip| ip.to_string()).unwrap_or_default();
    format!("{route}|{}", parts.join(","))
}

/// How often the network is looked at (reading the interfaces is cheap, but prompts are
/// redrawn all the time).
const WATCH: Duration = Duration::from_secs(1);

struct Watch {
    at: Option<Instant>,
    seen: Option<String>,
}

static WATCHED: Mutex<Watch> = Mutex::new(Watch { at: None, seen: None });

/// True if the network changed since the last time this was asked (never the first time).
fn network_changed() -> bool {
    if cfg!(test) {
        return false;
    }
    let mut w = WATCHED.lock().unwrap_or_else(|e| e.into_inner());
    if w.at.is_some_and(|t| t.elapsed() < WATCH) {
        return false;
    }
    w.at = Some(Instant::now());
    let now = fingerprint();
    let changed = w.seen.as_ref().is_some_and(|old| *old != now);
    w.seen = Some(now);
    changed
}

static PRIVATE: Mutex<Option<(Instant, String)>> = Mutex::new(None);

/// Private IP, or "" if there is none. Cached for a few seconds (prompts are redrawn
/// all the time).
pub fn private_ip() -> String {
    let changed = network_changed();
    if changed {
        forget_public();
    }
    let mut g = PRIVATE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((t, v)) = g.as_ref() {
        if !changed && t.elapsed() < Duration::from_secs(5) {
            return v.clone();
        }
    }
    let v = route_ip().or_else(interface_ip).map(|ip| ip.to_string()).unwrap_or_default();
    *g = Some((Instant::now(), v.clone()));
    v
}

// ── public address ──────────────────────────────────────────────────────────

/// Services that answer with just the caller's IP, over plain HTTP: (host, path).
const SERVICES: &[(&str, &str)] = &[("api.ipify.org", "/"), ("icanhazip.com", "/"), ("ifconfig.me", "/ip")];

const TIMEOUT: Duration = Duration::from_secs(2);
const FRESH: Duration = Duration::from_secs(600);
const RETRY: Duration = Duration::from_secs(60);

/// The IP in an HTTP response: status 200 and a body line that is an address (so
/// chunked bodies, where size lines surround it, work too).
pub fn parse_http_ip(resp: &str) -> Option<String> {
    let (head, body) = resp.split_once("\r\n\r\n")?;
    let status = head.lines().next()?;
    if !status.split_whitespace().nth(1).is_some_and(|c| c == "200") {
        return None;
    }
    body.lines().map(str::trim).find_map(|l| l.parse::<IpAddr>().ok()).map(|ip| ip.to_string())
}

fn fetch_from(addr: SocketAddr, host: &str, path: &str) -> Option<String> {
    let mut s = TcpStream::connect_timeout(&addr, TIMEOUT).ok()?;
    s.set_read_timeout(Some(TIMEOUT)).ok()?;
    s.set_write_timeout(Some(TIMEOUT)).ok()?;
    // nothing about the user is sent: just a plain GET
    write!(s, "GET {path} HTTP/1.1\r\nHost: {host}\r\nUser-Agent: brash\r\nAccept: */*\r\nConnection: close\r\n\r\n").ok()?;
    let mut buf = String::new();
    s.take(8192).read_to_string(&mut buf).ok()?;
    parse_http_ip(&buf)
}

fn fetch_public_ip() -> Option<String> {
    SERVICES.iter().find_map(|(host, path)| {
        let addr = (*host, 80).to_socket_addrs().ok()?.find(|a| a.is_ipv4())?; // the IPv4 address
        fetch_from(addr, host, path)
    })
}

struct Public {
    value: Option<String>,
    at: Option<Instant>,
    fetching: bool,
    /// Counts the changes of network: an answer that was asked before one is not the answer now.
    generation: u64,
}

static PUBLIC: Mutex<Public> = Mutex::new(Public { value: None, at: None, fetching: false, generation: 0 });

/// The network changed: what was fetched belongs to the old one. It is dropped (an old address
/// shown as if it were the new one would be wrong) and asked again the next time it is needed.
fn forget_public() {
    let mut g = PUBLIC.lock().unwrap_or_else(|e| e.into_inner());
    g.value = None;
    g.at = None;
    g.fetching = false;
    g.generation += 1;
}

/// Public IP, or "" until it has been fetched (or if there is no network). It is looked up
/// in the background the first time it is asked for, and again after 10 minutes (1 minute
/// after a failure); nothing is contacted unless a prompt or banner uses it.
pub fn public_ip() -> String {
    if network_changed() {
        forget_public();
    }
    let mut g = PUBLIC.lock().unwrap_or_else(|e| e.into_inner());
    let max_age = if g.value.is_some() { FRESH } else { RETRY };
    let stale = g.at.is_none_or(|t| t.elapsed() > max_age);
    // `cargo test` must never reach the internet
    if stale && !g.fetching && !cfg!(test) {
        g.fetching = true;
        let generation = g.generation;
        std::thread::spawn(move || {
            let found = fetch_public_ip();
            let mut g = PUBLIC.lock().unwrap_or_else(|e| e.into_inner());
            if g.generation != generation {
                return; // the network changed while asking: that answer is already old
            }
            if found.is_some() {
                g.value = found;
            } // on failure keep the old value
            g.at = Some(Instant::now());
            g.fetching = false;
        });
    }
    g.value.clone().unwrap_or_default()
}

/// Ask for the public IP and wait up to `max` for it (for the banner, which is printed once).
pub fn wait_public_ip(max: Duration) -> String {
    let start = Instant::now();
    loop {
        let v = public_ip();
        let done = {
            let g = PUBLIC.lock().unwrap_or_else(|e| e.into_inner());
            g.value.is_some() || (!g.fetching && g.at.is_some())
        };
        if done || start.elapsed() >= max {
            return v;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn parses_plain_and_chunked_responses() {
        let plain = "HTTP/1.1 200 OK\r\nContent-Length: 12\r\n\r\n203.0.113.7\n";
        assert_eq!(parse_http_ip(plain).as_deref(), Some("203.0.113.7"));
        let chunked = "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nc\r\n203.0.113.7\r\n\r\n0\r\n\r\n";
        assert_eq!(parse_http_ip(chunked).as_deref(), Some("203.0.113.7"));
        let v6 = "HTTP/1.1 200 OK\r\n\r\n2001:db8::1\n";
        assert_eq!(parse_http_ip(v6).as_deref(), Some("2001:db8::1"));
    }

    #[test]
    fn rejects_bad_responses() {
        assert_eq!(parse_http_ip("HTTP/1.1 503 Busy\r\n\r\n203.0.113.7"), None);
        assert_eq!(parse_http_ip("HTTP/1.1 200 OK\r\n\r\n<html>not an ip</html>"), None);
        assert_eq!(parse_http_ip("garbage"), None);
        assert_eq!(parse_http_ip(""), None);
    }

    #[test]
    fn fetches_from_a_server_without_touching_the_internet() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        let t = std::thread::spawn(move || {
            let (mut c, _) = l.accept().unwrap();
            // read the whole request first: closing with unread data would reset the connection
            let mut req = String::new();
            let mut chunk = [0u8; 512];
            while !req.contains("\r\n\r\n") {
                let n = c.read(&mut chunk).unwrap();
                assert!(n > 0, "client closed early");
                req.push_str(&String::from_utf8_lossy(&chunk[..n]));
            }
            c.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 11\r\n\r\n198.51.100.4").unwrap();
            req
        });
        assert_eq!(fetch_from(addr, "example.test", "/ip").as_deref(), Some("198.51.100.4"));
        let req = t.join().unwrap();
        assert!(req.starts_with("GET /ip HTTP/1.1\r\n") && req.contains("Host: example.test"));
        // only a generic client name is sent
        assert!(req.contains("User-Agent: brash") && !req.to_lowercase().contains("cookie"));
    }

    #[test]
    fn a_dead_server_gives_none_quickly() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        drop(l); // nothing listens there any more
        let t = Instant::now();
        assert_eq!(fetch_from(addr, "x", "/"), None);
        assert!(t.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn private_ip_is_empty_or_a_real_address() {
        let ip = private_ip();
        if !ip.is_empty() {
            let parsed: IpAddr = ip.parse().expect("an IP address");
            assert!(!parsed.is_loopback() && !parsed.is_unspecified());
        }
        assert_eq!(private_ip(), ip); // cached
    }
}

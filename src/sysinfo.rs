//! Small facts about the machine and the environment, for the prompt tokens `\k` (uptime),
//! `\B` (battery), `\F` (memory), `\Q` (processors), `\P` (processor use), `\Y` (network),
//! `\z` (ssh) and `\y` (Python environment).
//!
//! Everything is read from `/proc`, `/sys` or the environment: no process is started. Some of those
//! files take the kernel (or lxcfs, in a container) most of a millisecond, and the prompt is drawn for
//! every key, so what is read is kept for a moment (`kept`). Each reader takes its source as a
//! parameter so it can be tested with made-up data.

use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// How long what is read of the machine is good for.
const KEPT: Duration = Duration::from_millis(500);

/// The text of `path` (in `/proc`), as it was at most `KEPT` ago.
pub fn kept(path: &'static str) -> Option<String> {
    static READ: Mutex<Vec<(&'static str, Instant, Option<String>)>> = Mutex::new(Vec::new());
    let mut read = READ.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, _, text)) = read.iter().find(|(p, at, _)| *p == path && at.elapsed() < KEPT) {
        return text.clone();
    }
    let text = std::fs::read_to_string(path).ok();
    read.retain(|(p, _, _)| *p != path);
    read.push((path, Instant::now(), text.clone()));
    text
}

// ── uptime ──────────────────────────────────────────────────────────────────

/// `3d4h`, `2h15m`, `12m`: the two biggest units that are not zero.
pub fn format_uptime(secs: u64) -> String {
    let (d, h, m) = (secs / 86_400, (secs % 86_400) / 3600, (secs % 3600) / 60);
    if d > 0 {
        format!("{}d{}h", d, h)
    } else if h > 0 {
        format!("{}h{}m", h, m)
    } else {
        format!("{}m", m)
    }
}

/// The first number of `/proc/uptime` ("12345.67 54321.00"), in whole seconds.
pub fn parse_proc_uptime(text: &str) -> Option<u64> {
    text.split_whitespace().next()?.parse::<f64>().ok().map(|s| s as u64)
}

/// How long the machine has been on, e.g. `3d4h`; empty if it cannot be read.
pub fn uptime() -> String {
    kept("/proc/uptime")
        .and_then(|t| parse_proc_uptime(&t))
        .map(format_uptime)
        .unwrap_or_default()
}

// ── battery ─────────────────────────────────────────────────────────────────

/// The battery as the prompt shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Battery {
    pub percent: u8,
    pub charging: bool,
}

impl Battery {
    /// `87%`, or `87%+` while it charges.
    pub fn text(&self) -> String {
        format!("{}%{}", self.percent, if self.charging { "+" } else { "" })
    }

    /// Low and not on its way up: worth a warning color.
    pub fn is_low(&self) -> bool {
        self.percent <= 20 && !self.charging
    }
}

/// Some batteries have no `capacity` file and only tell how much energy (`energy_now` out of
/// `energy_full`, in µWh) or charge (`charge_now` out of `charge_full`, in µAh) they hold.
fn percent_from_charge(read: &dyn Fn(&str) -> Option<String>) -> Option<u8> {
    for (now, full) in [("energy_now", "energy_full"), ("charge_now", "charge_full")] {
        let (n, f) = (read(now).and_then(|v| v.parse::<f64>().ok()), read(full).and_then(|v| v.parse::<f64>().ok()));
        if let (Some(n), Some(f)) = (n, f) {
            if f > 0.0 {
                return Some((n * 100.0 / f).round().clamp(0.0, 100.0) as u8);
            }
        }
    }
    None
}

/// The first battery under `dir` (`/sys/class/power_supply`), if the machine has one.
pub fn read_battery(dir: &Path) -> Option<Battery> {
    let mut names: Vec<_> = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).collect();
    names.sort();
    for p in names {
        let read = |f: &str| std::fs::read_to_string(p.join(f)).ok().map(|s| s.trim().to_string());
        if read("type").as_deref() != Some("Battery") {
            continue; // the AC adapter and USB supplies are listed here too
        }
        let percent = read("capacity")
            .and_then(|c| c.parse::<u8>().ok())
            .or_else(|| percent_from_charge(&read))?
            .min(100);
        let charging = read("status").is_some_and(|s| s == "Charging");
        return Some(Battery { percent, charging });
    }
    None
}

static BATTERY: Mutex<Option<(Instant, Option<Battery>)>> = Mutex::new(None);

/// The battery, cached for a few seconds (the prompt is drawn all the time).
pub fn battery() -> Option<Battery> {
    let mut g = BATTERY.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((t, b)) = g.as_ref() {
        if t.elapsed() < Duration::from_secs(5) {
            return b.clone();
        }
    }
    let b = read_battery(Path::new("/sys/class/power_supply"));
    *g = Some((Instant::now(), b.clone()));
    b
}

// ── memory and cpu ──────────────────────────────────────────────────────────

/// `512M`, `3.2G`: a size given in KiB, as `/proc/meminfo` gives it.
pub fn format_kib(kib: u64) -> String {
    let gib = kib as f64 / (1024.0 * 1024.0);
    if gib >= 1.0 {
        format!("{:.1}G", gib)
    } else {
        format!("{}M", kib / 1024)
    }
}

/// `(total, available)` in KiB from the text of `/proc/meminfo`.
pub fn parse_meminfo(text: &str) -> Option<(u64, u64)> {
    let field = |name: &str| {
        text.lines()
            .find_map(|l| l.strip_prefix(name))?
            .trim_start_matches(':')
            .split_whitespace()
            .next()?
            .parse::<u64>()
            .ok()
    };
    let total = field("MemTotal")?;
    // very old kernels have no MemAvailable: free plus caches is the closest thing
    let avail = field("MemAvailable").or_else(|| Some(field("MemFree")? + field("Buffers").unwrap_or(0) + field("Cached").unwrap_or(0)))?;
    Some((total, avail.min(total)))
}

/// `3.2G/15.5G`: what is in use (not counting what the system could give back) out of the
/// total; empty where `/proc/meminfo` does not exist.
pub fn memory_from(meminfo: &str) -> String {
    match parse_meminfo(meminfo) {
        Some((total, avail)) if total > 0 => format!("{}/{}", format_kib(total - avail), format_kib(total)),
        _ => String::new(),
    }
}

pub fn memory() -> String {
    kept("/proc/meminfo").map(|t| memory_from(&t)).unwrap_or_default()
}

/// `0.5G/8.0G`: the swap in use out of the total, from the text of `/proc/meminfo` (empty without swap).
pub fn swap_from(meminfo: &str) -> String {
    let field = |name: &str| {
        meminfo.lines().find_map(|l| l.strip_prefix(name))?.trim_start_matches(':').split_whitespace().next()?.parse::<u64>().ok()
    };
    match (field("SwapTotal"), field("SwapFree")) {
        (Some(total), Some(free)) if total > 0 => format!("{}/{}", format_kib(total - free.min(total)), format_kib(total)),
        _ => String::new(),
    }
}

pub fn swap() -> String {
    kept("/proc/meminfo").map(|t| swap_from(&t)).unwrap_or_default()
}

/// `120G/500G`: the space in use out of the total, in the filesystem of `path` (empty if it cannot be asked).
pub fn disk(path: &str) -> String {
    let Ok(c) = std::ffi::CString::new(if path.is_empty() { "/" } else { path }) else { return String::new() };
    // SAFETY: `c` is a valid C string and `st` is only read after statvfs filled it in
    let st = unsafe {
        let mut st: libc::statvfs = std::mem::zeroed();
        if libc::statvfs(c.as_ptr(), &mut st) != 0 {
            return String::new();
        }
        st
    };
    let unit = st.f_frsize as u64;
    let (total, free) = (st.f_blocks as u64 * unit / 1024, st.f_bfree as u64 * unit / 1024);
    if total == 0 {
        return String::new();
    }
    format!("{}/{}", format_kib(total - free.min(total)), format_kib(total))
}

/// `used/total` of the video memory, from the two numbers in MiB (`None` with no total).
pub fn vram_text(used_mib: u64, total_mib: u64) -> Option<String> {
    (total_mib > 0).then(|| format!("{}/{}", format_kib(used_mib.min(total_mib) * 1024), format_kib(total_mib * 1024)))
}

/// `(used, total)` in MiB, added up over the cards, from the text of
/// `nvidia-smi --query-gpu=memory.used,memory.total --format=csv,noheader,nounits`.
pub fn parse_nvidia(text: &str) -> Option<(u64, u64)> {
    let mut sum = (0, 0);
    let mut any = false;
    for line in text.lines() {
        let mut f = line.split(',').map(|v| v.trim().parse::<u64>());
        if let (Some(Ok(used)), Some(Ok(total))) = (f.next(), f.next()) {
            sum = (sum.0 + used, sum.1 + total);
            any = true;
        }
    }
    any.then_some(sum)
}

/// The cards of AMD (and Intel Arc) tell it in sysfs, in bytes: cheap, read each time.
fn vram_sysfs() -> Option<(u64, u64)> {
    let mut sum = (0u64, 0u64);
    for e in std::fs::read_dir("/sys/class/drm").ok()?.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if !name.starts_with("card") || name.contains('-') {
            continue;
        }
        let read = |f: &str| std::fs::read_to_string(e.path().join("device").join(f)).ok()?.trim().parse::<u64>().ok();
        if let (Some(used), Some(total)) = (read("mem_info_vram_used"), read("mem_info_vram_total")) {
            sum = (sum.0 + used / (1024 * 1024), sum.1 + total / (1024 * 1024));
        }
    }
    (sum.1 > 0).then_some(sum)
}

/// NVIDIA has to be asked (`nvidia-smi` takes a while): in the background, and the last answer is used.
fn vram_nvidia() -> Option<(u64, u64)> {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    struct Ask {
        at: Option<Instant>,
        value: Option<(u64, u64)>,
        asking: bool,
    }
    static ASK: Mutex<Ask> = Mutex::new(Ask { at: None, value: None, asking: false });
    let mut g = ASK.lock().unwrap_or_else(|e| e.into_inner());
    let stale = g.at.is_none_or(|t| t.elapsed() > Duration::from_secs(5));
    // `cargo test` must not run programs of the machine
    if stale && !g.asking && !cfg!(test) {
        g.asking = true;
        std::thread::spawn(|| {
            let out = std::process::Command::new("nvidia-smi")
                .args(["--query-gpu=memory.used,memory.total", "--format=csv,noheader,nounits"])
                .stdin(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .output()
                .ok()
                .filter(|o| o.status.success())
                .and_then(|o| parse_nvidia(&String::from_utf8_lossy(&o.stdout)));
            let mut g = ASK.lock().unwrap_or_else(|e| e.into_inner());
            g.value = out;
            g.at = Some(Instant::now());
            g.asking = false;
        });
    }
    g.value
}

/// `1.2G/8.0G`: the video memory in use out of the total (empty without a card that tells it).
pub fn vram() -> String {
    vram_sysfs().or_else(vram_nvidia).and_then(|(u, t)| vram_text(u, t)).unwrap_or_default()
}

/// The load of the last minute, from the text of `/proc/loadavg`: `0.42`.
pub fn parse_loadavg(text: &str) -> Option<f64> {
    text.split_whitespace().next()?.parse().ok()
}

/// The load average of the last minute, as `0.42` (empty where there is no `/proc/loadavg`).
pub fn load() -> String {
    kept("/proc/loadavg").and_then(|t| parse_loadavg(&t)).map(|l| format!("{l:.2}")).unwrap_or_default()
}

/// The hottest of the sensors, in degrees (millidegrees, as the kernel gives them, in `texts`).
pub fn hottest(texts: &[String]) -> Option<f64> {
    texts.iter().filter_map(|t| t.trim().parse::<f64>().ok()).filter(|m| *m > 0.0 && *m < 150_000.0).map(|m| m / 1000.0).reduce(f64::max)
}

/// How hot the machine is, in degrees (`None` without sensors).
pub fn temperature_degrees() -> Option<f64> {
    static LAST: Mutex<Option<(Instant, Option<f64>)>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, degrees)) = last.filter(|(at, _)| at.elapsed() < Duration::from_secs(2)) {
        return degrees;
    }
    let zones: Vec<String> = std::fs::read_dir("/sys/class/thermal")
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("thermal_zone"))
        .filter_map(|e| std::fs::read_to_string(e.path().join("temp")).ok())
        .collect();
    let degrees = hottest(&zones);
    *last = Some((Instant::now(), degrees));
    degrees
}

/// `54°C`, or nothing where there are no sensors.
pub fn temperature() -> String {
    temperature_degrees().map(|d| format!("{d:.0}°C")).unwrap_or_default()
}

/// How many processors the machine has online.
pub fn cpu_count() -> usize {
    static COUNT: Mutex<Option<(Instant, usize)>> = Mutex::new(None);
    let mut count = COUNT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, n)) = count.filter(|(at, _)| at.elapsed() < Duration::from_secs(5)) {
        return n;
    }
    let n = unsafe { libc::sysconf(libc::_SC_NPROCESSORS_ONLN) };
    let n = if n > 0 { n as usize } else { 0 };
    *count = Some((Instant::now(), n));
    n
}

/// `(idle, total)` jiffies of the first line of `/proc/stat` (the sum of all processors).
pub fn parse_cpu_stat(text: &str) -> Option<(u64, u64)> {
    let line = text.lines().next()?;
    let mut it = line.split_whitespace();
    if it.next()? != "cpu" {
        return None;
    }
    let v: Vec<u64> = it.map(|n| n.parse().unwrap_or(0)).collect();
    if v.len() < 4 {
        return None;
    }
    // user nice system idle iowait irq softirq steal: waiting for the disk is not work
    let idle = v[3] + v.get(4).copied().unwrap_or(0);
    let total: u64 = v.iter().take(8).sum();
    Some((idle, total))
}

/// Percentage of time the processors were busy between two samples.
pub fn cpu_percent(before: (u64, u64), after: (u64, u64)) -> Option<u8> {
    let total = after.1.checked_sub(before.1)?;
    let idle = after.0.checked_sub(before.0)?;
    if total == 0 {
        return None;
    }
    Some((100 - (idle.min(total) * 100 / total)) as u8)
}

struct CpuState {
    prev: Option<((u64, u64), Instant)>,
    percent: Option<u8>,
}

static CPU: Mutex<CpuState> = Mutex::new(CpuState { prev: None, percent: None });

/// How busy the processors have been since the last time (a sample is taken at most once a
/// second), e.g. `12%`. The first call only starts measuring: it is empty for about a second.
pub fn cpu_usage() -> String {
    let mut st = CPU.lock().unwrap_or_else(|e| e.into_inner());
    let text_of = |p: Option<u8>| p.map(|p| format!("{}%", p)).unwrap_or_default();
    // (too soon for another sample: nothing is read)
    if st.prev.is_some_and(|(_, at)| at.elapsed() < KEPT) {
        return text_of(st.percent);
    }
    let Ok(text) = std::fs::read_to_string("/proc/stat") else { return String::new() };
    let Some(now) = parse_cpu_stat(&text) else { return String::new() };
    match st.prev {
        None => {
            st.prev = Some((now, Instant::now()));
            // measure without waiting for the next redraw
            if !cfg!(test) {
                std::thread::spawn(|| {
                    std::thread::sleep(Duration::from_millis(600));
                    cpu_usage();
                });
            }
        }
        Some((before, _)) => {
            if let Some(p) = cpu_percent(before, now) {
                st.percent = Some(p);
            }
            st.prev = Some((now, Instant::now()));
        }
    }
    text_of(st.percent)
}

// ── network ─────────────────────────────────────────────────────────────────

/// The interface of the default route in the text of `/proc/net/route` (the one with the lowest
/// metric, if there are several).
pub fn default_interface(route: &str) -> Option<String> {
    route
        .lines()
        .skip(1)
        .filter_map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            // destination and mask zero: where everything else goes
            (f.get(1) == Some(&"00000000") && f.get(7) == Some(&"00000000"))
                .then(|| (f[6].parse::<u32>().unwrap_or(u32::MAX), f[0].to_string()))
        })
        .min()
        .map(|(_, name)| name)
}

/// `(received, sent)` bytes in the text of `/proc/net/dev`: of `interface`, or of all but the
/// loopback if there is none.
pub fn parse_net_dev(text: &str, interface: Option<&str>) -> Option<(u64, u64)> {
    let mut sum = None;
    for line in text.lines() {
        let Some((name, counters)) = line.split_once(':') else { continue };
        let name = name.trim();
        if !interface.map_or(name != "lo", |i| i == name) {
            continue;
        }
        // eight numbers of what was received, then those of what was sent: the bytes come first
        let v: Vec<u64> = counters.split_whitespace().map(|n| n.parse().unwrap_or(0)).collect();
        if v.len() > 8 {
            let (rx, tx) = sum.unwrap_or((0, 0));
            sum = Some((rx + v[0], tx + v[8]));
        }
    }
    sum
}

/// `0B`, `870B`, `12K`, `3.4M`: bytes per second, short.
pub fn format_rate(bytes: u64) -> String {
    const K: f64 = 1024.0;
    let b = bytes as f64;
    // (the next unit starts where this one would need four figures)
    if b < 999.5 {
        format!("{}B", bytes)
    } else if b < 999.5 * K {
        format!("{:.0}K", b / K)
    } else if b < 999.5 * K * K {
        format!("{:.1}M", b / (K * K))
    } else {
        format!("{:.1}G", b / (K * K * K))
    }
}

/// `↓1.2M ↑30K`: bytes per second received and sent between two samples `elapsed` apart.
pub fn net_rates(before: (u64, u64), after: (u64, u64), elapsed: Duration) -> Option<String> {
    let (down, up) = per_second(before, after, elapsed)?;
    Some(format!("↓{} ↑{}", format_rate(down), format_rate(up)))
}

fn per_second(before: (u64, u64), after: (u64, u64), elapsed: Duration) -> Option<(u64, u64)> {
    let secs = elapsed.as_secs_f64();
    if secs <= 0.0 {
        return None;
    }
    // (counters that went backwards: another interface, or it was restarted)
    let rate = |a: u64, b: u64| Some((b.checked_sub(a)? as f64 / secs).round() as u64);
    Some((rate(before.0, after.0)?, rate(before.1, after.1)?))
}

struct NetState {
    prev: Option<(Option<String>, (u64, u64), Instant)>,
    text: String,
    rates: Option<(u64, u64)>,
}

static NET: Mutex<NetState> = Mutex::new(NetState { prev: None, text: String::new(), rates: None });

/// Bytes per second received and sent, as last measured by `net_usage`.
pub fn net_bytes() -> Option<(u64, u64)> {
    net_usage();
    NET.lock().unwrap_or_else(|e| e.into_inner()).rates
}

/// The traffic of the network since the last time (a sample is taken at most once a second).
/// Like `cpu_usage`, empty for about a second at first, and where there is no `/proc`.
pub fn net_usage() -> String {
    let mut st = NET.lock().unwrap_or_else(|e| e.into_inner());
    if st.prev.as_ref().is_some_and(|p| p.2.elapsed() < Duration::from_secs(1)) {
        return st.text.clone();
    }
    let Ok(dev) = std::fs::read_to_string("/proc/net/dev") else { return String::new() };
    let interface = std::fs::read_to_string("/proc/net/route").ok().and_then(|r| default_interface(&r));
    let Some(now) = parse_net_dev(&dev, interface.as_deref()) else { return String::new() };
    match st.prev.take() {
        Some((was, before, at)) if was == interface => {
            if let Some(text) = net_rates(before, now, at.elapsed()) {
                st.text = text;
                st.rates = per_second(before, now, at.elapsed());
            }
        }
        // another interface: its counters say nothing yet
        Some(_) => {
            st.text.clear();
            st.rates = None;
        }
        None => {
            // measure without waiting for the next redraw
            if !cfg!(test) {
                std::thread::spawn(|| {
                    std::thread::sleep(Duration::from_millis(1100));
                    net_usage();
                });
            }
        }
    }
    st.prev = Some((interface, now, Instant::now()));
    st.text.clone()
}

// ── ssh and python environments ─────────────────────────────────────────────

/// `ssh` when this shell runs inside an SSH session, else empty.
pub fn ssh_from(env: &dyn Fn(&str) -> Option<String>) -> String {
    let set = |k: &str| env(k).is_some_and(|v| !v.is_empty());
    if set("SSH_CONNECTION") || set("SSH_CLIENT") || set("SSH_TTY") {
        "ssh".to_string()
    } else {
        String::new()
    }
}

/// Name of the active Python environment (virtualenv, venv or conda); empty if none.
///
/// A virtualenv named `.venv` or `venv` says nothing, so the project directory it lives in
/// is used instead (`~/work/api/.venv` -> `api`); `VIRTUAL_ENV_PROMPT`, which venv sets from
/// `--prompt`, wins when present.
pub fn pyenv_from(env: &dyn Fn(&str) -> Option<String>) -> String {
    let get = |k: &str| env(k).filter(|v| !v.is_empty());
    if let Some(p) = get("VIRTUAL_ENV_PROMPT") {
        return p.trim().trim_start_matches('(').trim_end_matches(')').trim().to_string();
    }
    if let Some(v) = get("VIRTUAL_ENV") {
        let path = Path::new(&v);
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if matches!(name.as_str(), ".venv" | "venv" | "env" | ".env") {
            if let Some(proj) = path.parent().and_then(|p| p.file_name()) {
                return proj.to_string_lossy().to_string();
            }
        }
        return name;
    }
    get("CONDA_DEFAULT_ENV").unwrap_or_default()
}

pub fn ssh() -> String {
    ssh_from(&|k| std::env::var(k).ok())
}

pub fn pyenv() -> String {
    pyenv_from(&|k| std::env::var(k).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |k| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| v.to_string())
    }

    #[test]
    fn uptime_uses_the_two_biggest_units() {
        assert_eq!(format_uptime(0), "0m");
        assert_eq!(format_uptime(59), "0m");
        assert_eq!(format_uptime(60 * 12), "12m");
        assert_eq!(format_uptime(3600), "1h0m");
        assert_eq!(format_uptime(2 * 3600 + 15 * 60 + 40), "2h15m");
        assert_eq!(format_uptime(86_400), "1d0h");
        assert_eq!(format_uptime(3 * 86_400 + 4 * 3600 + 59 * 60), "3d4h");
    }

    #[test]
    fn proc_uptime_is_read() {
        assert_eq!(parse_proc_uptime("12345.67 54321.00\n"), Some(12345));
        assert_eq!(parse_proc_uptime(""), None);
        assert_eq!(parse_proc_uptime("soon"), None);
        // and the real one, on a machine that has /proc
        if Path::new("/proc/uptime").exists() {
            assert!(!uptime().is_empty());
        }
    }

    fn fake_supply(root: &Path, name: &str, kind: &str, files: &[(&str, &str)]) {
        let d = root.join(name);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("type"), format!("{}\n", kind)).unwrap();
        for (f, v) in files {
            std::fs::write(d.join(f), format!("{}\n", v)).unwrap();
        }
    }

    #[test]
    fn the_battery_is_found_among_the_power_supplies() {
        let root = std::env::temp_dir().join(format!("brash-bat-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        // a machine with only an adapter has no battery
        fake_supply(&root, "AC", "Mains", &[("online", "1")]);
        assert_eq!(read_battery(&root), None);
        fake_supply(&root, "BAT0", "Battery", &[("capacity", "87"), ("status", "Discharging")]);
        let b = read_battery(&root).unwrap();
        assert_eq!(b, Battery { percent: 87, charging: false });
        assert_eq!(b.text(), "87%");
        assert!(!b.is_low());
        fake_supply(&root, "BAT0", "Battery", &[("capacity", "87"), ("status", "Charging")]);
        assert_eq!(read_battery(&root).unwrap().text(), "87%+");
        // low only counts while it is not charging
        fake_supply(&root, "BAT0", "Battery", &[("capacity", "12"), ("status", "Discharging")]);
        assert!(read_battery(&root).unwrap().is_low());
        fake_supply(&root, "BAT0", "Battery", &[("capacity", "12"), ("status", "Charging")]);
        assert!(!read_battery(&root).unwrap().is_low());
        // no `capacity`: the percentage is worked out from the energy or the charge it holds
        let _ = std::fs::remove_dir_all(root.join("BAT0"));
        fake_supply(&root, "BAT0", "Battery", &[("energy_now", "21500000"), ("energy_full", "43000000"), ("status", "Discharging")]);
        assert_eq!(read_battery(&root), Some(Battery { percent: 50, charging: false }));
        let _ = std::fs::remove_dir_all(root.join("BAT0"));
        fake_supply(&root, "BAT0", "Battery", &[("charge_now", "1234"), ("charge_full", "4000"), ("status", "Charging")]);
        assert_eq!(read_battery(&root), Some(Battery { percent: 31, charging: true }));
        // `Full` and `Not charging` are not charging
        let _ = std::fs::remove_dir_all(root.join("BAT0"));
        fake_supply(&root, "BAT0", "Battery", &[("capacity", "100"), ("status", "Full")]);
        assert_eq!(read_battery(&root).unwrap().text(), "100%");
        // a nonsense capacity with nothing to fall back on does not panic
        let _ = std::fs::remove_dir_all(root.join("BAT0"));
        fake_supply(&root, "BAT0", "Battery", &[("capacity", "lots")]);
        assert_eq!(read_battery(&root), None);
        // nor does a full battery of zero energy
        let _ = std::fs::remove_dir_all(root.join("BAT0"));
        fake_supply(&root, "BAT0", "Battery", &[("energy_now", "0"), ("energy_full", "0")]);
        assert_eq!(read_battery(&root), None);
        assert_eq!(read_battery(&root.join("nope")), None);
        let _ = std::fs::remove_dir_all(&root);
    }

    const MEMINFO: &str = "MemTotal:       16384000 kB\nMemFree:         2000000 kB\nMemAvailable:    8192000 kB\nBuffers: 1 kB\nCached: 2 kB\n";

    #[test]
    fn the_swap_and_the_disk_are_used_out_of_total() {
        assert_eq!(swap_from("SwapTotal:  4194304 kB\nSwapFree:   3145728 kB\n"), "1.0G/4.0G");
        assert_eq!(swap_from("SwapTotal: 0 kB\nSwapFree: 0 kB\n"), "");
        assert_eq!(swap_from("MemTotal: 1 kB\n"), "");
        let d = disk("/");
        let (used, total) = d.split_once('/').expect("used/total");
        assert!(used.ends_with(['G', 'M']) && total.ends_with(['G', 'M']), "{d}");
        assert_eq!(disk("/no/such/place"), "");
    }

    #[test]
    fn the_video_memory_is_used_out_of_total() {
        assert_eq!(parse_nvidia("1024, 8192\n512, 8192\n"), Some((1536, 16384)));
        assert_eq!(parse_nvidia("N/A, N/A\n"), None);
        assert_eq!(parse_nvidia(""), None);
        assert_eq!(vram_text(1536, 8192).as_deref(), Some("1.5G/8.0G"));
        assert_eq!(vram_text(300, 512).as_deref(), Some("300M/512M"));
        assert_eq!(vram_text(1, 0), None);
    }

    #[test]
    fn memory_is_used_out_of_total() {
        assert_eq!(format_kib(512 * 1024), "512M");
        assert_eq!(format_kib(1024 * 1024), "1.0G");
        assert_eq!(format_kib(3 * 1024 * 1024 + 300 * 1024), "3.3G");
        assert_eq!(parse_meminfo(MEMINFO), Some((16_384_000, 8_192_000)));
        // used = total - available: 8 GB of 16 GB (a kB is a KiB here)
        assert_eq!(memory_from(MEMINFO), "7.8G/15.6G");
        // an old kernel with no MemAvailable: free + buffers + cache
        let old = "MemTotal: 1000000 kB\nMemFree: 200000 kB\nBuffers: 100000 kB\nCached: 300000 kB\n";
        assert_eq!(parse_meminfo(old), Some((1_000_000, 600_000)));
        // small amounts are shown in megabytes, not as 0.0G
        assert_eq!(memory_from("MemTotal: 524288 kB\nMemAvailable: 262144 kB\n"), "256M/512M");
        // nonsense gives nothing rather than a wrong number
        assert_eq!(memory_from(""), "");
        assert_eq!(memory_from("MemTotal: lots kB\n"), "");
        assert_eq!(memory_from("MemTotal: 0 kB\nMemAvailable: 0 kB\n"), "");
        // available can never be more than the total
        assert_eq!(parse_meminfo("MemTotal: 100 kB\nMemAvailable: 900 kB\n"), Some((100, 100)));
        if Path::new("/proc/meminfo").exists() {
            let m = memory();
            assert!(m.contains('/') && m.ends_with('G') || m.ends_with('M'), "{m}");
        }
    }

    #[test]
    fn load_and_temperature_are_read() {
        assert_eq!(parse_loadavg("0.42 0.38 0.30 1/500 12345\n"), Some(0.42));
        assert_eq!(parse_loadavg(""), None);
        assert_eq!(hottest(&["45000\n".into(), "61500\n".into(), "junk".into(), "0".into()]), Some(61.5));
        assert_eq!(hottest(&[]), None);
    }

    #[test]
    fn processors_are_counted() {
        if cfg!(target_os = "linux") {
            assert!(cpu_count() >= 1);
        }
    }

    #[test]
    fn cpu_use_comes_from_two_samples() {
        let stat1 = "cpu  100 0 100 800 0 0 0 0 0 0\ncpu0 1 2 3 4 5 6 7 8 9 10\n";
        let stat2 = "cpu  200 0 200 1000 0 0 0 0 0 0\n"; // 400 more jiffies, 200 of them idle
        let (a, b) = (parse_cpu_stat(stat1).unwrap(), parse_cpu_stat(stat2).unwrap());
        assert_eq!(a, (800, 1000));
        assert_eq!(cpu_percent(a, b), Some(50));
        // all idle, all busy
        assert_eq!(cpu_percent((0, 0), (100, 100)), Some(0));
        assert_eq!(cpu_percent((0, 0), (0, 100)), Some(100));
        // iowait counts as idle, steal as work
        assert_eq!(parse_cpu_stat("cpu 10 0 10 70 10 0 0 0\n"), Some((80, 100)));
        // no time has passed, or the counters went backwards
        assert_eq!(cpu_percent(a, a), None);
        assert_eq!(cpu_percent(b, a), None);
        // not the aggregate line, or too short
        assert_eq!(parse_cpu_stat("cpu0 1 2 3 4\n"), None);
        assert_eq!(parse_cpu_stat("cpu 1 2\n"), None);
        assert_eq!(parse_cpu_stat(""), None);
    }

    #[test]
    fn network_traffic_comes_from_two_samples() {
        let route = "Iface Destination Gateway Flags RefCnt Use Metric Mask\n\
                     wlan0 00000000 0101A8C0 0003 0 0 600 00000000\n\
                     eth0 00000000 0101A8C0 0003 0 0 100 00000000\n\
                     eth0 0001A8C0 00000000 0001 0 0 0 00FFFFFF\n";
        assert_eq!(default_interface(route).as_deref(), Some("eth0"));
        assert_eq!(default_interface("Iface Destination\n"), None);
        let dev = "Inter-| Receive | Transmit\n face |bytes packets|bytes packets\n\
                   lo: 5 0 0 0 0 0 0 0 5 0 0 0 0 0 0 0\n\
                   eth0: 1000 1 0 0 0 0 0 0 200 1 0 0 0 0 0 0\n  wg0:30 1 0 0 0 0 0 0 4 1 0 0 0 0 0 0\n";
        assert_eq!(parse_net_dev(dev, Some("eth0")), Some((1000, 200)));
        // no default route: everything but the loopback
        assert_eq!(parse_net_dev(dev, None), Some((1030, 204)));
        assert_eq!(parse_net_dev(dev, Some("tun0")), None);
        assert_eq!(format_rate(0), "0B");
        assert_eq!(format_rate(999), "999B");
        assert_eq!(format_rate(1000), "1K");
        assert_eq!(format_rate(30 * 1024), "30K");
        assert_eq!(format_rate(1_258_291), "1.2M");
        assert_eq!(format_rate(3 << 30), "3.0G");
        let two = Duration::from_secs(2);
        assert_eq!(net_rates((0, 100), (2048, 100), two).as_deref(), Some("↓1K ↑0B"));
        assert_eq!(net_rates((10, 10), (5, 20), two), None);
        assert_eq!(net_rates((0, 0), (1, 1), Duration::ZERO), None);
    }

    #[test]
    fn ssh_sessions_are_noticed() {
        assert_eq!(ssh_from(&env(&[])), "");
        assert_eq!(ssh_from(&env(&[("SSH_CONNECTION", "1.2.3.4 5 6.7.8.9 22")])), "ssh");
        assert_eq!(ssh_from(&env(&[("SSH_TTY", "/dev/pts/3")])), "ssh");
        assert_eq!(ssh_from(&env(&[("SSH_CLIENT", "")])), ""); // set but empty
    }

    #[test]
    fn python_environments_get_a_useful_name() {
        assert_eq!(pyenv_from(&env(&[])), "");
        assert_eq!(pyenv_from(&env(&[("VIRTUAL_ENV", "/home/u/.virtualenvs/webapp")])), "webapp");
        // `.venv` says nothing: the project name does
        assert_eq!(pyenv_from(&env(&[("VIRTUAL_ENV", "/home/u/work/api/.venv")])), "api");
        assert_eq!(pyenv_from(&env(&[("VIRTUAL_ENV", "/home/u/work/api/venv")])), "api");
        // the prompt chosen with `python -m venv --prompt`
        assert_eq!(pyenv_from(&env(&[("VIRTUAL_ENV", "/x/.venv"), ("VIRTUAL_ENV_PROMPT", "(mine) ")])), "mine");
        assert_eq!(pyenv_from(&env(&[("CONDA_DEFAULT_ENV", "science")])), "science");
        assert_eq!(pyenv_from(&env(&[("CONDA_DEFAULT_ENV", "")])), "");
        // a virtualenv wins over conda
        assert_eq!(pyenv_from(&env(&[("VIRTUAL_ENV", "/a/b"), ("CONDA_DEFAULT_ENV", "base")])), "b");
    }
}

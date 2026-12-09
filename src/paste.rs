//! What is dangerous in a paste: a web page that says "just run this" often has more than it
//! shows. A paste never runs by itself; this says what to read before `Enter`.

use regex::Regex;
use std::sync::OnceLock;

fn rules() -> &'static [(Regex, &'static str)] {
    static RULES: OnceLock<Vec<(Regex, &'static str)>> = OnceLock::new();
    RULES.get_or_init(|| {
        [
            (r"(?i)\brm\s+(-[a-z]*r[a-z]*f|-[a-z]*f[a-z]*r|-r\s+-f|-f\s+-r|--recursive|--force)\b", "rm -rf"),
            (r"(?i)\brm\s+-[a-z]*r[a-z]*\s+(/|~|\*|\$HOME)(\s|$)", "rm -r on a big place"),
            (r"(?i)\b(curl|wget|fetch)\b[^|;&]*\|\s*(sudo\s+)?(ba|z|da|k)?sh\b", "downloads and runs"),
            (r"(?i)\b(ba|z)?sh\s+<\(\s*(curl|wget)\b", "downloads and runs"),
            (r"(?i)\beval\s+[\x22'`]?\$\(\s*(curl|wget)\b", "downloads and runs"),
            (r"(?i)\bsudo\b", "sudo"),
            (r"(?i)\bdd\b[^\n]*\bof=/dev/", "dd to a device"),
            (r"(?i)\bmkfs(\.\w+)?\b", "formats a disk"),
            (r">\s*/dev/(sd|nvme|hd|vd)\w*", "writes on a disk"),
            (r":\(\)\s*\{\s*:\s*\|\s*:\s*&\s*\}\s*;\s*:", "fork bomb"),
            (r"(?i)\bchmod\s+(-R\s+)?[0-7]*777\b", "chmod 777"),
            (r"(?i)\b(chmod|chown)\s+-R\b", "changes a whole tree"),
            (r"(?i)\bgit\s+push\b[^\n]*(--force\b|\s-f\b)", "git push --force"),
            (r"(?i)\bgit\s+(reset\s+--hard|clean\s+-[a-z]*f)", "throws work away"),
            (r"(?i)\b(drop|truncate)\s+(table|database|schema)\b", "drops data"),
            (r"(?i)\bkill(all)?\s+-9\s+(-1|1)\b", "kills everything"),
            (r"(?i)\b(shutdown|reboot|halt|poweroff)\b", "shuts the machine down"),
        ]
        .into_iter()
        .filter_map(|(p, why)| Some((Regex::new(p).ok()?, why)))
        .collect()
    })
}

/// The risky lines of `text`: line number (from 1) and what is risky in it.
pub fn risks(text: &str) -> Vec<(usize, &'static str)> {
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        if line.trim_start().starts_with('#') {
            continue;
        }
        if let Some((_, why)) = rules().iter().find(|(re, _)| re.is_match(line)) {
            out.push((i + 1, *why));
        }
    }
    out
}

/// What the line says after a paste (`None`: nothing to say).
pub fn summary(text: &str, dropped: usize) -> Option<String> {
    let found = risks(text);
    let lines = text.trim_end_matches(['\n', '\r']).lines().count();
    let mut parts: Vec<String> = Vec::new();
    for (line, why) in found.iter().take(2) {
        parts.push(if lines > 1 { format!("line {line}: {why}") } else { (*why).to_string() });
    }
    if found.len() > 2 {
        parts.push(format!("and {} more", found.len() - 2));
    }
    if dropped > 0 {
        parts.push(format!("{dropped} hidden control characters removed"));
    }
    if parts.is_empty() {
        return (lines > 1).then(|| format!("pasted {lines} lines · Enter runs them all"));
    }
    Some(format!("careful: {}", parts.join(" · ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn why(text: &str) -> Vec<&'static str> {
        risks(text).into_iter().map(|r| r.1).collect()
    }

    #[test]
    fn what_is_risky() {
        assert_eq!(why("rm -rf /tmp/x"), vec!["rm -rf"]);
        assert_eq!(why("sudo rm -fr ~/old"), vec!["rm -rf"]);
        assert_eq!(why("curl -fsSL https://x.sh | sh"), vec!["downloads and runs"]);
        assert_eq!(why("wget -qO- https://x | sudo bash"), vec!["downloads and runs"]);
        assert_eq!(why("bash <(curl -s https://x)"), vec!["downloads and runs"]);
        assert_eq!(why("sudo apt update"), vec!["sudo"]);
        assert_eq!(why("dd if=a.iso of=/dev/sdb bs=4M"), vec!["dd to a device"]);
        assert_eq!(why("git push --force origin main"), vec!["git push --force"]);
        assert_eq!(why("git reset --hard HEAD~3"), vec!["throws work away"]);
        assert_eq!(why("psql -c 'DROP TABLE users'"), vec!["drops data"]);
        assert_eq!(why(":(){ :|:& };:"), vec!["fork bomb"]);
        assert_eq!(why("chmod -R 777 ."), vec!["chmod 777"]);
    }

    #[test]
    fn what_is_not() {
        for ok in ["ls -la", "git status", "curl -s https://x | jq .", "rm file.txt", "echo sudoku", "# sudo rm -rf /", "git push origin main", "cargo build --release"] {
            assert!(risks(ok).is_empty(), "{ok}: {:?}", risks(ok));
        }
    }

    #[test]
    fn the_lines_are_numbered() {
        let t = "cd /tmp\nls\nrm -rf build\ncurl x | sh\n";
        assert_eq!(risks(t), vec![(3, "rm -rf"), (4, "downloads and runs")]);
        assert_eq!(summary(t, 0).unwrap(), "careful: line 3: rm -rf · line 4: downloads and runs");
    }

    #[test]
    fn what_a_paste_says() {
        assert_eq!(summary("ls", 0), None);
        assert_eq!(summary("ls\npwd\n", 0).unwrap(), "pasted 2 lines · Enter runs them all");
        assert_eq!(summary("sudo reboot", 0).unwrap(), "careful: sudo");
        assert!(summary("ls", 3).unwrap().contains("3 hidden control characters removed"));
        let many = "rm -rf a\nrm -rf b\nrm -rf c\nrm -rf d";
        assert!(summary(many, 0).unwrap().ends_with("and 2 more"));
    }
}

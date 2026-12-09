//! What changed between what a command printed one time and another.

/// The most lines compared one with one; past that only the ends that are the same are set apart.
const MOST: usize = 4_000_000;
/// Lines that are the same shown around the changes.
const AROUND: usize = 2;

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Change {
    Same,
    Gone,
    New,
}

pub fn changes<'a>(old: &[&'a str], new: &[&'a str]) -> Vec<(Change, &'a str)> {
    let start = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let end = old[start..].iter().rev().zip(new[start..].iter().rev()).take_while(|(a, b)| a == b).count();
    let (a, b) = (&old[start..old.len() - end], &new[start..new.len() - end]);
    let mut out: Vec<(Change, &str)> = old[..start].iter().map(|&l| (Change::Same, l)).collect();
    if a.len().saturating_mul(b.len()) <= MOST {
        // the longest that both have in common, in order
        let w = b.len() + 1;
        let mut common = vec![0u32; (a.len() + 1) * w];
        for i in (0..a.len()).rev() {
            for j in (0..b.len()).rev() {
                common[i * w + j] = if a[i] == b[j] { common[(i + 1) * w + j + 1] + 1 } else { common[(i + 1) * w + j].max(common[i * w + j + 1]) };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < a.len() || j < b.len() {
            if i < a.len() && j < b.len() && a[i] == b[j] {
                out.push((Change::Same, a[i]));
                (i, j) = (i + 1, j + 1);
            } else if i < a.len() && (j == b.len() || common[(i + 1) * w + j] >= common[i * w + j + 1]) {
                out.push((Change::Gone, a[i]));
                i += 1;
            } else {
                out.push((Change::New, b[j]));
                j += 1;
            }
        }
    } else {
        out.extend(a.iter().map(|&l| (Change::Gone, l)));
        out.extend(b.iter().map(|&l| (Change::New, l)));
    }
    out.extend(old[old.len() - end..].iter().map(|&l| (Change::Same, l)));
    out
}

/// The changes from `old` to `new` as lines to show, in color. Empty if there are none.
pub fn report(old: &str, new: &str) -> Vec<String> {
    let (a, b): (Vec<&str>, Vec<&str>) = (old.lines().collect(), new.lines().collect());
    let all = changes(&a, &b);
    let near: Vec<bool> = (0..all.len())
        .map(|i| all[i.saturating_sub(AROUND)..(i + AROUND + 1).min(all.len())].iter().any(|c| c.0 != Change::Same))
        .collect();
    let mut out = Vec::new();
    let mut skipped = false;
    for ((change, line), near) in all.iter().zip(near) {
        if !near {
            skipped = true;
            continue;
        }
        if std::mem::take(&mut skipped) && !out.is_empty() {
            out.push("\x1b[2m  ⋯\x1b[0m".to_string());
        }
        out.push(match change {
            Change::Same => format!("\x1b[2m  {line}\x1b[0m"),
            Change::Gone => format!("\x1b[31m- {line}\x1b[0m"),
            Change::New => format!("\x1b[32m+ {line}\x1b[0m"),
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_changed_and_a_little_around() {
        use Change::*;
        assert_eq!(changes(&["a", "b", "c"], &["a", "x", "c", "d"]), [(Same, "a"), (Gone, "b"), (New, "x"), (Same, "c"), (New, "d")]);
        assert!(report("a\nb", "a\nb").is_empty());
        let old = "1\n2\n3\n4\n5\n6\n7\n8\n9";
        let out = report(old, &old.replace('2', "two").replace('8', "eight"));
        let plain: Vec<String> = out.iter().map(|l| l.replace("\x1b[2m", "").replace("\x1b[31m", "").replace("\x1b[32m", "").replace("\x1b[0m", "")).collect();
        assert_eq!(plain, ["  1", "- 2", "+ two", "  3", "  4", "  ⋯", "  6", "  7", "- 8", "+ eight", "  9"]);
    }
}

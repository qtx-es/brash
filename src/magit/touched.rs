//! What an agent changed while it was open (`brash-touched`), to read it and take back any part of it.

use super::*;
use crate::ai::touched::{files_of, Changes};

pub(crate) fn name_of(d: &Diff) -> Option<String> {
    let find = |p: &str| d.head.iter().find_map(|l| String::from_utf8_lossy(l).strip_prefix(p).map(|s| s.trim_end_matches('\t').to_string()));
    find("+++ b/").or_else(|| find("--- a/")).or_else(|| find("diff --git a/").map(|l| l.split(" b/").next().unwrap_or("").to_string()))
}

impl View {
    pub(super) fn touched_page(&self, whose: &str, changes: Changes) -> Step {
        let title = format!("what {whose} changed");
        let rows = self.touched_rows(&changes);
        Step::Page(Page { title, log: None, rows, about: String::from_utf8_lossy(&changes.patch).into_owned(), of: Of::Touched(changes) })
    }

    fn touched_rows(&self, c: &Changes) -> Vec<Row> {
        let mut rows = Vec::new();
        for (i, d) in gitrepo::parse_diffs(&c.patch).into_iter().enumerate() {
            // (the rows of a file: a blank one, its name, and each piece with its lines)
            let mut hunk = None;
            for (k, r) in patch_rows(std::slice::from_ref(&d), self.options.words).into_iter().enumerate() {
                if k > 1 && r.head {
                    hunk = Some(hunk.map_or(0, |h: usize| h + 1));
                }
                if k > 0 || i > 0 {
                    rows.push(Row { kind: if k == 0 { Kind::Plain } else { Kind::Touched(i, hunk) }, ..r });
                }
            }
        }
        rows
    }

    /// Undo a piece, a file (on its name), or everything.
    pub(super) fn take_back(&mut self, all: bool) -> Step {
        let Some(Of::Touched(c)) = self.pages.last().map(|p| &p.of) else { return Step::Nothing };
        let diffs = gitrepo::parse_diffs(&c.patch);
        let whole = files_of(&c.patch);
        let (patch, left, what) = if all {
            (c.patch.clone(), Vec::new(), format!("all of it ({} file{})", c.files, if c.files == 1 { "" } else { "s" }))
        } else {
            let Some(Kind::Touched(i, h)) = self.here().map(|r| r.kind.clone()) else { return Step::Fail("nothing to undo here".into()) };
            let (Some(d), Some(file)) = (diffs.get(i), whole.get(i)) else { return Step::Nothing };
            let name = visible(&name_of(d).unwrap_or_default());
            // (the only piece of a file is the file: it may be new, or be gone)
            match h.filter(|_| d.hunks.len() > 1).and_then(|h| Some((h, gitrepo::patch(d, h, None, true)?))) {
                Some((h, p)) => {
                    let rest: Vec<Vec<u8>> = whole.iter().enumerate().map(|(k, f)| if k == i { without(f, h) } else { f.clone() }).collect();
                    (p, rest.concat(), format!("this piece of {name}"))
                }
                None => (file.clone(), whole.iter().enumerate().filter(|(k, _)| *k != i).flat_map(|(_, f)| f.clone()).collect(), format!("what was done to {name}")),
            }
        };
        let left = Changes { top: c.top.clone(), files: files_of(&left).len(), patch: left, new: c.new, gone: c.gone };
        let job: Job = Box::new(move |top, _| {
            let o = gitrepo::run(top, &words(&["apply", "--reverse", "--whitespace=nowarn", "-"]), Some(&patch), false);
            Box::new(move |v| {
                if !o.ok {
                    return Step::Fail(format!("it has changed since: {}", visible(o.err.lines().next().unwrap_or("").trim_start_matches("error: "))));
                }
                v.undo = Some(patch);
                v.left = Some(left.clone());
                let rows = v.touched_rows(&left);
                if rows.is_empty() {
                    v.back();
                } else if let Some(p) = v.pages.last_mut() {
                    (p.rows, p.of) = (rows, Of::Touched(left));
                    v.move_to(v.place().cur);
                }
                v.reload(Duration::ZERO);
                Step::Say("undone · Z brings it back".into())
            })
        });
        let step = Step::Wait("undoing".into(), job);
        if self.options.confirm { Step::Confirm(format!("Undo {what}?"), Box::new(step)) } else { step }
    }
}

/// The patch of a file without one of its pieces.
fn without(file: &[u8], hunk: usize) -> Vec<u8> {
    let mut n = None;
    file.split_inclusive(|b| *b == b'\n')
        .filter(|l| {
            if l.starts_with(b"@@ ") {
                n = Some(n.map_or(0, |n: usize| n + 1));
            }
            n != Some(hunk)
        })
        .collect::<Vec<_>>()
        .concat()
}

//! Who wrote each line of a file, how it was before each commit, and the commits that changed a file or some lines of it.

use super::*;

/// A line of a file and the commit it comes from.
#[derive(Debug, Clone, PartialEq, Default)]
pub(super) struct Blamed {
    pub hash: String,
    pub author: String,
    pub at: u64,
    pub subject: String,
    pub text: String,
    /// its number in the file as it is shown
    pub line: usize,
    /// the commit before that one and what the file was called there
    pub before: Option<(String, String)>,
    /// its number in the commit it comes from
    pub from: usize,
}

impl Blamed {
    /// Not in any commit yet.
    pub fn is_new(&self) -> bool {
        self.hash.chars().all(|c| c == '0')
    }
}

pub(super) struct File {
    pub path: String,
    pub lines: Vec<Blamed>,
}

pub(super) fn parse(text: &str) -> Vec<Blamed> {
    let mut out = Vec::new();
    let mut now = Blamed::default();
    for l in text.lines() {
        if let Some(t) = l.strip_prefix('\t') {
            now.text = t.to_string();
            out.push(std::mem::take(&mut now));
            continue;
        }
        let (k, v) = l.split_once(' ').unwrap_or((l, ""));
        match k {
            "author" => now.author = v.to_string(),
            "author-time" => now.at = v.parse().unwrap_or(0),
            "summary" => now.subject = v.to_string(),
            "previous" => now.before = v.split_once(' ').map(|(h, p)| (h.to_string(), p.to_string())),
            _ if k.len() >= 40 && k.chars().all(|c| c.is_ascii_hexdigit()) => {
                let mut n = v.split(' ').map(|n| n.parse().unwrap_or(0));
                (now.hash, now.from, now.line) = (k[..9].to_string(), n.next().unwrap_or(0), n.next().unwrap_or(0));
            }
            _ => {}
        }
    }
    out
}

impl View {
    pub(super) fn blamed(&self) -> Option<&File> {
        match &self.pages.last()?.of {
            Of::Blame(f) => Some(f),
            _ => None,
        }
    }

    /// `rev`: as it was then; `None`: as it is now. `line`: where to be.
    pub(super) fn blame(&self, path: &str, rev: Option<String>, line: usize) -> Step {
        let path = path.to_string();
        let job: Job = Box::new(move |top, _| {
            let mut args = words(&["blame", "--line-porcelain"]);
            args.extend(rev.iter().cloned());
            args.extend(words(&["--", &path]));
            let o = gitrepo::run(top, &args, None, true);
            let lines = parse(&o.text());
            Box::new(move |v| {
                if !o.ok {
                    return Step::Fail(visible(o.err.lines().next().unwrap_or("git could not say").trim_start_matches("fatal: ")));
                }
                if lines.is_empty() {
                    return Step::Say("the file is empty".into());
                }
                let title = match &rev {
                    Some(r) => format!("{} at {}", visible(&path), &r[..r.len().min(9)]),
                    None => visible(&path),
                };
                let rows = blame_rows(&lines, v.wide);
                let step = Step::Page(Page { title, log: None, rows, about: path.clone(), of: Of::Blame(File { path, lines }) });
                v.act(step);
                v.move_to(line.saturating_sub(1));
                Step::Nothing
            })
        });
        Step::Wait("git looks who wrote each line".into(), job)
    }

    /// `,`: the file as it was before the commit of this line.
    pub(super) fn blame_before(&self) -> Step {
        let (Some(f), Some(Kind::Blame(i))) = (self.blamed(), self.here().map(|r| r.kind.clone())) else { return Step::Nothing };
        match f.lines.get(i) {
            Some(Blamed { before: Some((h, p)), from, .. }) => self.blame(p, Some(h.clone()), *from),
            Some(l) if l.is_new() => Step::Fail("it is not committed yet".into()),
            _ => Step::Fail("it is as it was in the first commit of the file".into()),
        }
    }

    /// The file the cursor is about, and some lines of it: as they are in the last commit.
    fn file_here(&self) -> Option<(String, Option<(usize, usize)>)> {
        if let Some(f) = self.blamed() {
            let n: Vec<usize> = self.chosen().iter().filter_map(|r| if let Kind::Blame(i) = r.kind { f.lines.get(i).map(|l| l.line) } else { None }).collect();
            return Some((f.path.clone(), Some((*n.first()?, *n.last()?))));
        }
        match self.here()?.kind {
            Kind::File(a, i) if a != Area::Untracked => Some((self.file_at(i)?.1.path.clone(), None)),
            Kind::Hunk(_, i, h) | Kind::Line(_, i, h, _) => {
                let (a, f) = self.file_at(i)?;
                let hunk = self.diffs.get(&(*a, f.path.clone()))?.hunks.get(h)?;
                let n = hunk.lines.iter().filter(|l| matches!(l.first(), Some(b' ' | b'-'))).count();
                Some((f.path.clone(), (n > 0).then_some((hunk.old.max(1), hunk.old.max(1) + n - 1))))
            }
            _ => None,
        }
    }

    pub(super) fn file_menu(&self) -> Step {
        let Some((path, lines)) = self.file_here() else {
            // (no file here: which one?)
            let all = gitrepo::run(&self.top_dir, &words(&["ls-files"]), None, true).text().lines().map(str::to_string).collect();
            return Ask::one_of("of which file", all, false, |f| {
                let f = f.to_string();
                Step::Wait("reading".into(), Box::new(move |_, _| Box::new(move |v| v.menu_of(&f, None))))
            });
        };
        self.menu_of(&path, lines)
    }

    fn menu_of(&self, path: &str, lines: Option<(usize, usize)>) -> Step {
        let blame = std::cell::RefCell::new(Some(self.blame(path, None, lines.map_or(1, |l| l.0))));
        let (p, p2) = (path.to_string(), path.to_string());
        let (a, b) = lines.unwrap_or((0, 0));
        Menu::new(visible(path))
            .item('b', "who wrote each line (blame)", move |_| blame.borrow_mut().take().unwrap_or(Step::Nothing))
            .item('h', "its commits, also from before it was renamed", move |_| history(&p, None))
            .item_if(a > 0, 'l', if a == b { format!("the commits that changed line {a}") } else { format!("the commits that changed lines {a} to {b}") }, move |_| history(&p2, Some((a, b))))
            .done()
    }

    /// `brash-git blame src/x.rs:12`, `brash-git history src/x.rs`.
    pub(super) fn of_file(&self, named: &str, blame: bool) -> Step {
        if named.is_empty() {
            return self.file_menu();
        }
        let (name, line) = match named.rsplit_once(':') {
            Some((f, n)) if n.parse::<usize>().is_ok() => (f, n.parse().unwrap_or(1)),
            _ => (named, 1),
        };
        // (it was named from where one was, that may be inside of the repository)
        let full = std::env::current_dir().unwrap_or_default().join(name);
        let path = full.strip_prefix(&self.top_dir).ok().filter(|_| full.exists()).map_or(name.to_string(), |p| p.to_string_lossy().into_owned());
        if blame { self.blame(&path, None, line) } else { history(&path, None) }
    }

    /// The file of this page, at the line of the cursor.
    pub(super) fn edit_on_page(&self) -> Step {
        let found = match (self.pages.last().map(|p| &p.of), self.here().map(|r| r.kind.clone())) {
            (Some(Of::Blame(f)), Some(Kind::Blame(i))) => Some((f.path.clone(), f.lines.get(i).map_or(1, |l| l.line))),
            (Some(Of::Touched(c)), Some(Kind::Touched(i, h))) => gitrepo::parse_diffs(&c.patch).get(i).and_then(|d| Some((touched::name_of(d)?, d.hunks.get(h.unwrap_or(0)).map_or(1, |h| h.new.max(1))))),
            _ => None,
        };
        let Some((path, line)) = found else { return Step::Nothing };
        let full = self.top_dir.join(&path);
        if !full.is_file() {
            return Step::Fail(format!("{} is not there to open", visible(&path)));
        }
        Step::Terminal(crate::links::editor_command(&crate::editor::command(), &full, Some(line as u32), None))
    }
}

fn history(path: &str, lines: Option<(usize, usize)>) -> Step {
    let (title, args) = match lines {
        Some((a, b)) => (format!("history of {}:{a}-{b}", visible(path)), words(&["-s", &format!("-L{a},{b}:{path}")])),
        None => (format!("history of {}", visible(path)), words(&["--follow", "--", path])),
    };
    Step::Page(Page { title, log: Some((args, 300)), rows: Vec::new(), about: path.into(), of: Of::Nothing })
}

fn blame_rows(lines: &[Blamed], wide: usize) -> Vec<Row> {
    let th = crate::theme::colors();
    let faint = Style::default().dim();
    let fit = |s: &str, n: usize| {
        let s: String = visible(s).chars().take(n).collect();
        format!("{s}{}", " ".repeat(n.saturating_sub(width(&s))))
    };
    let digits = lines.len().to_string().len();
    // each commit in one of a few colors, so that where it begins and ends is seen
    let colors = [th.accent, th.path, th.warn, th.branch, th.success];
    let mut seen: Vec<&str> = Vec::new();
    let mut last = String::new();
    lines
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let first = l.hash != last;
            last = l.hash.clone();
            let nth = seen.iter().position(|h| *h == l.hash).unwrap_or_else(|| {
                seen.push(&l.hash);
                seen.len() - 1
            });
            let color = colors[nth % colors.len()];
            let who = if l.is_new() { "you, now".to_string() } else { l.author.clone() };
            let small = wide < 80;
            let head = if small && first {
                format!("{} ", if l.is_new() { "·········" } else { &l.hash })
            } else if small {
                " ".repeat(10)
            } else if first { format!("{} {} {:>6} ", if l.is_new() { "·········" } else { &l.hash }, fit(&who, 12), if l.is_new() { String::new() } else { ago(l.at) }) } else { " ".repeat(30) };
            let line = Line::from(vec![Span::styled("▎", Style::default().fg(color)), Span::styled(head, if first { Style::default().fg(color) } else { faint }), Span::styled(format!("{:>digits$} ", l.line), faint), Span::raw(visible(&l.text))]);
            Row { kind: Kind::Blame(i), line, head: first, ..plain_row(Line::default()) }
        })
        .collect()
}

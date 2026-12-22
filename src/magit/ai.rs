//! What the AI does in `brash-git`: it writes the message of a commit, reviews the changes with its notes under each
//! line, and explains a commit. It is asked by running the agent that is installed; it sees what is sent and nothing more.

use super::*;
use crate::ai::{self, Note, Who};

/// Changes as they are sent: each line that is there with its number, and nothing of the files that keep passwords.
pub(super) fn numbered(patch: &[u8]) -> String {
    let mut out = String::new();
    for d in gitrepo::parse_diffs(patch) {
        let head: Vec<String> = d.head.iter().map(|l| String::from_utf8_lossy(l).into_owned()).collect();
        let name = head.iter().find_map(|l| l.strip_prefix("+++ b/").or(l.strip_prefix("rename to "))).or_else(|| head.iter().find_map(|l| l.strip_prefix("--- a/"))).map(str::to_string).unwrap_or_else(|| head.first().cloned().unwrap_or_default());
        let name = name.trim_end_matches('\t');
        out.push_str(&format!("=== {name}\n"));
        if crate::peek::is_secret(Path::new(name)) {
            out.push_str("(it keeps passwords: left out)\n");
            continue;
        }
        for l in head.iter().filter(|l| ["new file", "deleted file", "rename from", "Binary", "new mode"].iter().any(|w| l.starts_with(w))) {
            out.push_str(&format!("({l})\n"));
        }
        for h in &d.hunks {
            out.push_str(&format!("@@ {}\n", h.about));
            for (i, l) in h.lines.iter().enumerate() {
                let text = String::from_utf8_lossy(l);
                match l.first() {
                    Some(b'-') => out.push_str(&format!("      {text}\n")),
                    Some(b'\\') => {}
                    _ => out.push_str(&format!("{:>5} {text}\n", h.line_number(i))),
                }
            }
        }
    }
    out
}

const PATCH: [&str; 4] = ["--no-ext-diff", "--src-prefix=a/", "--dst-prefix=b/", "-M"];

impl View {
    fn patch(&self, args: &[&str]) -> Vec<u8> {
        let mut all = words(&args[..1]);
        all.extend(words(&PATCH));
        all.extend(words(&args[1..]));
        gitrepo::run(&self.top_dir, &all, None, true).out
    }

    /// The changes to look at: what is staged, or else what is not.
    fn at_hand(&self) -> Option<(Area, Vec<u8>)> {
        let has = |a: Area| self.repo.files.iter().any(|f| f.0 == a);
        if has(Area::Staged) {
            Some((Area::Staged, self.patch(&["diff", "--cached"])))
        } else if has(Area::Unstaged) {
            Some((Area::Unstaged, self.patch(&["diff"])))
        } else {
            None
        }
    }

    /// Ask it, saying before what goes and to whom if that is wanted.
    fn asked(&self, what: &str, sent: &str, doing: &str, question: String, hidden: usize, after: impl FnOnce(&mut View, String) -> Step + Send + 'static) -> Step {
        let who: Who = match &self.options.ai {
            Ok(w) => w.clone(),
            Err(e) => return Step::Fail(e.clone()),
        };
        let name = who.name.clone();
        let job: Job = Box::new(move |_, stop| {
            let said = ai::ask(&who, &question, stop);
            Box::new(move |v| match said {
                Ok(text) => after(v, text),
                Err(e) => Step::Fail(e),
            })
        });
        let step = Step::Wait(format!("{name} {doing}"), job);
        if !self.options.ai_confirm {
            return step;
        }
        let lines = sent.lines().count();
        let left = match hidden {
            0 => String::new(),
            1 => ", without 1 that looks like a password".into(),
            n => format!(", without {n} that look like passwords"),
        };
        Step::Confirm(format!("Send {what} to {name}? {lines} lines{left}"), Box::new(step))
    }

    pub(super) fn ai_menu(&mut self) -> Step {
        let name = match &self.options.ai {
            Ok(w) => w.name.clone(),
            Err(e) => return Step::Fail(e.clone()),
        };
        let has = |a: Area| self.repo.files.iter().any(|f| f.0 == a);
        let (staged, changed) = (has(Area::Staged), has(Area::Unstaged));
        let once = |s: Step| {
            let cell = std::cell::RefCell::new(Some(s));
            move |_: &[String]| cell.borrow_mut().take().unwrap_or(Step::Nothing)
        };
        let review = if staged || changed { self.review() } else { Step::Nothing };
        let commit = if staged { self.commit_written() } else { Step::Nothing };
        let here = self.commit_here();
        let explain = match &here {
            Some(h) => self.explain(h),
            None => Step::Nothing,
        };
        let tell = if staged || changed { self.tell_menu() } else { Step::Nothing };
        let which = if staged { "what is staged" } else { "the changes" };
        if !staged && !changed && here.is_none() {
            return Step::Fail("there are no changes for it to look at (on a commit, it explains it)".into());
        }
        Menu::new(name.clone())
            .item_if(staged || changed, 'r', format!("review {which}: its notes go under each line"), once(review))
            .item_if(staged, 'c', "commit, with a message it writes and you change", once(commit))
            .item_if(here.is_some(), 'e', format!("explain {}", here.unwrap_or_default()), once(explain))
            .item_if(staged || changed, 't', format!("give {which} to an agent that is open in tmux"), once(tell))
            .done()
    }

    // ── the message ─────────────────────────────────────────────────────────

    fn commit_written(&self) -> Step {
        let branch = self.repo.branch.clone().unwrap_or_else(|| "HEAD".into());
        let write = self.message(&format!("Commit to {branch}"), "", words(&["commit", "-F", "-"]), Vec::new(), "", false);
        // (the box is opened, and it is written there)
        let both = |s: Step| Step::Both(Box::new(write), Box::new(s));
        match self.for_message(false) {
            Step::Confirm(q, then) => Step::Confirm(q, Box::new(both(*then))),
            s @ Step::Wait(..) => both(s),
            other => other,
        }
    }

    fn for_message(&self, amend: bool) -> Step {
        let base: &[&str] = if amend { &["diff", "--cached", "HEAD~1"] } else { &["diff", "--cached"] };
        let mut patch = self.patch(base);
        if patch.is_empty() {
            // (nothing staged: all of it is what is going to be committed)
            patch = self.patch(&["diff", "HEAD"]);
        }
        if patch.is_empty() {
            return Step::Fail("there are no changes to write about".into());
        }
        let (diff, hidden) = ai::to_send(&numbered(&patch));
        let stat = gitrepo::parse_diffs(&patch).len();
        let before = gitrepo::run(&self.top_dir, &words(&["log", "-8", "--no-merges", "--format=%B---"]), None, true).text();
        let (before, _) = ai::to_send(&ai::shortened(&before, 6000));
        let question = ai::for_a_message(&diff, &before, &format!("{stat} files"));
        self.asked("the changes", &diff, "writes the message", question, hidden, |_, text| Step::Fill(ai::message_of(&text)))
    }

    /// `Ctrl+R` in the box: it writes the message.
    pub(super) fn write_message(&mut self) -> Step {
        match self.message.as_ref() {
            Some(m) if m.makes.is_some() => self.for_pull_text(),
            Some(m) => {
                let amend = m.args.iter().any(|a| a == "--amend");
                self.for_message(amend)
            }
            None => Step::Nothing,
        }
    }

    /// The title and the text of a pull request.
    fn for_pull_text(&self) -> Step {
        let base = self.base_branch();
        let log = gitrepo::run(&self.top_dir, &words(&["log", "--format=%B---", &format!("{base}..HEAD")]), None, true).text();
        let (diff, hidden) = ai::to_send(&numbered(&self.patch(&["diff", &format!("{base}...HEAD")])));
        let (log, h) = ai::to_send(&ai::shortened(&log, 20_000));
        self.asked("the commits of this branch", &diff, "writes it", ai::for_a_pull_request(&log, &diff), hidden + h, |_, text| Step::Fill(ai::message_of(&text)))
    }

    // ── explaining ──────────────────────────────────────────────────────────

    fn explain(&self, hash: &str) -> Step {
        let about = gitrepo::run(&self.top_dir, &words(&["show", "-s", "--format=%B", hash, "--"]), None, true).text();
        let (text, hidden) = ai::to_send(&format!("{about}\n{}", numbered(&self.patch(&["show", "--format=", "--first-parent", "-m", hash, "--"]))));
        let title = format!("commit {hash}, explained");
        self.asked(&format!("the commit {hash}"), &text, "reads it", ai::for_an_explanation(&text), hidden, move |v, said| {
            let wide = v.wide.saturating_sub(4).max(20);
            let rows = crate::peek::markdown_lines(&said, wide).into_iter().map(|mut l| {
                l.spans.insert(0, Span::raw(" "));
                plain_row(l)
            });
            Step::Page(Page { title, log: None, rows: rows.collect(), about: said.clone(), of: Of::Nothing })
        })
    }

    // ── the review ──────────────────────────────────────────────────────────

    pub(super) fn review(&self) -> Step {
        let Some((area, patch)) = self.at_hand() else { return Step::Fail("there are no changes to review".into()) };
        let (diff, hidden) = ai::to_send(&numbered(&patch));
        let which = if area == Area::Staged { "what is staged" } else { "the changes" };
        self.asked(which, &diff, "reviews them", ai::for_a_review(&diff), hidden, move |_, said| match ai::notes_of(&said) {
            Ok(notes) => Step::Notes(area, notes),
            Err(_) => Step::Page(Page { title: "review".into(), log: None, rows: said.lines().map(|l| plain_row(Line::from(format!(" {}", visible(l))))).collect(), about: said.clone(), of: Of::Nothing }),
        })
    }

    pub(super) fn take_notes(&mut self, area: Area, notes: Vec<Note>) {
        self.notes.clear();
        if notes.is_empty() {
            self.rebuild();
            return self.say("nothing wrong was found", true);
        }
        // (the files it speaks of are unfolded, and the first note is where one is)
        for n in &notes {
            if self.repo.files.iter().any(|(a, f)| *a == area && f.path == n.path) {
                self.open.insert(View::file_id(area, &n.path));
            }
        }
        let n = notes.len();
        self.notes = notes.into_iter().map(|n| (area, n)).collect();
        while !self.pages.is_empty() {
            self.back();
        }
        self.build();
        if let Some(i) = self.rows.iter().position(|r| matches!(r.kind, Kind::Note(_))) {
            self.places[0].cur = i;
        }
        self.say(if n == 1 { "1 note".to_string() } else { format!("{n} notes") }, true);
    }

    /// A note, in the rows it takes. `whole`: also of which line it is.
    pub(super) fn note_rows(&self, i: usize, n: &Note, whole: bool) -> Vec<Row> {
        let th = crate::theme::colors();
        let (mark, color) = match n.level {
            0 => ("✗", th.error),
            1 => ("!", th.warn),
            _ => ("·", th.path),
        };
        let indent = if whole { 5 } else { 10 };
        let room = self.wide.saturating_sub(indent + 3).max(16);
        let mut lines = vec![String::new()];
        let place = if whole { format!("{}:{}  ", visible(&n.path), n.line) } else { String::new() };
        let mut used = width(&place);
        for w in visible(&n.text).split(' ') {
            let last = lines.len() - 1;
            if used + width(w) + 1 > room && used > 0 {
                lines.push(w.to_string());
                used = width(w) + 1;
            } else {
                if !lines[last].is_empty() {
                    lines[last].push(' ');
                }
                lines[last].push_str(w);
                used += width(w) + 1;
            }
        }
        let back = shade(color, 0.12);
        lines
            .into_iter()
            .enumerate()
            .map(|(k, l)| {
                let sign = if k == 0 { format!("{}{mark} ", " ".repeat(indent - 2)) } else { " ".repeat(indent) };
                let mut spans = vec![Span::styled(sign, Style::default().fg(color).bold())];
                if k == 0 && whole {
                    spans.push(Span::styled(place.clone(), Style::default().fg(th.path)));
                }
                spans.push(Span::styled(l, if whole { Style::default() } else { Style::default().fg(color) }));
                Row { id: if k == 0 { format!("note\0{whole}\0{i}\0{}", n.text) } else { String::new() }, kind: Kind::Note(i), line: Line::from(spans), right: String::new(), back: if whole { None } else { back }, head: k == 0 }
            })
            .collect()
    }

    pub(super) fn on_notes(&self) -> bool {
        matches!(self.here().map(|r| &r.kind), Some(Kind::Note(_) | Kind::Section("Review")))
    }

    pub(super) fn drop_notes(&mut self) -> Step {
        match self.here().map(|r| r.kind.clone()) {
            Some(Kind::Note(i)) if i < self.notes.len() => {
                self.notes.remove(i);
            }
            _ => self.notes.clear(),
        }
        self.rebuild();
        Step::Nothing
    }

    /// From the list of notes to the line, or to the nearest that is seen.
    pub(super) fn go_to_note(&mut self, i: usize) {
        let Some((area, n)) = self.notes.get(i).cloned() else { return };
        self.open.insert(View::file_id(area, &n.path));
        self.build();
        let mut best: Option<(usize, usize)> = None;
        for (k, r) in self.rows.iter().enumerate() {
            let Kind::Line(a, f, h, l) = r.kind else { continue };
            let Some((_, file)) = self.file_at(f).filter(|x| a == area && x.1.path == n.path) else { continue };
            let Some(at) = self.diffs.get(&(a, file.path.clone())).and_then(|d| d.hunks.get(h)).filter(|h| h.lines.get(l).is_some_and(|l| l.first() != Some(&b'-'))).map(|h| h.line_number(l)) else { continue };
            let far = at.abs_diff(n.line);
            if best.is_none_or(|b| far < b.0) {
                best = Some((far, k));
            }
        }
        match best {
            Some((_, k)) => self.places[0].cur = k,
            None => self.say("that line is not in the changes any more", false),
        }
    }

    pub(super) fn edit_note(&self, i: usize) -> Step {
        let Some((_, n)) = self.notes.get(i) else { return Step::Nothing };
        let path = self.top_dir.join(&n.path);
        // (its name comes from what the agent wrote)
        if !path.is_file() || !self.repo.files.iter().any(|f| f.1.path == n.path) {
            return Step::Fail(format!("{} is not there to open", visible(&n.path)));
        }
        Step::Terminal(crate::links::editor_command(&crate::editor::command(), &path, Some(n.line as u32), None))
    }

    // ── giving it to one that is open ───────────────────────────────────────

    fn tell_menu(&self) -> Step {
        let Some((_, patch)) = self.at_hand() else { return Step::Nothing };
        if crate::tmux::pane().is_none() {
            return Step::Fail("it works inside tmux".into());
        }
        let (text, _) = ai::to_send(&numbered(&patch));
        let text = format!("These are my changes in {}:\n```\n{text}\n```\n", self.top_dir.display());
        let open: Vec<(String, String)> = ai::live::list().into_iter().filter_map(|l| Some((format!("{} · {} · {}", l.name, crate::board::short_dir(&l.cwd), l.title), l.pane?))).collect();
        if open.is_empty() {
            return Step::Fail("no agent is open in tmux".into());
        }
        Ask::one_of("give it to", open.iter().map(|o| o.0.clone()).collect(), false, move |c| {
            let Some((_, pane)) = open.iter().find(|o| o.0 == c) else { return Step::Nothing };
            match ai::tell::type_in(pane, &text, false) {
                Ok(()) => Step::Say("it is written there: go and send it".into()),
                Err(e) => Step::Fail(e),
            }
        })
    }
}

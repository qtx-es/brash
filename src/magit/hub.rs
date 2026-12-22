//! The pull requests and the issues, read and handled from `brash-git` with the program of each site: `gh` for GitHub
//! and `glab` for GitLab. Who one is, and what one may do, is what that program knows.

use super::*;
use crate::json::Node;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
enum Checks {
    #[default]
    None,
    Good,
    Running,
    Bad,
}

#[derive(Debug, Clone, PartialEq, Default)]
struct Pull {
    number: u64,
    title: String,
    author: String,
    draft: bool,
    /// `approved`, `changes asked`...
    review: String,
    checks: Checks,
    branch: String,
    base: String,
    at: u64,
    counts: Option<(u64, u64)>,
    state: String,
    labels: Vec<String>,
    comments: u64,
}

/// `2026-12-22T10:11:12.5Z`, in seconds since 1970.
fn seconds(text: &str) -> u64 {
    let n: Vec<i64> = text.split(|c: char| !c.is_ascii_digit()).take(6).map(|n| n.parse().unwrap_or(0)).collect();
    let [y, m, d, h, min, s] = n[..] else { return 0 };
    // (days since 1970, with the year beginning in March)
    let (y, m) = if m > 2 { (y, m - 3) } else { (y - 1, m + 9) };
    let days = 365 * y + y.div_euclid(4) - y.div_euclid(100) + y.div_euclid(400) + (153 * m + 2) / 5 + d - 1 - 719_468;
    (days * 86_400 + h * 3600 + min * 60 + s).max(0) as u64
}

/// How each check is: `gh` and `glab` have their own words.
fn check_of(word: &str) -> Checks {
    match word.to_ascii_lowercase().as_str() {
        "success" | "neutral" | "skipped" | "passed" | "manual" => Checks::Good,
        "failure" | "failed" | "error" | "timed_out" | "cancelled" | "canceled" | "action_required" | "startup_failure" => Checks::Bad,
        "" => Checks::None,
        _ => Checks::Running,
    }
}

fn checks_of(n: &Node) -> Vec<(String, Checks)> {
    let all = n.get("statusCheckRollup").map(|c| c.items()).unwrap_or(&[]);
    all.iter()
        .map(|c| {
            let word = [c.say("conclusion"), c.say("state")].concat();
            let word = if word.is_empty() { c.say("status") } else { word };
            (visible(&[c.say("name"), c.say("context")].concat()), check_of(&word))
        })
        .collect()
}

fn together(all: &[(String, Checks)]) -> Checks {
    [Checks::Bad, Checks::Running, Checks::Good].into_iter().find(|w| all.iter().any(|c| c.1 == *w)).unwrap_or_default()
}

fn read(n: &Node) -> Pull {
    let or = |a: &str, b: &str| {
        let t = n.say(a);
        visible(&if t.is_empty() { n.say(b) } else { t })
    };
    let labels = n.get("labels").map(|l| l.items().iter().map(|l| visible(&[l.say("name"), l.text()].concat())).collect()).unwrap_or_default();
    let checks = match n.say("head_pipeline.status") {
        s if s.is_empty() => together(&checks_of(n)),
        s => check_of(&s),
    };
    Pull {
        number: n.number("number").max(n.number("iid")) as u64,
        title: or("title", "title"),
        author: or("author.login", "author.username"),
        draft: n.say("isDraft") == "true" || n.say("draft") == "true",
        review: match n.say("reviewDecision").as_str() {
            "APPROVED" => "approved".into(),
            "CHANGES_REQUESTED" => "changes asked".into(),
            "REVIEW_REQUIRED" => "to review".into(),
            _ => String::new(),
        },
        checks,
        branch: or("headRefName", "source_branch"),
        base: or("baseRefName", "target_branch"),
        at: seconds(&or("updatedAt", "updated_at")),
        counts: n.get("additions").map(|_| (n.number("additions") as u64, n.number("deletions") as u64)),
        state: or("state", "state").to_lowercase().replace("opened", "open"),
        labels,
        comments: n.get("comments").map_or(0, |c| c.items().len() as u64) + n.number("user_notes_count") as u64,
    }
}

fn mark(c: Checks) -> Span<'static> {
    let th = crate::theme::colors();
    match c {
        Checks::Good => Span::styled("✓", Style::default().fg(th.success).bold()),
        Checks::Bad => Span::styled("✗", Style::default().fg(th.error).bold()),
        Checks::Running => Span::styled("●", Style::default().fg(th.warn).bold()),
        Checks::None => Span::styled("·", Style::default().dim()),
    }
}

fn list_row(p: &Pull, pull: bool) -> Row {
    let th = crate::theme::colors();
    let faint = Style::default().dim();
    let mut spans = vec![Span::styled(format!(" {:>5} ", format!("#{}", p.number)), Style::default().fg(th.accent))];
    if pull {
        spans.extend([mark(p.checks), Span::raw(" ")]);
    }
    spans.push(Span::styled(p.title.clone(), if p.draft { faint } else { Style::default() }));
    if p.draft {
        spans.push(Span::styled("  draft", faint));
    }
    if !p.review.is_empty() {
        spans.push(Span::styled(format!("  {}", p.review), Style::default().fg(if p.review == "approved" { th.success } else { th.warn })));
    }
    for l in &p.labels {
        spans.push(Span::styled(format!("  {l}"), Style::default().fg(th.path)));
    }
    if let Some((a, b)) = p.counts.filter(|_| pull) {
        spans.push(Span::styled(format!("  +{a}"), Style::default().fg(th.success)));
        spans.push(Span::styled(format!(" −{b}"), Style::default().fg(th.error)));
    }
    if p.comments > 0 {
        spans.push(Span::styled(format!("  {} comment{}", p.comments, if p.comments == 1 { "" } else { "s" }), faint));
    }
    Row { id: format!("hub\0{}", p.number), kind: if pull { Kind::Pull(p.number) } else { Kind::Issue(p.number) }, right: format!("{} · {}", p.author, ago(p.at)), ..plain_row(Line::from(spans)) }
}

/// What such a program says when it fails, in a line.
fn why(tool: &str, o: &gitrepo::Out) -> String {
    let said = o.err.lines().chain(std::str::from_utf8(&o.out).unwrap_or("").lines()).map(str::trim).find(|l| !l.is_empty()).unwrap_or("it did not work").to_string();
    format!("{tool}: {}", visible(&said))
}

const LIST: &str = "number,title,author,isDraft,reviewDecision,statusCheckRollup,headRefName,updatedAt,additions,deletions,labels";
const ONE: &str = "number,title,author,isDraft,reviewDecision,statusCheckRollup,headRefName,baseRefName,updatedAt,additions,deletions,labels,state,body,comments,reviews,mergeable";

impl View {
    /// The program of the site of this repository.
    fn forge(&self) -> Result<&'static str, String> {
        let remote = self.remote();
        if remote.is_empty() {
            return Err("this repository has no remote (M a: add one)".into());
        }
        let url = gitrepo::run(&self.top_dir, &words(&["remote", "get-url", &remote]), None, true).text().to_lowercase();
        let has = |t| crate::completion::on_path(t);
        // (a GitLab of one's own may be called anything: it is the one that is installed)
        let tool = if url.contains("gitlab") || !url.contains("github") && !has("gh") && has("glab") { "glab" } else { "gh" };
        if has(tool) { Ok(tool) } else { Err(format!("{tool} is not installed: it is what talks to {}", if tool == "gh" { "GitHub (cli.github.com)" } else { "GitLab (gitlab.com/gitlab-org/cli)" })) }
    }

    /// Read something with that program, and make a page of it.
    fn ask_forge(&self, doing: &str, args: impl FnOnce(&'static str) -> Vec<Vec<String>>, page: impl FnOnce(&mut View, Vec<gitrepo::Out>) -> Step + Send + 'static) -> Step {
        let tool = match self.forge() {
            Ok(t) => t,
            Err(e) => return Step::Fail(e),
        };
        let all = args(tool);
        Step::Wait(
            doing.into(),
            Box::new(move |top, _| {
                let outs: Vec<gitrepo::Out> = std::thread::scope(|s| {
                    let begun: Vec<_> = all.iter().map(|a| s.spawn(move || gitrepo::run_tool(Some(tool), top, a, None, true))).collect();
                    begun.into_iter().filter_map(|b| b.join().ok()).collect()
                });
                Box::new(move |v| match outs.first() {
                    Some(o) if o.ok => page(v, outs),
                    Some(o) => Step::Fail(why(tool, o)),
                    None => Step::Nothing,
                })
            }),
        )
    }

    fn list(&self, pulls: bool, title: String, args: impl FnOnce(&'static str) -> Vec<String>) -> Step {
        self.ask_forge(if pulls { "reading the pull requests" } else { "reading the issues" }, |t| vec![args(t)], move |_, outs| {
            let all: Vec<Pull> = crate::json::parse(outs[0].text().trim()).map(|n| n.items().iter().map(read).collect()).unwrap_or_default();
            if all.is_empty() {
                return Step::Say(format!("{title}: there are none"));
            }
            Step::Page(Page { title, log: None, rows: all.iter().map(|p| list_row(p, pulls)).collect(), about: String::new(), of: Of::Nothing })
        })
    }

    /// `which`: `open`, `closed`, `all`. `search`: as the site searches (only GitHub).
    pub(super) fn list_pulls(&self, which: &'static str, search: &'static str) -> Step {
        let title = match search {
            "" => format!("{which} pull requests"),
            s if s.starts_with("review") => "pull requests that wait for your review".into(),
            _ => "your pull requests".into(),
        };
        self.list(true, title, move |t| {
            if t == "gh" {
                let mut a = words(&["pr", "list", "--limit", "100", "--state", which, "--json", LIST]);
                if !search.is_empty() {
                    a.extend(words(&["--search", search]));
                }
                return a;
            }
            let mut a = words(&["mr", "list", "--per-page", "100", "--output", "json"]);
            match (which, search) {
                (_, s) if s.starts_with("review") => a.push("--reviewer=@me".into()),
                (_, s) if !s.is_empty() => a.push("--author=@me".into()),
                ("closed", _) => a.push("--closed".into()),
                ("all", _) => a.push("--all".into()),
                _ => {}
            }
            a
        })
    }

    pub(super) fn list_issues(&self, who: &'static str) -> Step {
        self.list(false, if who.is_empty() { "open issues".into() } else { "issues that are yours to do".into() }, move |t| {
            let mut a = if t == "gh" { words(&["issue", "list", "--limit", "100", "--json", "number,title,author,labels,updatedAt,comments,state"]) } else { words(&["issue", "list", "--per-page", "100", "--output", "json"]) };
            if !who.is_empty() {
                a.extend(words(&["--assignee", who]));
            }
            a
        })
    }

    pub(super) fn see_pull(&self, n: u64) -> Step {
        let words_too = self.options.words;
        self.ask_forge(
            &format!("reading #{n}"),
            |t| {
                let n = n.to_string();
                if t == "gh" { vec![words(&["pr", "view", &n, "--json", ONE]), words(&["pr", "diff", &n, "--color", "never"])] } else { vec![words(&["mr", "view", &n, "--output", "json"]), words(&["mr", "diff", &n, "--raw", "--color=never"])] }
            },
            move |v, outs| {
                let Some(node) = crate::json::parse(outs[0].text().trim()) else { return Step::Fail("what it answered was not understood".into()) };
                let mut rows = v.about_rows(&node, true);
                if let Some(d) = outs.get(1).filter(|d| d.ok) {
                    rows.extend(patch_rows(&gitrepo::parse_diffs(&d.out), words_too));
                }
                Step::Page(Page { title: format!("pull request #{n}"), log: None, rows, about: format!("#{n}"), of: Of::Pull(n) })
            },
        )
    }

    pub(super) fn see_issue(&self, n: u64) -> Step {
        self.ask_forge(
            &format!("reading #{n}"),
            |t| {
                let n = n.to_string();
                vec![if t == "gh" { words(&["issue", "view", &n, "--json", "number,title,author,labels,updatedAt,comments,state,body"]) } else { words(&["issue", "view", &n, "--output", "json"]) }]
            },
            move |v, outs| match crate::json::parse(outs[0].text().trim()) {
                Some(node) => Step::Page(Page { title: format!("issue #{n}"), log: None, rows: v.about_rows(&node, false), about: format!("#{n}"), of: Of::Issue(n) }),
                None => Step::Fail("what it answered was not understood".into()),
            },
        )
    }

    /// The page of one: what it is, its checks, its text and what was said of it.
    fn about_rows(&self, n: &Node, pull: bool) -> Vec<Row> {
        let th = crate::theme::colors();
        let faint = Style::default().dim();
        let p = read(n);
        let wide = self.wide.saturating_sub(4).max(20);
        let head = |rows: &mut Vec<Row>, text: String, right: String| {
            rows.push(plain_row(Line::default()));
            rows.push(Row { head: true, right, ..plain_row(Line::from(Span::styled(format!(" {text}"), Style::default().fg(th.accent).bold()))) });
        };
        let mut rows = vec![plain_row(Line::from(Span::styled(format!(" {}", p.title), Style::default().bold())))];
        let color = match p.state.as_str() {
            "open" => th.success,
            "merged" => th.accent,
            _ => th.error,
        };
        let mut line = vec![Span::styled(format!(" {}", if p.draft { "draft" } else { &p.state }), Style::default().fg(color).bold()), Span::styled(format!("  {} · {}", p.author, ago(p.at)), faint)];
        if pull {
            line.extend([Span::styled(format!("  {}", p.branch), Style::default().fg(th.branch)), Span::styled(" → ", faint), Span::styled(p.base.clone(), Style::default().fg(th.branch))]);
        }
        if !p.review.is_empty() {
            line.push(Span::styled(format!("  {}", p.review), Style::default().fg(if p.review == "approved" { th.success } else { th.warn })));
        }
        if n.say("mergeable") == "CONFLICTING" || n.say("has_conflicts") == "true" {
            line.push(Span::styled("  has conflicts", Style::default().fg(th.error).bold()));
        }
        line.extend(p.labels.iter().map(|l| Span::styled(format!("  {l}"), Style::default().fg(th.path))));
        rows.push(plain_row(Line::from(line)));
        let checks = checks_of(n);
        if !checks.is_empty() {
            let count = |w: Checks| checks.iter().filter(|c| c.1 == w).count();
            let mut spans = vec![Span::raw(" ")];
            for (w, name) in [(Checks::Bad, "failed"), (Checks::Running, "running"), (Checks::Good, "passed")] {
                if count(w) > 0 {
                    spans.extend([mark(w), Span::raw(format!(" {} {name}  ", count(w)))]);
                }
            }
            rows.push(plain_row(Line::from(spans)));
            // (those that passed are not what one looks for)
            for (name, c) in checks.iter().filter(|c| matches!(c.1, Checks::Bad | Checks::Running)) {
                rows.push(plain_row(Line::from(vec![Span::raw("   "), mark(*c), Span::raw(format!(" {name}"))])));
            }
        }
        let text = |rows: &mut Vec<Row>, body: &str| {
            for mut l in crate::peek::markdown_lines(&crate::ai::tidy(body), wide) {
                l.spans.insert(0, Span::raw("  "));
                rows.push(plain_row(l));
            }
        };
        let body = [n.say("body"), n.say("description")].concat();
        if !body.trim().is_empty() {
            rows.push(plain_row(Line::default()));
            text(&mut rows, &body);
        }
        // what was said, in the order it was
        let mut said: Vec<(u64, String, String, String)> = Vec::new();
        for c in n.get("comments").map(|c| c.items()).unwrap_or(&[]) {
            said.push((seconds(&c.say("createdAt")), visible(&c.say("author.login")), String::new(), c.say("body")));
        }
        for r in n.get("reviews").map(|c| c.items()).unwrap_or(&[]) {
            let what = match r.say("state").as_str() {
                "APPROVED" => " approved it",
                "CHANGES_REQUESTED" => " asked for changes",
                _ => "",
            };
            if !what.is_empty() || !r.say("body").trim().is_empty() {
                said.push((seconds(&r.say("submittedAt")), visible(&r.say("author.login")), what.into(), r.say("body")));
            }
        }
        said.sort_by_key(|s| s.0);
        for (at, who, what, body) in said {
            head(&mut rows, format!("{who}{what}"), ago(at));
            text(&mut rows, &body);
        }
        rows
    }

    // ── what is done with them ──────────────────────────────────────────────

    /// The branch that others go into, as this repository knows it (`origin/main`).
    pub(super) fn base_branch(&self) -> String {
        let remote = self.remote();
        let o = gitrepo::run(&self.top_dir, &words(&["symbolic-ref", "--short", &format!("refs/remotes/{remote}/HEAD")]), None, true);
        if o.ok {
            return o.text().trim().to_string();
        }
        let all = gitrepo::names(&self.top_dir, &["refs/remotes", "refs/heads"]);
        let named = [format!("{remote}/main"), format!("{remote}/master"), "main".into(), "master".into()];
        named.into_iter().find(|n| all.contains(n)).unwrap_or_else(|| "HEAD".into())
    }

    fn write(&self, title: String, verb: &'static str, done: &str, changes: Vec<Line<'static>>, makes: impl Fn(&str) -> Vec<Op> + 'static) -> Step {
        Step::Write(Message { title, text: Vec::new(), cursor: 0, args: Vec::new(), then: Vec::new(), done: done.into(), about: None, changes, top: 0, verb, makes: Some(Box::new(makes)) })
    }

    fn new_pull(&self, tool: &'static str, draft: bool) -> Step {
        let Some(branch) = self.repo.branch.clone() else { return Step::Fail("you are not on a branch".into()) };
        let base = self.base_branch();
        let into = base.rsplit_once('/').filter(|_| base.starts_with(&format!("{}/", self.remote()))).map_or(base.clone(), |b| base[base.len() - b.1.len()..].to_string());
        if branch == into {
            return Step::Fail(format!("you are on {branch}: make a branch with your commits first (b c)"));
        }
        let patch = gitrepo::run(&self.top_dir, &words(&["diff", "--no-ext-diff", "--src-prefix=a/", "--dst-prefix=b/", "-M", &format!("{base}...HEAD")]), None, true).out;
        if patch.is_empty() {
            return Step::Fail(format!("{branch} has nothing that {base} has not"));
        }
        let changes = patch_rows(&gitrepo::parse_diffs(&patch), false).into_iter().map(|r| r.line).collect();
        let remote = self.remote();
        // (it has to be there for a request of it to be made)
        let push = Op { tool: None, args: words(&["push", "-u", &remote, &branch]), input: None };
        self.write(format!("Push {branch} and ask to merge it into {into}"), "push and create", "the pull request is there", changes, move |text| {
            let (title, body) = text.split_once('\n').unwrap_or((text, ""));
            let body = body.trim();
            let create = if tool == "gh" {
                let mut a = words(&["pr", "create", "--title", title, "--body-file", "-", "--base", &into, "--head", &branch]);
                if draft {
                    a.push("--draft".into());
                }
                Op { tool: Some(tool), args: a, input: Some(body.as_bytes().to_vec()) }
            } else {
                let mut a = words(&["mr", "create", "--title", title, "--description", body, "--target-branch", &into, "--source-branch", &branch, "--yes"]);
                if draft {
                    a.push("--draft".into());
                }
                Op { tool: Some(tool), args: a, input: None }
            };
            vec![Op { tool: push.tool, args: push.args.clone(), input: None }, create]
        })
    }

    /// The one the cursor is on, or that of the page.
    fn hub_here(&self) -> Option<(bool, u64)> {
        match self.here().map(|r| &r.kind) {
            Some(Kind::Pull(n)) => return Some((true, *n)),
            Some(Kind::Issue(n)) => return Some((false, *n)),
            _ => {}
        }
        match self.pages.last()?.of {
            Of::Pull(n) => Some((true, n)),
            Of::Issue(n) => Some((false, n)),
            _ => None,
        }
    }

    pub(super) fn hub_menu(&self) -> Step {
        let tool = match self.forge() {
            Ok(t) => t,
            Err(e) => return Step::Fail(e),
        };
        let gh = tool == "gh";
        let run = move |args: Vec<String>, done: &str| Step::Git(vec![Op { tool: Some(tool), args, input: None }], done.into());
        let once = |s: Step| {
            let cell = std::cell::RefCell::new(Some(s));
            move |_: &[String]| cell.borrow_mut().take().unwrap_or(Step::Nothing)
        };
        // a text that is written in the box, and given to the program as it wants it
        let said_of = |title: String, verb: &'static str, done: &str, args: Vec<String>| {
            self.write(title, verb, done, Vec::new(), move |text| {
                let mut args = args.clone();
                if gh {
                    args.extend(words(&["--body-file", "-"]));
                    vec![Op { tool: Some(tool), args, input: Some(text.as_bytes().to_vec()) }]
                } else {
                    args.extend(words(&["--message", text]));
                    vec![Op { tool: Some(tool), args, input: None }]
                }
            })
        };
        let Some((pull, n)) = self.hub_here() else {
            let on_other = self.repo.branch.is_some();
            return Menu::new(if gh { "GitHub" } else { "GitLab" })
                .item('p', "pull requests: the open ones", once(self.list_pulls("open", "")))
                .item('r', "those that wait for your review", once(self.list_pulls("open", "review-requested:@me")))
                .item('m', "yours", once(self.list_pulls("open", "author:@me")))
                .item('a', "all, also the closed ones", once(self.list_pulls("all", "")))
                .item('i', "issues: the open ones", once(self.list_issues("")))
                .item('y', "issues that are yours to do", once(self.list_issues("@me")))
                .item_if(on_other, 'n', "new pull request from this branch", once(self.new_pull(tool, false)))
                .item_if(on_other, 'd', "the same, as a draft", once(self.new_pull(tool, true)))
                .item('I', "new issue", {
                    let write = self.write("New issue: its title, a blank line and the rest".into(), "create", "the issue is there", Vec::new(), move |text| {
                        let (title, body) = text.split_once('\n').unwrap_or((text, ""));
                        let body = body.trim();
                        if gh {
                            vec![Op { tool: Some(tool), args: words(&["issue", "create", "--title", title, "--body-file", "-"]), input: Some(body.as_bytes().to_vec()) }]
                        } else {
                            vec![Op { tool: Some(tool), args: words(&["issue", "create", "--title", title, "--description", body, "--yes"]), input: None }]
                        }
                    });
                    once(write)
                })
                .done();
        };
        let id = n.to_string();
        let of = if !pull { "issue" } else if gh { "pr" } else { "mr" };
        let note = if gh { "comment" } else { "note" };
        let args = {
            let id = id.clone();
            move |verb: &str, rest: &[&str]| {
                let mut a = words(&[of, verb, &id]);
                a.extend(words(rest));
                a
            }
        };
        let menu = Menu::new(format!("{} #{n}", if pull { "Pull request" } else { "Issue" }))
            .item('c', "comment", once(said_of(format!("Comment on #{n}"), "comment", "said", args(note, &[]))))
            .item('w', "open it in the browser", once(run(args("view", &["--web"]), "opened")));
        if !pull {
            let slug: String = self.title_here().to_lowercase().split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).take(5).collect::<Vec<_>>().join("-");
            let branch = if slug.is_empty() { id.clone() } else { format!("{id}-{slug}") };
            return menu
                .item('b', format!("begin it: a branch {branch}"), once(Step::Git(vec![op(&["switch", "-c", &branch])], format!("on {branch}"))))
                .item('x', "close it", once(Step::Confirm(format!("Close the issue #{n}?"), Box::new(run(args("close", &[]), "closed")))))
                .item('o', "open it again", once(run(args("reopen", &[]), "open again")))
                .done();
        }
        let merge = |how: &[&str]| {
            let mut a = args("merge", how);
            if !gh {
                a.push("--yes".into());
            }
            a
        };
        let merging = |how: &'static str, a: Vec<String>| {
            move |f: &[String]| {
                let mut a = a.clone();
                a.extend(f.iter().cloned());
                Step::Confirm(format!("Merge #{n}{how}?"), Box::new(run(a, "merged")))
            }
        };
        menu.flag('d', if gh { "--delete-branch" } else { "--remove-source-branch" }, "delete its branch after merging")
            .item('o', "bring it here to try it (checkout)", once(run(args("checkout", &[]), &format!("you are on #{n}"))))
            .item('a', "approve", once(Step::Confirm(format!("Approve #{n}?"), Box::new(run(if gh { args("review", &["--approve"]) } else { args("approve", &[]) }, "approved")))))
            .item_if(gh, 'r', "ask for changes", once(said_of(format!("What has to change in #{n}"), "ask for it", "asked", args("review", &["--request-changes"]))))
            .item('m', "merge", merging("", merge(if gh { &["--merge"] } else { &[] })))
            .item('s', "merge, all in one commit (squash)", merging(" as one commit", merge(&["--squash"])))
            .item('b', "merge, its commits on top (rebase)", merging(" by rebase", merge(&["--rebase"])))
            .item('e', "it is ready (no longer a draft)", once(run(if gh { args("ready", &[]) } else { args("update", &["--ready"]) }, "it is ready")))
            .item('x', "close it without merging", once(Step::Confirm(format!("Close #{n} without merging it?"), Box::new(run(args("close", &[]), "closed")))))
            .done()
    }

    fn title_here(&self) -> String {
        let line = match self.pages.last() {
            Some(p) if !matches!(p.of, Of::Nothing) => p.rows.first().map(|r| r.line.to_string()),
            _ => self.here().map(|r| r.line.spans.get(1).map(|s| s.content.to_string()).unwrap_or_default()),
        };
        line.unwrap_or_default().trim().to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_each_program_says_is_read() {
        assert_eq!(seconds("1970-01-02T00:00:01Z"), 86_401);
        assert_eq!(seconds("2024-02-29T12:00:00.123Z"), 1_709_208_000);
        assert_eq!(seconds(""), 0);
        let gh = crate::json::parse(r#"[{"number":7,"title":"Fix\u001b it","author":{"login":"ana"},"isDraft":false,"reviewDecision":"APPROVED","statusCheckRollup":[{"name":"a","status":"COMPLETED","conclusion":"SUCCESS"},{"name":"b","status":"IN_PROGRESS","conclusion":""}],"headRefName":"x","updatedAt":"2024-02-29T12:00:00Z","additions":5,"deletions":2,"labels":[{"name":"bug"}]}]"#).unwrap();
        let p = read(&gh.items()[0]);
        assert_eq!((p.number, p.author.as_str(), p.review.as_str(), p.checks, p.counts, p.labels.len()), (7, "ana", "approved", Checks::Running, Some((5, 2)), 1));
        assert!(!p.title.contains('\u{1b}'));
        let lab = crate::json::parse(r#"{"iid":3,"title":"Y","author":{"username":"leo"},"draft":true,"source_branch":"f","target_branch":"main","updated_at":"2024-02-29T12:00:00Z","head_pipeline":{"status":"failed"},"state":"opened","labels":["ui"]}"#).unwrap();
        let p = read(&lab);
        assert_eq!((p.number, p.author.as_str(), p.draft, p.checks, p.state.as_str(), p.base.as_str(), p.labels[0].as_str()), (3, "leo", true, Checks::Bad, "open", "main", "ui"));
    }
}

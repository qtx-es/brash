//! The menus of `brash-git`: each key of the panel that opens one, and what its keys do.

use super::*;

fn git(args: &[&str]) -> Step {
    Step::Git(vec![op(args)], String::new())
}

/// The same, with the flags of the menu after the command.
fn with(args: &[&str], flags: &[String], rest: &[&str]) -> Vec<String> {
    let mut all = words(args);
    all.extend(flags.iter().cloned());
    all.extend(words(rest));
    all
}

fn said(args: Vec<String>, done: &str) -> Step {
    Step::Git(vec![Op { tool: None, args, input: None }], done.into())
}

fn sure(question: String, step: Step) -> Step {
    Step::Confirm(question, Box::new(step))
}

/// A rebase that asks nothing: the list of what to do is taken as it comes.
const QUIET: [&str; 3] = ["-c", "sequence.editor=true", "rebase"];

impl View {
    fn locals(&self) -> Vec<String> {
        let here = self.repo.branch.clone();
        gitrepo::names(&self.top_dir, &["refs/heads"]).into_iter().filter(|b| Some(b) != here.as_ref()).collect()
    }

    /// Everything a commit can be named with: branches, remote ones, tags and the last commits.
    fn revisions(&self) -> Vec<String> {
        let mut all = self.locals();
        all.extend(gitrepo::names(&self.top_dir, &["refs/remotes"]));
        all.extend(gitrepo::names(&self.top_dir, &["refs/tags"]));
        all.extend(self.commit_list());
        all
    }

    fn commit_list(&self) -> Vec<String> {
        gitrepo::log(&self.top_dir, &[], 200, false).iter().map(|c| format!("{} {}", c.hash, visible(&c.subject))).collect()
    }

    pub(super) fn remote(&self) -> String {
        let from = self.repo.upstream.as_deref().and_then(|u| u.split_once('/')).map(|u| u.0.to_string());
        let all = gitrepo::remotes(&self.top_dir);
        from.filter(|r| all.contains(r)).or_else(|| all.iter().find(|r| *r == "origin").or(all.first()).cloned()).unwrap_or_default()
    }

    pub(super) fn message(&self, title: &str, text: &str, args: Vec<String>, then: Vec<Op>, done: &str, amend: bool) -> Step {
        let text: Vec<char> = if text.is_empty() { self.draft.clone() } else { text.trim_end().chars().collect() };
        // (at the end of the first line: where one goes on writing)
        let cursor = text.iter().position(|c| *c == '\n').unwrap_or(text.len());
        Step::Write(Message { title: title.into(), text, cursor, args, then, done: done.into(), about: None, changes: self.changes(amend), top: 0, verb: "commit", makes: None })
    }

    fn last_message(&self, of: &str) -> String {
        gitrepo::run(&self.top_dir, &words(&["log", "-1", "--format=%B", of, "--"]), None, true).text()
    }

    /// A key of the panel that is not of moving or staging.
    pub(super) fn command(&mut self, c: char) -> Step {
        let branch = self.repo.branch.clone().unwrap_or_else(|| "HEAD".into());
        let staged = self.repo.files.iter().any(|f| f.0 == Area::Staged);
        let changed = self.repo.files.iter().any(|f| f.0 == Area::Unstaged);
        let here = self.commit_here();
        match c {
            'a' => self.ai_menu(),
            'H' => self.hub_menu(),
            'L' => self.file_menu(),
            'c' => self.commit_menu(&branch, staged, changed),
            'b' => self.branch_menu(&branch, here),
            'l' => self.log_menu(),
            'z' => self.stash_menu(),
            'P' => self.push_menu(&branch),
            'F' => {
                let up = self.repo.upstream.clone();
                let from = up.clone().unwrap_or_else(|| "(no upstream)".into());
                Menu::new(format!("Pull into {branch}"))
                    .flag('a', "--autostash", "keep the changes apart meanwhile")
                    .item_if(up.is_some(), 'p', format!("from {from}, as you have it configured"), |f| said(with(&["pull"], f, &[]), ""))
                    .item_if(up.is_some(), 'r', format!("rebase onto {from}"), |f| said(with(&["pull", "--rebase"], f, &[]), ""))
                    .item_if(up.is_some(), 'f', "only if it is a fast forward", |f| said(with(&["pull", "--ff-only"], f, &[]), ""))
                    .item('e', "from somewhere else...", {
                        let all = gitrepo::names(&self.top_dir, &["refs/remotes"]);
                        move |f| {
                            let f = f.to_vec();
                            Ask::one_of("pull from", all.clone(), false, move |r| {
                                let (remote, name) = r.split_once('/').unwrap_or((r, ""));
                                said(with(&["pull", "--no-rebase"], &f, &[remote, name]), "")
                            })
                        }
                    })
                    .done()
            }
            'f' => {
                let remote = self.remote();
                let all = gitrepo::remotes(&self.top_dir);
                if all.is_empty() {
                    return Step::Fail("there are no remotes (M a: add one)".into());
                }
                Menu::new("Fetch")
                    .flag('p', "--prune", "forget the branches that are gone")
                    .flag('t', "--tags", "all the tags")
                    .item('f', format!("from {remote}"), move |f| said(with(&["fetch"], f, &[&remote]), "fetched"))
                    .item('a', "from all the remotes", |f| said(with(&["fetch", "--all"], f, &[]), "fetched"))
                    .item('e', "from another...", move |f| {
                        let f = f.to_vec();
                        Ask::one_of("fetch from", all.clone(), false, move |r| said(with(&["fetch"], &f, &[r]), "fetched"))
                    })
                    .done()
            }
            'm' => {
                if self.repo.operation.is_some() {
                    return self.operation_menu();
                }
                let all = self.revisions();
                let ask = move |title: &'static str, args: &'static [&'static str]| {
                    let all = all.clone();
                    move |f: &[String]| {
                        let f = f.to_vec();
                        Ask::one_of(title, all.clone(), true, move |b| said(with(args, &f, &[first(b)]), ""))
                    }
                };
                Menu::new(format!("Merge into {branch}"))
                    .flag('n', "--no-ff", "a commit always, also in a fast forward")
                    .flag('f', "--ff-only", "only a fast forward")
                    .item('m', "merge...", ask("merge", &["merge", "--no-edit"]))
                    .item('n', "merge, without committing...", ask("merge", &["merge", "--no-commit"]))
                    .item('s', "all of it as one change (squash)...", ask("squash", &["merge", "--squash"]))
                    .done()
            }
            'r' => self.rebase_menu(&branch, here),
            'A' => Menu::new(format!("Cherry-pick onto {branch}"))
                .flag('x', "-x", "say in the message where it comes from")
                .item('A', picked("commit it here", &here), self.for_commit("cherry-pick", |f, h| said(with(&["cherry-pick"], f, &[h]), "")))
                .item('a', picked("bring its changes, without committing", &here), self.for_commit("cherry-pick", |f, h| said(with(&["cherry-pick", "--no-commit"], f, &[h]), "its changes are staged")))
                .done(),
            'V' => Menu::new("Revert")
                .item('V', picked("commit the opposite", &here), self.for_commit("revert", |f, h| said(with(&["revert", "--no-edit"], f, &[h]), "")))
                .item('v', picked("the opposite, without committing", &here), self.for_commit("revert", |f, h| said(with(&["revert", "--no-commit"], f, &[h]), "the opposite is staged")))
                .done(),
            'X' => {
                let to = |mode: &'static str, asks: bool| {
                    move |_: &[String], h: &str| {
                        let step = said(words(&["reset", mode, h]), &format!("now at {h}"));
                        if asks { sure(format!("Go back to {h} and lose every change since then that is not in another branch?"), step) } else { step }
                    }
                };
                Menu::new(format!("Reset {branch}"))
                    .item('m', picked("to a commit; the changes stay, unstaged (mixed)", &here), self.for_commit("reset to", to("--mixed", false)))
                    .item('s', picked("to a commit; the changes stay, staged (soft)", &here), self.for_commit("reset to", to("--soft", false)))
                    .item('k', picked("to a commit; what is not committed stays (keep)", &here), self.for_commit("reset to", to("--keep", true)))
                    .item('h', picked("to a commit, and lose everything else (hard)", &here), self.for_commit("reset to", to("--hard", true)))
                    .done()
            }
            't' => {
                let at = here.clone().unwrap_or_else(|| "HEAD".into());
                let (at2, remote) = (at.clone(), self.remote());
                let tags = gitrepo::names(&self.top_dir, &["refs/tags"]);
                let push = tags.clone();
                Menu::new(format!("Tag {at}"))
                    .item('t', "a new tag...", move |_| {
                        let at = at.clone();
                        Ask::text("name of the tag", move |n| said(words(&["tag", n, &at]), &format!("tagged {n}")))
                    })
                    .item('a', "one with a message...", move |_| {
                        let at = at2.clone();
                        Ask::text("name of the tag", move |n| {
                            let (at, n) = (at.clone(), n.to_string());
                            Ask::text("message", move |m| said(words(&["tag", "-a", &n, "-m", m, &at]), &format!("tagged {n}")))
                        })
                    })
                    .item('d', "delete one...", move |_| Ask::one_of("delete tag", tags.clone(), false, |n| sure(format!("Delete the tag {n}?"), said(words(&["tag", "-d", n]), &format!("deleted the tag {n}")))))
                    .item_if(!remote.is_empty(), 'P', format!("push one to {remote}..."), move |_| {
                        let remote = remote.clone();
                        Ask::one_of("push tag", push.clone(), false, move |n| said(words(&["push", &remote, &format!("refs/tags/{n}")]), &format!("pushed the tag {n}")))
                    })
                    .done()
            }
            'B' => {
                let on = self.repo.operation.as_deref() == Some("bisect");
                let all = self.revisions();
                Menu::new("Bisect: which commit broke it")
                    .item_if(!on, 'B', "begin: this one is bad, and one that was good is...", move |_| Ask::one_of("a commit that was good", all.clone(), true, |g| git(&["bisect", "start", "HEAD", first(g)])))
                    .item_if(on, 'g', "this one is good", |_| git(&["bisect", "good"]))
                    .item_if(on, 'b', "this one is bad", |_| git(&["bisect", "bad"]))
                    .item_if(on, 's', "it cannot be told: skip it", |_| git(&["bisect", "skip"]))
                    .item_if(on, 'r', "end, and back to where it was", |_| said(words(&["bisect", "reset"]), "bisect ended"))
                    .done()
            }
            'M' => {
                let all = gitrepo::remotes(&self.top_dir);
                let (gone, named) = (all.clone(), all.clone());
                Menu::new("Remotes")
                    .item('a', "add one...", |_| {
                        Ask::text("name of the remote", |n| {
                            let n = n.to_string();
                            Ask::text("its address", move |u| said(words(&["remote", "add", "-f", &n, u]), &format!("added {n}")))
                        })
                    })
                    .item_if(!all.is_empty(), 'u', "change the address of one...", move |_| {
                        Ask::one_of("remote", all.clone(), false, |n| {
                            let n = n.to_string();
                            Ask::text("its new address", move |u| said(words(&["remote", "set-url", &n, u]), &format!("{n} has another address")))
                        })
                    })
                    .item_if(!named.is_empty(), 'r', "rename one...", move |_| {
                        Ask::one_of("remote", named.clone(), false, |n| {
                            let n = n.to_string();
                            Ask::text("its new name", move |to| said(words(&["remote", "rename", &n, to]), &format!("{n} is now {to}")))
                        })
                    })
                    .item_if(!gone.is_empty(), 'x', "forget one...", move |_| Ask::one_of("forget remote", gone.clone(), false, |n| sure(format!("Forget the remote {n}?"), said(words(&["remote", "remove", n]), &format!("forgot {n}")))))
                    .done()
            }
            'C' => self.operation_menu(),
            'o' => self.sides_menu(),
            'd' => self.diff_menu(here),
            'i' => self.ignore(),
            '!' => Ask::text("git", |line| match split(line) {
                Some(args) if !args.is_empty() => said(args, ""),
                _ => Step::Fail("a quote is not closed".into()),
            }),
            _ => Step::Say("? shows the keys".into()),
        }
    }

    /// Something to do with a commit: that of the cursor, or one that is chosen.
    fn for_commit(&self, title: &'static str, then: impl Fn(&[String], &str) -> Step + Clone + 'static) -> impl Fn(&[String]) -> Step + 'static {
        let here = self.commit_here();
        // (they are only looked for if there is none here)
        let all = if here.is_some() { Vec::new() } else { self.revisions() };
        move |f| match &here {
            Some(h) => then(f, h),
            None => {
                let (then, f) = (then.clone(), f.to_vec());
                Ask::one_of(title, all.clone(), true, move |c| then(&f, first(c)))
            }
        }
    }

    fn commit_menu(&mut self, branch: &str, staged: bool, changed: bool) -> Step {
        if !staged && !changed && self.repo.empty {
            return Step::Fail("there is nothing to commit: stage something first (s)".into());
        }
        let in_box = self.options.message_box;
        let empty = self.repo.empty;
        // (the box is made now: what it shows is what there is)
        let new = |view: &View, args: &[&str], title: String| view.message(&title, "", with(args, &[], &["-F", "-"]), Vec::new(), "", false);
        let step = std::cell::RefCell::new(Some(new(self, &["commit"], format!("Commit to {branch}"))));
        let take = move |cell: &std::cell::RefCell<Option<Step>>, flags: &[String]| -> Step {
            let mut step = cell.borrow_mut().take().unwrap_or(Step::Nothing);
            if let Step::Write(m) = &mut step {
                m.args.splice(1..1, flags.iter().cloned());
            }
            step
        };
        let last = if empty { String::new() } else { self.last_message("HEAD") };
        let amend = std::cell::RefCell::new(Some(self.message(&format!("Change the last commit of {branch}"), &last, words(&["commit", "--amend", "-F", "-"]), Vec::new(), "", true)));
        let reword = std::cell::RefCell::new(Some(self.message("Another message for the last commit", &last, words(&["commit", "--amend", "--only", "--allow-empty", "-F", "-"]), Vec::new(), "", true)));
        let nothing = !staged;
        let fix = |then: bool| {
            move |f: &[String], h: &str| {
                let mut ops = vec![Op { tool: None, args: with(&["commit", "--fixup", h], f, &[]), input: None }];
                if then {
                    ops.push(Op { tool: None, args: with(&QUIET, &[], &["-i", "--autosquash", "--autostash", &format!("{h}~1")]), input: None });
                }
                if nothing && !f.iter().any(|f| f == "--all") { Step::Fail("nothing is staged to put in it (s)".into()) } else { Step::Git(ops, if then { format!("it is in {h} now") } else { format!("a fixup of {h}: r a puts it in its place") }) }
            }
        };
        Menu::new(if staged { format!("Commit to {branch}") } else { format!("Commit to {branch} (nothing is staged)") })
            .flag('a', "--all", "all the changes, also what is not staged")
            .flag('n', "--no-verify", "without the hooks")
            .flag('s', "--signoff", "signed off by")
            .flag('S', "--gpg-sign", "with your key")
            .flag('e', "--allow-empty", "also with nothing in it")
            .item('c', "commit", move |f| {
                let some = staged || f.iter().any(|f| f == "--all" || f == "--allow-empty");
                if !some && !changed {
                    return Step::Fail("there is nothing to commit".into());
                }
                let mut f = f.to_vec();
                if !some {
                    f.push("--all".into());
                }
                let step = if in_box { take(&step, &f) } else { Step::Interactive(with(&["commit"], &f, &[])) };
                if some { step } else { sure("Nothing is staged. Commit all the changes?".into(), step) }
            })
            .item_if(!empty, 'a', "add it to the last commit, and look at its message (amend)", move |f| if in_box { take(&amend, f) } else { Step::Interactive(with(&["commit", "--amend"], f, &[])) })
            .item_if(!empty, 'e', "add it to the last commit as it is (extend)", |f| said(with(&["commit", "--amend", "--no-edit"], f, &[]), "it is in the last commit"))
            .item_if(!empty, 'w', "only another message for the last commit (reword)", move |f| if in_box { take(&reword, f) } else { Step::Interactive(with(&["commit", "--amend", "--only", "--allow-empty"], f, &[])) })
            .item_if(!empty, 'f', "a fixup of another commit", self.for_commit("fixup of", fix(false)))
            .item_if(!empty, 'F', "put it in another commit now", self.for_commit("put it in", fix(true)))
            .item('E', "in your editor", |f| Step::Interactive(with(&["commit", "--verbose"], f, &[])))
            .done()
    }

    fn branch_menu(&self, branch: &str, here: Option<String>) -> Step {
        let (locals, all) = (self.locals(), self.revisions());
        let remotes = gitrepo::names(&self.top_dir, &["refs/remotes"]);
        // to switch: what is only in a remote gets its own branch
        let mut to = locals.clone();
        to.extend(remotes.iter().filter(|r| !r.ends_with("/HEAD") && r.split_once('/').is_some_and(|(_, n)| n != branch && !locals.iter().any(|l| l == n))).cloned());
        let own: Vec<String> = remotes.clone();
        let create = |switches: bool, here: Option<String>, all: Vec<String>, branch: String| {
            move |_: &[String]| {
                let (here, all, branch) = (here.clone(), all.clone(), branch.clone());
                Ask::text("name of the new branch", move |n| {
                    let n = n.replace(' ', "-");
                    let make = move |n: &str, from: &str| said(words(&if switches { ["switch", "-c", n, from] } else { ["branch", "--", n, from] }), &format!("new branch {n}"));
                    match &here {
                        Some(h) => make(&n, h),
                        None => {
                            let mut from = vec![branch.clone()];
                            from.extend(all.clone());
                            Ask::one_of("from", from, true, move |f| make(&n, first(f)))
                        }
                    }
                })
            }
        };
        let (now, gone, own_name) = (branch.to_string(), locals.clone(), branch.to_string());
        let anywhere = all.clone();
        Menu::new(format!("Branches (on {branch})"))
            .item('b', "switch to...", move |_| {
                let remotes = remotes.clone();
                Ask::one_of("switch to", to.clone(), true, move |b| if remotes.iter().any(|r| r == b) { said(words(&["switch", "--track", b]), &format!("on {b}")) } else { said(words(&["switch", b]), &format!("on {b}")) })
            })
            .item('c', picked("create one and switch to it", &here), create(true, here.clone(), all.clone(), branch.to_string()))
            .item('n', picked("create one, without switching", &here), create(false, here.clone(), all, branch.to_string()))
            .item('m', format!("rename {branch}"), move |_| {
                let now = now.clone();
                Ask::text("its new name", move |n| said(words(&["branch", "-m", &now, n]), &format!("{now} is now {n}")))
            })
            .item('d', "delete one...", move |_| {
                Ask::one_of("delete branch", gone.clone(), false, |b| {
                    // (`-d` refuses if something would be lost: then it is asked)
                    let b = b.to_string();
                    Menu::new(format!("Delete {b}")).item('d', "only if all of it is in another branch", { let b = b.clone(); move |_| said(words(&["branch", "-d", "--", &b]), &format!("deleted {b}")) }).item('D', "anyway, and lose what is only there", move |_| said(words(&["branch", "-D", "--", &b]), &format!("deleted {b}"))).done()
                })
            })
            .item('u', "set what it follows (upstream)...", move |_| {
                let b = own_name.clone();
                Ask::one_of("upstream", own.clone(), false, move |u| said(words(&["branch", &format!("--set-upstream-to={u}"), &b]), &format!("{b} follows {u}")))
            })
            .item('o', picked("go to a commit, on no branch (detached)", &here), {
                let here = here.clone();
                move |_| match &here {
                    Some(h) => said(words(&["switch", "--detach", h]), &format!("at {h}, on no branch")),
                    None => Ask::one_of("go to", anywhere.clone(), true, |c| said(words(&["switch", "--detach", first(c)]), &format!("at {}, on no branch", first(c)))),
                }
            })
            .done()
    }

    fn log_menu(&mut self) -> Step {
        let file = self.chosen_files().and_then(|(_, f)| f.first().map(|f| f.path.clone()));
        let all = self.revisions();
        // (a list is a screen, and that is not made by a menu)
        let list = |title: &str, args: &[&str]| Step::Page(Page { title: title.into(), log: Some((words(args), 300)), rows: Vec::new(), about: String::new(), of: Of::Nothing });
        let mut m = Menu::new("Log")
            .item('l', "of this branch", move |_| list("log", &["--"]))
            .item('a', "of all the branches", move |_| list("log of all", &["--all", "--"]))
            .item('b', "of another branch...", move |_| Ask::one_of("log of", all.clone(), true, move |b| list(&format!("log of {}", first(b)), &[first(b), "--"])))
            .item('m', "of what I did", {
                let me = gitrepo::run(&self.top_dir, &words(&["config", "user.email"]), None, true).text().trim().to_string();
                move |_| list("log of mine", &["-F", &format!("--author={me}"), "--"])
            })
            .item('s', "whose message says...", move |_| Ask::text("the message says", move |t| list(&format!("commits that say {t}"), &["-i", "-F", &format!("--grep={t}"), "--"])))
            .item('S', "that changed how many times something is written...", move |_| Ask::text("added or removed", move |t| list(&format!("commits that added or removed {t}"), &[&format!("-S{t}"), "--"])))
            .item('r', "where HEAD has been (reflog)", move |_| list("reflog", &["-g", "--"]));
        if let Some(f) = file {
            m = m.item('f', format!("of {}", visible(&f)), move |_| list(&format!("log of {}", visible(&f)), &["--", &f]));
        }
        m.done()
    }

    fn stash_menu(&self) -> Step {
        let at = match self.here().map(|r| r.kind.clone()) {
            Some(Kind::Stash(i)) => self.repo.stashes.get(i).map(|s| s.name.clone()),
            _ => None,
        };
        let all: Vec<String> = self.repo.stashes.iter().map(|s| format!("{} {}", s.name, visible(&s.about))).collect();
        let some = !all.is_empty();
        let on = |verb: &'static str, done: &'static str| {
            let (at, all) = (at.clone(), all.clone());
            move |_: &[String]| match &at {
                Some(s) => said(words(&["stash", verb, s]), done),
                None => Ask::one_of(verb, all.clone(), false, move |s| said(words(&["stash", verb, first(s)]), done)),
            }
        };
        let push = |args: &'static [&'static str]| {
            move |_: &[String]| {
                Step::Ask(Ask {
                    title: "message (or nothing)".into(),
                    text: String::new(),
                    choices: vec![String::new()],
                    free: true,
                    selected: 0,
                    then: Box::new(move |m| {
                        let mut all = words(args);
                        if !m.trim().is_empty() {
                            all.extend(words(&["-m", m.trim()]));
                        }
                        said(all, "put away")
                    }),
                })
            }
        };
        let gone = all.clone();
        let place = at.clone();
        Menu::new("Stash")
            .item('z', "put the changes away", push(&["stash", "push"]))
            .item('u', "also what is untracked", push(&["stash", "push", "--include-untracked"]))
            .item('i', "only what is staged", push(&["stash", "push", "--staged"]))
            .item('k', "all, but what is staged stays here too", push(&["stash", "push", "--keep-index"]))
            .item_if(some, 'p', picked("bring back and drop (pop)", &at), on("pop", "it is back"))
            .item_if(some, 'a', picked("bring back and keep (apply)", &at), on("apply", "it is back, and kept"))
            .item_if(some, 'b', picked("in a new branch, where it was made", &at), move |_| {
                let s = place.clone().unwrap_or_else(|| "stash@{0}".into());
                Ask::text("name of the new branch", move |n| said(words(&["stash", "branch", n, &s]), &format!("on {n}")))
            })
            .item_if(some, 'd', picked("drop", &at), {
                let at = at.clone();
                move |_| {
                    let drop = |s: &str| sure(format!("Drop {s}?"), said(words(&["stash", "drop", s]), "dropped"));
                    match &at {
                        Some(s) => drop(s),
                        None => Ask::one_of("drop", gone.clone(), false, move |s| drop(first(s))),
                    }
                }
            })
            .done()
    }

    fn push_menu(&self, branch: &str) -> Step {
        let remote = self.remote();
        if remote.is_empty() {
            return Step::Fail("there are no remotes (M a: add one)".into());
        }
        if self.repo.branch.is_none() {
            return Step::Fail("the head is not on a branch (b c: create one here)".into());
        }
        let up = self.repo.upstream.clone();
        let all = gitrepo::remotes(&self.top_dir);
        let (b, r, b2, r2) = (branch.to_string(), remote.clone(), branch.to_string(), remote.clone());
        let mut m = Menu::new(format!("Push {branch}")).flag('f', "--force-with-lease", "over what is there, if it is what you last saw").flag('n', "--no-verify", "without the hooks").flag('d', "--dry-run", "only say what would be done").flag('t', "--follow-tags", "with its tags");
        // over what others may have: it is asked
        let careful = |f: &[String], to: String, step: Step| if f.iter().any(|f| f == "--force-with-lease") { sure(format!("Push over what is in {to}?"), step) } else { step };
        if let Some(up) = up {
            let (to, name) = up.split_once('/').map(|(a, b)| (a.to_string(), b.to_string())).unwrap_or((remote.clone(), branch.to_string()));
            m = m.item('p', format!("to {up}"), move |f| careful(f, up.clone(), said(with(&["push"], f, &[&to, &format!("{b}:{name}")]), "pushed")));
        } else {
            m = m.item('p', format!("to {remote}/{branch}, and follow it"), move |f| careful(f, format!("{r}/{b}"), said(with(&["push", "-u"], f, &[&r, &b]), "pushed")));
        }
        m.item('e', "to another remote...", move |f| {
            let (f, b) = (f.to_vec(), b2.clone());
            Ask::one_of("push to", all.clone(), false, move |r| careful(&f, format!("{r}/{b}"), said(with(&["push"], &f, &[r, &b]), "pushed")))
        })
        .item('t', format!("all the tags to {remote}"), move |f| said(with(&["push", "--tags"], f, &[&r2]), "the tags are there"))
        .done()
    }

    fn rebase_menu(&self, branch: &str, here: Option<String>) -> Step {
        if self.repo.operation.is_some() {
            return self.operation_menu();
        }
        let up = self.repo.upstream.clone();
        let all = self.revisions();
        let base = up.clone().unwrap_or_else(|| {
            let far = gitrepo::run(&self.top_dir, &words(&["rev-parse", "-q", "--verify", "HEAD~10"]), None, true).ok;
            if far { "HEAD~10" } else { "--root" }.to_string()
        });
        let reword = here.as_ref().map(|h| {
            let text = self.last_message(h);
            let subject = text.lines().next().unwrap_or("").to_string();
            (h.clone(), text, subject)
        });
        let mut m = Menu::new(format!("Rebase {branch}"))
            .item_if(up.is_some(), 'u', format!("onto {}", up.clone().unwrap_or_default()), {
                let up = up.clone().unwrap_or_default();
                move |f| said(with(&["rebase", "--autostash"], f, &[&up]), "")
            })
            .item('e', "onto...", move |f| {
                let f = f.to_vec();
                Ask::one_of("rebase onto", all.clone(), true, move |b| said(with(&["rebase", "--autostash"], &f, &[first(b)]), ""))
            })
            .item('i', picked("choose what to do with each commit from here (interactive)", &here), self.for_commit("rebase from", |_, h| Step::Interactive(words(&["rebase", "-i", "--autostash", &format!("{h}~1")]))))
            .item('a', "put the fixups in their place (autosquash)", move |_| said(with(&QUIET, &[], &["-i", "--autosquash", "--autostash", &base]), "the fixups are in their place"));
        if let Some((h, text, subject)) = reword {
            // (`amend!` is how git writes a fixup that only has another message)
            let onto = Op { tool: None, args: with(&QUIET, &[], &["-i", "--autosquash", "--autostash", &format!("{h}~1")]), input: None };
            let mut step = self.message(&format!("Another message for {h}"), &text, words(&["commit", "--only", "--allow-empty", "--no-verify", "-F", "-"]), vec![onto], "it has another message", false);
            if let Step::Write(w) = &mut step {
                w.changes = Vec::new();
                w.about = Some(format!("amend! {subject}\n\n"));
            }
            let step = std::cell::RefCell::new(Some(step));
            let h2 = h.clone();
            m = m
                .item('w', format!("another message for {h}"), move |_| step.borrow_mut().take().unwrap_or(Step::Nothing))
                .item('k', format!("take {h} out of the history"), move |_| sure(format!("Take {h2} out of the history?"), said(words(&["rebase", "--autostash", "--onto", &format!("{h2}~1"), &h2]), &format!("{h2} is not there any more"))))
                .item('m', format!("stop at {h} to change it"), move |_| {
                    // the first of the list is the one: it is marked by git's own list, edited without an editor
                    let mut args = words(&["-c", "sequence.editor=sed -i.brash -e '1s/^p[a-z]* /edit /'", "rebase", "-i", "--autostash"]);
                    args.push(format!("{h}~1"));
                    said(args, "stopped there: change it, c e puts it in, C c goes on")
                });
        }
        m.done()
    }

    /// To go on with a merge, a rebase... that stopped, or to leave it.
    fn operation_menu(&self) -> Step {
        let Some(o) = self.repo.operation.clone() else { return Step::Fail("there is no merge or rebase to go on with".into()) };
        let verb = match o.split(' ').next() {
            Some("rebase") => "rebase",
            Some("merge") => "merge",
            Some("cherry-pick") => "cherry-pick",
            Some("revert") => "revert",
            Some("am") => "am",
            _ => return self.bisect(),
        };
        let left = self.repo.files.iter().filter(|f| f.0 == Area::Conflict).count();
        let title = if left > 0 { format!("{o}: {left} with conflicts") } else { o.clone() };
        Menu::new(title)
            .item('c', "go on (continue)", move |_| if left > 0 { Step::Fail("resolve the conflicts and stage them first (o, e, s)".into()) } else { said(words(&[verb, "--continue"]), "") })
            .item_if(verb != "merge", 's', "skip this one", move |_| said(words(&[verb, "--skip"]), ""))
            .item_if(verb == "rebase", 'e', "change what is left to do", |_| Step::Interactive(words(&["rebase", "--edit-todo"])))
            .item('a', "leave it, and all as it was (abort)", move |_| sure(format!("Leave the {verb} and go back to how it was?"), said(words(&[verb, "--abort"]), &format!("the {verb} was left"))))
            .done()
    }

    fn bisect(&self) -> Step {
        Step::Say("B: go on with the bisect".into())
    }

    /// Of a file with conflicts: one side of it, whole.
    fn sides_menu(&self) -> Step {
        let Some((Area::Conflict, files)) = self.chosen_files() else { return Step::Fail("o is for a file with conflicts".into()) };
        let name = counted(&files);
        let take = |side: &'static str| {
            let files = files.clone();
            move |_: &[String]| Step::Git(vec![with_files(&["checkout", side], &files), with_files(&["add"], &files)], format!("resolved with {}", if side == "--ours" { "ours" } else { "theirs" }))
        };
        // (in a rebase the names are the other way round, and that confuses everybody)
        let (ours, theirs) = if self.repo.operation.as_deref().is_some_and(|o| o.starts_with("rebase")) { ("ours: what it is rebased onto", "theirs: your commit") } else { ("ours: what this branch has", "theirs: what comes") };
        Menu::new(format!("Resolve {name}"))
            .item('o', ours, take("--ours"))
            .item('t', theirs, take("--theirs"))
            .item('m', "both, with the marks again", {
                let files = files.clone();
                move |_| Step::Git(vec![with_files(&["checkout", "--merge"], &files)], "with its marks again".into())
            })
            .done()
    }

    fn diff_menu(&self, here: Option<String>) -> Step {
        let all = self.revisions();
        let (all2, up) = (all.clone(), self.repo.upstream.clone());
        let show = |title: &str, args: &[&str]| Step::Diff(title.to_string(), words(args));
        Menu::new("Differences")
            .item('d', "all that is not staged", move |_| show("not staged", &["diff"]))
            .item('s', "all that is staged", move |_| show("staged", &["diff", "--cached"]))
            .item('w', "everything since the last commit", move |_| show("since the last commit", &["diff", "HEAD"]))
            .item('c', picked("from a commit to now", &here), {
                let here = here.clone();
                move |_| match &here {
                    Some(h) => show(&format!("from {h} to now"), &["diff", h]),
                    None => Ask::one_of("from", all.clone(), true, move |c| show(&format!("from {} to now", first(c)), &["diff", first(c)])),
                }
            })
            .item('r', "between two...", move |_| {
                let all = all2.clone();
                Ask::one_of("from", all.clone(), true, move |a| {
                    let a = first(a).to_string();
                    Ask::one_of("to", all.clone(), true, move |b| show(&format!("{a}..{}", first(b)), &["diff", &format!("{a}..{}", first(b))]))
                })
            })
            .item_if(up.is_some(), 'u', format!("with {}", up.clone().unwrap_or_default()), move |_| {
                let up = up.clone().unwrap_or_default();
                show(&format!("since {up}"), &["diff", &format!("{up}...HEAD")])
            })
            .done()
    }

    /// `i`: git is not to see it any more.
    fn ignore(&self) -> Step {
        let Some((Area::Untracked, files)) = self.chosen_files() else { return Step::Fail("i is for untracked files".into()) };
        let [f] = &files[..] else { return Step::Fail("one at a time".into()) };
        let mut choices = vec![format!("/{}", f.path)];
        if let Some((_, e)) = f.path.rsplit_once('.').filter(|(_, e)| !e.contains('/') && !e.is_empty()) {
            choices.push(format!("*.{e}"));
        }
        if let Some((dir, _)) = f.path.trim_end_matches('/').rsplit_once('/') {
            choices.push(format!("/{dir}/"));
        }
        Ask::one_of("ignore (in .gitignore)", choices, true, |p| Step::Ignore(p.to_string()))
    }
}

/// `text`, of the commit of the cursor or of one to be chosen.
fn picked(text: &str, here: &Option<String>) -> String {
    match here {
        Some(h) => format!("{text}: {h}"),
        None => format!("{text}..."),
    }
}

/// The name at the beginning of `1a2b3c what it did`.
fn first(choice: &str) -> &str {
    choice.split(' ').next().unwrap_or(choice)
}

/// The words of a line, as a shell would cut them (nothing else is done to them).
pub(super) fn split(line: &str) -> Option<Vec<String>> {
    let (mut out, mut word, mut quote) = (Vec::new(), None::<String>, None);
    let mut chars = line.trim().strip_prefix("git ").unwrap_or(line.trim()).chars();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(q), c) if q == c => quote = None,
            (None, '\'' | '"') => {
                quote = Some(c);
                word.get_or_insert_with(String::new);
            }
            (None | Some('"'), '\\') => word.get_or_insert_with(String::new).push(chars.next()?),
            (None, c) if c.is_whitespace() => out.extend(word.take()),
            (_, c) => word.get_or_insert_with(String::new).push(c),
        }
    }
    out.extend(word);
    quote.is_none().then_some(out)
}

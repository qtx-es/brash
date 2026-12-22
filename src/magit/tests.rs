use super::*;
use crate::gitrepo::tests::{git, repo};
use std::path::Path;

fn options() -> Options {
    Options { recent: 10, refresh: 0.0, message_box: true, confirm: true, words: true, ai: Err("off".into()), ai_confirm: true }
}

/// A view that is given keys as one would write them: `⏎`, `⇥` and `⎋` are those keys, `^s` is with Ctrl.
struct Hand(View);

impl Hand {
    fn new(d: &Path) -> Hand {
        Hand(View::new(d.to_path_buf(), options()))
    }

    fn keys(&mut self, keys: &str) -> &mut Hand {
        let mut chars = keys.chars();
        while let Some(c) = chars.next() {
            let (code, mods) = match c {
                '⏎' => (KeyCode::Enter, KeyModifiers::NONE),
                '⇥' => (KeyCode::Tab, KeyModifiers::NONE),
                '⎋' => (KeyCode::Esc, KeyModifiers::NONE),
                '↓' => (KeyCode::Down, KeyModifiers::NONE),
                '^' => (KeyCode::Char(chars.next().unwrap()), KeyModifiers::CONTROL),
                c => (KeyCode::Char(c), KeyModifiers::NONE),
            };
            let step = self.0.key(code, mods);
            self.0.act(step);
            // (a slow machine: what was begun ends)
            for _ in 0..600 {
                self.0.tick();
                if self.0.running.is_none() && self.0.loading.is_none() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        self
    }

    /// Put the cursor on the first row that has this.
    fn on(&mut self, text: &str) -> &mut Hand {
        let at = self.0.rows().iter().position(|r| r.line.to_string().contains(text)).unwrap_or_else(|| panic!("no {text} in\n{}", self.text()));
        self.0.move_to(at);
        self
    }

    fn text(&self) -> String {
        self.0.rows().iter().map(|r| r.line.to_string() + "\n").collect()
    }

    fn said(&self) -> String {
        self.0.said.as_ref().map(|s| s.0.clone()).unwrap_or_default()
    }

    fn screen(&mut self, w: u16, h: u16) -> String {
        let at = Rect::new(0, 0, w, h);
        let mut buf = Buffer::empty(at);
        self.0.draw(at, &mut buf);
        (0..h).map(|y| (0..w).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>().trim_end().to_string() + "\n").collect()
    }
}

fn write(d: &Path, name: &str, text: &str) {
    std::fs::write(d.join(name), text).unwrap();
}

fn read(d: &Path, name: &str) -> String {
    std::fs::read_to_string(d.join(name)).unwrap()
}

fn started(tag: &str) -> std::path::PathBuf {
    let d = repo(tag);
    write(&d, "a.txt", &(1..=30).map(|n| format!("line {n}\n")).collect::<String>());
    git(&d, &["add", "."]);
    git(&d, &["commit", "-qm", "first"]);
    d
}

fn done(d: &Path) {
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn files_pieces_and_lines_are_staged_and_unstaged() {
    let d = started("stage");
    let text = read(&d, "a.txt").replace("line 2\n", "LINE 2\n").replace("line 25\n", "line 25\nnew one\nnew two\n");
    write(&d, "a.txt", &text);
    write(&d, "new file.txt", "hello\n");
    let mut h = Hand::new(&d);
    // it starts on the first file
    h.keys("s");
    assert_eq!(git(&d, &["diff", "--cached", "--name-only"]), "new file.txt\n");
    h.on("new file.txt").keys("u");
    assert_eq!(git(&d, &["diff", "--cached", "--name-only"]), "");
    // the second piece
    h.on("a.txt").keys("⇥").on("line 23 ").keys("s");
    assert_eq!(git(&d, &["diff", "--cached", "--numstat"]), "2\t0\ta.txt\n", "{}", h.text());
    // of what is staged, one line back
    h.0.closed.insert("Changes".into());
    h.0.rebuild();
    h.on("Staged").keys("n⇥").on("+new one").keys("vu");
    assert_eq!(git(&d, &["diff", "--cached", "-U0"]).lines().last(), Some("+new two"), "{}", h.said());
    // only the new line of a changed one, by lines
    h.0.closed.clear();
    h.0.rebuild();
    h.on("+LINE 2").keys("vs");
    assert!(git(&d, &["diff", "--cached"]).contains(" line 2\n+LINE 2\n"), "{}", h.said());
    // everything back, and the file is as it was written
    h.keys("U");
    assert_eq!((git(&d, &["diff", "--cached"]), read(&d, "a.txt")), (String::new(), text));
    done(&d);
}

#[test]
fn what_is_discarded_is_asked_and_comes_back() {
    let d = started("discard");
    let text = read(&d, "a.txt").replace("line 2\n", "LINE 2\n").replace("line 25\n", "");
    write(&d, "a.txt", &text);
    write(&d, "other", "x\n");
    let mut h = Hand::new(&d);
    h.on("a.txt").keys("⇥").on("LINE 2").keys("x");
    assert!(h.screen(80, 24).contains("Discard this piece of a.txt?"));
    h.keys("n");
    assert_eq!(read(&d, "a.txt"), text);
    h.keys("xy");
    assert!(read(&d, "a.txt").contains("line 2\n") && !read(&d, "a.txt").contains("line 25\n"), "{}", h.said());
    h.keys("Z");
    assert_eq!(read(&d, "a.txt"), text, "{}", h.said());
    // the whole file, staged and all
    git(&d, &["add", "a.txt"]);
    h.keys("g").on("modified").keys("xy");
    assert_eq!(git(&d, &["status", "--porcelain"]), "?? other\n");
    h.keys("Z");
    assert_eq!(read(&d, "a.txt"), text, "{}", h.said());
    // a new one is deleted for good, and it says so
    h.on("other").keys("x");
    assert!(h.screen(80, 24).contains("cannot be brought back"), "{}", h.screen(80, 24));
    h.keys("y");
    assert!(!d.join("other").exists());
    done(&d);
}

#[test]
fn a_file_with_odd_bytes_and_no_last_newline() {
    let d = repo("bytes");
    std::fs::write(d.join("b"), b"caf\xe9\r\nuno").unwrap();
    git(&d, &["add", "."]);
    git(&d, &["commit", "-qm", "first"]);
    let new = b"caf\xe9\r\nuno\r\ndos \xff";
    std::fs::write(d.join("b"), new).unwrap();
    let mut h = Hand::new(&d);
    h.on("modified").keys("⇥").on("line 1").keys("s");
    assert_eq!(h.said(), "piece staged");
    assert_eq!(git(&d, &["diff"]), "");
    h.on("modified").keys("⇥").on("line 1").keys("xy");
    assert_eq!(std::fs::read(d.join("b")).unwrap(), b"caf\xe9\r\nuno", "{}", h.said());
    h.keys("Z");
    assert_eq!(std::fs::read(d.join("b")).unwrap(), new);
    done(&d);
}

#[test]
fn commits_with_their_message() {
    let d = started("commit");
    write(&d, "b.txt", "b\n");
    let mut h = Hand::new(&d);
    h.keys("scc");
    assert!(h.screen(90, 24).contains("Commit to main"), "{}", h.screen(90, 24));
    // it is left and taken again
    h.keys("Add b⎋cc").keys("⏎⏎Because.^s");
    assert_eq!(git(&d, &["log", "-1", "--format=%B"]).trim(), "Add b\n\nBecause.", "{}", h.said());
    // amend: with its message there
    write(&d, "c.txt", "c\n");
    h.keys("g").on("c.txt").keys("sca").keys(" and c^s");
    assert_eq!(git(&d, &["log", "-1", "--format=%B"]).trim(), "Add b and c\n\nBecause.", "{}", h.said());
    assert_eq!(git(&d, &["rev-list", "--count", "HEAD"]), "2\n");
    // with nothing staged it asks for all
    write(&d, "a.txt", "all\n");
    h.keys("gcc");
    assert!(h.screen(90, 24).contains("Commit all the changes?"));
    h.keys("yAll^s");
    assert_eq!(git(&d, &["status", "--porcelain"]), "");
    // a fixup goes to its place
    write(&d, "b.txt", "bb\n");
    h.keys("g").on("b.txt").keys("s").on("Add b").keys("cF");
    assert_eq!(git(&d, &["log", "--format=%s"]), "All\nAdd b and c\nfirst\n", "{}", h.said());
    assert_eq!(git(&d, &["show", "HEAD~1:b.txt"]), "bb\n");
    // another message for one that is not the last
    h.on("Add b").keys("rw").keys("!^s");
    assert_eq!(git(&d, &["log", "--format=%s"]), "All\nAdd b and c!\nfirst\n", "{}", h.said());
    // and out of the history
    h.on("All").keys("rky");
    assert_eq!(git(&d, &["log", "--format=%s"]), "Add b and c!\nfirst\n", "{}", h.said());
    done(&d);
}

#[test]
fn branches_merges_and_conflicts() {
    let d = started("branch");
    let mut h = Hand::new(&d);
    h.keys("bcside⏎⏎");
    assert_eq!(git(&d, &["branch", "--show-current"]), "side\n", "{}", h.said());
    write(&d, "a.txt", "side\n");
    git(&d, &["commit", "-qam", "on side"]);
    h.keys("gbbmain⏎");
    assert_eq!(git(&d, &["branch", "--show-current"]), "main\n", "{}", h.said());
    write(&d, "a.txt", "main\n");
    git(&d, &["commit", "-qam", "on main"]);
    h.keys("gmmside⏎");
    assert!(h.text().contains("merge in progress") && h.text().contains("both modified"), "{}\n{}", h.said(), h.text());
    h.on("both modified").keys("⇥");
    assert!(h.text().contains("<<<<<<< HEAD") && h.text().contains(">>>>>>> side"), "{}", h.text());
    h.keys("⇥");
    // the keys, on a screen where they do not fit
    h.keys("?");
    assert!(h.screen(60, 20).contains("esc") && !h.screen(60, 20).contains("Remotes"));
    h.keys("    ");
    assert!(h.screen(60, 20).contains("bisect"), "{}", h.screen(60, 20));
    h.keys("⎋");
    assert!(!h.screen(60, 20).contains("bisect"));
    // it is not resolved because it is staged
    h.on("both modified").keys("s");
    assert!(h.screen(90, 24).contains("conflict marks"));
    h.keys("n").on("both modified").keys("ot");
    assert_eq!(read(&d, "a.txt"), "side\n", "{}", h.said());
    h.keys("Cc");
    assert!(!h.text().contains("in progress"), "{}", h.said());
    assert_eq!(git(&d, &["rev-list", "--count", "--merges", "HEAD"]), "1\n");
    // a branch that is merged goes; its name has to be one that there is
    h.keys("bdnothing⏎");
    assert_eq!(git(&d, &["branch", "--list", "side"]).trim(), "side");
    h.keys("bdside⏎d");
    assert_eq!(git(&d, &["branch", "--list", "side"]), "", "{}", h.said());
    done(&d);
}

#[test]
fn stashes_and_remotes() {
    let d = started("stash");
    let bare = d.with_extension("bare");
    let _ = std::fs::remove_dir_all(&bare);
    git(&d, &["init", "-q", "--bare", bare.to_str().unwrap()]);
    write(&d, "a.txt", "changed\n");
    let mut h = Hand::new(&d);
    h.keys("zzfor later⏎");
    assert!(h.text().contains("for later"), "{}\n{}", h.said(), h.text());
    h.on("for later").keys("⏎");
    assert!(h.text().contains("+changed"), "{}", h.text());
    h.keys("q").on("for later").keys("zp");
    assert_eq!((read(&d, "a.txt").as_str(), git(&d, &["stash", "list"]).as_str()), ("changed\n", ""), "{}", h.said());
    // with no message at all
    h.keys("zz⏎").on("Stashes").keys("↓xy");
    assert_eq!(git(&d, &["stash", "list"]), "");
    h.keys("P");
    assert!(h.said().contains("no remotes"));
    h.keys("Maorigin⏎").keys(&format!("{}⏎", bare.display())).keys("Pp");
    assert_eq!(git(&bare, &["log", "--format=%s", "main"]), "first\n", "{}", h.said());
    git(&d, &["commit", "-q", "--allow-empty", "-m", "second"]);
    h.keys("g");
    assert!(h.text().contains("To push 1") && h.screen(100, 24).contains("→ origin/main  ↑1"), "{}", h.screen(100, 24));
    h.keys("Pp");
    assert!(!h.text().contains("To push"), "{}", h.said());
    done(&d);
    done(&bare);
}

#[test]
fn the_log_a_commit_and_what_was_told() {
    let d = started("log");
    git(&d, &["tag", "v1"]);
    git(&d, &["commit", "-q", "--allow-empty", "-m", "second"]);
    let mut h = Hand::new(&d);
    h.keys("ll");
    assert!(h.text().contains("second") && h.text().contains("◆ v1"), "{}", h.text());
    h.on("first").keys("⇥");
    assert!(h.text().contains("t@example.org"), "{}", h.text());
    h.keys("⏎");
    assert!(h.text().contains("+line 30"), "{}", h.text());
    h.keys("qq/first⏎");
    assert!(h.0.commit_here().is_some());
    h.keys("Xmtttag2⏎$");
    assert!(h.text().contains("git reset --mixed") && h.text().contains("git tag tag2"), "{}", h.text());
    h.keys("q!git status -s⏎$");
    assert!(h.text().contains("git status -s"));
    h.keys("qlsnothing like this⏎");
    assert_eq!((h.said().as_str(), h.0.pages.len()), ("there are no commits", 0));
    h.keys("lr");
    assert_eq!(h.0.pages.len(), 1, "{}", h.said());
    done(&d);
}

#[test]
fn it_is_drawn_in_any_size_with_anything_open() {
    let d = started("draw");
    write(&d, "a.txt", &read(&d, "a.txt").replace("line 3\n", "line 3 日本語 \x1b[31mred\u{7}\n"));
    write(&d, "ñandú 日本.txt", "x\n");
    let mut h = Hand::new(&d);
    h.on("a.txt").keys("⇥");
    let s = h.screen(100, 30);
    assert!(s.contains("line 3 日") && !s.contains('\x1b'), "{s}");
    for keys in ["", "?", "⎋c", "-", "a⎋", "bb", "⎋", "⎋S", "nccmessage that is longer than what there is room for in a narrow screen", "⎋ll", "⎋v↓↓"] {
        h.keys(keys);
        for (w, hh) in [(200, 60), (100, 30), (60, 20), (40, 12), (24, 8), (20, 5), (10, 3), (1, 1)] {
            h.screen(w, hh);
        }
    }
    // a repository with nothing yet
    let e = repo("empty");
    let mut h = Hand::new(&e);
    assert!(h.screen(80, 20).contains("a new repository"), "{}", h.screen(80, 20));
    h.keys("cbqlqrqPXq⎋");
    write(&e, "one", "1\n");
    h.keys("g").on("one").keys("s").on("one").keys("u").on("one").keys("sccfirst^s");
    assert_eq!(git(&e, &["log", "--format=%s"]), "first\n", "{}", h.said());
    done(&d);
    done(&e);
}

#[test]
fn a_git_that_is_written_by_hand() {
    assert_eq!(menus::split("git commit -m 'a b' x\\ y \"it's\""), Some(words(&["commit", "-m", "a b", "x y", "it's"])));
    assert_eq!(menus::split("log 'a"), None);
    assert_eq!(shown_command(&words(&["commit", "-m", "a b"])), "git commit -m 'a b'");
    assert!(gitrepo::wanted_a_terminal("fatal: could not read Username for 'https://x': No such device or address"));
    assert!(!gitrepo::wanted_a_terminal("! [rejected] main -> main (fetch first)"));
}

//! What was said with the agents, in every directory, to find it and go on with it (`brash-chats`).

use std::collections::HashSet;
use std::io::{BufRead, Read};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq)]
pub struct Chat {
    pub agent: &'static str,
    pub id: String,
    pub cwd: String,
    pub title: String,
    pub last: String,
    pub at: u64,
    pub path: PathBuf,
}

/// The most that are listed, the newest.
const MOST: usize = 400;

fn inside(dir: &Path, deep: usize, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            if deep > 0 {
                inside(&p, deep - 1, out);
            }
        } else if p.extension().is_some_and(|x| x == "jsonl") {
            out.push(p);
        }
    }
}

fn files(home: &Path) -> Vec<(&'static str, PathBuf)> {
    let mut all = Vec::new();
    let mut add = |agent, dir: &str, deep, fine: &dyn Fn(&Path) -> bool| {
        let mut found = Vec::new();
        inside(&home.join(dir), deep, &mut found);
        all.extend(found.into_iter().filter(|p| fine(p)).map(|p| (agent, p)));
    };
    // (deeper there are the helpers each of them started)
    add("claude", ".claude/projects", 1, &|_| true);
    add("qwen", ".qwen/projects", 2, &|p| p.parent().is_some_and(|d| d.ends_with("chats")));
    add("codex", ".codex/sessions", 3, &|_| true);
    all
}

/// What the user wrote, of a line of a conversation.
fn written(n: &crate::json::Node) -> Option<String> {
    let role = [n.say("message.role"), n.say("payload.role")].concat();
    if role != "user" || n.say("isMeta") == "true" || n.say("isSidechain") == "true" || !matches!(n.say("type").as_str(), "user" | "response_item") {
        return None;
    }
    let m = n.get("message").or_else(|| n.get("payload"))?;
    let part = |c: &crate::json::Node| c.text();
    let mut text = m.get("content").map(part).unwrap_or_default();
    if text.is_empty() {
        text = m.get("content").or_else(|| m.get("parts")).map(|c| c.items().iter().map(|p| p.say("text")).filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ")).unwrap_or_default();
    }
    let text = super::tidy(&text).split_whitespace().collect::<Vec<_>>().join(" ");
    // (what the program itself puts there: orders, reminders, the environment)
    (!text.is_empty() && !text.starts_with('<') && !text.starts_with("Caveat:") && !text.starts_with("# AGENTS.md")).then(|| text.chars().take(300).collect())
}

fn read(agent: &'static str, path: &Path, at: u64) -> Option<Chat> {
    let mut chat = Chat { agent, id: String::new(), cwd: String::new(), title: String::new(), last: String::new(), at, path: path.to_path_buf() };
    let mut head = Vec::new();
    std::fs::File::open(path).ok()?.take(256 << 10).read_to_end(&mut head).ok()?;
    let head = String::from_utf8_lossy(&head).into_owned();
    let mut first = String::new();
    for n in head.lines().take(200).filter(|l| l.len() < 200_000).filter_map(crate::json::parse) {
        if chat.id.is_empty() {
            chat.id = [n.say("sessionId"), n.say("payload.id")].concat();
        }
        if chat.cwd.is_empty() {
            chat.cwd = [n.say("cwd"), n.say("payload.cwd")].concat();
        }
        if first.is_empty() {
            first = written(&n).unwrap_or_default();
        }
        if !first.is_empty() && !chat.cwd.is_empty() && !chat.id.is_empty() {
            break;
        }
    }
    for l in super::live::tail(path, 128 << 10).lines().rev() {
        let (title, said) = (l.contains("\"aiTitle\"") || l.contains("\"customTitle\""), l.contains("\"user\""));
        if chat.title.is_empty() && title {
            chat.title = crate::json::parse(l).map(|n| super::tidy(&[n.say("customTitle"), n.say("aiTitle")].concat())).unwrap_or_default();
        } else if chat.last.is_empty() && said {
            chat.last = crate::json::parse(l).and_then(|n| written(&n)).unwrap_or_default();
        }
        if !chat.title.is_empty() && !chat.last.is_empty() {
            break;
        }
    }
    if chat.title.is_empty() {
        chat.title = first.clone();
    }
    // (one where nobody said anything is not one)
    let fine = |id: &str| !id.is_empty() && !id.starts_with('-') && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    (fine(&chat.id) && !chat.title.is_empty()).then_some(chat)
}

pub fn list(home: &Path) -> Vec<Chat> {
    let mut all: Vec<(u64, &'static str, PathBuf)> = files(home)
        .into_iter()
        .map(|(a, p)| (std::fs::metadata(&p).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs()), a, p))
        .collect();
    all.sort_by_key(|a| std::cmp::Reverse(a.0));
    all.truncate(MOST);
    all.iter().filter_map(|(at, a, p)| read(a, p, *at)).collect()
}

/// The command that goes on with one, in its directory.
pub fn go_on(agent: &str, id: &str, cwd: &str) -> String {
    let again = match agent {
        "codex" => format!("codex resume {id}"),
        a => format!("{a} --resume {id}"),
    };
    if cwd.is_empty() { again } else { format!("cd {} && {again}", crate::executor::shell_quote(cwd)) }
}

/// Which conversations have all these words in them.
fn with_inside(home: &Path, words: &str) -> HashSet<String> {
    let words: Vec<String> = words.to_lowercase().split_whitespace().map(str::to_string).collect();
    let mut found = HashSet::new();
    for (agent, path) in files(home) {
        let Ok(f) = std::fs::File::open(&path) else { continue };
        let mut left = words.clone();
        // (what was said, not what the programs printed: those lines are long)
        for l in std::io::BufReader::new(f).lines().map_while(Result::ok).filter(|l| l.contains("\"user\"") || l.contains("\"assistant\"") || l.contains("\"response_item\"")) {
            let l = l.to_lowercase();
            left.retain(|w| !l.contains(w.as_str()));
            if left.is_empty() {
                found.insert(format!("{agent}|{}", path.display()));
                break;
            }
        }
    }
    found
}

pub fn board(home: PathBuf, here: &str) -> crate::board::Board {
    use crate::board::{ago, cell, short_dir, Board, Do, Item, Outcome};
    use crossterm::event::KeyCode;
    let (h, own) = (home.clone(), here.to_string());
    let load = move || {
        let th = crate::theme::colors();
        let mut all = list(&h);
        // those of this directory first
        all.sort_by_key(|c| c.cwd != own);
        all.into_iter()
            .map(|c| Item {
                id: format!("{}|{}", c.agent, c.path.display()),
                cells: vec![cell(c.agent, None), cell(short_dir(&c.cwd), Some(if c.cwd == own { th.success } else { th.path })), cell(c.title, None)],
                right: ago(c.at),
                more: vec![format!("last: {}", c.last), c.id],
            })
            .collect()
    };
    Board {
        title: "conversations".into(),
        keys: vec![("⏎", "go on with it"), ("c", "go to its directory")],
        empty: "claude, qwen and codex have kept no conversation here".into(),
        load: std::sync::Arc::new(load),
        act: Box::new(|k, i| {
            let Some((agent, path)) = i.id.split_once('|') else { return Do::Nothing };
            let agent = super::agent(agent).map_or("", |a| a.name);
            let Some(c) = read(agent, Path::new(path), 0) else { return Do::Fail("it is gone".into()) };
            let there = Path::new(&c.cwd).is_dir();
            match k {
                KeyCode::Enter | KeyCode::Char('c') if !there => Do::Fail(format!("{} is not there any more", c.cwd)),
                KeyCode::Enter => Do::Leave(Outcome::Run(go_on(c.agent, &c.id, &c.cwd))),
                KeyCode::Char('c') => Do::Leave(Outcome::Run(format!("cd {}", crate::executor::shell_quote(&c.cwd)))),
                _ => Do::Nothing,
            }
        }),
        every: std::time::Duration::ZERO,
        deep: Some(std::sync::Arc::new(move |w| with_inside(&home, w))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_conversations_are_found_and_gone_on_with() {
        let home = std::env::temp_dir().join(format!("brash-chats-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let put = |p: &str, t: &str| {
            let p = home.join(p);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, t).unwrap();
        };
        put(".claude/projects/-w/1.jsonl", "{\"type\":\"mode\",\"sessionId\":\"ab-1\"}\n{\"type\":\"user\",\"cwd\":\"/w x\",\"sessionId\":\"ab-1\",\"message\":{\"role\":\"user\",\"content\":\"<command>x</command>\"}}\n{\"type\":\"user\",\"cwd\":\"/w x\",\"message\":{\"role\":\"user\",\"content\":[{\"type\":\"text\",\"text\":\"fix the\\nlogin\"}]}}\n{\"type\":\"assistant\",\"message\":{\"role\":\"assistant\",\"content\":[{\"type\":\"text\",\"text\":\"The Zebra is done\"}]}}\n{\"type\":\"ai-title\",\"aiTitle\":\"Login page\"}\n");
        put(".claude/projects/-w/sub/agents/2.jsonl", "{\"sessionId\":\"no\"}");
        put(".qwen/projects/-w/chats/3.jsonl", "{\"type\":\"user\",\"sessionId\":\"q-3\",\"cwd\":\"/w\",\"message\":{\"role\":\"user\",\"parts\":[{\"text\":\"hola\"}]}}\n");
        put(".claude/projects/-w/bad.jsonl", "{\"type\":\"user\",\"sessionId\":\"$(rm)\",\"message\":{\"role\":\"user\",\"content\":\"x\"}}\n");
        put(".codex/sessions/2026/12/22/r.jsonl", "{\"type\":\"session_meta\",\"payload\":{\"id\":\"c-9\",\"cwd\":\"/c\"}}\n{\"type\":\"response_item\",\"payload\":{\"role\":\"user\",\"content\":[{\"type\":\"input_text\",\"text\":\"port it\"}]}}\n");
        let mut all = list(&home);
        all.sort_by_key(|c| c.agent);
        let said: Vec<_> = all.iter().map(|c| (c.agent, c.id.as_str(), c.title.as_str(), c.last.as_str())).collect();
        assert_eq!(said, [("claude", "ab-1", "Login page", "fix the login"), ("codex", "c-9", "port it", "port it"), ("qwen", "q-3", "hola", "hola")]);
        assert_eq!(go_on(all[0].agent, &all[0].id, &all[0].cwd), "cd '/w x' && claude --resume ab-1");
        assert_eq!(go_on("codex", "c-9", ""), "codex resume c-9");
        let f = with_inside(&home, "zebra done");
        assert!(f.len() == 1 && f.iter().next().unwrap().ends_with("1.jsonl"));
        let _ = std::fs::remove_dir_all(&home);
    }
}

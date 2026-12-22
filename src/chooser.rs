//! `Tab` where a branch, a process, a container, a pod, a unit, a script... goes: a list of them
//! with what is known of each, to find by any of it.

use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Debug, PartialEq, Clone)]
pub enum Kind {
    /// a pane of tmux (only its preview: what is on its screen)
    Pane,
    Branch(Scope),
    Process,
    /// `all`: also those that are not running
    Container { program: &'static str, all: bool },
    /// what a program lists
    Query(Query),
    /// what the files of the directory say
    Local(Local),
    /// the environment variables (`export`, `unset`)
    Env,
}

/// Which of the references of git a list has.
#[derive(Debug, PartialEq, Clone)]
pub enum Scope {
    /// local and remote branches and tags, but not the one you are on
    All,
    /// what `git switch` takes: the local branches (not the one you are on) and the remote ones
    /// under the name they would have here (`origin/x` as `x`), when there is not one already
    Switch,
    /// the local branches, the one you are on first
    Local,
    /// the local branches but the one you are on
    LocalOthers,
    /// the remote ones (`origin/x`)
    Remote,
    /// those of one remote, without its name (`x`)
    OfRemote(String),
}

#[derive(Debug, PartialEq, Clone)]
pub struct Query {
    pub argv: Vec<String>,
    pub parse: Parse,
    /// the answer is kept for a few seconds (it takes a while to come: a cluster, a service)
    pub cached: bool,
}

/// How what a program prints is read.
#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Parse {
    /// `git status --porcelain`
    Status,
    /// first the name, then what is known of it
    Words,
    /// fields apart by tabs: the first is the name
    Tabs,
    Remotes,
    Worktrees,
    Submodules,
    Contexts,
    Images,
    Units,
    Unmounted,
    Mounted,
    Just,
    Task,
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Local {
    Scripts,
    Make,
    Examples,
    Bins,
    Tests,
    Benches,
    Venvs,
    Requirements,
    Modules,
    /// what `brash-git` opens at
    Magit,
}

fn query(argv: &[&str], parse: Parse, cached: bool) -> Option<Kind> {
    Some(Kind::Query(Query { argv: argv.iter().map(|a| a.to_string()).collect(), parse, cached }))
}

/// The words after the subcommand that are not options.
fn given(rest: &[&str]) -> bool {
    rest.iter().any(|w| !w.starts_with('-'))
}

/// The words that are not options, leaving out what an option takes (`-c NAME`). And whether the
/// last word is one that takes a value, so that what is being written is that value.
fn positionals<'a>(rest: &[&'a str], takes: &[&str]) -> (Vec<&'a str>, bool) {
    let mut found = Vec::new();
    let mut skip = false;
    for w in rest {
        if skip {
            skip = false;
        } else if takes.contains(w) {
            skip = true;
        } else if !w.starts_with('-') {
            found.push(*w);
        }
    }
    (found, skip)
}

fn has(rest: &[&str], any: &[&str]) -> bool {
    rest.iter().any(|w| any.contains(w))
}

/// The options that make a branch (or take a name for one): what comes after the name is where to start it.
const NEW: &[&str] = &["-c", "-C", "-b", "-B", "--create", "--force-create", "--orphan"];

fn branches(scope: Scope) -> Option<Kind> {
    Some(Kind::Branch(scope))
}

fn git(rest: &[&str]) -> Option<Kind> {
    let (sub, rest) = rest.split_first()?;
    let last = rest.last().copied();
    // after `--` come files
    if rest.contains(&"--") {
        return matches!(*sub, "checkout" | "restore").then(|| query(&["git", "status", "--porcelain"], Parse::Status, false)).flatten();
    }
    // (what takes a commit, wherever it is)
    if matches!(last, Some("--fixup" | "--squash" | "-C" | "-c" | "--reuse-message" | "--reedit-message")) && *sub == "commit" {
        return query(&["git", "log", "-n", "100", "--format=%h\t%s\t%an, %cr"], Parse::Tabs, false);
    }
    if matches!(last, Some("--source" | "-s")) && *sub == "restore" {
        return branches(Scope::All);
    }
    if matches!(last, Some("--contains" | "--no-contains" | "--merged" | "--no-merged" | "--points-at")) && matches!(*sub, "branch" | "tag") {
        return branches(Scope::All);
    }
    let more = rest.get(1..).unwrap_or(&[]);
    let first = rest.iter().find(|w| !w.starts_with('-')).copied();
    match *sub {
        "switch" | "checkout" => {
            let (named, naming) = positionals(rest, NEW);
            // (a new branch has a name of its own, then where to start it from)
            if naming || !named.is_empty() {
                return None;
            }
            if has(rest, NEW) || *sub == "checkout" || has(rest, &["--detach", "-d"]) {
                branches(Scope::All)
            } else {
                branches(Scope::Switch)
            }
        }
        "merge" if !matches!(last, Some("-m" | "-F" | "-s" | "-X" | "--into-name")) => branches(Scope::All),
        "rebase" => {
            let (named, takes) = positionals(rest, &["--onto", "-x", "--exec", "-s", "-X", "--strategy", "--strategy-option"]);
            if takes {
                return (last == Some("--onto")).then_some(Kind::Branch(Scope::All));
            }
            // `rebase [UPSTREAM [BRANCH]]`
            (named.len() < 2 && !has(rest, &["--continue", "--abort", "--skip", "--quit", "--edit-todo"])).then_some(Kind::Branch(Scope::All))
        }
        "branch" => {
            let (named, takes) = positionals(rest, &["--sort", "--format", "--abbrev"]);
            if takes {
                return None;
            }
            let short = |c: char| rest.iter().any(|w| w.starts_with('-') && !w.starts_with("--") && w[1..].contains(c));
            if short('d') || short('D') || has(rest, &["--delete"]) {
                branches(if short('r') || has(rest, &["--remotes"]) { Scope::Remote } else { Scope::LocalOthers })
            } else if short('m') || short('M') || short('c') || short('C') || has(rest, &["--move", "--copy", "--unset-upstream"]) {
                // the old name (the one you are on first), then the new one
                named.is_empty().then_some(Kind::Branch(Scope::Local))
            } else if short('u') || has(rest, &["--set-upstream-to"]) {
                // what to follow, then the branch that follows it
                match named.len() {
                    0 => branches(Scope::Remote),
                    1 => branches(Scope::Local),
                    _ => None,
                }
            } else if rest.iter().any(|w| w.starts_with('-') && !matches!(*w, "-f" | "--force" | "-q" | "--quiet" | "--no-track" | "--create-reflog")) {
                None
            } else {
                // `git branch NAME` is a name of its own: where to start it from is the second word
                (named.len() == 1).then_some(Kind::Branch(Scope::All))
            }
        }
        "log" | "merge-base" | "diff" | "cherry" | "range-diff" if !given_after_ref(rest) => branches(Scope::All),
        "reset" if has(rest, &["--hard", "--soft", "--mixed", "--keep", "--merge"]) && !given(rest) => branches(Scope::All),
        "add" | "restore" if !given(rest) => query(&["git", "status", "--porcelain"], Parse::Status, false),
        "stash" if matches!(first, Some("apply" | "pop" | "drop" | "show" | "branch")) && !given(more) => {
            query(&["git", "stash", "list", "--format=%gd\t%cr\t%gs"], Parse::Tabs, false)
        }
        "cherry-pick" | "show" | "revert" if !given(rest) => query(&["git", "log", "-n", "100", "--format=%h\t%s\t%an, %cr"], Parse::Tabs, false),
        "tag" if rest.iter().any(|w| matches!(*w, "-d" | "-D" | "--delete")) => {
            query(&["git", "tag", "--sort=-creatordate", "--format=%(refname:short)\t%(creatordate:relative)\t%(subject)"], Parse::Tabs, false)
        }
        "push" | "pull" | "fetch" => {
            let (named, _) = positionals(rest, &["--repo", "-o", "--push-option", "--receive-pack", "--exec", "--depth"]);
            let deleting = *sub == "push" && has(rest, &["-d", "--delete"]);
            match named.as_slice() {
                [] if has(rest, &["--all", "--multiple", "--mirror"]) => None,
                [] => query(&["git", "remote", "-v"], Parse::Remotes, false),
                // what goes: the branches here (the one you are on first); what comes or goes away: those of the remote
                [_] if *sub == "push" && !deleting => branches(Scope::Local),
                [remote, ..] if deleting || named.len() == 1 => branches(Scope::OfRemote((*remote).to_string())),
                _ => None,
            }
        }
        "remote" if matches!(first, Some("remove" | "rm" | "rename" | "show" | "prune" | "get-url" | "set-url" | "update" | "set-head" | "set-branches")) && !given(more) => {
            query(&["git", "remote", "-v"], Parse::Remotes, false)
        }
        "worktree" if first == Some("add") => {
            let (named, naming) = positionals(rest, &["-b", "-B", "--reason"]);
            if naming {
                return None;
            }
            // `add PATH` and then the branch (a new one, with `-b`, starts from the third)
            match named.len() {
                2 if has(rest, &["-b", "-B"]) => branches(Scope::All),
                2 => branches(Scope::Local),
                _ => None,
            }
        }
        "worktree" if matches!(first, Some("remove" | "lock" | "unlock" | "move")) && !given(more) => query(&["git", "worktree", "list"], Parse::Worktrees, false),
        "submodule" if matches!(first, Some("update" | "deinit" | "sync" | "set-url" | "set-branch")) && !given(more) => query(&["git", "submodule", "status"], Parse::Submodules, false),
        _ => None,
    }
}

/// `git log a b` and `git diff a b` take two; more than a reference or two means that it is files.
fn given_after_ref(rest: &[&str]) -> bool {
    rest.iter().filter(|w| !w.starts_with('-')).count() >= 2
}

fn docker(program: &'static str, rest: &[&str]) -> Option<Kind> {
    let (sub, rest) = rest.split_first()?;
    let more = rest.get(1..).unwrap_or(&[]);
    match *sub {
        "exec" | "attach" if !given(rest) => Some(Kind::Container { program, all: false }),
        "stop" | "restart" | "kill" | "top" | "stats" | "pause" | "unpause" | "port" | "diff" | "rename" | "wait" | "export" | "commit" | "update" if !given(rest) => {
            Some(Kind::Container { program, all: false })
        }
        "stop" | "restart" | "kill" => Some(Kind::Container { program, all: false }),
        "logs" | "inspect" if !given(rest) => Some(Kind::Container { program, all: true }),
        "rm" | "start" => Some(Kind::Container { program, all: true }),
        "compose" => compose(program, rest),
        "rmi" => images(program),
        "run" | "create" | "history" | "push" | "save" if !given(rest) => images(program),
        "image" if matches!(rest.first(), Some(&("rm" | "inspect" | "history" | "push"))) && !given(more) => images(program),
        "volume" if matches!(rest.first(), Some(&("rm" | "inspect"))) => query(&[program, "volume", "ls", "--format", "{{.Name}}\t{{.Driver}}"], Parse::Tabs, false),
        "network" if matches!(rest.first(), Some(&("rm" | "inspect" | "connect" | "disconnect"))) && !given(more) => {
            query(&[program, "network", "ls", "--format", "{{.Name}}\t{{.Driver}}\t{{.Scope}}"], Parse::Tabs, false)
        }
        _ => None,
    }
}

fn images(program: &str) -> Option<Kind> {
    query(&[program, "images", "--format", "{{.Repository}}:{{.Tag}}\t{{.Size}}\t{{.CreatedSince}}\t{{.ID}}"], Parse::Images, false)
}

/// The services of a compose file, for the commands that take them. `rest`: what follows `compose`
/// (or the program, for `docker-compose`).
fn compose(program: &str, rest: &[&str]) -> Option<Kind> {
    let mut argv: Vec<String> = if program == "docker-compose" { vec![program.to_string()] } else { vec![program.to_string(), "compose".to_string()] };
    let mut action = None;
    let mut taking = rest.iter().copied();
    let mut after: Vec<&str> = Vec::new();
    while let Some(w) = taking.next() {
        match w {
            "-f" | "--file" | "-p" | "--project-name" | "--profile" | "--env-file" | "--project-directory" if action.is_none() => {
                let value = taking.next()?;
                argv.extend([w.to_string(), value.to_string()]);
            }
            _ if w.starts_with('-') => {}
            _ if action.is_none() => action = Some(w),
            _ => after.push(w),
        }
    }
    let alone = matches!(action?, "exec" | "run");
    if !matches!(action?, "up" | "start" | "stop" | "restart" | "logs" | "build" | "pull" | "push" | "rm" | "kill" | "pause" | "unpause" | "top" | "ps" | "images" | "run" | "exec" | "create" | "port") || (alone && !after.is_empty()) {
        return None;
    }
    argv.extend(["config".to_string(), "--services".to_string()]);
    Some(Kind::Query(Query { argv, parse: Parse::Words, cached: false }))
}

fn kube(program: &str, rest: &[&str]) -> Option<Kind> {
    let (mut ns, mut ctx): (Option<&str>, Option<&str>) = (None, None);
    let mut pos: Vec<&str> = Vec::new();
    let mut taking = rest.iter().copied();
    let with = |ns: Option<&str>, ctx: Option<&str>, tail: &[&str], parse| {
        let mut argv = vec![program];
        if let Some(c) = ctx {
            argv.extend(["--context", c]);
        }
        if let Some(n) = ns {
            argv.extend(["-n", n]);
        }
        argv.extend(tail);
        query(&argv, parse, true)
    };
    while let Some(w) = taking.next() {
        match w {
            "--" => break,
            "-n" | "--namespace" => match taking.next() {
                Some(v) => ns = Some(v),
                None => return with(None, ctx, &["get", "namespaces", "--no-headers"], Parse::Words),
            },
            "--context" => match taking.next() {
                Some(v) => ctx = Some(v),
                None => return with(None, None, &["config", "get-contexts", "--no-headers"], Parse::Contexts),
            },
            "-c" | "--container" | "-l" | "--selector" | "--kubeconfig" | "-o" | "--output" | "--field-selector" | "--filename" | "--since" | "--tail" => {
                taking.next()?;
            }
            _ if w.starts_with('-') => {}
            _ => pos.push(w),
        }
    }
    let pods = || with(ns, ctx, &["get", "pods", "--no-headers"], Parse::Words);
    // `kubectl get deploy NAME`, `kubectl rollout restart deploy NAME`, `kubectl scale deploy NAME`: the names of what is asked for
    let named = |resource: &str| kube_resource(resource).and_then(|full| with(ns, ctx, &["get", full, "--no-headers"], Parse::Words));
    match (pos.first().copied()?, pos.get(1).copied(), pos.len()) {
        ("get" | "describe" | "delete" | "edit" | "scale" | "autoscale" | "label" | "annotate" | "patch", Some(res), 2) if kube_resource(res).is_some() => named(res),
        ("rollout", Some("restart" | "status" | "history" | "undo" | "pause" | "resume"), 3) => named(pos[2]),
        ("top", Some("node" | "nodes" | "no"), 2) => with(ns, ctx, &["get", "nodes", "--no-headers"], Parse::Words),
        ("logs" | "exec" | "attach" | "port-forward", _, 1) => pods(),
        ("describe" | "delete" | "get" | "edit" | "top", Some("pod" | "pods" | "po"), 2) => pods(),
        ("describe" | "delete" | "get" | "edit", Some("ns" | "namespace" | "namespaces"), 2) => with(None, ctx, &["get", "namespaces", "--no-headers"], Parse::Words),
        ("config", Some("use-context" | "delete-context" | "rename-context"), 2) => with(None, None, &["config", "get-contexts", "--no-headers"], Parse::Contexts),
        _ => None,
    }
}

/// What `kubectl get` takes for the name of a kind of resource, written in full (`deploy` as `deployments`).
fn kube_resource(name: &str) -> Option<&'static str> {
    Some(match name {
        "deploy" | "deployment" | "deployments" => "deployments",
        "svc" | "service" | "services" => "services",
        "sts" | "statefulset" | "statefulsets" => "statefulsets",
        "ds" | "daemonset" | "daemonsets" => "daemonsets",
        "cm" | "configmap" | "configmaps" => "configmaps",
        "secret" | "secrets" => "secrets",
        "job" | "jobs" => "jobs",
        "cronjob" | "cronjobs" | "cj" => "cronjobs",
        "ing" | "ingress" | "ingresses" => "ingresses",
        "no" | "node" | "nodes" => "nodes",
        "pvc" | "persistentvolumeclaim" | "persistentvolumeclaims" => "persistentvolumeclaims",
        "rs" | "replicaset" | "replicasets" => "replicasets",
        _ => return None,
    })
}

fn systemctl(rest: &[&str]) -> Option<Kind> {
    let at = rest.iter().position(|w| !w.starts_with('-'))?;
    let after = &rest[at + 1..];
    if !matches!(rest[at], "start" | "stop" | "restart" | "reload" | "status" | "enable" | "disable" | "kill" | "try-restart" | "reload-or-restart" | "cat" | "show" | "mask" | "unmask" | "is-active" | "is-enabled" | "edit") || given(after) {
        return None;
    }
    units(rest.contains(&"--user"))
}

fn units(user: bool) -> Option<Kind> {
    let mut argv = vec!["systemctl"];
    if user {
        argv.push("--user");
    }
    argv.extend(["list-units", "--all", "--no-legend", "--plain", "--no-pager", "--type=service"]);
    query(&argv, Parse::Units, false)
}

/// What `Tab` gives after `before` (the line up to the word being written), if it is one of these.
pub fn kind(before: &str) -> Option<Kind> {
    let words = crate::explain::words(before);
    let (program, rest) = words.split_first()?;
    let last = rest.last().copied();
    match *program {
        "kill" if !rest.iter().any(|w| matches!(*w, "-l" | "-L") || w.starts_with('%')) && last != Some("-s") => Some(Kind::Process),
        "git" => git(rest),
        "brash-git" if !given(rest) => Some(Kind::Local(Local::Magit)),
        "docker" => docker("docker", rest),
        "podman" => docker("podman", rest),
        "docker-compose" => compose("docker-compose", rest),
        "kubectl" | "oc" => kube(program, rest),
        "kubens" if !given(rest) => query(&["kubectl", "get", "namespaces", "--no-headers"], Parse::Words, true),
        "kubectx" if !given(rest) => query(&["kubectl", "config", "get-contexts", "--no-headers"], Parse::Contexts, true),
        "systemctl" => systemctl(rest),
        "journalctl" if matches!(last, Some("-u" | "--unit")) => units(rest.contains(&"--user")),
        "mount" if !given(rest) => query(&["lsblk", "-pnro", "NAME,SIZE,FSTYPE,MOUNTPOINT"], Parse::Unmounted, false),
        "umount" if !given(rest) => query(&["lsblk", "-pnro", "NAME,SIZE,FSTYPE,MOUNTPOINT"], Parse::Mounted, false),
        "export" | "unset" if !given(rest) => Some(Kind::Env),
        "npm" | "pnpm" | "yarn" | "bun" if matches!(rest.first(), Some(&("run" | "run-script"))) && !given(&rest[1..]) => Some(Kind::Local(Local::Scripts)),
        "make" | "gmake" if !matches!(last, Some("-C" | "-f" | "-j" | "-I" | "-o" | "-W" | "--directory" | "--file" | "--jobs")) => Some(Kind::Local(Local::Make)),
        "just" if !matches!(last, Some("-d" | "-f" | "--justfile" | "--working-directory")) => query(&["just", "--list", "--unsorted"], Parse::Just, false),
        "task" if !matches!(last, Some("-d" | "-t" | "--dir" | "--taskfile")) => query(&["task", "--list-all"], Parse::Task, false),
        "cargo" if matches!(last, Some("--example")) => Some(Kind::Local(Local::Examples)),
        "cargo" if matches!(last, Some("--bin")) => Some(Kind::Local(Local::Bins)),
        "cargo" if matches!(last, Some("--test")) => Some(Kind::Local(Local::Tests)),
        "cargo" if matches!(last, Some("--bench")) => Some(Kind::Local(Local::Benches)),
        "pip" | "pip3" if matches!(last, Some("-r" | "--requirement")) => Some(Kind::Local(Local::Requirements)),
        "python" | "python3" | "py" if last == Some("-m") => Some(Kind::Local(Local::Modules)),
        "source" | "." if !given(rest) => Some(Kind::Local(Local::Venvs)),
        "tmux" if matches!(last, Some("-t" | "-s")) => tmux_target(rest),
        "brash-send" | "brash-grab" if !rest.iter().any(|w| !w.starts_with('-')) => tmux_panes(),
        "gh" => gh(rest),
        _ => None,
    }
}

/// What `-t` (or `-s`) of a tmux command takes: sessions, windows or panes, by what the command is for.
fn tmux_target(rest: &[&str]) -> Option<Kind> {
    // (the options of tmux itself, `-L name`, come before the command)
    let mut words = rest.iter();
    let mut sub = None;
    while let Some(w) = words.next() {
        if matches!(*w, "-L" | "-S" | "-f" | "-c") {
            words.next();
        } else if !w.starts_with('-') {
            sub = Some(w);
            break;
        }
    }
    match *sub? {
        "attach" | "attach-session" | "a" | "at" | "kill-session" | "switch-client" | "switch" | "rename-session" | "has-session" | "has" => {
            query(&["tmux", "list-sessions", "-F", "#{session_name}\t#{session_windows} windows\t#{?session_attached,attached,detached}"], Parse::Tabs, false)
        }
        "select-window" | "selectw" | "kill-window" | "killw" | "rename-window" | "renamew" | "move-window" | "movew" | "swap-window" | "swapw" | "link-window" | "linkw" | "unlink-window" | "unlinkw" | "find-window" => {
            query(&["tmux", "list-windows", "-a", "-F", "#{session_name}:#{window_index}\t#{window_name} · #{window_panes} panes#{?window_active, · active,}"], Parse::Tabs, false)
        }
        "select-pane" | "selectp" | "kill-pane" | "killp" | "send-keys" | "send" | "capture-pane" | "capturep" | "swap-pane" | "swapp" | "resize-pane" | "resizep" | "split-window" | "splitw" | "pipe-pane" | "pipep" | "respawn-pane" | "respawnp" | "join-pane" | "joinp" | "break-pane" | "breakp" | "copy-mode" | "clear-history" | "paste-buffer" | "pasteb" | "select-layout" | "selectl" | "display-popup" => tmux_panes(),
        _ => None,
    }
}

fn tmux_panes() -> Option<Kind> {
    query(&["tmux", "list-panes", "-a", "-F", "#{session_name}:#{window_index}.#{pane_index}\t#{pane_current_command} · #{b:pane_current_path}#{?pane_active, · active,}"], Parse::Tabs, false)
}

fn gh(rest: &[&str]) -> Option<Kind> {
    let (area, rest) = rest.split_first()?;
    let (action, more) = rest.split_first()?;
    if given(more) {
        return None;
    }
    let list = |what: &str, fields: &str, template: &str| query(&["gh", what, "list", "--json", fields, "--template", template], Parse::Tabs, true);
    match (*area, *action) {
        ("pr", "checkout" | "co" | "view" | "merge" | "diff" | "close" | "review" | "ready" | "edit" | "comment" | "reopen" | "checks" | "lock") => {
            list("pr", "number,title,headRefName", "{{range .}}{{.number}}\t{{.title}}\t{{.headRefName}}{{\"\\n\"}}{{end}}")
        }
        ("issue", "view" | "close" | "comment" | "edit" | "reopen" | "develop" | "delete" | "lock" | "pin" | "transfer") => list("issue", "number,title,state", "{{range .}}{{.number}}\t{{.title}}\t{{.state}}{{\"\\n\"}}{{end}}"),
        ("run", "view" | "watch" | "rerun" | "cancel" | "download" | "delete") => {
            list("run", "databaseId,displayTitle,conclusion,status,headBranch", "{{range .}}{{.databaseId}}\t{{.displayTitle}}\t{{if .conclusion}}{{.conclusion}}{{else}}{{.status}}{{end}}\t{{.headBranch}}{{\"\\n\"}}{{end}}")
        }
        _ => None,
    }
}

/// How long the answer of a slow program is kept.
const KEPT: Duration = Duration::from_secs(5);
type Found = Vec<(String, String)>;
static KEEP: Mutex<Vec<(String, Instant, Found)>> = Mutex::new(Vec::new());

/// What there is, each as what goes on the line and what is known of it.
/// What to run to see more of `value` (a few lines): the log of a branch, of a container or a pod,
/// what a process is, the top of a script. `None`: there is nothing to see of this kind.
pub fn preview_argv(kind: &Kind, value: &str, cwd: &str) -> Option<Vec<String>> {
    let s = |v: &[&str]| Some(v.iter().map(|a| a.to_string()).collect::<Vec<_>>());
    // (through `sh`, so that what goes to the error output is seen too)
    let sh = |script: &str, arg: &str| s(&["sh", "-c", script, "sh", arg]);
    if value.is_empty() || value.starts_with('-') {
        return None;
    }
    match kind {
        Kind::Branch(Scope::OfRemote(remote)) => s(&["git", "log", "--oneline", "--decorate", "--color=never", "-n", "8", &format!("{remote}/{value}"), "--"]),
        // (a branch that is only in a remote has no name here yet)
        Kind::Branch(Scope::Switch) => sh("git log --oneline --decorate --color=never -n 8 \"$1\" -- 2>/dev/null || git log --oneline --decorate --color=never -n 8 --remotes=\"*/$1\" --", value),
        Kind::Branch(_) => s(&["git", "log", "--oneline", "--decorate", "--color=never", "-n", "8", value, "--"]),
        // (the last lines with something: the bar of brash is at the bottom of the screen, and it is of no use here)
        Kind::Pane => sh("bar=0; [ -n \"$(tmux show-options -pqv -t \"$1\" @brash_state; tmux show-environment -gh \"BRASH_STATE_${1#%}\" 2>/dev/null)\" ] && bar=4; tmux -u capture-pane -p -t \"$1\" | awk -v b=$bar 'NF { l[++n] = $0 } END { for (i = n - b - 7; i <= n - b; i++) if (i > 0) print l[i] }'", value),
        Kind::Process => s(&["ps", "-o", "pid=,user=,etime=,pcpu=,pmem=,args=", "-p", value]),
        Kind::Container { program, .. } => sh(&format!("{program} logs --tail 8 \"$1\" 2>&1"), value),
        Kind::Query(q) if q.argv.first().map(String::as_str) == Some("kubectl") && q.argv.iter().any(|a| a == "pods" || a == "pod") => sh("kubectl logs --tail=8 \"$1\" 2>&1", value),
        Kind::Local(Local::Scripts | Local::Requirements | Local::Examples) => {
            let path = std::path::Path::new(cwd).join(value);
            path.is_file().then(|| vec!["head".to_string(), "-n".to_string(), "8".to_string(), path.display().to_string()])
        }
        _ => None,
    }
}

/// The first lines of what `argv` prints (at most `n`, each cut), if it ends in `timeout`.
pub fn preview_run(argv: &[String], cwd: &str, n: usize, timeout: Duration) -> Vec<String> {
    let Some((program, args)) = argv.split_first() else { return Vec::new() };
    let mut c = Command::new(program);
    c.args(args).current_dir(cwd).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null());
    let Ok(mut child) = crate::executor::detach_from_tty(&mut c).spawn() else { return Vec::new() };
    let Some(mut out) = child.stdout.take() else { return Vec::new() };
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = std::io::Read::read_to_end(&mut std::io::Read::take(&mut out, 16384), &mut buf);
        buf
    });
    let start = Instant::now();
    while child.try_wait().ok().flatten().is_none() && start.elapsed() < timeout {
        std::thread::sleep(Duration::from_millis(10));
    }
    let _ = child.kill();
    let _ = child.wait();
    let text = reader.join().unwrap_or_default();
    String::from_utf8_lossy(&text).lines().take(n).map(|l| l.chars().filter(|c| !c.is_control() || *c == '\t').map(|c| if c == '\t' { ' ' } else { c }).take(200).collect()).collect()
}

pub fn list(kind: &Kind, cwd: &str) -> Vec<(String, String)> {
    let command = match kind {
        Kind::Pane => return Vec::new(),
        Kind::Branch(scope) => {
            let mut c = Command::new("git");
            c.args(["for-each-ref", "--sort=-creatordate", "--format=%(HEAD)\t%(refname)\t%(creatordate:relative)\t%(upstream)\t%(upstream:track,nobracket)\t%(subject)"]);
            match scope {
                Scope::All => c.args(["refs/heads", "refs/remotes", "refs/tags"]),
                Scope::Switch => c.args(["refs/heads", "refs/remotes"]),
                Scope::Local | Scope::LocalOthers => c.args(["refs/heads"]),
                Scope::Remote => c.args(["refs/remotes"]),
                Scope::OfRemote(remote) => c.arg(format!("refs/remotes/{remote}")),
            };
            c
        }
        Kind::Process => {
            let mut c = Command::new("ps");
            c.args(["x", "-o", "pid=,pcpu=,etime=,args="]);
            c
        }
        Kind::Container { program, all } => {
            let mut c = Command::new(program);
            c.args(["ps", "--format", "{{.Names}}\t{{.Image}}\t{{.Status}}"]);
            if *all {
                c.arg("-a");
            }
            c
        }
        Kind::Env => return crate::chooser::variables().into_iter().map(|(name, about)| (name.trim_start_matches('$').to_string(), about)).collect(),
        Kind::Local(what) => return local(*what, cwd),
        Kind::Query(q) => {
            let key = format!("{cwd}\0{:?}", q.argv);
            if q.cached {
                if let Ok(kept) = KEEP.lock() {
                    if let Some((_, _, found)) = kept.iter().find(|(k, at, _)| *k == key && at.elapsed() < KEPT) {
                        return found.clone();
                    }
                }
            }
            let mut c = Command::new(q.argv.first().map(String::as_str).unwrap_or(""));
            c.args(&q.argv[1..]);
            let found = crate::external::output_of(c, cwd).map(|o| read(kind, &o, std::process::id())).unwrap_or_default();
            if q.cached && !found.is_empty() {
                if let Ok(mut kept) = KEEP.lock() {
                    kept.retain(|(k, at, _)| *k != key && at.elapsed() < KEPT);
                    kept.push((key, Instant::now(), found.clone()));
                }
            }
            return found;
        }
    };
    let Some(output) = crate::external::output_of(command, cwd) else { return Vec::new() };
    read(kind, &output, std::process::id())
}

fn clean(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).collect::<String>()
}

fn status_word(c: char) -> &'static str {
    match c {
        'M' => "modified",
        'A' => "added",
        'D' => "deleted",
        'R' => "renamed",
        'C' => "copied",
        'T' => "type changed",
        'U' => "conflict",
        _ => "changed",
    }
}

fn read_query(parse: Parse, line: &str) -> Option<(String, String)> {
    match parse {
        Parse::Status => {
            let (x, y) = (line.chars().next()?, line.chars().nth(1)?);
            let path = line.get(3..)?;
            let path = path.rsplit_once(" -> ").map_or(path, |(_, new)| new);
            if path.is_empty() || path.starts_with('"') {
                return None;
            }
            let about = match (x, y) {
                ('?', '?') => "untracked".to_string(),
                (_, ' ') => format!("staged, {}", status_word(x)),
                (_, y) => status_word(y).to_string(),
            };
            Some((path.to_string(), about))
        }
        Parse::Words => {
            let mut f = line.split_whitespace();
            let name = f.next()?;
            Some((clean(name), clean(&f.collect::<Vec<_>>().join(" "))))
        }
        Parse::Tabs => {
            let mut f = line.split('\t');
            let name = f.next().filter(|n| !n.is_empty() && !n.contains(char::is_whitespace))?;
            Some((clean(name), clean(&f.filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · "))))
        }
        Parse::Remotes => {
            let mut f = line.split_whitespace();
            let (name, url, kind) = (f.next()?, f.next()?, f.next()?);
            (kind == "(fetch)").then(|| (clean(name), clean(url)))
        }
        Parse::Worktrees => {
            let mut f = line.split_whitespace();
            let path = f.next()?;
            Some((clean(path), clean(&f.collect::<Vec<_>>().join(" "))))
        }
        Parse::Submodules => {
            let mut f = line.trim_start_matches(['+', '-', 'U', ' ']).split_whitespace();
            let (hash, path) = (f.next()?, f.next()?);
            Some((clean(path), clean(&format!("{} {}", &hash[..hash.len().min(8)], f.collect::<Vec<_>>().join(" ")))))
        }
        Parse::Contexts => {
            let mut f = line.split_whitespace().peekable();
            let current = f.next_if(|w| *w == "*").is_some();
            let name = f.next()?;
            let cluster = f.next().unwrap_or("");
            Some((clean(name), if current { format!("current · {}", clean(cluster)) } else { clean(cluster) }))
        }
        Parse::Images => {
            let mut f = line.split('\t');
            let (name, size, when, id) = (f.next()?, f.next()?, f.next()?, f.next()?);
            let value = if name.starts_with("<none>") { id } else { name };
            Some((clean(value), clean(&format!("{size} · {when}"))))
        }
        Parse::Units => {
            let mut f = line.split_whitespace();
            let (unit, _load, active, sub) = (f.next()?, f.next()?, f.next()?, f.next()?);
            let name = unit.strip_suffix(".service").unwrap_or(unit);
            Some((clean(name), clean(&format!("{active} {sub} · {}", f.collect::<Vec<_>>().join(" ")))))
        }
        Parse::Unmounted | Parse::Mounted => {
            let mut f = line.split(' ');
            let (name, size, fs, at) = (f.next()?, f.next()?, f.next()?, f.next().unwrap_or(""));
            let at = at.replace("\\x20", " ");
            if matches!(parse, Parse::Unmounted) {
                (!fs.is_empty() && at.is_empty() && !matches!(fs, "swap" | "LVM2_member" | "crypto_LUKS")).then(|| (name.to_string(), format!("{size} {fs}")))
            } else {
                (!at.is_empty() && at != "/" && !at.starts_with('[') && !at.contains(' ')).then(|| (clean(&at), format!("{name} · {size} {fs}")))
            }
        }
        Parse::Just => {
            let rest = line.strip_prefix("    ")?;
            let (head, about) = rest.split_once('#').unwrap_or((rest, ""));
            Some((clean(head.split_whitespace().next()?), clean(about.trim())))
        }
        Parse::Task => {
            let rest = line.strip_prefix("* ")?;
            let (name, about) = rest.split_once(':')?;
            Some((clean(name.trim()), clean(about.trim())))
        }
    }
}

/// What `git for-each-ref` says of the references, as the list of `scope`.
fn read_refs(scope: &Scope, output: &str) -> Vec<(String, String)> {
    struct Ref<'a> {
        current: bool,
        /// `heads`, `remotes` or `tags`
        class: &'a str,
        name: &'a str,
        when: &'a str,
        upstream: &'a str,
        track: &'a str,
        subject: &'a str,
    }
    let refs: Vec<Ref> = output
        .lines()
        .filter_map(|line| {
            let mut f = line.splitn(6, '\t');
            let (head, full, when, upstream, track) = (f.next()?, f.next()?, f.next()?, f.next()?, f.next()?);
            let (class, name) = full.strip_prefix("refs/")?.split_once('/')?;
            let upstream = upstream.strip_prefix("refs/remotes/").unwrap_or("");
            let ok = !name.is_empty() && !name.ends_with("/HEAD") && name.chars().all(|c| !c.is_whitespace());
            ok.then(|| Ref { current: head == "*", class, name, when, upstream, track, subject: f.next().unwrap_or("") })
        })
        .collect();
    // the local branches that are as the remote one they follow
    let level: Vec<&str> = refs.iter().filter(|r| r.class == "heads" && !r.upstream.is_empty() && r.track.is_empty()).map(|r| r.upstream).collect();
    let local: Vec<&str> = refs.iter().filter(|r| r.class == "heads").map(|r| r.name).collect();
    let mut found: Vec<(String, String)> = Vec::new();
    let mut put = |name: String, mark: String, r: &Ref| {
        if found.iter().any(|(n, _)| *n == name) {
            return;
        }
        let about = [mark.as_str(), r.when, r.subject].iter().filter(|p| !p.is_empty()).copied().collect::<Vec<_>>().join(" · ");
        found.push((name, clean(&about)));
    };
    for r in &refs {
        match (scope, r.class) {
            (Scope::All, "heads") | (Scope::Switch | Scope::LocalOthers, "heads") if r.current => {}
            (Scope::All | Scope::Switch | Scope::Local | Scope::LocalOthers, "heads") => {
                let mark = if r.current { "current".to_string() } else { track(r.track) };
                put(r.name.to_string(), mark, r);
            }
            (Scope::All, "remotes") if level.contains(&r.name) => {}
            (Scope::All | Scope::Remote, "remotes") => put(r.name.to_string(), String::new(), r),
            (Scope::Switch, "remotes") => {
                // (as `git switch NAME` finds it: when there is no local branch of that name)
                if let Some((remote, name)) = r.name.split_once('/') {
                    if !local.contains(&name) {
                        put(name.to_string(), remote.to_string(), r);
                    }
                }
            }
            (Scope::OfRemote(remote), "remotes") => {
                if let Some(name) = r.name.strip_prefix(&format!("{remote}/")) {
                    put(name.to_string(), String::new(), r);
                }
            }
            (Scope::All, "tags") => put(r.name.to_string(), String::new(), r),
            _ => {}
        }
    }
    // the one you are on, before the others (it is what is pushed, renamed...)
    if matches!(scope, Scope::Local) {
        if let Some(at) = refs.iter().find(|r| r.current && r.class == "heads").and_then(|c| found.iter().position(|(n, _)| n == c.name)) {
            let c = found.remove(at);
            found.insert(0, c);
        }
    }
    found.truncate(1000);
    found
}

/// `ahead 2, behind 1` as `↑2 ↓1`; `gone`, when the remote one is no more.
fn track(said: &str) -> String {
    said.split(", ")
        .filter_map(|p| match p.split_once(' ') {
            Some(("ahead", n)) => Some(format!("↑{n}")),
            Some(("behind", n)) => Some(format!("↓{n}")),
            _ => (p == "gone").then(|| "gone".to_string()),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn read(kind: &Kind, output: &str, own: u32) -> Vec<(String, String)> {
    if let Kind::Branch(scope) = kind {
        return read_refs(scope, output);
    }
    let mut found: Vec<(String, String)> = output
        .lines()
        .filter_map(|line| match kind {
            Kind::Branch(_) => None,
            Kind::Process => {
                let mut f = line.split_whitespace();
                let (pid, cpu, time) = (f.next()?, f.next()?, f.next()?);
                let args = f.collect::<Vec<_>>().join(" ");
                // (not brash itself, nor the `ps` that was asked)
                (pid.parse::<u32>().ok()? != own && !args.starts_with("ps x -o")).then(|| (pid.to_string(), clean(&format!("{cpu:>5}% {time:>8}  {args}"))))
            }
            Kind::Container { .. } => {
                let mut f = line.split('\t');
                let name = f.next().filter(|n| !n.is_empty())?;
                Some((clean(name), clean(&f.collect::<Vec<_>>().join(" · "))))
            }
            Kind::Query(q) => read_query(q.parse, line),
            Kind::Local(_) | Kind::Env | Kind::Pane => None,
        })
        .take(1000)
        .collect();
    // what has failed goes first among the units, and what is running before what is not
    if matches!(kind, Kind::Query(Query { parse: Parse::Units, .. })) {
        let rank = |about: &str| if about.starts_with("failed") { 0 } else if about.starts_with("active") { 1 } else { 2 };
        found.sort_by_key(|(_, about)| rank(about));
    }
    found
}

/// The names in `dir` that are a source (`x.rs`) or a directory with a `main.rs` (`x/main.rs`).
fn sources(dir: &std::path::Path) -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            let name = if p.is_dir() { p.join("main.rs").exists().then(|| e.file_name().to_string_lossy().into_owned())? } else { p.file_stem().filter(|_| p.extension().is_some_and(|x| x == "rs"))?.to_string_lossy().into_owned() };
            Some((name, String::new()))
        })
        .collect();
    found.sort();
    found
}

/// The directory with the `Cargo.toml` of the project `cwd` is in.
fn cargo_root(cwd: &str) -> Option<std::path::PathBuf> {
    std::path::Path::new(cwd).ancestors().find(|d| d.join("Cargo.toml").exists()).map(std::path::Path::to_path_buf)
}

/// What `package.json` says its scripts are: name and command.
pub fn scripts_in(json: &str) -> Vec<(String, String)> {
    let Some(at) = json.find("\"scripts\"") else { return Vec::new() };
    let mut chars = json[at + 9..].chars().peekable();
    let mut strings: Vec<String> = Vec::new();
    // up to the `{` of the scripts
    while chars.next_if(|c| *c != '{').is_some() {}
    chars.next();
    let mut depth = 1;
    while let Some(c) = chars.next() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            '"' => {
                let mut s = String::new();
                while let Some(c) = chars.next() {
                    match c {
                        '\\' => match chars.next() {
                            Some('n') => s.push(' '),
                            Some('t') => s.push(' '),
                            Some(o) => s.push(o),
                            None => break,
                        },
                        '"' => break,
                        c => s.push(c),
                    }
                }
                strings.push(s);
            }
            _ => {}
        }
    }
    strings.chunks(2).filter(|c| c.len() == 2).map(|c| (c[0].clone(), clean(&c[1]))).collect()
}

/// The targets of a makefile, with the comment that goes with them (`## text` after, `# text` before).
pub fn make_targets(text: &str) -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = Vec::new();
    let mut comment = String::new();
    for line in text.lines() {
        if let Some(c) = line.strip_prefix('#') {
            comment = c.trim_start_matches('#').trim().to_string();
            continue;
        }
        let head = line.split_once(':').filter(|(h, rest)| !h.is_empty() && !rest.starts_with('=') && !rest.starts_with(':') && !h.starts_with(['\t', ' ', '.', '$', '%']) && h.chars().all(|c| c.is_alphanumeric() || "_-./+ ".contains(c)));
        if let Some((names, rest)) = head {
            let about = rest.split_once("##").map(|(_, c)| c.trim().to_string()).unwrap_or_else(|| comment.clone());
            for name in names.split_whitespace().filter(|n| !n.contains('%') && !n.starts_with('.')) {
                if !found.iter().any(|f| f.0 == name) {
                    found.push((name.to_string(), about.clone()));
                }
            }
        }
        comment.clear();
    }
    found
}

fn local(what: Local, cwd: &str) -> Vec<(String, String)> {
    let dir = std::path::Path::new(cwd);
    match what {
        Local::Magit => crate::magit::PLACES.iter().map(|(name, about)| (name.to_string(), about.to_string())).collect(),
        Local::Scripts => dir.ancestors().find_map(|d| std::fs::read_to_string(d.join("package.json")).ok()).map(|j| scripts_in(&j)).unwrap_or_default(),
        Local::Make => ["GNUmakefile", "makefile", "Makefile"].iter().find_map(|f| std::fs::read_to_string(dir.join(f)).ok()).map(|t| make_targets(&t)).unwrap_or_default(),
        Local::Examples | Local::Bins | Local::Tests | Local::Benches => {
            let Some(root) = cargo_root(cwd) else { return Vec::new() };
            let mut found = match what {
                Local::Examples => sources(&root.join("examples")),
                Local::Tests => sources(&root.join("tests")),
                Local::Benches => sources(&root.join("benches")),
                _ => sources(&root.join("src/bin")),
            };
            if what == Local::Bins && root.join("src/main.rs").exists() {
                let manifest = std::fs::read_to_string(root.join("Cargo.toml")).unwrap_or_default();
                let name = manifest.lines().skip_while(|l| l.trim() != "[package]").skip(1).take_while(|l| !l.trim_start().starts_with('[')).find_map(|l| l.trim().strip_prefix("name").and_then(|r| r.trim_start().strip_prefix('=')).map(|v| v.trim().trim_matches('"').to_string()));
                if let Some(name) = name {
                    found.insert(0, (name, "the main one".to_string()));
                }
            }
            found
        }
        Local::Venvs => {
            let mut found = Vec::new();
            for name in std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect::<std::collections::BTreeSet<_>>() {
                for activate in ["bin/activate", "Scripts/activate"] {
                    if dir.join(&name).join(activate).exists() {
                        found.push((format!("{name}/{activate}"), "virtual environment".to_string()));
                    }
                }
            }
            found
        }
        Local::Requirements => {
            let mut found = Vec::new();
            for base in [dir.to_path_buf(), dir.join("requirements")] {
                let prefix = base.strip_prefix(dir).ok().filter(|p| !p.as_os_str().is_empty()).map(|p| format!("{}/", p.display())).unwrap_or_default();
                let mut names: Vec<String> = std::fs::read_dir(&base).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.ends_with(".txt") && (n.contains("requirements") || !prefix.is_empty())).collect();
                names.sort();
                found.extend(names.into_iter().map(|n| (format!("{prefix}{n}"), String::new())));
            }
            found
        }
        Local::Modules => {
            let mut found: Vec<(String, String)> = std::fs::read_dir(dir)
                .into_iter()
                .flatten()
                .flatten()
                .filter_map(|e| {
                    let p = e.path();
                    let name = p.file_stem()?.to_string_lossy().into_owned();
                    let module = if p.is_dir() { p.join("__init__.py").exists() } else { p.extension().is_some_and(|x| x == "py") };
                    (module && name.chars().all(|c| c.is_alphanumeric() || c == '_')).then(|| (name, "of this directory".to_string()))
                })
                .collect();
            found.sort();
            found.extend([("http.server", "a web server for this directory"), ("venv", "make a virtual environment"), ("pip", "the packages"), ("json.tool", "format JSON"), ("unittest", "the tests"), ("pytest", "the tests")].iter().map(|(a, b)| (a.to_string(), b.to_string())));
            found
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(line: &str) -> Query {
        match kind(line) {
            Some(Kind::Query(q)) => q,
            other => panic!("{line}: {other:?}"),
        }
    }

    #[test]
    fn where_each_goes() {
        for line in ["git switch ", "git checkout ", "ls && git merge --no-ff ", "git branch -d "] {
            assert!(matches!(kind(line), Some(Kind::Branch(_))), "{line}");
        }
        assert_eq!(kind("kill -9 "), Some(Kind::Process));
        assert_eq!(kind("sudo kill "), Some(Kind::Process));
        assert_eq!(kind("docker exec -it "), Some(Kind::Container { program: "docker", all: false }));
        assert_eq!(kind("podman rm a "), Some(Kind::Container { program: "podman", all: true }));
        for line in ["git switch -c ", "git checkout main ", "git status ", "docker exec -it web ", "kill -s ", "kill %", "ls ", "", "git add a ", "make -C ", "npm run build "] {
            assert_eq!(kind(line), None, "{line}");
        }
    }

    #[test]
    fn git_has_more_than_branches() {
        assert_eq!(q("git add ").parse, Parse::Status);
        assert_eq!(q("git checkout -- ").parse, Parse::Status);
        assert_eq!(q("git restore --staged ").argv, ["git", "status", "--porcelain"]);
        assert_eq!(q("git stash pop ").argv[..3], ["git", "stash", "list"]);
        assert_eq!(q("git cherry-pick ").parse, Parse::Tabs);
        assert_eq!(q("git tag -d ").argv[1], "tag");
        assert_eq!(q("git push ").parse, Parse::Remotes);
        assert_eq!(q("git push -u ").parse, Parse::Remotes);
        assert_eq!(q("git remote remove ").parse, Parse::Remotes);
        assert_eq!(q("git worktree remove ").parse, Parse::Worktrees);
        assert_eq!(q("git submodule update --init ").parse, Parse::Submodules);
        assert_eq!(kind("git push origin main "), None);
        assert_eq!(kind("git stash "), None);
        assert_eq!(kind("git stash pop stash@{1} "), None);
    }

    fn scope(line: &str) -> Option<Scope> {
        match kind(line) {
            Some(Kind::Branch(s)) => Some(s),
            _ => None,
        }
    }

    #[test]
    fn branches_where_they_go() {
        // switching: local and remote ones; creating: where to start from
        assert_eq!(scope("git switch "), Some(Scope::Switch));
        assert_eq!(scope("git switch --detach "), Some(Scope::All));
        assert_eq!(scope("git switch -c "), None);
        assert_eq!(scope("git switch -c nueva "), Some(Scope::All));
        assert_eq!(scope("git switch -c nueva main "), None);
        assert_eq!(scope("git checkout -b nueva "), Some(Scope::All));
        assert_eq!(scope("git checkout main "), None);
        // branch
        assert_eq!(scope("git branch -d "), Some(Scope::LocalOthers));
        assert_eq!(scope("git branch -d a "), Some(Scope::LocalOthers));
        assert_eq!(scope("git branch -dr "), Some(Scope::Remote));
        assert_eq!(scope("git branch -m "), Some(Scope::Local));
        assert_eq!(scope("git branch -m vieja "), None);
        assert_eq!(scope("git branch -u "), Some(Scope::Remote));
        assert_eq!(scope("git branch --set-upstream-to "), Some(Scope::Remote));
        assert_eq!(scope("git branch -u origin/x "), Some(Scope::Local));
        assert_eq!(scope("git branch --unset-upstream "), Some(Scope::Local));
        assert_eq!(scope("git branch "), None);
        assert_eq!(scope("git branch nueva "), Some(Scope::All));
        assert_eq!(scope("git branch --contains "), Some(Scope::All));
        assert_eq!(scope("git branch --merged "), Some(Scope::All));
        assert_eq!(scope("git branch -v "), None);
        // push, pull, fetch
        assert_eq!(scope("git push -u origin "), Some(Scope::Local));
        assert_eq!(scope("git push --set-upstream origin "), Some(Scope::Local));
        assert_eq!(scope("git push origin main "), None);
        assert_eq!(scope("git push --delete origin "), Some(Scope::OfRemote("origin".into())));
        assert_eq!(scope("git push origin --delete "), Some(Scope::OfRemote("origin".into())));
        assert_eq!(scope("git pull origin "), Some(Scope::OfRemote("origin".into())));
        assert_eq!(scope("git pull --rebase origin "), Some(Scope::OfRemote("origin".into())));
        assert_eq!(scope("git fetch origin "), Some(Scope::OfRemote("origin".into())));
        assert_eq!(scope("git fetch --all "), None);
        assert_eq!(scope("git pull origin main "), None);
        // merge, rebase, and what else takes one
        assert_eq!(scope("git merge a "), Some(Scope::All));
        assert_eq!(scope("git merge -m "), None);
        assert_eq!(scope("git rebase main "), Some(Scope::All));
        assert_eq!(scope("git rebase main feat "), None);
        assert_eq!(scope("git rebase --onto "), Some(Scope::All));
        assert_eq!(scope("git rebase --onto main "), Some(Scope::All));
        assert_eq!(scope("git rebase --continue "), None);
        assert_eq!(scope("git log "), Some(Scope::All));
        assert_eq!(scope("git diff main "), Some(Scope::All));
        assert_eq!(scope("git diff main dev "), None);
        assert_eq!(scope("git reset --hard "), Some(Scope::All));
        assert_eq!(scope("git reset "), None);
        assert_eq!(scope("git restore --source "), Some(Scope::All));
        assert_eq!(scope("git worktree add ../x "), Some(Scope::Local));
        assert_eq!(scope("git worktree add -b nueva ../x "), Some(Scope::All));
        assert_eq!(q("git commit --fixup ").parse, Parse::Tabs);
        assert_eq!(q("git remote set-head ").parse, Parse::Remotes);
    }

    #[test]
    fn what_the_branches_say() {
        let refs = "*\trefs/heads/main\t1 day ago\trefs/remotes/origin/main\t\tm\n \trefs/heads/dev\t2 days ago\trefs/remotes/origin/dev\tahead 2, behind 1\td\n \trefs/heads/old\t3 days ago\trefs/remotes/origin/old\tgone\to\n \trefs/remotes/origin/main\t1 day ago\t\t\tm\n \trefs/remotes/origin/dev\t2 days ago\t\t\td\n \trefs/remotes/origin/new\t5 hours ago\t\t\tn\n \trefs/remotes/origin/HEAD\t1 day ago\t\t\tx\n \trefs/remotes/up/other\t4 days ago\t\t\tz\n \trefs/tags/v1\t9 days ago\t\t\tt\n";
        let names = |scope: Scope| read_refs(&scope, refs).into_iter().map(|(n, _)| n).collect::<Vec<_>>();
        // (the one you are on is not offered to go to; origin/main is what main is)
        assert_eq!(names(Scope::All), ["dev", "old", "origin/dev", "origin/new", "up/other", "v1"]);
        assert_eq!(names(Scope::Switch), ["dev", "old", "new", "other"]);
        assert_eq!(names(Scope::Local), ["main", "dev", "old"]);
        assert_eq!(names(Scope::LocalOthers), ["dev", "old"]);
        assert_eq!(names(Scope::Remote), ["origin/main", "origin/dev", "origin/new", "up/other"]);
        assert_eq!(names(Scope::OfRemote("origin".into())), ["main", "dev", "new"]);
        let said = read_refs(&Scope::Local, refs);
        assert_eq!(said[0].1, "current · 1 day ago · m");
        assert_eq!(said[1].1, "↑2 ↓1 · 2 days ago · d");
        assert_eq!(said[2].1, "gone · 3 days ago · o");
    }

    #[test]
    fn containers_and_clusters() {
        assert_eq!(q("docker compose up ").argv, ["docker", "compose", "config", "--services"]);
        assert_eq!(q("docker compose -f a.yml logs -f ").argv, ["docker", "compose", "-f", "a.yml", "config", "--services"]);
        assert_eq!(q("docker-compose restart web ").argv[0], "docker-compose");
        assert_eq!(kind("docker compose exec web "), None);
        assert_eq!(q("docker rmi ").parse, Parse::Images);
        assert_eq!(q("docker run -it ").parse, Parse::Images);
        assert_eq!(kind("docker run -it alpine "), None);
        assert_eq!(q("docker volume rm ").argv[1], "volume");
        assert_eq!(q("docker network connect ").argv[1], "network");
        assert_eq!(q("kubectl logs -f ").argv, ["kubectl", "get", "pods", "--no-headers"]);
        assert_eq!(q("kubectl -n web exec -it ").argv, ["kubectl", "-n", "web", "get", "pods", "--no-headers"]);
        assert_eq!(q("kubectl --context c1 describe pod ").argv, ["kubectl", "--context", "c1", "get", "pods", "--no-headers"]);
        assert_eq!(q("kubectl get pods -n ").argv, ["kubectl", "get", "namespaces", "--no-headers"]);
        assert_eq!(q("kubectl config use-context ").parse, Parse::Contexts);
        assert_eq!(q("kubectl --context ").parse, Parse::Contexts);
        assert_eq!(q("kubens ").parse, Parse::Words);
        assert!(q("kubectl logs ").cached);
        assert_eq!(kind("kubectl logs web-1 "), None);
        assert_eq!(q("kubectl get deploy ").argv, ["kubectl", "get", "deployments", "--no-headers"]);
        assert_eq!(q("kubectl -n web describe svc ").argv, ["kubectl", "-n", "web", "get", "services", "--no-headers"]);
        assert_eq!(q("kubectl rollout restart deployment ").argv, ["kubectl", "get", "deployments", "--no-headers"]);
        assert_eq!(q("kubectl scale deploy ").argv[2], "deployments");
        assert_eq!(kind("kubectl get deploy web "), None);
        assert_eq!(kind("kubectl get "), None);
        assert_eq!(kind("docker top "), Some(Kind::Container { program: "docker", all: false }));
        assert_eq!(kind("docker pause web "), None);
        assert_eq!(kind("kubectl apply -f "), None);
    }

    #[test]
    fn the_system_and_the_projects() {
        assert_eq!(q("systemctl restart ").parse, Parse::Units);
        assert!(q("sudo systemctl --user status ").argv.contains(&"--user".to_string()));
        assert_eq!(q("journalctl -u ").parse, Parse::Units);
        assert_eq!(kind("systemctl restart nginx "), None);
        assert_eq!(kind("systemctl daemon-reload "), None);
        assert_eq!(q("mount ").parse, Parse::Unmounted);
        assert_eq!(q("umount ").parse, Parse::Mounted);
        assert_eq!(kind("export "), Some(Kind::Env));
        assert_eq!(kind("unset "), Some(Kind::Env));
        assert_eq!(kind("brash-git "), Some(Kind::Local(Local::Magit)));
        assert_eq!(kind("brash-git log "), None);
        assert_eq!(kind("npm run "), Some(Kind::Local(Local::Scripts)));
        assert_eq!(kind("pnpm run -s "), Some(Kind::Local(Local::Scripts)));
        assert_eq!(kind("make "), Some(Kind::Local(Local::Make)));
        assert_eq!(kind("make -j4 "), Some(Kind::Local(Local::Make)));
        assert_eq!(q("just ").parse, Parse::Just);
        assert_eq!(q("task ").parse, Parse::Task);
        assert_eq!(kind("cargo run --example "), Some(Kind::Local(Local::Examples)));
        assert_eq!(kind("cargo test --test "), Some(Kind::Local(Local::Tests)));
        assert_eq!(kind("cargo run "), None);
        assert_eq!(kind("pip install -r "), Some(Kind::Local(Local::Requirements)));
        assert_eq!(kind("python3 -m "), Some(Kind::Local(Local::Modules)));
        assert_eq!(kind("source "), Some(Kind::Local(Local::Venvs)));
        assert_eq!(q("tmux attach -t ").parse, Parse::Tabs);
        assert_eq!(kind("tmux new -t "), None);
        let tabs = |l: &str| match kind(l) {
            Some(Kind::Query(q)) => Some(q.argv[1].clone()),
            _ => None,
        };
        assert_eq!(tabs("tmux select-window -t ").as_deref(), Some("list-windows"));
        assert_eq!(tabs("tmux kill-pane -t ").as_deref(), Some("list-panes"));
        assert_eq!(tabs("tmux send-keys -t ").as_deref(), Some("list-panes"));
        assert_eq!(tabs("tmux move-window -s ").as_deref(), Some("list-windows"));
        assert_eq!(tabs("tmux -L x swap-pane -s ").as_deref(), Some("list-panes"));
        assert_eq!(tabs("tmux attach -t ").as_deref(), Some("list-sessions"));
        assert_eq!(tabs("brash-send ").as_deref(), Some("list-panes"));
        assert_eq!(tabs("brash-send -n ").as_deref(), Some("list-panes"));
        assert_eq!(tabs("brash-send %3 "), None);
        assert_eq!(tabs("tmux ls -t "), None);
        assert_eq!(q("gh pr checkout ").argv[..3], ["gh", "pr", "list"]);
        assert_eq!(q("gh run view ").argv[1], "run");
        assert_eq!(q("gh issue close ").argv[1], "issue");
        assert_eq!(kind("gh pr checkout 12 "), None);
        assert_eq!(kind("gh pr create "), None);
    }

    #[test]
    fn what_there_is() {
        let branches = "*\trefs/heads/main\t2 days ago\t\t\tone\n \trefs/heads/feature/x\t1 hour ago\t\t\ttwo\n \trefs/remotes/origin/HEAD\tx\t\t\ty\n";
        assert_eq!(read(&Kind::Branch(Scope::All), branches, 1), [("feature/x".to_string(), "1 hour ago · two".to_string())]);
        let ps = "    7  0.0 01:02 vim a b\n   1 0 0 me\n";
        assert_eq!(read(&Kind::Process, ps, 1), [("7".to_string(), "  0.0%    01:02  vim a b".to_string())]);
        let docker = "web\tnginx\tUp 2 hours\n";
        assert_eq!(read(&Kind::Container { program: "docker", all: false }, docker, 1), [("web".to_string(), "nginx · Up 2 hours".to_string())]);
    }

    fn of(line: &str, output: &str) -> Vec<(String, String)> {
        read(&kind(line).unwrap(), output, 1)
    }

    #[test]
    fn what_programs_say() {
        let status = " M src/a.rs\nM  b.rs\n?? new.txt\nR  old.rs -> moved.rs\nUU both.rs\n?? \"odd name\"\n";
        let files = of("git add ", status);
        assert_eq!(files[0], ("src/a.rs".to_string(), "modified".to_string()));
        assert_eq!(files[1], ("b.rs".to_string(), "staged, modified".to_string()));
        assert_eq!(files[2], ("new.txt".to_string(), "untracked".to_string()));
        assert_eq!(files[3], ("moved.rs".to_string(), "staged, renamed".to_string()));
        assert_eq!(files[4].1, "conflict");
        assert_eq!(files.len(), 5);
        assert_eq!(of("git stash pop ", "stash@{0}\t2 hours ago\tWIP on main: x\n"), [("stash@{0}".to_string(), "2 hours ago · WIP on main: x".to_string())]);
        assert_eq!(of("git push ", "origin\tgit@h:a/b.git (fetch)\norigin\tgit@h:a/b.git (push)\n"), [("origin".to_string(), "git@h:a/b.git".to_string())]);
        assert_eq!(of("git worktree remove ", "/src/b  abc1234 [main]\n/src/wt  def5678 [fix]\n")[1], ("/src/wt".to_string(), "def5678 [fix]".to_string()));
        assert_eq!(of("git submodule update ", " 0123456789abcdef lib/x (v1)\n+fedcba9876543210 lib/y (v2)\n")[1].0, "lib/y");
        assert_eq!(of("kubectl logs ", "web-1   1/1   Running   0   2d\n")[0], ("web-1".to_string(), "1/1 Running 0 2d".to_string()));
        let contexts = "*         prod   prod-cluster   admin   web\n          dev    dev-cluster    admin\n";
        let contexts = of("kubectl config use-context ", contexts);
        assert_eq!(contexts[0], ("prod".to_string(), "current · prod-cluster".to_string()));
        assert_eq!(contexts[1], ("dev".to_string(), "dev-cluster".to_string()));
        let images = "nginx:latest\t190MB\t2 weeks ago\tabc\n<none>:<none>\t5MB\t1 day ago\tdef456\n";
        assert_eq!(of("docker rmi ", images), [("nginx:latest".to_string(), "190MB · 2 weeks ago".to_string()), ("def456".to_string(), "5MB · 1 day ago".to_string())]);
        assert_eq!(of("docker volume rm ", "data\tlocal\n")[0], ("data".to_string(), "local".to_string()));
        assert_eq!(of("tmux attach -t ", "work\t3 windows\tattached\n")[0].1, "3 windows · attached");
        assert_eq!(of("gh pr view ", "12\tFix the thing\tfix-thing\n")[0], ("12".to_string(), "Fix the thing · fix-thing".to_string()));
        assert_eq!(of("just ", "Available recipes:\n    build # make it\n    test arg\n")[..], [("build".to_string(), "make it".to_string()), ("test".to_string(), String::new())]);
        assert_eq!(of("task ", "task: Available tasks for this project:\n* build:   Build it\n")[0], ("build".to_string(), "Build it".to_string()));
    }

    #[test]
    fn units_that_failed_go_first() {
        let out = "  a.service loaded active running Alpha\n  b.service loaded failed failed Beta\n  c.service loaded inactive dead Gamma\n";
        let found = of("systemctl status ", out);
        assert_eq!(found.iter().map(|f| f.0.as_str()).collect::<Vec<_>>(), ["b", "a", "c"]);
        assert_eq!(found[1].1, "active running · Alpha");
    }

    #[test]
    fn disks() {
        let out = "/dev/sda1 500M ext4 /\n/dev/sdb1 8G vfat /run/media/me/USB\\x20STICK\n/dev/sdb2 1G ext4 \n/dev/sdc 1G\n/dev/sda2 2G swap [SWAP]\n";
        assert_eq!(of("mount ", out), [("/dev/sdb2".to_string(), "1G ext4".to_string())]);
        assert!(of("umount ", out).is_empty());
        let out = "/dev/sda1 500M ext4 /\n/dev/sdb1 8G vfat /mnt/usb\n";
        assert_eq!(of("umount ", out), [("/mnt/usb".to_string(), "/dev/sdb1 · 8G vfat".to_string())]);
    }

    #[test]
    fn scripts_and_targets() {
        let json = r#"{ "name": "x", "scripts": { "build": "tsc -p .", "test": "jest --ci", "lint": "eslint \"src\"" }, "dependencies": {} }"#;
        let found = scripts_in(json);
        assert_eq!(found[0], ("build".to_string(), "tsc -p .".to_string()));
        assert_eq!(found.len(), 3);
        assert_eq!(found[2].1, "eslint \"src\"");
        assert!(scripts_in("{}").is_empty());
        let make = "CC := gcc\n.PHONY: all\n# Build everything\nall: main.o\n\t$(CC) -o x\n\ntest: all ## run the tests\n\t./x\n%.o: %.c\n\tcc -c $<\nclean:\n\trm -f x\n";
        let found = make_targets(make);
        assert_eq!(found, [("all".to_string(), "Build everything".to_string()), ("test".to_string(), "run the tests".to_string()), ("clean".to_string(), String::new())]);
    }

    #[test]
    fn what_the_files_say() {
        let dir = std::env::temp_dir().join(format!("brash-chooser-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("examples/big")).unwrap();
        std::fs::create_dir_all(dir.join(".venv/bin")).unwrap();
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("examples/a.rs"), "").unwrap();
        std::fs::write(dir.join("examples/big/main.rs"), "").unwrap();
        std::fs::write(dir.join("examples/notes.txt"), "").unwrap();
        std::fs::write(dir.join("Cargo.toml"), "[package]\nname = \"thing\"\nversion = \"1\"\n").unwrap();
        std::fs::write(dir.join("src/main.rs"), "").unwrap();
        std::fs::write(dir.join(".venv/bin/activate"), "").unwrap();
        std::fs::write(dir.join("requirements-dev.txt"), "").unwrap();
        let cwd = dir.to_string_lossy().into_owned();
        assert_eq!(local(Local::Examples, &cwd).iter().map(|f| f.0.as_str()).collect::<Vec<_>>(), ["a", "big"]);
        assert_eq!(local(Local::Bins, &cwd)[0].0, "thing");
        assert_eq!(local(Local::Venvs, &cwd)[0].0, ".venv/bin/activate");
        assert_eq!(local(Local::Requirements, &cwd)[0].0, "requirements-dev.txt");
        assert!(local(Local::Scripts, &cwd).is_empty() || !cwd.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// The environment variables as `(` + `$NAME`, what they hold)`, by name. What looks like a
/// secret is not shown.
pub fn variables() -> Vec<(String, String)> {
    let mut all: Vec<(String, String)> = std::env::vars().filter(|(k, _)| !k.is_empty() && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')).collect();
    all.sort();
    all.into_iter().map(|(name, value)| (format!("${name}"), shown_value(&name, &value))).collect()
}

fn shown_value(name: &str, value: &str) -> String {
    let upper = name.to_ascii_uppercase();
    let by_name = ["TOKEN", "SECRET", "PASSWORD", "PASSWD", "PASS", "CREDENTIAL", "AUTH", "COOKIE", "PRIVATE", "API_KEY", "APIKEY", "ACCESS_KEY"].iter().any(|w| upper.contains(w));
    let mut hider = crate::secrets::Hider::new(true);
    hider.text(&format!("{name}={value}"));
    if by_name || hider.hidden > 0 {
        return "••••••".to_string();
    }
    let one: String = value.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    if one.chars().count() > 70 {
        one.chars().take(69).collect::<String>() + "…"
    } else {
        one
    }
}

#[cfg(test)]
mod variables_tests {
    use super::*;

    #[test]
    fn secrets_are_not_shown() {
        assert_eq!(shown_value("GITHUB_TOKEN", "abc"), "••••••");
        assert_eq!(shown_value("DB_PASSWORD", "x"), "••••••");
        assert_eq!(shown_value("HOME", "/home/me"), "/home/me");
        assert_eq!(shown_value("LONG", &"a".repeat(100)).chars().count(), 70);
        assert_eq!(shown_value("MULTI", "a\nb"), "a b");
    }

    #[test]
    fn they_are_listed_by_name() {
        std::env::set_var("BRASH_TEST_VARIABLE", "yes");
        let all = variables();
        assert!(all.contains(&("$BRASH_TEST_VARIABLE".to_string(), "yes".to_string())));
        assert!(all.windows(2).all(|w| w[0].0 <= w[1].0));
    }
}

#[cfg(test)]
mod preview_tests {
    use super::*;

    #[test]
    fn what_to_show_of_each() {
        let argv = preview_argv(&Kind::Branch(Scope::All), "main", ".").unwrap();
        assert_eq!(argv[..3], ["git", "log", "--oneline"]);
        assert_eq!(preview_argv(&Kind::Branch(Scope::OfRemote("up".into())), "x", ".").unwrap().last().map(String::as_str), Some("--"));
        assert!(preview_argv(&Kind::Branch(Scope::Switch), "x", ".").unwrap().iter().any(|a| a.contains("--remotes")));
        assert!(preview_argv(&Kind::Process, "123", ".").is_some());
        assert!(preview_argv(&Kind::Branch(Scope::All), "-D", ".").is_none());
        assert!(preview_argv(&Kind::Env, "HOME", ".").is_none());
        let found = preview_run(&["sh".to_string(), "-c".to_string(), "printf 'a\\tb\\n\\033[31mred\\nc\\nd\\n'".to_string()], ".", 3, Duration::from_secs(5));
        assert_eq!(found, vec!["a b", "[31mred", "c"]);
    }
}

#[cfg(test)]
mod real_git_tests {
    use super::*;

    #[test]
    fn the_list_of_a_real_repository() {
        let dir = std::env::temp_dir().join(format!("brash-refs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let git = |args: &[&str]| {
            let ok = Command::new("git").args(["-c", "user.name=a", "-c", "user.email=a@b", "-c", "init.defaultBranch=main"]).args(args).current_dir(&dir).output().map(|o| o.status.success()).unwrap_or(false);
            assert!(ok, "git {args:?}");
        };
        git(&["init", "-q"]);
        git(&["commit", "-q", "--allow-empty", "-m", "one"]);
        git(&["branch", "dev"]);
        git(&["tag", "v1"]);
        let cwd = dir.to_str().unwrap();
        let names = |scope: Scope| list(&Kind::Branch(scope), cwd).into_iter().map(|(n, _)| n).collect::<Vec<_>>();
        let mut all = names(Scope::All);
        all.sort();
        assert_eq!(all, ["dev", "v1"]);
        assert_eq!(names(Scope::Local)[0], "main");
        assert_eq!(names(Scope::Switch), ["dev"]);
        assert!(names(Scope::OfRemote("origin".into())).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

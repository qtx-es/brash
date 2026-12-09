//! Commands that change or destroy something, for the extra `Enter` when a context shown in red
//! (`prod`, see `danger` in `[segments]`) is in use.

/// Does `command` change something that is hard to undo? (Reading commands never do.)
pub fn destructive(command: &str) -> bool {
    command.lines().any(|line| line.split(['|', ';', '&']).any(one))
}

fn one(part: &str) -> bool {
    let words: Vec<&str> = part.split_whitespace().filter(|w| !w.contains('=') || w.starts_with('/')).collect();
    let mut w = words.iter().copied().skip_while(|w| matches!(*w, "sudo" | "time" | "nohup" | "env"));
    let Some(program) = w.next() else { return false };
    let program = program.rsplit('/').next().unwrap_or(program);
    let rest: Vec<&str> = w.collect();
    let has = |names: &[&str]| rest.iter().any(|a| names.contains(a));
    match program {
        "kubectl" | "oc" => has(&["delete", "apply", "replace", "patch", "scale", "drain", "cordon", "taint", "rollout", "edit", "create", "set", "label", "annotate"]),
        "helm" => has(&["install", "upgrade", "uninstall", "delete", "rollback"]),
        "terraform" | "tofu" => has(&["apply", "destroy", "import", "taint", "untaint"]) || (has(&["state"]) && has(&["rm", "mv", "push"])),
        "aws" | "gcloud" | "az" => has(&["delete", "terminate", "terminate-instances", "remove", "destroy", "stop", "reboot", "update", "put", "rm", "deregister"]),
        "docker" | "podman" => has(&["rm", "rmi", "prune", "kill", "stop"]) || (has(&["system", "volume", "network"]) && has(&["prune", "rm"])),
        "rm" | "rmdir" | "shred" | "dd" | "mkfs" | "truncate" => true,
        "git" => has(&["push"]) && rest.iter().any(|a| matches!(*a, "--force" | "-f" | "--force-with-lease" | "--delete" | "-d")) || (has(&["reset"]) && has(&["--hard"])) || (has(&["clean"])),
        "systemctl" => has(&["stop", "restart", "disable", "mask", "reboot", "poweroff", "halt"]),
        "reboot" | "shutdown" | "poweroff" | "halt" => true,
        "psql" | "mysql" | "mongosh" | "redis-cli" => rest.iter().any(|a| {
            let l = a.to_lowercase();
            l.contains("drop") || l.contains("delete") || l.contains("truncate") || l.contains("flushall") || l.contains("flushdb")
        }),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_changes_something() {
        for c in ["kubectl delete pod web-1", "sudo kubectl apply -f x.yaml", "terraform apply", "helm upgrade web ./chart", "rm -rf build", "git push --force origin main", "git reset --hard HEAD~1", "docker system prune -af", "aws ec2 terminate-instances --instance-ids i-1", "systemctl restart nginx", "echo hi; kubectl scale deploy/web --replicas=0", "psql -c 'DROP TABLE users'"] {
            assert!(destructive(c), "{c}");
        }
    }

    #[test]
    fn what_only_reads() {
        for c in ["kubectl get pods", "kubectl logs web-1", "terraform plan", "helm list", "ls -la", "git push origin main", "git status", "docker ps", "aws ec2 describe-instances", "systemctl status nginx", "psql -c 'select 1'", "FOO=1 kubectl get nodes", ""] {
            assert!(!destructive(c), "{c}");
        }
    }
}

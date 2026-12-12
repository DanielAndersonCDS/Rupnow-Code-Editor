//! Git through the command line: status, stage, commit, push/pull, diff, log, branches.
//! Every call runs in a background thread (see App::git_op) so the UI never waits on the network.
use crate::run::quiet;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone, Debug)]
pub struct Change {
    pub path: String,
    /// index (staged) status letter and work-tree status letter, as in `git status --porcelain`
    pub x: char,
    pub y: char,
}

#[derive(Clone, Default)]
pub struct GitInfo {
    pub checked: bool,
    pub git_missing: bool,
    pub repo: bool,
    pub root: String,
    pub branch: String,
    pub upstream: bool,
    pub ahead: usize,
    pub behind: usize,
    pub changes: Vec<Change>,
    pub log: Vec<(String, String)>,
    pub branches: Vec<String>,
}

pub enum GitOp {
    Refresh,
    Init,
    Clone { url: String, parent: PathBuf },
    Stage(String),
    StageAll,
    Unstage(String),
    UnstageAll,
    Commit { msg: String, all: bool },
    Pull,
    Push,
    Fetch,
    Diff { path: String, staged: bool, untracked: bool },
    Checkout(String),
    NewBranch(String),
    Identity { name: String, email: String },
}

pub struct GitResult {
    pub info: GitInfo,
    pub output: String,
    pub ok: bool,
    pub diff: Option<(String, String)>,
    pub cloned: Option<PathBuf>,
}

/// Run git; returns (success, stdout+stderr).
fn run(git: &Path, root: &Path, args: &[&str]) -> (bool, String) {
    let mut c = Command::new(git);
    c.args(["-c", "core.quotepath=false"])
        .args(args)
        .current_dir(root)
        .env("GIT_TERMINAL_PROMPT", "0") // never hang waiting for a password on a hidden terminal
        .env("GIT_EDITOR", "true")
        .env("GIT_MERGE_AUTOEDIT", "no")
        .env("LC_ALL", "C");
    quiet(&mut c);
    match c.output() {
        Ok(o) => {
            let mut s = String::from_utf8_lossy(&o.stdout).to_string();
            let e = String::from_utf8_lossy(&o.stderr);
            if !e.trim().is_empty() {
                if !s.is_empty() && !s.ends_with('\n') {
                    s.push('\n');
                }
                s.push_str(e.trim_end());
            }
            (o.status.success(), s)
        }
        Err(e) => (false, format!("git could not be started: {e}")),
    }
}

/// `git status --porcelain=v1 -b` -> (branch, has upstream, ahead, behind, changes)
pub fn parse_status(text: &str) -> (String, bool, usize, usize, Vec<Change>) {
    let mut branch = String::new();
    let (mut up, mut ahead, mut behind) = (false, 0usize, 0usize);
    let mut ch = Vec::new();
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("## ") {
            let (name, tail) = match rest.find("...") {
                Some(p) => (&rest[..p], &rest[p + 3..]),
                None => (rest, ""),
            };
            let name = name.trim();
            branch = if let Some(n) = name.strip_prefix("No commits yet on ") {
                n.to_string()
            } else if let Some(n) = name.strip_prefix("Initial commit on ") {
                n.to_string()
            } else {
                name.to_string()
            };
            if !tail.is_empty() {
                up = true;
                if let Some(b) = tail.find('[') {
                    let inner = tail[b + 1..].trim_end_matches(']');
                    for part in inner.split(',') {
                        let part = part.trim();
                        if let Some(n) = part.strip_prefix("ahead ") {
                            ahead = n.parse().unwrap_or(0);
                        } else if let Some(n) = part.strip_prefix("behind ") {
                            behind = n.parse().unwrap_or(0);
                        }
                    }
                }
            }
            continue;
        }
        if line.len() < 4 {
            continue;
        }
        let cs: Vec<char> = line.chars().collect();
        let (x, y) = (cs[0], cs[1]);
        let mut path: String = cs[3..].iter().collect();
        if let Some(p) = path.find(" -> ") {
            path = path[p + 4..].to_string(); // rename: show the new name
        }
        let path = path.trim_matches('"').to_string();
        ch.push(Change { path, x, y });
    }
    (branch, up, ahead, behind, ch)
}

pub fn snapshot(git: &Path, root: &Path) -> GitInfo {
    let mut info = GitInfo { checked: true, ..Default::default() };
    let (ok, out) = run(git, root, &["rev-parse", "--is-inside-work-tree"]);
    if !ok || !out.trim().starts_with("true") {
        return info;
    }
    info.repo = true;
    let (ok, top) = run(git, root, &["rev-parse", "--show-toplevel"]);
    info.root = if ok { top.trim().to_string() } else { root.to_string_lossy().to_string() };
    let (ok, st) = run(git, root, &["status", "--porcelain=v1", "-b"]);
    if ok {
        let (b, u, a, bh, ch) = parse_status(&st);
        info.branch = b;
        info.upstream = u;
        info.ahead = a;
        info.behind = bh;
        info.changes = ch;
    }
    let (ok, lg) = run(git, root, &["log", "--oneline", "-n", "15"]);
    if ok {
        info.log = lg
            .lines()
            .filter_map(|l| {
                let (h, s) = l.split_once(' ')?;
                Some((h.to_string(), s.to_string()))
            })
            .collect();
    }
    let (ok, br) = run(git, root, &["branch", "--format=%(refname:short)"]);
    if ok {
        info.branches = br.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
    }
    info
}

fn write_gitignore(root: &Path) {
    let p = root.join(".gitignore");
    if !p.exists() {
        let body = "# build output and local environments\ntarget/\n.venv/\n__pycache__/\n*.pyc\n*.o\n*.obj\n*.exe\na.out\nnode_modules/\n.vscode/\n*.log\n";
        let _ = std::fs::write(p, body);
    }
}

pub fn run_op(git: &Path, root: &Path, op: GitOp) -> GitResult {
    let mut output = String::new();
    let mut ok = true;
    let mut diff = None;
    let mut cloned = None;
    match op {
        GitOp::Refresh => {}
        GitOp::Init => {
            let (o, t) = run(git, root, &["init"]);
            ok = o;
            output = t;
            if o {
                write_gitignore(root);
            }
        }
        GitOp::Clone { url, parent } => {
            let (o, t) = run(git, &parent, &["clone", url.as_str()]);
            ok = o;
            output = t;
            if o {
                let name = url.trim_end_matches('/').rsplit(|c| c == '/' || c == ':').next().unwrap_or("repo").trim_end_matches(".git").to_string();
                cloned = Some(parent.join(name));
            }
        }
        GitOp::Stage(p) => {
            let (o, t) = run(git, root, &["add", "--", p.as_str()]);
            ok = o;
            output = t;
        }
        GitOp::StageAll => {
            let (o, t) = run(git, root, &["add", "-A"]);
            ok = o;
            output = t;
        }
        GitOp::Unstage(p) => {
            let (o, t) = run(git, root, &["restore", "--staged", "--", p.as_str()]);
            if o {
                ok = true;
            } else {
                // a repository without commits has nothing to restore from
                let (o2, t2) = run(git, root, &["rm", "--cached", "-q", "--", p.as_str()]);
                ok = o2;
                output = if o2 { String::new() } else { format!("{t}\n{t2}") };
            }
        }
        GitOp::UnstageAll => {
            let (o, t) = run(git, root, &["reset", "-q"]);
            ok = o;
            output = t;
        }
        GitOp::Commit { msg, all } => {
            if all {
                run(git, root, &["add", "-A"]);
            }
            let (o, t) = run(git, root, &["commit", "-m", msg.as_str()]);
            ok = o;
            output = t;
        }
        GitOp::Pull => {
            let (o, t) = run(git, root, &["pull", "--ff-only"]);
            ok = o;
            output = if o { t } else { format!("{t}\n(If the branches diverged, resolve it in a terminal: git pull --rebase)") };
        }
        GitOp::Push => {
            let (o, t) = run(git, root, &["push"]);
            if o || !t.contains("no upstream branch") {
                ok = o;
                output = t;
            } else {
                let (o2, t2) = run(git, root, &["push", "-u", "origin", "HEAD"]);
                ok = o2;
                output = t2;
            }
        }
        GitOp::Fetch => {
            let (o, t) = run(git, root, &["fetch", "--all", "--prune"]);
            ok = o;
            output = t;
        }
        GitOp::Diff { path, staged, untracked } => {
            let text = if untracked {
                let body = std::fs::read_to_string(root.join(&path)).unwrap_or_else(|_| "(not a text file)".to_string());
                body.lines().map(|l| format!("+{l}")).collect::<Vec<_>>().join("\n")
            } else if staged {
                run(git, root, &["diff", "--cached", "--", path.as_str()]).1
            } else {
                run(git, root, &["diff", "--", path.as_str()]).1
            };
            let text = if text.trim().is_empty() { "(no differences)".to_string() } else { text };
            diff = Some((path, text));
        }
        GitOp::Checkout(b) => {
            let (o, t) = run(git, root, &["checkout", b.as_str()]);
            ok = o;
            output = t;
        }
        GitOp::NewBranch(b) => {
            let (o, t) = run(git, root, &["checkout", "-b", b.as_str()]);
            ok = o;
            output = t;
        }
        GitOp::Identity { name, email } => {
            let (o1, t1) = run(git, root, &["config", "--global", "user.name", name.as_str()]);
            let (o2, t2) = run(git, root, &["config", "--global", "user.email", email.as_str()]);
            ok = o1 && o2;
            output = if ok { "Identity saved. You can commit now.".to_string() } else { format!("{t1}\n{t2}") };
        }
    }
    GitResult { info: snapshot(git, root), output, ok, diff, cloned }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_status() {
        let t = "## main...origin/main [ahead 2, behind 1]\n M src/a.rs\nA  new file.txt\n?? notes.md\nR  old.c -> new.c\n";
        let (b, up, a, bh, ch) = parse_status(t);
        assert_eq!((b.as_str(), up, a, bh), ("main", true, 2, 1));
        assert_eq!(ch.len(), 4);
        assert_eq!((ch[0].x, ch[0].y, ch[0].path.as_str()), (' ', 'M', "src/a.rs"));
        assert_eq!(ch[1].path, "new file.txt");
        assert_eq!(ch[3].path, "new.c");
    }

    #[test]
    fn fresh_repo_branch() {
        let (b, up, _, _, ch) = parse_status("## No commits yet on master\n?? a.txt\n");
        assert_eq!((b.as_str(), up, ch.len()), ("master", false, 1));
    }
}

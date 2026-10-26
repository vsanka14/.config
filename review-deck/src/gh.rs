//! Thin wrappers around the gh, git, and tmux CLIs.

use crate::store::{Draft, PrInfo};
use serde::Serialize;
use serde_json::{json, Value};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::OnceLock;

pub fn run(args: &[&str], cwd: Option<&Path>, stdin: Option<&str>) -> Result<String, String> {
    let mut cmd = Command::new(args[0]);
    cmd.args(&args[1..]).stdout(Stdio::piped()).stderr(Stdio::piped());
    cmd.stdin(if stdin.is_some() { Stdio::piped() } else { Stdio::null() });
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    let mut child = cmd.spawn().map_err(|e| format!("{}: {e}", args[0]))?;
    if let (Some(input), Some(mut pipe)) = (stdin, child.stdin.take()) {
        pipe.write_all(input.as_bytes()).map_err(|e| e.to_string())?;
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(if out.stderr.is_empty() { &out.stdout } else { &out.stderr });
        let err = err.trim();
        return Err(if err.is_empty() { format!("{} failed", args[0]) } else { err.to_string() });
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn run_json(args: &[&str]) -> Result<Value, String> {
    let out = run(args, None, None)?;
    if out.trim().is_empty() {
        return Ok(Value::Null);
    }
    serde_json::from_str(&out).map_err(|e| format!("bad JSON from {}: {e}", args.join(" ")))
}

/// `gh api --paginate` prints one JSON array per page.
fn paginated(path: &str) -> Result<Vec<Value>, String> {
    let out = run(&["gh", "api", "--paginate", path], None, None)?;
    let mut items = Vec::new();
    for page in serde_json::Deserializer::from_str(&out).into_iter::<Value>() {
        if let Value::Array(list) = page.map_err(|e| e.to_string())? {
            items.extend(list);
        }
    }
    Ok(items)
}

fn s(v: &Value, path: &[&str]) -> String {
    let mut cur = v;
    for key in path {
        cur = &cur[*key];
    }
    cur.as_str().unwrap_or("").to_string()
}

pub fn me() -> Result<String, String> {
    static LOGIN: OnceLock<String> = OnceLock::new();
    if let Some(login) = LOGIN.get() {
        return Ok(login.clone());
    }
    let login = run(&["gh", "api", "user", "-q", ".login"], None, None)?.trim().to_string();
    Ok(LOGIN.get_or_init(|| login).clone())
}

pub struct Found {
    pub repo: String,
    pub number: u64,
    pub title: String,
    pub author: String,
    pub url: String,
    pub is_draft: bool,
}

pub fn review_requested(repos: &[String]) -> Result<Vec<Found>, String> {
    let mut args = vec![
        "gh", "search", "prs", "--review-requested=@me", "--state=open", "--limit", "100", "--json",
        "number,title,author,url,isDraft,repository",
    ];
    for repo in repos {
        args.extend(["--repo", repo.as_str()]);
    }
    let data = run_json(&args)?;
    Ok(data
        .as_array()
        .map(|items| {
            items
                .iter()
                .map(|item| Found {
                    repo: s(item, &["repository", "nameWithOwner"]),
                    number: item["number"].as_u64().unwrap_or(0),
                    title: s(item, &["title"]),
                    author: s(item, &["author", "login"]),
                    url: s(item, &["url"]),
                    is_draft: item["isDraft"].as_bool().unwrap_or(false),
                })
                .collect()
        })
        .unwrap_or_default())
}

pub fn pr_info(repo: &str, number: u64) -> Result<PrInfo, String> {
    let n = number.to_string();
    let v = run_json(&[
        "gh", "pr", "view", &n, "-R", repo, "--json", "title,author,state,isDraft,headRefOid,headRefName",
    ])?;
    Ok(PrInfo {
        title: s(&v, &["title"]),
        author: s(&v, &["author", "login"]),
        is_draft: v["isDraft"].as_bool().unwrap_or(false),
        head: s(&v, &["headRefOid"]),
        head_ref: s(&v, &["headRefName"]),
        state: s(&v, &["state"]),
    })
}

#[derive(Serialize, Clone)]
pub struct Activity {
    pub user: String,
    pub at: String,
    pub body: String,
}

/// Comments and reviews by other people after `since` (an ISO time). Bots (`svc-*`) are skipped.
pub fn activity_since(repo: &str, number: u64, since: &str, login: &str) -> Result<Vec<Activity>, String> {
    if since.is_empty() {
        return Ok(Vec::new());
    }
    let mut items = Vec::new();
    for kind in ["pulls", "issues"] {
        for c in paginated(&format!("repos/{repo}/{kind}/{number}/comments"))? {
            items.push(Activity { user: s(&c, &["user", "login"]), at: s(&c, &["created_at"]), body: s(&c, &["body"]) });
        }
    }
    for r in paginated(&format!("repos/{repo}/pulls/{number}/reviews"))? {
        let body = s(&r, &["body"]);
        if !body.is_empty() {
            items.push(Activity { user: s(&r, &["user", "login"]), at: s(&r, &["submitted_at"]), body });
        }
    }
    items.retain(|a| a.user != login && a.at.as_str() > since && !a.user.starts_with("svc-"));
    Ok(items)
}

/// Post the drafts as one COMMENT review. Return the review URL.
pub fn post_review(repo: &str, number: u64, commit: &str, drafts: &[Draft]) -> Result<String, String> {
    let comments: Vec<Value> = drafts
        .iter()
        .map(|d| {
            let mut c = json!({"path": d.path, "line": d.line, "side": d.side, "body": d.body});
            if let Some(start) = d.start_line.filter(|s| *s < d.line) {
                c["start_line"] = json!(start);
                c["start_side"] = json!(d.side);
            }
            c
        })
        .collect();
    let payload = json!({"commit_id": commit, "event": "COMMENT", "comments": comments}).to_string();
    let path = format!("repos/{repo}/pulls/{number}/reviews");
    let out = run(&["gh", "api", &path, "--method", "POST", "--input", "-"], None, Some(&payload))?;
    let v: Value = serde_json::from_str(&out).unwrap_or(Value::Null);
    Ok(s(&v, &["html_url"]))
}

pub fn approve(repo: &str, number: u64, body: &str) -> Result<String, String> {
    run(&["gh", "pr", "review", &number.to_string(), "-R", repo, "--approve", "--body", body], None, None)
}

pub fn current_branch(path: &Path) -> Result<String, String> {
    Ok(run(&["git", "rev-parse", "--abbrev-ref", "HEAD"], Some(path), None)?.trim().to_string())
}

/// `gh pr checkout` without --force. Refuse when tracked files have changes.
pub fn checkout(repo: &str, number: u64, path: &Path) -> Result<String, String> {
    let dirty = run(&["git", "status", "--porcelain", "--untracked-files=no"], Some(path), None)?;
    if !dirty.trim().is_empty() {
        return Err(format!("{} has uncommitted changes; commit or stash them first", path.display()));
    }
    run(&["gh", "pr", "checkout", &number.to_string(), "-R", repo], Some(path), None)?;
    current_branch(path)
}

pub fn in_tmux() -> bool {
    std::env::var_os("TMUX").is_some()
}

pub fn tmux(args: &[&str]) -> Result<String, String> {
    let mut full = vec!["tmux"];
    full.extend_from_slice(args);
    run(&full, None, None)
}

/// True when a tmux window that uses this PR's Copilot session (`rd-<n>-diff` or `rd-<n>-chat`) is open.
pub fn pr_window_open(number: u64) -> bool {
    if !in_tmux() {
        return false;
    }
    let names = [format!("rd-{number}-diff"), format!("rd-{number}-chat")];
    tmux(&["list-windows", "-a", "-F", "#{window_name}"])
        .map(|out| out.lines().any(|name| names.iter().any(|n| n == name)))
        .unwrap_or(false)
}

pub fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

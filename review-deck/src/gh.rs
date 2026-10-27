//! Thin wrappers around the gh, git, and tmux CLIs.

use crate::store::{Comment, Draft, PrInfo, Thread, CONVERSATION};
use serde::Serialize;
use serde_json::{json, Value};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::OnceLock;

pub fn run(args: &[&str], cwd: Option<&Path>, stdin: Option<&str>) -> Result<String, String> {
    let mut cmd = Command::new(args[0]);
    cmd.args(&args[1..])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    cmd.stdin(if stdin.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    });
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    let mut child = cmd.spawn().map_err(|e| format!("{}: {e}", args[0]))?;
    if let (Some(input), Some(mut pipe)) = (stdin, child.stdin.take()) {
        pipe.write_all(input.as_bytes())
            .map_err(|e| e.to_string())?;
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(if out.stderr.is_empty() {
            &out.stdout
        } else {
            &out.stderr
        });
        let err = err.trim();
        return Err(if err.is_empty() {
            format!("{} failed", args[0])
        } else {
            err.to_string()
        });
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

static LOGIN: OnceLock<String> = OnceLock::new();

/// Your login when it is known, without a call to GitHub.
pub fn me_cached() -> Option<String> {
    LOGIN.get().cloned()
}

pub fn me() -> Result<String, String> {
    if let Some(login) = LOGIN.get() {
        return Ok(login.clone());
    }
    let login = run(&["gh", "api", "user", "-q", ".login"], None, None)?
        .trim()
        .to_string();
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

/// Open PRs that request your review: only direct requests, or also requests to your teams.
pub fn review_requested(teams: bool) -> Result<Vec<Found>, String> {
    let mut args = vec![
        "gh",
        "search",
        "prs",
        "--state=open",
        "--limit",
        "100",
        "--json",
        "number,title,author,url,isDraft,repository",
    ];
    args.extend(if teams {
        ["--review-requested=@me"].as_slice()
    } else {
        ["--", "user-review-requested:@me"].as_slice()
    });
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
        "gh",
        "pr",
        "view",
        &n,
        "-R",
        repo,
        "--json",
        "title,author,state,isDraft,headRefOid,baseRefName",
    ])?;
    Ok(PrInfo {
        title: s(&v, &["title"]),
        author: s(&v, &["author", "login"]),
        is_draft: v["isDraft"].as_bool().unwrap_or(false),
        head: s(&v, &["headRefOid"]),
        base_ref: s(&v, &["baseRefName"]),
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
pub fn activity_since(
    repo: &str,
    number: u64,
    since: &str,
    login: &str,
) -> Result<Vec<Activity>, String> {
    if since.is_empty() {
        return Ok(Vec::new());
    }
    let mut items = Vec::new();
    for kind in ["pulls", "issues"] {
        for c in paginated(&format!("repos/{repo}/{kind}/{number}/comments"))? {
            items.push(Activity {
                user: s(&c, &["user", "login"]),
                at: s(&c, &["created_at"]),
                body: s(&c, &["body"]),
            });
        }
    }
    for r in paginated(&format!("repos/{repo}/pulls/{number}/reviews"))? {
        let body = s(&r, &["body"]);
        if !body.is_empty() {
            items.push(Activity {
                user: s(&r, &["user", "login"]),
                at: s(&r, &["submitted_at"]),
                body,
            });
        }
    }
    items.retain(|a| a.user != login && a.at.as_str() > since && !a.user.starts_with("svc-"));
    Ok(items)
}

/// Post the drafts as one COMMENT review. Return the review URL.
pub fn post_review(
    repo: &str,
    number: u64,
    commit: &str,
    drafts: &[Draft],
) -> Result<String, String> {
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
    let payload =
        json!({"commit_id": commit, "event": "COMMENT", "comments": comments}).to_string();
    let path = format!("repos/{repo}/pulls/{number}/reviews");
    let out = run(
        &["gh", "api", &path, "--method", "POST", "--input", "-"],
        None,
        Some(&payload),
    )?;
    let v: Value = serde_json::from_str(&out).unwrap_or(Value::Null);
    Ok(s(&v, &["html_url"]))
}

const THREADS_QUERY: &str = "query($owner: String!, $name: String!, $n: Int!) {
  repository(owner: $owner, name: $name) { pullRequest(number: $n) {
    reviewThreads(first: 100) { nodes { id isResolved isOutdated path line originalLine
      comments(first: 100) { nodes { databaseId author { login } body createdAt } } } }
    comments(first: 100) { nodes { author { login } body createdAt } }
    reviews(first: 100) { nodes { author { login } body submittedAt } }
  } } }";

fn comment(c: &Value, at: &str) -> Comment {
    Comment {
        user: s(c, &["author", "login"]),
        at: s(c, &[at]),
        body: s(c, &["body"]).trim().to_string(),
    }
}

/// The review threads and the top-level conversation of a PR. Threads with only `bot` comments are dropped, and
/// so are bot comments in the conversation.
pub fn threads(repo: &str, number: u64, bot: impl Fn(&str) -> bool) -> Result<Vec<Thread>, String> {
    let (owner, name) = repo.split_once('/').ok_or("bad repo name")?;
    let (q, o, nm, n) = (
        format!("query={THREADS_QUERY}"),
        format!("owner={owner}"),
        format!("name={name}"),
        format!("n={number}"),
    );
    let v = run_json(&[
        "gh", "api", "graphql", "-f", &q, "-f", &o, "-f", &nm, "-F", &n,
    ])?;
    let pr = &v["data"]["repository"]["pullRequest"];
    let login = me()?;
    let nodes = |path: &[&str]| -> Vec<Value> {
        let mut cur = pr;
        for key in path {
            cur = &cur[*key];
        }
        cur["nodes"].as_array().cloned().unwrap_or_default()
    };
    let mention = format!("@{}", login.trim_end_matches("_LinkedIn"));
    let finish = |mut t: Thread| -> Option<Thread> {
        t.comments
            .retain(|c| !c.body.is_empty() && !(t.id == CONVERSATION && bot(&c.user)));
        let people: Vec<&Comment> = t.comments.iter().filter(|c| !bot(&c.user)).collect();
        t.last_is_mine = people.last().is_some_and(|c| c.user == login);
        t.involved = t
            .comments
            .iter()
            .any(|c| c.user == login || c.body.contains(&mention));
        (!people.is_empty()).then_some(t)
    };
    let mut out = Vec::new();
    for t in nodes(&["reviewThreads"]) {
        let comments = t["comments"]["nodes"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        let line = t["line"]
            .as_u64()
            .or(t["originalLine"].as_u64())
            .unwrap_or(0) as u32;
        out.extend(finish(Thread {
            id: s(&t, &["id"]),
            path: s(&t, &["path"]),
            line,
            resolved: t["isResolved"].as_bool().unwrap_or(false),
            outdated: t["isOutdated"].as_bool().unwrap_or(false),
            reply_to: comments
                .first()
                .and_then(|c| c["databaseId"].as_u64())
                .unwrap_or(0),
            comments: comments.iter().map(|c| comment(c, "createdAt")).collect(),
            ..Default::default()
        }));
    }
    let mut talk: Vec<Comment> = nodes(&["comments"])
        .iter()
        .map(|c| comment(c, "createdAt"))
        .collect();
    talk.extend(
        nodes(&["reviews"])
            .iter()
            .map(|r| comment(r, "submittedAt")),
    );
    talk.sort_by(|a, b| a.at.cmp(&b.at));
    out.extend(finish(Thread {
        id: CONVERSATION.into(),
        comments: talk,
        ..Default::default()
    }));
    Ok(out)
}

/// Reply in a review thread, or add a top-level comment for the conversation.
pub fn reply(repo: &str, number: u64, thread: &Thread, body: &str) -> Result<(), String> {
    let path = if thread.conversation() {
        format!("repos/{repo}/issues/{number}/comments")
    } else {
        format!(
            "repos/{repo}/pulls/{number}/comments/{}/replies",
            thread.reply_to
        )
    };
    let payload = json!({ "body": body }).to_string();
    run(
        &["gh", "api", &path, "--method", "POST", "--input", "-"],
        None,
        Some(&payload),
    )
    .map(|_| ())
}

/// Resolve a review thread, or open it again.
pub fn resolve(thread_id: &str, resolve: bool) -> Result<(), String> {
    let op = if resolve {
        "resolveReviewThread"
    } else {
        "unresolveReviewThread"
    };
    let q = format!("query=mutation($id: ID!) {{ {op}(input: {{threadId: $id}}) {{ thread {{ isResolved }} }} }}");
    run(
        &[
            "gh",
            "api",
            "graphql",
            "-f",
            &q,
            "-f",
            &format!("id={thread_id}"),
        ],
        None,
        None,
    )
    .map(|_| ())
}

pub fn approve(repo: &str, number: u64, body: &str) -> Result<String, String> {
    run(
        &[
            "gh",
            "pr",
            "review",
            &number.to_string(),
            "-R",
            repo,
            "--approve",
            "--body",
            body,
        ],
        None,
        None,
    )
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

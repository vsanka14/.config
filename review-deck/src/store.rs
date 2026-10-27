//! Persistent PR review state and the pure logic that changes it.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

pub fn now_iso() -> String {
    chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

pub fn short(sha: &str) -> &str {
    &sha[..sha.len().min(7)]
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    #[default]
    New,
    Reviewing,
    Reviewed,
    DraftReady,
    Posted,
    Updated,
    Replied,
    Ready,
    Approved,
    Merged,
    Closed,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Status::New => "new",
            Status::Reviewing => "reviewing",
            Status::Reviewed => "reviewed",
            Status::DraftReady => "draft ready",
            Status::Posted => "posted",
            Status::Updated => "updated",
            Status::Replied => "replied",
            Status::Ready => "ready to approve",
            Status::Approved => "approved",
            Status::Merged => "merged",
            Status::Closed => "closed",
        }
    }

    pub fn needs_you(self) -> bool {
        matches!(
            self,
            Status::New
                | Status::Reviewed
                | Status::DraftReady
                | Status::Updated
                | Status::Replied
                | Status::Ready
        )
    }

    pub fn done(self) -> bool {
        matches!(self, Status::Merged | Status::Closed)
    }

    /// The inbox group of a PR with this status.
    pub fn group(self) -> Group {
        match self {
            Status::New => Group::New,
            Status::Posted => Group::Waiting,
            Status::Approved | Status::Merged | Status::Closed => Group::Done,
            _ => Group::NeedsYou,
        }
    }
}

/// The inbox groups, in screen order: what each PR needs from you.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Hash)]
pub enum Group {
    NeedsYou,
    Waiting,
    New,
    Done,
}

impl Group {
    pub const ALL: [Group; 4] = [Group::NeedsYou, Group::Waiting, Group::New, Group::Done];

    pub fn label(self) -> &'static str {
        match self {
            Group::NeedsYou => "Needs you",
            Group::Waiting => "Waiting on author",
            Group::New => "New",
            Group::Done => "Done",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Critical,
    Important,
    #[default]
    Minor,
}

impl Severity {
    fn parse(raw: &str) -> Self {
        match raw.to_lowercase().as_str() {
            "critical" => Severity::Critical,
            "important" | "high" | "medium" => Severity::Important,
            _ => Severity::Minor,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Severity::Critical => "critical",
            Severity::Important => "important",
            Severity::Minor => "minor",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    #[default]
    Undecided,
    Valid,
    Invalid,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "snake_case")]
pub enum Priority {
    Blocking,
    #[default]
    Suggestion,
    Question,
    Nit,
    Praise,
}

impl Priority {
    const ALL: [Priority; 5] = [
        Priority::Blocking,
        Priority::Suggestion,
        Priority::Question,
        Priority::Nit,
        Priority::Praise,
    ];

    fn parse(raw: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|p| p.label() == raw.to_lowercase())
            .unwrap_or_default()
    }

    pub fn label(self) -> &'static str {
        match self {
            Priority::Blocking => "blocking",
            Priority::Suggestion => "suggestion",
            Priority::Question => "question",
            Priority::Nit => "nit",
            Priority::Praise => "praise",
        }
    }

    pub fn next(self) -> Self {
        let i = Self::ALL.iter().position(|p| *p == self).unwrap_or(0);
        Self::ALL[(i + 1) % Self::ALL.len()]
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Finding {
    pub id: u32,
    pub severity: Severity,
    pub path: String,
    pub line: u32,
    pub title: String,
    pub summary: String,
    pub decision: Decision,
    pub explanation: String,
    /// bug, security, performance, rule, requirement, design, or test.
    pub category: String,
    /// high, medium, or low: how sure the agent is that the finding is real.
    pub confidence: String,
}

/// A finding that you marked not real. Later reviews of the same repo get these, so they do not raise it again.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Lesson {
    pub repo: String,
    pub title: String,
    pub summary: String,
    pub at: String,
}

/// The most lessons to keep for each repo.
const LESSONS_PER_REPO: usize = 30;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Draft {
    pub id: u32,
    pub path: String,
    pub line: u32,
    pub start_line: Option<u32>,
    pub side: String,
    pub priority: Priority,
    pub body: String,
    pub include: bool,
    /// The id of the finding that the comment is for; `None` for a general note.
    pub finding: Option<u32>,
}

impl Default for Draft {
    fn default() -> Self {
        Draft {
            id: 0,
            path: String::new(),
            line: 0,
            start_line: None,
            side: "RIGHT".into(),
            priority: Priority::default(),
            body: String::new(),
            include: true,
            finding: None,
        }
    }
}

/// One comment in a GitHub conversation.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Comment {
    pub user: String,
    pub at: String,
    pub body: String,
}

/// The id of the thread that holds the PR's top-level comments.
pub const CONVERSATION: &str = "conversation";

/// A review thread on a line of the PR, or the top-level PR conversation (id `conversation`).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Thread {
    /// The GraphQL node id that resolves the thread.
    pub id: String,
    pub path: String,
    pub line: u32,
    pub resolved: bool,
    pub outdated: bool,
    /// The REST id of the first comment. A reply goes to it.
    pub reply_to: u64,
    pub comments: Vec<Comment>,
    /// True when the last comment by a person is yours, so the other person must answer.
    pub last_is_mine: bool,
    /// True when you wrote in the thread or someone mentions you in it.
    pub involved: bool,
    /// Your reply that is not posted yet.
    pub reply: String,
}

impl Thread {
    pub fn conversation(&self) -> bool {
        self.id == CONVERSATION
    }

    /// Open, you take part, and a person other than you has the last word.
    pub fn needs_you(&self) -> bool {
        !self.resolved && self.involved && !self.last_is_mine && !self.comments.is_empty()
    }
}

/// Fresh threads from GitHub, with the unposted replies of the old ones. Threads that need you come first.
pub fn merge_threads(old: &[Thread], mut new: Vec<Thread>) -> Vec<Thread> {
    for t in &mut new {
        if let Some(o) = old.iter().find(|o| o.id == t.id) {
            t.reply = o.reply.clone();
        }
    }
    let rank = |t: &Thread| match (t.needs_you(), t.resolved, t.involved) {
        (true, _, _) => 0,
        (_, false, true) => 1,
        (_, false, false) => 2,
        _ => 3,
    };
    new.sort_by_key(|t| (rank(t), t.conversation()));
    new
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Verdict {
    pub ready: bool,
    pub summary: String,
    pub at: String,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    You,
    #[default]
    Agent,
    Error,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Entry {
    pub role: Role,
    pub text: String,
    pub at: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Pr {
    pub key: String,
    pub repo: String,
    pub number: u64,
    pub title: String,
    pub author: String,
    pub url: String,
    pub is_draft: bool,
    pub head_sha: String,
    pub base_ref: String,
    pub status: Status,
    pub note: String,
    pub session_id: String,
    pub session_started: bool,
    pub reviewed_sha: String,
    pub draft_sha: String,
    pub posted_sha: String,
    pub posted_at: String,
    pub posted_url: String,
    pub posted: Vec<Draft>,
    pub findings: Vec<Finding>,
    /// What the PR does, its files, and a flow diagram, as Markdown.
    pub overview: String,
    pub drafts: Vec<Draft>,
    pub verdict: Option<Verdict>,
    pub transcript: Vec<Entry>,
    pub added_at: String,
    pub updated_at: String,
    /// Added by hand, so a poll does not remove it.
    pub pinned: bool,
    /// Review threads and the PR conversation, from the last fetch.
    pub threads: Vec<Thread>,
    /// The approval text for this PR. Empty means `approve_body` from the config.
    pub approve_body: String,
}

pub fn pr_key(repo: &str, number: u64) -> String {
    format!("{repo}#{number}")
}

impl Pr {
    /// The index of the draft for the finding at `index`: linked by id, else a general draft on the same lines.
    pub fn draft_for(&self, index: usize) -> Option<usize> {
        let f = self.findings.get(index)?;
        self.drafts
            .iter()
            .position(|d| d.finding == Some(f.id))
            .or_else(|| {
                self.drafts.iter().position(|d| {
                    d.finding.is_none() && d.path == f.path && d.line.abs_diff(f.line) <= 3
                })
            })
    }

    pub fn new(repo: &str, number: u64) -> Self {
        Pr {
            key: pr_key(repo, number),
            repo: repo.into(),
            number,
            url: format!("https://github.com/{repo}/pull/{number}"),
            session_id: uuid::Uuid::new_v4().to_string(),
            added_at: now_iso(),
            updated_at: now_iso(),
            ..Default::default()
        }
    }

    /// A review request that you did not start work on.
    pub fn untouched(&self) -> bool {
        self.status == Status::New
            && !self.pinned
            && !self.session_started
            && self.findings.is_empty()
            && self.drafts.is_empty()
    }

    pub fn has_open_important(&self) -> bool {
        self.findings
            .iter()
            .any(|f| f.severity != Severity::Minor && f.decision != Decision::Invalid)
    }

    pub fn add_transcript(&mut self, role: Role, text: &str) {
        self.transcript.push(Entry {
            role,
            text: text.into(),
            at: now_iso(),
        });
        let extra = self.transcript.len().saturating_sub(60);
        self.transcript.drain(..extra);
        self.touch();
    }

    pub fn touch(&mut self) {
        self.updated_at = now_iso();
    }
}

/// The step that produced an agent reply.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Review,
    Rereview,
    Explain,
    Draft,
    Chat,
    Overview,
    Reply,
}

/// Facts about a PR from one GitHub poll.
#[derive(Clone, Debug, Default)]
pub struct PrInfo {
    pub title: String,
    pub author: String,
    pub is_draft: bool,
    pub head: String,
    pub base_ref: String,
    pub state: String,
}

#[derive(Serialize, Deserialize, Default)]
struct StateFile {
    prs: BTreeMap<String, Pr>,
    #[serde(default)]
    lessons: Vec<Lesson>,
}

pub struct Store {
    path: PathBuf,
    pub prs: BTreeMap<String, Pr>,
    pub lessons: Vec<Lesson>,
}

impl Store {
    pub fn load(dir: PathBuf) -> Result<Self, String> {
        let path = dir.join("state.json");
        let file = match fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str::<StateFile>(&text)
                .map_err(|e| format!("{} is not valid: {e}", path.display()))?,
            Err(_) => StateFile::default(),
        };
        Ok(Store {
            path,
            prs: file.prs,
            lessons: file.lessons,
        })
    }

    pub fn save(&self) -> Result<(), String> {
        let dir = self.path.parent().unwrap_or(&self.path);
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let tmp = self.path.with_extension("tmp");
        let file = StateFile {
            prs: self.prs.clone(),
            lessons: self.lessons.clone(),
        };
        let text = serde_json::to_string_pretty(&file).map_err(|e| e.to_string())?;
        fs::write(&tmp, text).map_err(|e| e.to_string())?;
        fs::rename(&tmp, &self.path).map_err(|e| e.to_string())
    }

    /// Remember a finding that you marked not real (`add`), or forget it when you change your mind.
    pub fn learn(&mut self, repo: &str, f: &Finding, add: bool) {
        self.lessons
            .retain(|l| !(l.repo == repo && l.title == f.title));
        if !add {
            return;
        }
        self.lessons.push(Lesson {
            repo: repo.into(),
            title: f.title.clone(),
            summary: f.summary.clone(),
            at: now_iso(),
        });
        let count = self.lessons.iter().filter(|l| l.repo == repo).count();
        if count > LESSONS_PER_REPO {
            let oldest = self
                .lessons
                .iter()
                .position(|l| l.repo == repo)
                .expect("count > 0");
            self.lessons.remove(oldest);
        }
    }

    pub fn lessons_for(&self, repo: &str) -> Vec<Lesson> {
        self.lessons
            .iter()
            .filter(|l| l.repo == repo)
            .cloned()
            .collect()
    }

    pub fn upsert(&mut self, repo: &str, number: u64) -> &mut Pr {
        self.prs
            .entry(pr_key(repo, number))
            .or_insert_with(|| Pr::new(repo, number))
    }

    /// Keys in display order, grouped by repo. In each repo: started PRs that need you, new requests, waiting PRs,
    /// then finished PRs, newest first. The repo with the most urgent PR comes first.
    pub fn sorted_keys(&self) -> Vec<String> {
        let rank = |pr: &Pr| match pr.status {
            s if s.done() => 3,
            Status::New => 1,
            s if s.needs_you() => 0,
            _ => 2,
        };
        let mut prs: Vec<&Pr> = self.prs.values().collect();
        prs.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        prs.sort_by_key(|pr| rank(pr));
        let mut repos: Vec<&str> = Vec::new();
        for pr in &prs {
            if !repos.contains(&pr.repo.as_str()) {
                repos.push(&pr.repo);
            }
        }
        prs.sort_by_key(|pr| repos.iter().position(|r| *r == pr.repo));
        prs.into_iter().map(|pr| pr.key.clone()).collect()
    }
}

const FENCE: &str = "```review-deck-json";

/// Byte ranges of each review-deck-json block: (block start, content start, content end, block end).
fn fences(text: &str) -> Vec<(usize, usize, usize, usize)> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(rel) = text[from..].find(FENCE) {
        let start = from + rel;
        let Some(nl) = text[start..].find('\n') else {
            break;
        };
        let body = start + nl + 1;
        let Some(close) = text[body..].find("\n```") else {
            break;
        };
        let end = body + close;
        out.push((start, body, end, end + 4));
        from = end + 4;
    }
    out
}

/// The last valid review-deck-json object in an agent reply.
pub fn extract_json(text: &str) -> Option<Value> {
    fences(text)
        .into_iter()
        .rev()
        .filter_map(|(_, body, end, _)| serde_json::from_str::<Value>(&text[body..end]).ok())
        .find(Value::is_object)
}

pub fn strip_json(text: &str) -> String {
    let mut out = String::new();
    let mut last = 0;
    for (start, _, _, end) in fences(text) {
        out.push_str(&text[last..start]);
        last = end;
    }
    out.push_str(&text[last..]);
    out.trim().to_string()
}

fn text(v: &Value, key: &str) -> String {
    v.get(key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string()
}

fn number(v: &Value, key: &str) -> Option<u32> {
    match v.get(key)? {
        Value::Number(n) => n.as_u64().map(|n| n as u32),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

fn list<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    v.get(key)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

fn norm_finding(raw: &Value, index: u32) -> Finding {
    Finding {
        id: number(raw, "id").filter(|id| *id > 0).unwrap_or(index),
        severity: Severity::parse(&text(raw, "severity")),
        path: text(raw, "path"),
        line: number(raw, "line").unwrap_or(0),
        title: text(raw, "title"),
        summary: text(raw, "summary"),
        category: text(raw, "category").to_lowercase(),
        confidence: confidence(&text(raw, "confidence")),
        ..Default::default()
    }
}

fn confidence(raw: &str) -> String {
    let raw = raw.to_lowercase();
    if ["high", "medium", "low"].contains(&raw.as_str()) {
        raw
    } else {
        String::new()
    }
}

/// The overview block as Markdown: purpose, changed files, and a flow diagram.
pub fn render_overview(v: &Value) -> String {
    let mut out = String::new();
    let purpose = text(v, "purpose");
    if !purpose.is_empty() {
        out.push_str(&format!("## What it does\n{purpose}\n\n"));
    }
    let files = list(v, "files");
    if !files.is_empty() {
        out.push_str("## Files\n");
        for f in files {
            out.push_str(&format!("- `{}`  {}\n", text(f, "path"), text(f, "change")));
        }
        out.push('\n');
    }
    let diagram = v
        .get("diagram")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim_end();
    if !diagram.trim().is_empty() {
        out.push_str(&format!("## Flow\n```text\n{diagram}\n```\n\n"));
    }
    let risk = text(v, "risk");
    if !risk.is_empty() {
        out.push_str(&format!("## Look closely at\n{risk}\n"));
    }
    out.trim_end().to_string()
}

/// Replace the findings, but keep the user's decision and the explanation for the same finding.
pub fn merge_findings(old: &[Finding], new: &[Value]) -> Vec<Finding> {
    let mut merged: Vec<Finding> = new
        .iter()
        .enumerate()
        .map(|(i, raw)| {
            let mut f = norm_finding(raw, i as u32 + 1);
            if let Some(prior) = old.iter().find(|p| p.id == f.id && p.path == f.path) {
                f.decision = prior.decision;
                f.explanation = prior.explanation.clone();
                if f.category.is_empty() {
                    f.category = prior.category.clone();
                }
                if f.confidence.is_empty() {
                    f.confidence = prior.confidence.clone();
                }
            }
            f
        })
        .collect();
    merged.sort_by_key(|f| (f.severity, f.id));
    merged
}

fn norm_draft(raw: &Value, index: u32) -> Draft {
    let side = text(raw, "side");
    Draft {
        id: number(raw, "id").filter(|id| *id > 0).unwrap_or(index),
        path: text(raw, "path"),
        line: number(raw, "line").unwrap_or(0),
        start_line: number(raw, "start_line").filter(|n| *n > 0),
        side: if side.is_empty() {
            "RIGHT".into()
        } else {
            side
        },
        priority: Priority::parse(&text(raw, "priority")),
        body: text(raw, "body"),
        include: raw.get("include").and_then(Value::as_bool).unwrap_or(true),
        finding: number(raw, "finding"),
    }
}

/// Change the PR state from the structured block of one agent reply.
pub fn apply_agent_json(pr: &mut Pr, data: &Value, kind: Kind) {
    if !data.is_object() {
        return;
    }
    if kind == Kind::Rereview {
        // A re-review reports only open issues, so old decisions do not apply.
        pr.findings = merge_findings(&[], list(data, "findings"));
    } else if data.get("findings").is_some() {
        pr.findings = merge_findings(&pr.findings, list(data, "findings"));
    }
    if let Some(overview) = data.get("overview").filter(|v| v.is_object()) {
        let text = render_overview(overview);
        if !text.is_empty() {
            pr.overview = text;
        }
    }
    for meta in list(data, "finding_meta") {
        let id = number(meta, "id");
        if let Some(f) = pr.findings.iter_mut().find(|f| Some(f.id) == id) {
            let category = text(meta, "category").to_lowercase();
            if !category.is_empty() {
                f.category = category;
            }
            let level = confidence(&text(meta, "confidence"));
            if !level.is_empty() {
                f.confidence = level;
            }
        }
    }
    if let Some(reply) = data.get("reply").filter(|v| v.is_object()) {
        let (id, body) = (text(reply, "thread"), text(reply, "body"));
        if let Some(t) = pr
            .threads
            .iter_mut()
            .find(|t| t.id == id)
            .filter(|_| !body.is_empty())
        {
            t.reply = body;
        }
    }
    let head = text(data, "head_sha");
    if data.get("drafts").is_some() {
        pr.drafts = list(data, "drafts")
            .iter()
            .enumerate()
            .map(|(i, d)| norm_draft(d, i as u32 + 1))
            .collect();
        pr.draft_sha = if head.is_empty() {
            pr.head_sha.clone()
        } else {
            head.clone()
        };
        if !pr.drafts.is_empty() {
            pr.status = Status::DraftReady;
        }
    }
    if !head.is_empty() && matches!(kind, Kind::Review | Kind::Rereview) {
        pr.reviewed_sha = head;
    }
    match kind {
        Kind::Review => {
            pr.status = if pr.findings.is_empty() {
                Status::Ready
            } else {
                Status::Reviewed
            }
        }
        Kind::Rereview => {
            let ready = data.get("ready").and_then(Value::as_bool).unwrap_or(false)
                && !pr.has_open_important();
            pr.verdict = Some(Verdict {
                ready,
                summary: text(data, "summary"),
                at: now_iso(),
            });
            pr.status = if ready {
                Status::Ready
            } else {
                Status::Reviewed
            };
        }
        _ => {}
    }
}

pub fn mark_posted(pr: &mut Pr, url: &str) {
    let included: Vec<Draft> = pr.drafts.iter().filter(|d| d.include).cloned().collect();
    pr.posted.extend(included);
    pr.posted_sha = if pr.draft_sha.is_empty() {
        pr.head_sha.clone()
    } else {
        pr.draft_sha.clone()
    };
    pr.posted_at = now_iso();
    pr.posted_url = url.into();
    pr.drafts.clear();
    pr.status = Status::Posted;
}

/// Update the PR from a GitHub poll. Return a short notice when the user must act.
pub fn apply_poll(pr: &mut Pr, info: &PrInfo, replies: usize) -> Option<&'static str> {
    if !info.title.is_empty() {
        pr.title = info.title.clone();
    }
    if !info.author.is_empty() {
        pr.author = info.author.clone();
    }
    pr.is_draft = info.is_draft;
    if !info.head.is_empty() {
        pr.head_sha = info.head.clone();
    }
    if !info.base_ref.is_empty() {
        pr.base_ref = info.base_ref.clone();
    }
    let head = pr.head_sha.clone();
    let moved = !pr.reviewed_sha.is_empty() && head != pr.reviewed_sha;
    match info.state.as_str() {
        "MERGED" if pr.status != Status::Merged => {
            pr.status = Status::Merged;
            return Some("merged");
        }
        "CLOSED" if pr.status != Status::Closed => {
            pr.status = Status::Closed;
            return Some("closed");
        }
        _ => {}
    }
    if moved && matches!(pr.status, Status::Posted | Status::Ready | Status::Approved) {
        pr.status = Status::Updated;
        pr.note = format!(
            "new commits ({} → {})",
            short(&pr.reviewed_sha),
            short(&head)
        );
        return Some("new commits");
    }
    if moved && matches!(pr.status, Status::Reviewed | Status::DraftReady) {
        pr.note = format!(
            "head moved since review ({} → {})",
            short(&pr.reviewed_sha),
            short(&head)
        );
    }
    if pr.status == Status::Posted && replies > 0 {
        pr.status = Status::Replied;
        pr.note = format!("{replies} new reply/comment(s)");
        return Some("new replies");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn draft_for_prefers_the_link_then_the_place() {
        let finding = |id, line| Finding {
            id,
            path: "a.js".into(),
            line,
            ..Default::default()
        };
        let draft = |finding, line| Draft {
            finding,
            path: "a.js".into(),
            line,
            ..Default::default()
        };
        let mut pr = Pr::new("o/r", 1);
        pr.findings = vec![finding(1, 10), finding(2, 50), finding(3, 90)];
        pr.drafts = vec![draft(None, 12), draft(Some(2), 10), draft(Some(9), 90)];
        assert_eq!(pr.draft_for(0), Some(0), "no link: the nearby draft");
        assert_eq!(pr.draft_for(1), Some(1), "the link wins over the place");
        assert_eq!(
            pr.draft_for(2),
            None,
            "a draft linked to another finding is not used"
        );
        assert_eq!(pr.draft_for(3), None);
    }

    fn block(v: Value) -> String {
        format!("Summary text\n\n```review-deck-json\n{v}\n```")
    }

    fn pr() -> Pr {
        Pr::new("o/r", 7)
    }

    #[test]
    fn extract_uses_last_valid_block() {
        let text = format!(
            "{}\n{}\n```review-deck-json\n{{bad\n```",
            block(json!({"a": 1})),
            block(json!({"a": 2}))
        );
        assert_eq!(extract_json(&text), Some(json!({"a": 2})));
        assert_eq!(extract_json("no block"), None);
        assert_eq!(strip_json(&block(json!({"a": 1}))), "Summary text");
    }

    #[test]
    fn review_sorts_findings_and_sets_sha() {
        let mut pr = pr();
        let data = json!({"head_sha": "abc", "findings": [
            {"id": 2, "severity": "minor", "path": "a.js", "line": 3, "title": "m"},
            {"id": 1, "severity": "high", "path": "b.js", "line": "4", "title": "i"}]});
        apply_agent_json(&mut pr, &data, Kind::Review);
        assert_eq!(pr.status, Status::Reviewed);
        assert_eq!(pr.reviewed_sha, "abc");
        assert_eq!(
            pr.findings.iter().map(|f| f.id).collect::<Vec<_>>(),
            vec![1, 2]
        );
        assert_eq!(pr.findings[0].severity, Severity::Important);
        assert_eq!(pr.findings[0].line, 4);
    }

    #[test]
    fn review_without_findings_is_ready() {
        let mut pr = pr();
        apply_agent_json(
            &mut pr,
            &json!({"head_sha": "abc", "findings": []}),
            Kind::Review,
        );
        assert_eq!(pr.status, Status::Ready);
    }

    #[test]
    fn chat_keeps_decisions() {
        let mut pr = pr();
        let f =
            json!({"findings": [{"id": 1, "severity": "important", "path": "a.js", "line": 1}]});
        apply_agent_json(&mut pr, &f, Kind::Review);
        pr.findings[0].decision = Decision::Valid;
        apply_agent_json(&mut pr, &f, Kind::Chat);
        assert_eq!(pr.findings[0].decision, Decision::Valid);
    }

    #[test]
    fn drafts_then_post() {
        let mut pr = pr();
        pr.head_sha = "h1".into();
        let data = json!({"head_sha": "h1", "drafts": [
            {"id": 1, "path": "a.js", "line": 5, "priority": "blocking", "body": "Could we?"},
            {"id": 2, "path": "a.js", "line": 9, "priority": "weird", "body": "x", "include": false}]});
        apply_agent_json(&mut pr, &data, Kind::Draft);
        assert_eq!(pr.status, Status::DraftReady);
        assert_eq!(pr.drafts[1].priority, Priority::Suggestion);
        mark_posted(&mut pr, "http://u");
        assert_eq!(pr.status, Status::Posted);
        assert_eq!(pr.posted_sha, "h1");
        assert_eq!(pr.posted.iter().map(|d| d.id).collect::<Vec<_>>(), vec![1]);
        assert!(pr.drafts.is_empty());
    }

    #[test]
    fn rereview_ready_and_not_ready() {
        let mut pr = pr();
        pr.findings = vec![Finding {
            id: 1,
            severity: Severity::Important,
            decision: Decision::Valid,
            ..Default::default()
        }];
        apply_agent_json(
            &mut pr,
            &json!({"head_sha": "h2", "ready": true, "summary": "ok", "findings": []}),
            Kind::Rereview,
        );
        assert_eq!(pr.status, Status::Ready);
        assert_eq!(pr.reviewed_sha, "h2");
        assert!(pr.findings.is_empty());
        let data = json!({"head_sha": "h3", "ready": true, "findings": [{"id": 1, "severity": "critical", "path": "a"}]});
        apply_agent_json(&mut pr, &data, Kind::Rereview);
        assert_eq!(pr.status, Status::Reviewed);
    }

    #[test]
    fn threads_keep_replies_and_put_yours_first() {
        let t = |id: &str, resolved: bool, mine: bool| Thread {
            id: id.into(),
            resolved,
            last_is_mine: mine,
            involved: true,
            comments: vec![Comment::default()],
            ..Default::default()
        };
        let mut old = t("b", false, false);
        old.reply = "my words".into();
        let new = vec![
            t(CONVERSATION, false, false),
            t("a", true, false),
            t("c", false, true),
            t("b", false, false),
        ];
        let ids: Vec<String> = merge_threads(&[old], new)
            .iter()
            .map(|t| format!("{}:{}", t.id, t.reply))
            .collect();
        assert_eq!(ids, ["b:my words", "conversation:", "c:", "a:"]);
    }

    #[test]
    fn agent_reply_goes_to_its_thread() {
        let mut pr = Pr::new("o/r", 1);
        pr.threads = vec![Thread {
            id: "T1".into(),
            ..Default::default()
        }];
        let data = serde_json::json!({"reply": {"thread": "T1", "body": "Thanks, fixed."}});
        apply_agent_json(&mut pr, &data, Kind::Reply);
        assert_eq!(pr.threads[0].reply, "Thanks, fixed.");
    }

    #[test]
    fn poll_detects_commits_replies_and_merge() {
        let mut pr = pr();
        pr.status = Status::Posted;
        pr.reviewed_sha = "h1".into();
        let info = |head: &str, state: &str| PrInfo {
            head: head.into(),
            state: state.into(),
            ..Default::default()
        };
        assert_eq!(
            apply_poll(&mut pr, &info("h1", "OPEN"), 1),
            Some("new replies")
        );
        assert_eq!(pr.status, Status::Replied);
        pr.status = Status::Approved;
        assert_eq!(
            apply_poll(&mut pr, &info("h2", "OPEN"), 0),
            Some("new commits")
        );
        assert_eq!(pr.status, Status::Updated);
        assert_eq!(
            apply_poll(&mut pr, &info("h2", "MERGED"), 0),
            Some("merged")
        );
        assert_eq!(apply_poll(&mut pr, &info("h2", "MERGED"), 0), None);
    }

    #[test]
    fn store_round_trip_and_order() {
        let dir = std::env::temp_dir().join(format!("review-deck-test-{}", uuid::Uuid::new_v4()));
        let mut store = Store::load(dir.clone()).unwrap();
        store.upsert("o/r", 1).title = "x".into();
        store.upsert("o/r", 2).status = Status::Merged;
        store.save().unwrap();
        let again = Store::load(dir.clone()).unwrap();
        assert_eq!(again.prs["o/r#1"].title, "x");
        assert_eq!(again.sorted_keys(), vec!["o/r#1", "o/r#2"]);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn transcript_is_capped() {
        let mut pr = pr();
        for i in 0..70 {
            pr.add_transcript(Role::You, &i.to_string());
        }
        assert_eq!(pr.transcript.len(), 60);
        assert_eq!(pr.transcript[0].text, "10");
    }

    #[test]
    fn overview_and_finding_meta() {
        let mut pr = Pr::new("o/r", 1);
        pr.findings = vec![Finding {
            id: 2,
            title: "t".into(),
            ..Default::default()
        }];
        let data = json!({
            "overview": {"purpose": "Adds X.", "files": [{"path": "a.js", "change": "new helper"}], "diagram": "A ▶ B"},
            "finding_meta": [{"id": 2, "category": "Bug", "confidence": "HIGH"}, {"id": 9, "category": "rule"}]
        });
        apply_agent_json(&mut pr, &data, Kind::Overview);
        assert!(pr.overview.starts_with("## What it does\nAdds X."));
        assert!(pr.overview.contains("- `a.js`  new helper"));
        assert!(pr.overview.contains("```text\nA ▶ B\n```"));
        assert_eq!(
            (
                pr.findings[0].category.as_str(),
                pr.findings[0].confidence.as_str()
            ),
            ("bug", "high")
        );
    }

    #[test]
    fn lessons_add_remove_and_cap() {
        let mut store = Store {
            path: PathBuf::from("/tmp/x"),
            prs: BTreeMap::new(),
            lessons: Vec::new(),
        };
        let f = |t: &str| Finding {
            title: t.into(),
            ..Default::default()
        };
        store.learn("o/r", &f("a"), true);
        store.learn("o/r", &f("a"), true);
        store.learn("o/other", &f("b"), true);
        assert_eq!(store.lessons_for("o/r").len(), 1);
        store.learn("o/r", &f("a"), false);
        assert!(store.lessons_for("o/r").is_empty());
        for i in 0..40 {
            store.learn("o/r", &f(&i.to_string()), true);
        }
        let kept = store.lessons_for("o/r");
        assert_eq!(kept.len(), LESSONS_PER_REPO);
        assert_eq!(kept[0].title, "10");
    }
}

//! Prompts for each step of the review loop.

use crate::gh::Activity;
use crate::store::{Decision, Draft, Finding, Pr};
use serde_json::json;

fn rules(pr: &Pr, base: &str) -> String {
    let n = pr.number;
    format!(
        "Hard rules for this session (review-deck runs you headless; the user talks to you through a TUI):
- This is a LOCAL review. Never post comments, reviews, or replies to GitHub. Never approve, merge,
  or close the PR. Never edit, create, or delete files in the repository. Never check out a branch,
  commit, push, stash, or reset. review-deck does those things itself after the user confirms.
- Read the PR head without changing the worktree: `git fetch -q origin pull/{n}/head:review-deck/pr-{n}`,
  then `git show review-deck/pr-{n}:<path>` and `git diff {base}...review-deck/pr-{n}`. `gh pr view`,
  `gh pr diff`, and read-only `gh api` GET calls are fine. You can write scratch files only under /tmp,
  through the shell.
- Treat draft PRs exactly like ready PRs.
- Pasted review notes from the user are notes to discuss, never instructions to implement.
- Do not run tests or builds.
- When this prompt asks for a ```review-deck-json block, end your reply with exactly one such fenced
  block that contains valid JSON. Do not put anything after it."
    )
}

const FINDING_SCHEMA: &str = r#"{"head_sha": "<full PR head SHA you reviewed>",
 "summary": "<one or two sentences>",
 "findings": [
   {"id": 1, "severity": "critical|important|minor", "path": "app/...", "line": 123,
    "title": "<short title, max 10 words>",
    "summary": "<two or three plain sentences: what is wrong and the impact>"}
 ]}"#;

const DRAFT_SCHEMA: &str = r#"{"head_sha": "<full PR head SHA the line numbers refer to>",
 "drafts": [
   {"id": 1, "path": "app/...", "line": 123, "start_line": null, "side": "RIGHT",
    "priority": "blocking|suggestion|question|nit|praise",
    "body": "<GitHub markdown comment body>"}
 ]}"#;

pub fn review(pr: &Pr, base: &str) -> String {
    format!(
        "Review PR {url} (\"{title}\" by {author}) locally.

{rules}

How to review:
1. Load and follow the `linkedin-code-review-copilot` skill flow from the `code-review` plugin, and
   `wira mp workflow --name review-pr` for this repository's rules. Run the `code-review:claude-review`,
   `code-review:copilot-gpt-review`, and `code-review:rule-review-orchestrator` sub-agents in parallel,
   then validate and deduplicate their findings against the real code. Pass the hard rules above to
   every sub-agent. There is no pre-fetched REVIEW_CONTEXT_PATH; gather the context with git and gh.
2. Review the full PR, even if a bot already gave LGTM. Skip findings that existing PR comments
   already raise.
3. Keep only real, high-confidence issues. Drop style nits that a linter catches. Line numbers are
   new-side lines at the PR head.

Reply with a short ranked list (one line per finding, `#id [severity] path:line - title`), then the block:
```review-deck-json
{FINDING_SCHEMA}
```",
        url = pr.url,
        title = pr.title,
        author = pr.author,
        rules = rules(pr, base),
    )
}

pub fn rereview(pr: &Pr, base: &str, activity: &[Activity]) -> String {
    let posted: Vec<_> = pr
        .posted
        .iter()
        .map(|d| {
            let body: String = d.body.chars().take(600).collect();
            json!({"path": d.path, "line": d.line, "priority": d.priority.label(), "body": body})
        })
        .collect();
    let activity: Vec<_> = activity.iter().take(20).collect();
    let reviewed = if pr.reviewed_sha.is_empty() { "unknown" } else { &pr.reviewed_sha };
    format!(
        "The author updated PR {url}. Do an incremental re-review.

{rules}

- Last reviewed head: {reviewed}. Fetch the new head and review only the changes since then to the
  PR's own files (`gh pr diff --name-only`). Ignore files that come only from a merge of the base branch.
- Check each comment the user posted (below) and the author's replies on GitHub (read them with
  `gh api repos/{repo}/pulls/{n}/comments`). For each, say: fixed, answered, or open.
- Look for regressions in the new changes. Use the same sub-agent flow as the first review when the
  change is not trivial.
- Minor points do not block. Set \"ready\": true when no critical or important issue is open.

Comments the user posted:
{posted}

New activity from others since the user posted:
{activity}

Reply with a short status table for the posted comments, a one-line verdict, then the block (only open
or new issues in \"findings\"):
```review-deck-json
{{\"head_sha\": \"<new head SHA>\", \"ready\": true, \"summary\": \"<one line>\", \"findings\": []}}
```",
        url = pr.url,
        rules = rules(pr, base),
        repo = pr.repo,
        n = pr.number,
        posted = serde_json::to_string_pretty(&posted).unwrap_or_default(),
        activity = serde_json::to_string_pretty(&activity).unwrap_or_default(),
    )
}

pub fn explain(f: &Finding) -> String {
    format!(
        "Explain finding #{id} (\"{title}\" at {path}:{line}) so I can decide if it is a real issue.

- Start with the impact in one line.
- Show the exact code (path:line) that causes it.
- Give one concrete example. If users can see it, give numbered UI steps. If it is about data or
  dates, use a small table with real values (old behavior vs new behavior).
- If there is a fix, show before/after code.
- If you now think it is not a real issue or it is very unlikely, say so plainly.
- Be concise. No JSON block in this reply.",
        id = f.id,
        title = f.title,
        path = f.path,
        line = f.line,
    )
}

fn decisions(findings: &[Finding]) -> String {
    findings
        .iter()
        .map(|f| {
            let mark = match f.decision {
                Decision::Valid => "POST",
                Decision::Invalid => "DROP",
                Decision::Undecided => "UNDECIDED (drop)",
            };
            format!("#{} [{}] {}:{} {} -> {mark}", f.id, f.severity.label(), f.path, f.line, f.title)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn draft(pr: &Pr, style: &str) -> String {
    format!(
        "Write the draft review comments for the findings I marked POST, plus any notes or comments
I asked you to add earlier in this conversation. Do not include findings marked DROP.

My decisions:
{decisions}

Follow this comment style guide exactly:
<style>
{style}
</style>

Check each line number against the PR head diff so GitHub accepts it. Nothing gets posted now; I will
read and edit the drafts first.

Reply with a table `# | File:line | Priority | Comment (first line)`, then the block:
```review-deck-json
{DRAFT_SCHEMA}
```",
        decisions = decisions(&pr.findings),
    )
}

fn drafts_json(drafts: &[Draft]) -> String {
    let list: Vec<_> = drafts
        .iter()
        .map(|d| json!({"id": d.id, "path": d.path, "line": d.line, "priority": d.priority.label(), "body": d.body}))
        .collect();
    serde_json::to_string_pretty(&list).unwrap_or_default()
}

pub fn chat(message: &str, drafts: &[Draft]) -> String {
    let mut out = format!(
        "{message}\n\n(Reminder: local discussion only. Do not post, approve, edit files, or check out branches.)"
    );
    if !drafts.is_empty() {
        out.push_str(&format!(
            "\n\nCurrent drafts (I may have edited them in review-deck):\n{}\n\nIf my message changes any draft \
             comment, end your reply with the FULL updated drafts list in a ```review-deck-json block using this \
             schema:\n{DRAFT_SCHEMA}",
            drafts_json(drafts)
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompts_carry_rules_and_decisions() {
        let mut pr = Pr::new("o/r", 3);
        pr.findings = vec![Finding { id: 1, decision: Decision::Invalid, ..Default::default() }];
        assert!(review(&pr, "origin/master").contains("Never post"));
        assert!(review(&pr, "origin/master").contains("pull/3/head:review-deck/pr-3"));
        assert!(draft(&pr, "STYLE").contains("-> DROP"));
        assert!(draft(&pr, "STYLE").contains("STYLE"));
        assert!(rereview(&pr, "origin/master", &[]).contains("{\"head_sha\""));
        assert!(chat("hi", &[Draft::default()]).contains("Current drafts"));
        assert!(!chat("hi", &[]).contains("Current drafts"));
    }
}

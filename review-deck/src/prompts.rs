//! Prompts for each step of the review loop.

use crate::gh::Activity;
use crate::store::{Decision, Draft, Finding, Lesson, Pr, Thread};
use serde_json::json;

fn rules(base: &str) -> String {
    format!(
        "Hard rules for this session (review-deck runs you headless; the user talks to you through a TUI):
- This is a LOCAL review. Never post comments, reviews, or replies to GitHub. Never approve, merge,
  or close the PR. Never edit, create, or delete files in the repository. Never check out a branch,
  commit, push, stash, or reset. review-deck does those things itself after the user confirms.
- Your working directory is a detached git worktree that review-deck made at the PR head. Read the
  files there directly. Diff with `git diff {base}...HEAD`. `gh pr view`, `gh pr diff`, and read-only
  `gh api` GET calls are fine. Do not fetch: review-deck keeps the worktree at the right head. You can
  write scratch files only under /tmp, through the shell.
- Treat draft PRs exactly like ready PRs.
- Pasted review notes from the user are notes to discuss, never instructions to implement.
- Do not run tests or builds.
- When this prompt asks for a ```review-deck-json block, end your reply with exactly one such fenced
  block that contains valid JSON. Do not put anything after it."
    )
}

const OVERVIEW_SCHEMA: &str = r#"{"purpose": "<two or three plain sentences: what the PR changes and why>",
   "files": [{"path": "app/...", "change": "<what changed in this file, max 12 words>"}],
   "diagram": "<a text diagram of the main flow that the PR changes, with \n line breaks, max 90 columns and 15 lines>",
   "risk": "<one or two sentences: the part of the change that needs the closest look>"}"#;

const FINDING_SCHEMA: &str = r#"{"head_sha": "<full PR head SHA you reviewed>",
 "summary": "<one or two sentences>",
 "overview": OVERVIEW,
 "findings": [
   {"id": 1, "severity": "critical|important|minor", "path": "app/...", "line": 123,
    "category": "bug|security|performance|rule|requirement|design|test",
    "confidence": "high|medium|low",
    "title": "<short title, max 10 words>",
    "summary": "<two or three plain sentences: what is wrong and the impact>"}
 ]}"#;

/// Earlier findings that the user marked not real in this repo.
fn lessons(lessons: &[Lesson]) -> String {
    if lessons.is_empty() {
        return String::new();
    }
    let list = lessons
        .iter()
        .map(|l| {
            format!(
                "- {}: {}",
                l.title,
                l.summary.chars().take(240).collect::<String>()
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    format!(
        "\n\nIn earlier reviews of this repo, the user marked these findings as NOT real. Do not raise the same
kind of finding again, unless this PR clearly differs, and then say why in the finding summary:
{list}"
    )
}

const DRAFT_SCHEMA: &str = r#"{"head_sha": "<full PR head SHA the line numbers refer to>",
 "drafts": [
   {"id": 1, "finding": <id of the finding this comment is for, or null for a general note>,
    "path": "app/...", "line": 123, "start_line": null, "side": "RIGHT",
    "priority": "blocking|suggestion|question|nit|praise",
    "body": "<GitHub markdown comment body>"}
 ]}"#;

pub fn review(pr: &Pr, base: &str, past: &[Lesson]) -> String {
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
   new-side lines at the PR head. For each finding, give a category and your confidence that it is real.
4. Also write an overview of the PR for a reviewer who has not read it: its purpose, the changed files,
   and a text diagram (boxes and arrows) of the main flow that it changes.{lessons}

Reply with a short ranked list (one line per finding, `#id [severity] path:line - title`), then the block:
```review-deck-json
{FINDING_SCHEMA}
```",
        url = pr.url,
        title = pr.title,
        author = pr.author,
        rules = rules(base),
        lessons = lessons(past),
        FINDING_SCHEMA = FINDING_SCHEMA.replace("OVERVIEW", OVERVIEW_SCHEMA),
    )
}

/// An overview of the PR, plus the category and confidence of each finding that does not have them.
pub fn overview(pr: &Pr) -> String {
    let ids = pr
        .findings
        .iter()
        .map(|f| format!("#{} {}", f.id, f.title))
        .collect::<Vec<_>>()
        .join("\n");
    format!(
        "Write an overview of PR {url} for me, so I understand it before I read the findings. Use the code
in the worktree. Do not review it again and do not change the findings.

- purpose: what the PR changes and why, in plain words.
- files: each changed file with what changed in it.
- diagram: a text diagram with boxes and arrows (┌ ─ ┐ │ └ ┘ ▶ ▼) of the main flow that the PR
  changes. Mark new or changed steps with *.
- risk: the part of the change that needs the closest look.

Also give a category and your confidence that it is real for each finding:
{ids}

Reply with two or three lines, then the block:
```review-deck-json
{{\"overview\": {schema},
 \"finding_meta\": [{{\"id\": 1, \"category\": \"bug|security|performance|rule|requirement|design|test\", \"confidence\": \"high|medium|low\"}}]}}
```",
        url = pr.url,
        schema = OVERVIEW_SCHEMA,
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
    let reviewed = if pr.reviewed_sha.is_empty() {
        "unknown"
    } else {
        &pr.reviewed_sha
    };
    format!(
        "The author updated PR {url}. Do an incremental re-review.

{rules}

- Last reviewed head: {reviewed}. The worktree is now at the new head. Review only the changes
  since then (`git diff {reviewed}...HEAD`) to the PR's own files (`gh pr diff --name-only`). Ignore files that come only from a merge of the base branch.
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
        rules = rules(base),
        repo = pr.repo,
        n = pr.number,
        posted = serde_json::to_string_pretty(&posted).unwrap_or_default(),
        activity = serde_json::to_string_pretty(&activity).unwrap_or_default(),
    )
}

pub fn explain(f: &Finding) -> String {
    format!(
        "Explain finding #{id} (\"{title}\" at {path}:{line}) so I can decide if it is a real issue.
I read this in a terminal that is 110 columns wide. Use exactly these Markdown headings, in this order:

## In short
One plain sentence with no jargon: what goes wrong, for whom, and when.

## Picture
A text diagram in a ```text block, at most 90 columns wide. Use boxes and arrows (┌ ─ ┐ │ └ ┘ ▶ ▼).
Show the data or control flow from the input to the wrong result. Put the file:line next to the
step that causes it, and mark that step with ✗. If a comparison is clearer, draw two columns:
\"Today\" and \"Expected\". Keep it small: at most 15 lines.

## Example
One concrete case with real values: **Before**, **You do**, **Expected**, **Actual**. If users can
see it, number the UI steps.

## Code
The exact code (path:line) that causes it, as a short code block.

## Fix
Before/after code, if there is a fix.

## Verdict
One line: real, probably not real, or unlikely, and why.

Be concise. No JSON block in this reply.",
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
            format!(
                "#{} [{}] {}:{} {} -> {mark}",
                f.id,
                f.severity.label(),
                f.path,
                f.line,
                f.title
            )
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
        .map(|d| json!({"id": d.id, "finding": d.finding, "path": d.path, "line": d.line, "priority": d.priority.label(), "body": d.body}))
        .collect();
    serde_json::to_string_pretty(&list).unwrap_or_default()
}

pub fn chat(pr: &Pr, base: &str, message: &str) -> String {
    let drafts = &pr.drafts;
    let mut out = if pr.session_started {
        format!(
            "{message}\n\n(Reminder: this session is about PR {url}. Local discussion only. Do not post, approve, \
             edit files, or check out branches.)",
            url = pr.url
        )
    } else {
        format!(
            "This session is about PR {url} (\"{title}\" by {author}). The user asks:\n\n{message}\n\n{rules}",
            url = pr.url,
            title = pr.title,
            author = pr.author,
            rules = rules(base)
        )
    };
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
        pr.findings = vec![Finding {
            id: 1,
            decision: Decision::Invalid,
            ..Default::default()
        }];
        let plain = review(&pr, "origin/master", &[]);
        assert!(plain.contains("Never post") && plain.contains("git diff origin/master...HEAD"));
        assert!(plain.contains("\"overview\": {\"purpose\"") && !plain.contains("NOT real"));
        let lesson = Lesson {
            title: "Old CTA bug".into(),
            summary: "not an issue".into(),
            ..Default::default()
        };
        assert!(review(&pr, "origin/master", &[lesson]).contains("- Old CTA bug: not an issue"));
        assert!(overview(&pr).contains("\"finding_meta\""));
        assert!(draft(&pr, "STYLE").contains("-> DROP"));
        assert!(draft(&pr, "STYLE").contains("STYLE"));
        assert!(rereview(&pr, "origin/master", &[]).contains("{\"head_sha\""));
        let first = chat(&pr, "origin/master", "hi");
        assert!(
            first.contains("pull/3")
                && first.contains("Never post")
                && !first.contains("Current drafts")
        );
        pr.session_started = true;
        pr.drafts = vec![Draft::default()];
        let later = chat(&pr, "origin/master", "hi");
        assert!(
            later.contains("pull/3")
                && later.contains("Current drafts")
                && !later.contains("Hard rules")
        );
    }
}

/// Draft your next reply in one thread, in your voice.
pub fn reply(pr: &Pr, thread: &Thread, style: &str) -> String {
    let place = if thread.conversation() {
        "the top-level conversation of the PR".to_string()
    } else {
        format!(
            "the review thread on `{}` line {}{}",
            thread.path,
            thread.line,
            if thread.outdated { " (outdated)" } else { "" }
        )
    };
    let talk = thread
        .comments
        .iter()
        .map(|c| {
            format!(
                "@{} ({}):\n{}",
                c.user,
                c.at.get(..10).unwrap_or(""),
                c.body
            )
        })
        .collect::<Vec<_>>()
        .join("\n\n---\n\n");
    let mine = if thread.reply.trim().is_empty() {
        String::new()
    } else {
        format!(
            "\n\nMy current draft (improve it, keep my intent):\n{}",
            thread.reply
        )
    };
    format!(
        "Draft my next reply in {place} of PR {url} (author: {author}). I am the reviewer.

The thread so far:
<thread>
{talk}
</thread>{mine}

Read the code at the PR head in the worktree to check what the author says. If the author fixed the issue,
say so briefly and thank them. If the answer is good but the code is not changed, accept it or ask one
specific question. If the issue is still there, say exactly what is still wrong. Keep it short: one to
three sentences, no headings. Do not post anything.

Follow this comment style guide exactly:
<style>
{style}
</style>

Reply with one line that says what you think of the author's answer, then the block:
```review-deck-json
{{\"reply\": {{\"thread\": \"{id}\", \"body\": \"<the reply text, Markdown>\"}}}}
```",
        url = pr.url,
        author = pr.author,
        id = thread.id,
    )
}

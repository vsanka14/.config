//! Rendering. Reads the app state and never changes it. Colors come from the Tokyo Night palette in `theme`.

use crate::app::{App, Confirm, MainRow, Modal, Pane, Section, View};
use crate::md;
use crate::store::{Decision, Group, Pr, Priority, Role, Severity, Status, Thread};
use crate::theme::{
    BLUE, COMMENT, CYAN, FG, FG_DARK, GREEN, HIGHLIGHT, MAGENTA, ON_BADGE, ORANGE, RED, YELLOW,
};
use ratatui::layout::{Constraint, Flex, Layout, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, BorderType, Cell, Clear, HighlightSpacing, List, ListItem, ListState, Paragraph, Row,
    Table, TableState, Wrap,
};
use ratatui::Frame;
use std::time::Duration;

const SPINNER: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
const TOAST_FOR: Duration = Duration::from_secs(8);

fn fg(color: Color) -> Style {
    Style::default().fg(color)
}

fn dim() -> Style {
    fg(COMMENT)
}

/// Short text on a colored background.
fn badge(text: &str, color: Color) -> Span<'static> {
    Span::styled(
        format!(" {text} "),
        Style::default().bg(color).fg(ON_BADGE).bold(),
    )
}

/// A key in a key cap.
fn cap(key: &str) -> Span<'static> {
    Span::styled(
        format!(" {key} "),
        Style::default().bg(HIGHLIGHT).fg(CYAN).bold(),
    )
}

fn status_color(status: Status) -> Color {
    match status {
        Status::New => BLUE,
        Status::Reviewing | Status::Updated | Status::Replied => YELLOW,
        Status::Reviewed | Status::DraftReady => MAGENTA,
        Status::Ready | Status::Approved => GREEN,
        Status::Posted | Status::Merged => COMMENT,
        Status::Closed => RED,
    }
}

fn group_color(group: Group) -> Color {
    match group {
        Group::NeedsYou => YELLOW,
        Group::Waiting => BLUE,
        Group::New => CYAN,
        Group::Done => COMMENT,
    }
}

/// The mark and color of a thread: needs you, waits for the other person, or resolved.
fn thread_mark(t: &Thread) -> (&'static str, Style) {
    if t.resolved {
        ("✓", fg(GREEN))
    } else if t.needs_you() {
        ("●", fg(YELLOW).bold())
    } else if t.involved {
        ("○", fg(BLUE))
    } else {
        ("·", dim())
    }
}

fn decision_mark(d: Decision) -> (&'static str, Style) {
    match d {
        Decision::Valid => ("✓", fg(GREEN)),
        Decision::Invalid => ("✗", fg(RED)),
        Decision::Undecided => ("·", dim()),
    }
}

fn file_line(path: &str, line: u32) -> String {
    format!("{}:{line}", path.rsplit('/').next().unwrap_or(path))
}

fn first_line(s: &str) -> String {
    s.trim()
        .lines()
        .next()
        .unwrap_or("")
        .replace("**", "")
        .replace('`', "")
}

fn tail(s: &str, width: usize) -> String {
    let n = s.chars().count();
    s.chars().skip(n.saturating_sub(width)).collect()
}

/// `text` cut or padded to exactly `width` characters.
fn pad(text: &str, width: usize) -> String {
    let n = text.chars().count();
    if n > width {
        text.chars()
            .take(width.saturating_sub(1))
            .collect::<String>()
            + "…"
    } else {
        format!("{text}{}", " ".repeat(width - n))
    }
}

/// The zen column: centered, at most `width` cells wide (like the nvim Zen mode), with one blank row on top.
fn zen(area: Rect, width: u16) -> Rect {
    let width = if width == 0 {
        area.width
    } else {
        width.min(area.width.saturating_sub(4)).max(1)
    };
    let x = area.x + area.width.saturating_sub(width) / 2;
    Rect {
        x,
        y: area.y + 1,
        width,
        height: area.height.saturating_sub(1),
    }
}

pub fn draw(f: &mut Frame, app: &App) {
    let area = zen(f.area(), app.cfg.width);
    match &app.view {
        View::Main => main_view(f, app, area),
        View::Pr(key) => {
            if let Some(pr) = app.store.prs.get(key) {
                pr_view(f, app, pr, area)
            }
        }
    }
    match &app.modal {
        Some(Modal::Help) => help_view(f, app),
        Some(modal) => modal_view(f, modal),
        None => {}
    }
}

/// The agent's work, a toast, or the fallback text.
fn status_line(app: &App, key: Option<&str>, fallback: &str) -> Line<'static> {
    if let Some(busy) = key.and_then(|k| app.busy.get(k)) {
        let spin = SPINNER[app.tick % SPINNER.len()];
        return Line::styled(format!("{spin} {busy}"), fg(YELLOW));
    }
    if let Some(t) = app.toast.as_ref().filter(|t| t.at.elapsed() < TOAST_FOR) {
        let style = if t.error { fg(RED).bold() } else { fg(GREEN) };
        return Line::styled(t.text.clone(), style);
    }
    Line::styled(fallback.to_string(), dim())
}

/// Key hints: the key in a cap, the action dimmed.
fn keys_line(pairs: &[(&str, &str)]) -> Line<'static> {
    let mut spans = vec![];
    for (i, (k, what)) in pairs.iter().enumerate() {
        if i > 0 {
            spans.push(Span::raw("  "));
        }
        spans.push(cap(k));
        spans.push(Span::styled(format!(" {what}"), dim()));
    }
    Line::from(spans)
}

const SELECTED: Style = Style::new().add_modifier(Modifier::BOLD);

fn short_repo(repo: &str) -> &str {
    repo.rsplit('/').next().unwrap_or(repo)
}

/// The inbox: PRs grouped by what they need from you.
fn main_view(f: &mut Frame, app: &App, area: Rect) {
    let [header, _, body, status, help] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(area);
    let count = |group: Group| {
        app.store
            .prs
            .values()
            .filter(|pr| app.group_of(pr) == group)
            .count()
    };
    let mut spans = vec![Span::styled("review-deck", fg(BLUE).bold())];
    let need = count(Group::NeedsYou);
    if need > 0 {
        spans.push(Span::styled(format!("  {need} need you"), fg(YELLOW)));
    }
    if app.polling {
        spans.push(Span::styled(
            format!("  {} polling", SPINNER[app.tick % SPINNER.len()]),
            fg(YELLOW),
        ));
    } else {
        spans.push(Span::styled(
            format!("  · polled {}", app.last_poll_label),
            dim(),
        ));
    }
    f.render_widget(Line::from(spans), header);

    let rows = app.main_rows();
    if rows.is_empty() {
        let text = if app.store.prs.is_empty() {
            "No PRs yet. Press r to look for review requests, or a to add a PR."
        } else {
            "No PRs match. Press esc to clear the filter."
        };
        f.render_widget(Paragraph::new(text).style(dim()), body);
    } else {
        let width = body.width.saturating_sub(2) as usize;
        let meta = |pr: &Pr| {
            let author = pr.author.trim_end_matches("_LinkedIn");
            let state = if app.busy.contains_key(&pr.key) {
                format!("{} working · ", SPINNER[app.tick % SPINNER.len()])
            } else if pr.status.group() == Group::NeedsYou {
                format!("{} · ", pr.status.label())
            } else {
                String::new()
            };
            format!("{state}{author} · {}", short_repo(&pr.repo))
        };
        let prs: Vec<&Pr> = rows
            .iter()
            .filter_map(|row| match row {
                MainRow::Pr(key) => app.store.prs.get(key),
                MainRow::Group { .. } => None,
            })
            .collect();
        let meta_w = prs
            .iter()
            .map(|pr| meta(pr).chars().count())
            .max()
            .unwrap_or(0)
            .min(48);
        let num_w = 7;
        let title_w = width.saturating_sub(2 + 2 + num_w + 2 + meta_w + 2).max(10);
        let (mut items, mut selected) = (Vec::new(), 0);
        for (i, row) in rows.iter().enumerate() {
            match row {
                MainRow::Group { group, count, open } => {
                    if !items.is_empty() {
                        items.push(ListItem::new(""));
                    }
                    if i == app.main_sel {
                        selected = items.len();
                    }
                    let chevron = if *open { "▾" } else { "▸" };
                    items.push(ListItem::new(Line::from(vec![
                        Span::styled(format!("{chevron} "), fg(group_color(*group))),
                        Span::styled(group.label(), fg(group_color(*group)).bold()),
                        Span::styled(format!("  {count}"), dim()),
                    ])));
                }
                MainRow::Pr(key) => {
                    let Some(pr) = app.store.prs.get(key) else {
                        continue;
                    };
                    if i == app.main_sel {
                        selected = items.len();
                    }
                    let busy = app.busy.contains_key(&pr.key);
                    let dot = if busy {
                        Span::styled(SPINNER[app.tick % SPINNER.len()], fg(YELLOW))
                    } else {
                        Span::styled("●", fg(status_color(pr.status)))
                    };
                    let draft = if pr.is_draft { " draft" } else { "" };
                    items.push(ListItem::new(Line::from(vec![
                        Span::raw("  "),
                        dot,
                        Span::raw(" "),
                        Span::styled(pad(&format!("#{}", pr.number), num_w), dim()),
                        Span::raw("  "),
                        Span::styled(pad(&pr.title, title_w.saturating_sub(draft.len())), fg(FG)),
                        Span::styled(draft, dim()),
                        Span::raw("  "),
                        Span::styled(meta(pr), dim()),
                    ])));
                }
            }
        }
        let list = List::new(items)
            .highlight_symbol("▌ ")
            .highlight_spacing(HighlightSpacing::Always)
            .highlight_style(SELECTED.bg(HIGHLIGHT));
        let mut state = ListState::default().with_selected(Some(selected));
        f.render_stateful_widget(list, body, &mut state);
    }
    if app.filter_input || !app.filter.is_empty() {
        let cursor = if app.filter_input { "▏" } else { "" };
        f.render_widget(
            Line::styled(format!("/ {}{cursor}", app.filter), fg(CYAN)),
            status,
        );
    } else {
        f.render_widget(status_line(app, None, ""), status);
    }
    let pairs = [
        ("enter", "open"),
        ("R", "review"),
        ("/", "filter"),
        ("r", "poll"),
        ("a", "add"),
        ("?", "keys"),
        ("q", "quit"),
    ];
    f.render_widget(keys_line(&pairs), help);
}

fn pr_view(f: &mut Frame, app: &App, pr: &Pr, area: Rect) {
    let chat_height = if app.chat_focus { 2 } else { 1 };
    let [title, _, body, _, status, help] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(4),
        Constraint::Length(1),
        Constraint::Length(chat_height),
        Constraint::Length(1),
    ])
    .areas(area);

    let submit = app.submit_mode(pr);
    let overview = app.overview_mode(pr);
    let threads = app.threads_mode(pr);
    let log = app.transcript
        || (!overview && !threads && !submit && pr.findings.is_empty() && pr.drafts.is_empty());

    let progress = progress_line(app, pr, log);
    let [left, right] = Layout::horizontal([
        Constraint::Fill(1),
        Constraint::Length(progress.width() as u16),
    ])
    .areas(title);
    let mut spans = vec![
        Span::styled(format!("#{} ", pr.number), fg(BLUE).bold()),
        Span::styled(pr.title.clone(), fg(FG).bold()),
        Span::styled(
            format!("  {}", pr.author.trim_end_matches("_LinkedIn")),
            dim(),
        ),
    ];
    if pr.is_draft {
        spans.push(Span::styled("  draft", dim()));
    }
    f.render_widget(Line::from(spans), left);
    f.render_widget(progress, right);

    if log {
        scrolled(f, app, &transcript(pr), body);
    } else if overview {
        let text = if pr.overview.is_empty() {
            "The agent is writing the overview…"
        } else {
            &pr.overview
        };
        scrolled(f, app, text, body);
    } else if threads {
        threads_view(f, app, pr, body);
    } else if submit {
        submit_card(f, app, pr, body);
    } else {
        finding_card(f, app, pr, body);
    }

    if app.chat_focus {
        let width = status.width.saturating_sub(4) as usize * 2;
        let shown = tail(&app.chat.replace('\n', " ↵ "), width.max(1));
        let line = Line::from(vec![
            Span::styled("› ", fg(CYAN).bold()),
            Span::raw(shown),
            Span::raw("█"),
        ]);
        f.render_widget(Paragraph::new(line).wrap(Wrap { trim: false }), status);
    } else {
        f.render_widget(status_line(app, Some(&pr.key), &next_step(app, pr)), status);
    }

    let has_draft = pr.draft_for(app.f_sel).is_some();
    let pairs: &[(&str, &str)] = if app.chat_focus {
        &[
            ("enter", "send"),
            ("esc", "leave"),
            ("ctrl-e", "$EDITOR"),
            ("ctrl-u", "clear"),
            ("ctrl-w", "word"),
        ]
    } else if app.transcript {
        &[
            ("t", "close log"),
            ("J/K", "section"),
            ("i", "chat"),
            ("esc", "back"),
            ("?", "keys"),
        ]
    } else if log {
        &[
            ("R", "review"),
            ("i", "chat"),
            ("A", "approve"),
            ("esc", "back"),
            ("?", "keys"),
        ]
    } else if overview {
        &[
            ("j/k", "scroll"),
            ("enter", "findings"),
            ("i", "chat"),
            ("esc", "back"),
            ("?", "keys"),
        ]
    } else if threads {
        &[
            ("j/k", "thread"),
            ("d", "agent reply"),
            ("enter", "edit reply"),
            ("P", "post"),
            ("s", "resolve"),
            ("esc", "back"),
            ("?", "keys"),
        ]
    } else if submit {
        &[
            ("j/k", "comment"),
            ("enter", "edit"),
            ("space", "include"),
            ("P", "comment"),
            ("A", "approve"),
            ("esc", "back"),
            ("?", "keys"),
        ]
    } else if has_draft {
        &[
            ("j/k", "finding"),
            ("v", "real"),
            ("x", "not real"),
            ("e", "explain"),
            ("enter", "edit comment"),
            ("s", "submit"),
            ("esc", "back"),
            ("?", "keys"),
        ]
    } else {
        &[
            ("j/k", "finding"),
            ("v", "real"),
            ("x", "not real"),
            ("e", "explain"),
            ("d", "draft"),
            ("s", "submit"),
            ("esc", "back"),
            ("?", "keys"),
        ]
    };
    f.render_widget(keys_line(pairs), help);
}

/// Where you are in the PR: overview, one mark for each finding, submit, and threads. The current one is lit.
fn progress_line(app: &App, pr: &Pr, log: bool) -> Line<'static> {
    let lit = |text: String| Span::styled(text, Style::default().bg(HIGHLIGHT).fg(FG).bold());
    let at = |pane: Pane| !log && app.pane == pane;
    let mut spans = Vec::new();
    let word = |spans: &mut Vec<Span<'static>>, name: &str, current: bool| {
        spans.push(if current {
            lit(format!(" {name} "))
        } else {
            Span::styled(format!(" {name} "), dim())
        });
    };
    if log {
        word(&mut spans, "log", true);
    }
    if !pr.overview.is_empty() {
        word(&mut spans, "overview", at(Pane::Overview));
    }
    for (i, x) in pr.findings.iter().enumerate() {
        let (mark, style) = decision_mark(x.decision);
        spans.push(if at(Pane::Findings) && i == app.f_sel {
            Span::styled(format!(" {mark} "), style.bg(HIGHLIGHT).bold())
        } else {
            Span::styled(format!(" {mark} "), style)
        });
    }
    if !pr.findings.is_empty() || !pr.drafts.is_empty() {
        word(&mut spans, "submit", at(Pane::Submit));
    }
    if !pr.threads.is_empty() || !pr.posted_at.is_empty() || at(Pane::Threads) {
        word(&mut spans, "threads", at(Pane::Threads));
    }
    Line::from(spans)
}

/// One sentence that tells you what to do now.
fn next_step(app: &App, pr: &Pr) -> String {
    if app.busy.contains_key(&pr.key) {
        return "Wait for the agent to finish.".into();
    }
    if app.transcript {
        return "Read the log. Press t to close it.".into();
    }
    if app.threads_mode(pr) {
        let need = pr.threads.iter().filter(|t| t.needs_you()).count();
        return if app.fetching.contains(&pr.key) && pr.threads.is_empty() {
            "Wait while review-deck gets the threads from GitHub.".into()
        } else if need > 0 {
            format!("{need} thread(s) need you. Press d for an agent reply or enter to write one, then P to post it.")
        } else if pr.threads.iter().any(|t| !t.resolved) {
            "No thread needs you now. The others must answer. Press A to approve when the PR is good.".into()
        } else {
            "No open threads. Press A to approve when the PR is good.".into()
        };
    }
    let undecided = pr
        .findings
        .iter()
        .filter(|x| x.decision == Decision::Undecided)
        .count();
    let real = pr
        .findings
        .iter()
        .filter(|x| x.decision == Decision::Valid)
        .count();
    match pr.status {
        Status::Merged | Status::Closed => return "Nothing to do. The PR is closed.".into(),
        Status::Approved => return "Nothing to do. You approved this PR.".into(),
        Status::Replied => {
            return "Someone answered your comments. Press 3 to read the threads.".into()
        }
        Status::Updated => return "The PR changed. Press R to review the new commits.".into(),
        Status::Ready => return "The re-review found no problems. Press A to approve.".into(),
        Status::Posted => {
            return "Your comments are posted. review-deck tells you about replies and new commits."
                .into()
        }
        _ => {}
    }
    if app.overview_mode(pr) {
        return "Read what the PR does. Press enter for the findings.".into();
    }
    if pr.findings.is_empty() && pr.drafts.is_empty() {
        return if pr.transcript.is_empty() {
            "Press R to run the local review.".into()
        } else {
            "The review has no findings. Press A to approve, or i to ask the agent.".into()
        };
    }
    if app.submit_mode(pr) {
        return if pr.drafts.is_empty() && real > 0 {
            format!("Press d to draft comments for the {real} real finding(s).")
        } else if pr.drafts.is_empty() {
            "Nothing to post. Press A to approve.".into()
        } else {
            "Check each comment (enter edits, space includes it). Then P posts them, or A approves with them.".into()
        };
    }
    if undecided > 0 {
        return format!("Decide each finding: v if it is real, x if not ({undecided} left). Press e for an explanation.");
    }
    if pr.drafts.is_empty() {
        return if real > 0 {
            format!("Press d to draft comments for the {real} real finding(s).")
        } else {
            "No finding is real. Press A to approve.".into()
        };
    }
    "All findings are decided. Press s to check the comments and post them.".into()
}

fn severity_color(severity: Severity) -> Color {
    match severity {
        Severity::Critical => RED,
        Severity::Important => ORANGE,
        Severity::Minor => COMMENT,
    }
}

/// One finding: its title and place, a short explanation with the code, and its comment.
fn finding_card(f: &mut Frame, app: &App, pr: &Pr, area: Rect) {
    let Some(x) = pr.findings.get(app.f_sel) else {
        let text = if app.busy.contains_key(&pr.key) {
            "The agent is reviewing the PR…"
        } else {
            "No findings."
        };
        f.render_widget(Paragraph::new(text).style(dim()), area);
        return;
    };
    let heading = Line::from(vec![
        badge(x.severity.label(), severity_color(x.severity)),
        Span::styled(format!(" {}", x.title), fg(FG).bold()),
    ]);
    let heading_h = (Paragraph::new(heading.clone())
        .wrap(Wrap { trim: false })
        .line_count(area.width) as u16)
        .clamp(1, 3);
    let [head, meta, _, content] = Layout::vertical([
        Constraint::Length(heading_h),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Fill(1),
    ])
    .areas(area);
    f.render_widget(Paragraph::new(heading).wrap(Wrap { trim: false }), head);

    let mut spans = vec![Span::styled(format!("{}:{}", x.path, x.line), fg(FG_DARK))];
    if !x.category.is_empty() {
        spans.push(Span::styled(format!(" · {}", x.category), fg(MAGENTA)));
    }
    match x.confidence.as_str() {
        "" => {}
        "low" => spans.push(Span::styled(" · low confidence", fg(YELLOW))),
        level => spans.push(Span::styled(format!(" · {level} confidence"), dim())),
    }
    spans.push(Span::raw("   "));
    spans.push(match x.decision {
        Decision::Valid => Span::styled("✓ real", fg(GREEN)),
        Decision::Invalid => Span::styled("✗ not real", fg(RED)),
        Decision::Undecided => Span::styled("· undecided", dim()),
    });
    f.render_widget(Line::from(spans), meta);

    let expanded = app.section == Section::Explanation;
    let mut text = if expanded && !x.explanation.is_empty() {
        x.explanation.clone()
    } else {
        let diff = match app.hunk(pr, &x.path, x.line, x.id) {
            Some(hunk) if !hunk.is_empty() => hunk,
            Some(_) => "The PR does not show this line.".into(),
            None => "The code shows here when the PR worktree is ready.".into(),
        };
        let lead = if expanded && app.busy.contains_key(&pr.key) {
            "*The agent is writing the explanation…*\n\n".to_string()
        } else {
            String::new()
        };
        match in_short(&x.explanation) {
            Some(short) => format!("{lead}**In short:** {short}\n\n{}\n\n{diff}", x.summary),
            None => format!("{lead}{}\n\n{diff}", x.summary),
        }
    };
    if let Some(d) = pr.draft_for(app.f_sel).and_then(|i| pr.drafts.get(i)) {
        let state = if d.include {
            "included"
        } else {
            "not included"
        };
        text.push_str(&format!(
            "\n\n---\n\n### Your comment · {} · {state}\n\n{}",
            d.priority.label(),
            d.body
        ));
    } else if x.decision == Decision::Valid && pr.drafts.is_empty() {
        text.push_str(
            "\n\n---\n\nNo comment yet. Press d to draft the comments for the real findings.",
        );
    }
    scrolled(f, app, &text, content);
}

/// The text under the `## In short` heading of an explanation.
fn in_short(explanation: &str) -> Option<String> {
    let rest = explanation.split_once("## In short")?.1;
    let text = rest
        .split("\n#")
        .next()?
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    (!text.is_empty()).then_some(text)
}

/// The last card: what you decided, the comments to post, and the selected comment.
fn submit_card(f: &mut Frame, app: &App, pr: &Pr, area: Rect) {
    let count = |d: Decision| pr.findings.iter().filter(|x| x.decision == d).count();
    let (real, dropped, undecided) = (
        count(Decision::Valid),
        count(Decision::Invalid),
        count(Decision::Undecided),
    );
    let nd = pr.drafts.len();
    let list_h = (nd as u16).min(area.height / 3).max(1);
    let [head, _, list, _, meta, _, content] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(list_h),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Fill(1),
    ])
    .areas(area);
    let included = pr.drafts.iter().filter(|d| d.include).count();
    let mut spans = vec![
        Span::styled("Submit the review", fg(FG).bold()),
        Span::styled(format!("   {real} real · {dropped} not real"), dim()),
    ];
    if undecided > 0 {
        spans.push(Span::styled(
            format!(" · {undecided} undecided"),
            fg(YELLOW),
        ));
    }
    if nd > 0 {
        spans.push(Span::styled(
            format!(" · {included} of {nd} comments included"),
            dim(),
        ));
    }
    f.render_widget(Line::from(spans), head);
    if nd == 0 {
        let text = if app.busy.contains_key(&pr.key) {
            "The agent is writing the comments…"
        } else if real > 0 {
            "No comments yet. Press d and the agent drafts a comment for each real finding."
        } else {
            "Nothing to post. Press A to approve the PR."
        };
        f.render_widget(
            Paragraph::new(text).style(dim()).wrap(Wrap { trim: false }),
            list.union(content),
        );
        return;
    }
    let rows = pr.drafts.iter().map(|d| {
        let (mark, style) = if d.include {
            ("✓", fg(GREEN))
        } else {
            ("·", dim())
        };
        let prio = if d.priority == Priority::Blocking {
            fg(RED)
        } else {
            dim()
        };
        Row::new(vec![
            Cell::from(Span::styled(mark, style)),
            Cell::from(Span::styled(first_line(&d.body), fg(FG))),
            Cell::from(Span::styled(file_line(&d.path, d.line), dim())),
            Cell::from(Span::styled(d.priority.label(), prio)),
        ])
    });
    let table = Table::new(
        rows,
        [
            Constraint::Length(1),
            Constraint::Fill(3),
            Constraint::Fill(1),
            Constraint::Length(10),
        ],
    )
    .highlight_symbol("▌")
    .highlight_spacing(HighlightSpacing::Always)
    .row_highlight_style(SELECTED.bg(HIGHLIGHT));
    let mut state = TableState::default().with_selected(Some(app.d_sel));
    f.render_stateful_widget(table, list, &mut state);
    let Some(d) = pr.drafts.get(app.d_sel) else {
        return;
    };
    let state = if d.include {
        Span::styled("included, P or A posts it", fg(GREEN))
    } else {
        Span::styled("not included, space includes it", fg(YELLOW))
    };
    f.render_widget(
        Line::from(vec![
            Span::styled(format!("{}:{}", d.path, d.line), fg(FG_DARK)),
            Span::styled(format!(" · {} · ", d.priority.label()), dim()),
            state,
        ]),
        meta,
    );
    scrolled(f, app, &d.body, content);
}

fn strip(label: String, marks: Vec<(&'static str, Style)>, current: usize) -> Line<'static> {
    let mut spans = vec![
        Span::styled(label, Style::default().bold()),
        Span::raw("   "),
    ];
    for (i, (mark, style)) in marks.into_iter().enumerate() {
        let text = format!(" {} {mark} ", i + 1);
        let style = if i == current {
            style.add_modifier(Modifier::REVERSED | Modifier::BOLD)
        } else {
            style
        };
        spans.push(Span::styled(text, style));
        spans.push(Span::raw(" "));
    }
    Line::from(spans)
}

fn threads_view(f: &mut Frame, app: &App, pr: &Pr, area: Rect) {
    let n = pr.threads.len();
    let list_h = (n as u16).min(area.height / 3).max(1);
    let [strip_area, _, list, _, meta, _, content] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(list_h),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Fill(1),
    ])
    .areas(area);
    if n == 0 {
        let text = if app.fetching.contains(&pr.key) {
            "Getting the threads from GitHub…"
        } else {
            "No comments from people on this PR yet. Bot comments are not shown. Press r to check again."
        };
        f.render_widget(
            Paragraph::new(text).style(dim()).wrap(Wrap { trim: false }),
            strip_area.union(list),
        );
        return;
    }
    let marks = pr.threads.iter().map(thread_mark).collect();
    f.render_widget(
        strip(format!("Thread {} of {n}", app.t_sel + 1), marks, app.t_sel),
        strip_area,
    );
    let me = crate::gh::me_cached().unwrap_or_default();
    let who = |user: &str| {
        if user == me {
            "you".to_string()
        } else {
            user.trim_end_matches("_LinkedIn").to_string()
        }
    };
    let rows = pr.threads.iter().map(|t| {
        let (mark, style) = thread_mark(t);
        let place = if t.conversation() {
            "conversation".to_string()
        } else {
            file_line(&t.path, t.line)
        };
        let last = t.comments.last().cloned().unwrap_or_default();
        let draft = if t.reply.is_empty() {
            Span::raw("")
        } else {
            Span::styled("✎ reply", Style::default().fg(CYAN))
        };
        Row::new(vec![
            Cell::from(Span::styled(mark, style)),
            Cell::from(Span::styled(place, Style::default().fg(YELLOW))),
            Cell::from(Span::styled(who(&last.user), dim())),
            Cell::from(first_line(&last.body)),
            Cell::from(draft),
        ])
    });
    let widths = [
        Constraint::Length(1),
        Constraint::Length(28),
        Constraint::Length(14),
        Constraint::Fill(1),
        Constraint::Length(7),
    ];
    let table = Table::new(rows, widths)
        .highlight_symbol("▌")
        .highlight_spacing(HighlightSpacing::Always)
        .row_highlight_style(SELECTED.bg(HIGHLIGHT));
    let mut state = TableState::default().with_selected(Some(app.t_sel));
    f.render_stateful_widget(table, list, &mut state);

    let Some(t) = pr.threads.get(app.t_sel) else {
        return;
    };
    let state = if t.resolved {
        badge("resolved", GREEN)
    } else if t.needs_you() {
        badge("needs you", YELLOW)
    } else if t.involved {
        badge("waiting for them", BLUE)
    } else {
        badge("others", COMMENT)
    };
    let mut spans = vec![
        Span::styled(
            if t.conversation() {
                "PR conversation".to_string()
            } else {
                format!("{}:{}", t.path, t.line)
            },
            Style::default().fg(YELLOW),
        ),
        Span::raw("   "),
        state,
    ];
    if t.outdated {
        spans.push(Span::styled("  outdated", dim()));
    }
    spans.push(Span::styled(
        format!("   {} comment(s)", t.comments.len()),
        dim(),
    ));
    f.render_widget(Line::from(spans), meta);

    let mut text = String::new();
    for c in &t.comments {
        let date = c.at.get(..10).unwrap_or("");
        text.push_str(&format!("### {} · {date}\n\n{}\n\n", who(&c.user), c.body));
    }
    if t.reply.is_empty() && !t.resolved {
        text.push_str("---\n\nNo reply yet. Press **d** and the agent drafts one in your style, or **enter** to write it.\n\n");
    } else if !t.reply.is_empty() {
        text.push_str(&format!(
            "---\n\n### ✎ Your reply (not posted, P posts it)\n\n{}\n\n",
            t.reply
        ));
    }
    if !t.conversation() {
        if let Some(hunk) = app
            .hunk(pr, &t.path, t.line, 100_000 + app.t_sel as u32)
            .filter(|h| !h.is_empty())
        {
            text.push_str(&format!("---\n\n### Code\n\n{hunk}"));
        }
    }
    scrolled(f, app, &text, content);
}

/// Markdown in `area` at the current scroll. It records the section offsets for `}` and `{`.
fn scrolled(f: &mut Frame, app: &App, text: &str, area: Rect) {
    let (lines, marks) = md::render_marked(text, area.width as usize);
    let offsets = marks
        .iter()
        .map(|&m| {
            Paragraph::new(lines[..m].to_vec())
                .wrap(Wrap { trim: false })
                .line_count(area.width) as u16
        })
        .collect();
    *app.sections.borrow_mut() = offsets;
    let text = Paragraph::new(lines).wrap(Wrap { trim: false });
    app.max_scroll
        .set((text.line_count(area.width) as u16).saturating_sub(area.height));
    f.render_widget(text.scroll((app.scroll, 0)), area);
}

fn transcript(pr: &Pr) -> String {
    if pr.transcript.is_empty() {
        return "## No review yet\n\nPress **R** to run the local review. The agent uses the `code-review` plugin flow \
                and posts nothing."
            .into();
    }
    let start = pr.transcript.len().saturating_sub(12);
    pr.transcript[start..]
        .iter()
        .map(|e| {
            let who = match e.role {
                Role::You => "You",
                Role::Agent => "Agent",
                Role::Error => "Error",
            };
            let at = e.at.get(11..16).unwrap_or("");
            format!("### {who} · {at}Z\n\n{}", e.text)
        })
        .collect::<Vec<_>>()
        .join("\n\n---\n\n")
}

fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let [row] = Layout::vertical([Constraint::Length(height.min(area.height))])
        .flex(Flex::Center)
        .areas(area);
    let [cell] = Layout::horizontal([Constraint::Length(width.min(area.width))])
        .flex(Flex::Center)
        .areas(row);
    cell
}

type KeyGroup = (&'static str, &'static [(&'static str, &'static str)]);

const LIST_KEYS: &[KeyGroup] = &[
    (
        "Move",
        &[
            ("j / k", "next or previous PR"),
            ("g / G", "first or last PR"),
            ("enter", "open the PR"),
        ],
    ),
    (
        "Filter",
        &[
            ("/", "filter by title, repo, author, number, or status"),
            ("f", "show all → need you → started → new"),
            ("esc", "show all again"),
        ],
    ),
    (
        "Act",
        &[
            ("R", "run the local review"),
            ("r", "check GitHub now"),
            ("a", "add a PR by URL or number"),
            ("w", "open the PR in the browser"),
            ("X", "stop tracking the PR"),
        ],
    ),
    ("App", &[("q", "quit")]),
];

const FINDING_KEYS: &[KeyGroup] = &[
    (
        "Move",
        &[
            ("j / k", "next or previous finding (after the last: submit)"),
            ("J / K", "next or previous section"),
            ("wheel", "scroll"),
            ("0 / s / 3", "overview, submit, threads"),
            ("esc", "back to the list"),
        ],
    ),
    (
        "Decide",
        &[
            ("v", "real: it gets a comment"),
            ("x", "not real: dropped, and later reviews skip this kind"),
            ("e", "explain with an example; e again hides it"),
            ("d", "draft comments for the real findings"),
        ],
    ),
    (
        "Comment",
        &[
            ("enter", "edit this finding's comment in $EDITOR"),
            ("space", "include or exclude it"),
            ("p", "change its priority"),
        ],
    ),
    (
        "Read the code",
        &[
            ("f", "this file in nvim, at the line"),
            ("n", "the full diff in nvim, with the agent session"),
            ("w", "the PR in the browser"),
        ],
    ),
    (
        "Agent",
        &[
            ("i", "ask the agent a question"),
            ("I", "write the question in $EDITOR"),
            ("t", "show the agent log"),
            ("o", "open the agent session in tmux"),
        ],
    ),
    (
        "GitHub (asks first)",
        &[
            ("R", "review again"),
            ("P", "submit as Comment: post the included comments"),
            ("A", "submit as Approve: approve with the included comments"),
        ],
    ),
];

const SUBMIT_KEYS: &[KeyGroup] = &[
    (
        "Move",
        &[
            (
                "j / k",
                "next or previous comment (above the first: findings)",
            ),
            ("J / K", "next or previous section"),
            ("wheel", "scroll"),
            ("0 / 1 / 3", "overview, findings, threads"),
            ("esc", "back to the list"),
        ],
    ),
    (
        "Edit",
        &[
            ("enter", "edit the comment in $EDITOR"),
            ("space", "include or exclude it"),
            ("p", "change its priority"),
            ("d", "draft the comments again"),
        ],
    ),
    (
        "Read the code",
        &[
            ("f", "this file in nvim, at the line"),
            ("n", "the full diff in nvim"),
        ],
    ),
    (
        "Agent",
        &[
            ("i", "ask the agent to change the comments"),
            ("t", "show the agent log"),
        ],
    ),
    (
        "GitHub (asks first)",
        &[
            ("P", "submit as Comment: post the included comments"),
            ("A", "submit as Approve: approve with the included comments"),
        ],
    ),
];

const THREAD_KEYS: &[KeyGroup] = &[
    (
        "Move",
        &[
            ("j / k", "next or previous thread"),
            ("J / K", "next or previous section"),
            ("wheel", "scroll"),
            ("0 / 1 / 2", "overview, findings, drafts"),
            ("esc", "back to the list"),
        ],
    ),
    (
        "Reply",
        &[
            ("d", "the agent drafts a reply in your style"),
            ("enter", "write or edit the reply in $EDITOR"),
            ("r", "get the threads from GitHub again"),
        ],
    ),
    (
        "Read the code",
        &[
            ("f", "this file in nvim, at the line"),
            ("n", "the full diff in nvim"),
            ("w", "the PR in the browser"),
        ],
    ),
    (
        "Agent",
        &[
            ("i", "ask the agent a question"),
            ("t", "show the agent log"),
        ],
    ),
    (
        "GitHub (asks first)",
        &[
            ("P", "post the reply"),
            ("s", "resolve the thread, or reopen it"),
            ("A", "approve (e in the question edits the text)"),
        ],
    ),
];

const OVERVIEW_KEYS: &[KeyGroup] = &[
    (
        "Move",
        &[
            ("j / k", "scroll"),
            ("J / K", "next or previous section"),
            ("enter / 1", "go to the findings"),
            ("s", "go to submit"),
            ("esc", "back to the list"),
        ],
    ),
    (
        "Agent",
        &[
            ("i", "ask the agent a question"),
            ("t", "show the agent log"),
        ],
    ),
];

const LOG_KEYS: &[KeyGroup] = &[
    (
        "Move",
        &[
            ("J / K", "next or previous section"),
            ("wheel", "scroll"),
            ("t", "close the log"),
            ("esc", "back to the list"),
        ],
    ),
    (
        "Agent",
        &[
            ("R", "run the local review"),
            ("i", "ask the agent a question"),
            ("I", "write the question in $EDITOR"),
        ],
    ),
    (
        "GitHub (asks first)",
        &[
            ("A", "approve (e in the question edits the text)"),
            ("w", "open the PR in the browser"),
        ],
    ),
];

/// The keys for the screen that is under the help, one key on each line.
fn help_view(f: &mut Frame, app: &App) {
    let (name, groups) = match app.current_pr() {
        None => ("PR list", LIST_KEYS),
        Some(pr)
            if app.transcript
                || (!app.overview_mode(pr)
                    && !app.threads_mode(pr)
                    && !app.submit_mode(pr)
                    && pr.findings.is_empty()
                    && pr.drafts.is_empty()) =>
        {
            ("Agent log", LOG_KEYS)
        }
        Some(pr) if app.overview_mode(pr) => ("Overview", OVERVIEW_KEYS),
        Some(pr) if app.threads_mode(pr) => ("Threads", THREAD_KEYS),
        Some(pr) if app.submit_mode(pr) => ("Submit", SUBMIT_KEYS),
        Some(_) => ("Findings", FINDING_KEYS),
    };
    let mut lines = vec![
        Line::from(vec![
            Span::styled("Keys  ", Style::default().bold()),
            Span::styled(name, Style::default().fg(CYAN).bold()),
        ]),
        Line::raw(""),
    ];
    for (title, keys) in groups {
        lines.push(Line::styled(*title, Style::default().fg(MAGENTA).bold()));
        for (key, what) in *keys {
            let caps: Vec<Span> = key
                .split(" / ")
                .flat_map(|k| [cap(k), Span::raw(" ")])
                .collect();
            let used: usize = caps.iter().map(|s| s.content.chars().count()).sum();
            let mut row = vec![Span::raw("  ")];
            row.extend(caps);
            row.push(Span::raw(" ".repeat(16usize.saturating_sub(used))));
            row.push(Span::raw(*what));
            lines.push(Line::from(row));
        }
        lines.push(Line::raw(""));
    }
    lines.push(Line::styled("Press any key to close.", dim()));
    let area = zen(f.area(), app.cfg.width);
    let height = lines.len() as u16;
    let [body] = Layout::vertical([Constraint::Length(height.min(area.height))])
        .flex(Flex::Center)
        .areas(area);
    let [body] = Layout::horizontal([Constraint::Length(70.min(body.width))])
        .flex(Flex::Center)
        .areas(body);
    f.render_widget(Clear, f.area());
    f.render_widget(Paragraph::new(lines), body);
}

fn modal_view(f: &mut Frame, modal: &Modal) {
    let area = f.area();
    match modal {
        Modal::Help => {}
        Modal::AddPr { text } => {
            let rect = centered(area, 90, 5);
            f.render_widget(Clear, rect);
            let block = Block::bordered()
                .border_type(BorderType::Rounded)
                .title(" Add a PR to track (URL, or number in the first configured repo) ")
                .border_style(Style::default().fg(CYAN));
            let lines = vec![
                Line::from(vec![Span::raw(format!("› {text}")), Span::raw("█")]),
                Line::styled("enter add · esc cancel", dim()),
            ];
            f.render_widget(Paragraph::new(lines).block(block), rect);
        }
        Modal::Confirm {
            title,
            body,
            scroll,
            action,
        } => {
            let lines = md::render(body);
            let hint = if matches!(action, Confirm::Approve { .. }) {
                " y yes · e edit the text · n/esc no · j/k scroll "
            } else {
                " y yes · n/esc no · j/k scroll "
            };
            let height = (lines.len() as u16 + 4).clamp(6, area.height.saturating_mul(4) / 5);
            let rect = centered(area, 110, height);
            f.render_widget(Clear, rect);
            let block = Block::bordered()
                .border_type(BorderType::Rounded)
                .title(Span::styled(format!(" {title} "), Style::default().bold()))
                .title_bottom(Line::styled(hint, Style::default().fg(YELLOW)))
                .border_style(Style::default().fg(YELLOW));
            f.render_widget(
                Paragraph::new(lines)
                    .wrap(Wrap { trim: false })
                    .scroll((*scroll, 0))
                    .block(block),
                rect,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn in_short_reads_the_first_section() {
        let text =
            "## In short\nSaving adds a button\nto shared posts.\n\n## Picture\n```text\na\n```";
        assert_eq!(
            in_short(text).as_deref(),
            Some("Saving adds a button to shared posts.")
        );
        assert_eq!(in_short("no headings"), None);
    }
}

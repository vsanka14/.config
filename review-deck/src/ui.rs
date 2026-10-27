//! Rendering. Reads the app state and never changes it.

use crate::app::{App, Modal, Section, Show, View};
use crate::md;
use crate::store::{Decision, Pr, Priority, Role, Severity, Status, Thread};
use ratatui::layout::{Constraint, Flex, Layout, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, BorderType, Cell, Clear, HighlightSpacing, List, ListItem, ListState, Paragraph, Row, Table, TableState, Wrap,
};
use ratatui::Frame;
use std::time::Duration;

const SPINNER: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
const TOAST_FOR: Duration = Duration::from_secs(8);

fn status_style(status: Status) -> Style {
    let s = Style::default();
    match status {
        Status::New => s.fg(Color::Blue),
        Status::Reviewing => s.fg(Color::Yellow),
        Status::Reviewed | Status::DraftReady => s.fg(Color::Magenta).bold(),
        Status::Updated | Status::Replied => s.fg(Color::Yellow).bold(),
        Status::Ready => s.fg(Color::Green).bold(),
        Status::Approved => s.fg(Color::Green),
        Status::Posted | Status::Merged => s.fg(Color::DarkGray),
        Status::Closed => s.fg(Color::Red).add_modifier(Modifier::DIM),
    }
}

fn dim() -> Style {
    Style::default().fg(Color::DarkGray)
}

/// A soft background for key caps and the selected row.
const CAP_BG: Color = Color::Indexed(237);

/// Short text on a colored background.
fn badge(text: &str, color: Color) -> Span<'static> {
    Span::styled(format!(" {text} "), Style::default().bg(color).fg(Color::Black).bold())
}

/// A key in a key cap.
fn cap(key: &str) -> Span<'static> {
    Span::styled(format!(" {key} "), Style::default().bg(CAP_BG).fg(Color::Cyan).bold())
}

/// A thin full-width rule.
fn rule(width: u16) -> Line<'static> {
    Line::styled("─".repeat(width as usize), Style::default().fg(Color::Indexed(238)))
}

fn status_color(status: Status) -> Color {
    match status {
        Status::New => Color::Blue,
        Status::Reviewing | Status::Updated | Status::Replied => Color::Yellow,
        Status::Reviewed | Status::DraftReady => Color::Magenta,
        Status::Ready | Status::Approved => Color::Green,
        Status::Posted | Status::Merged => Color::Gray,
        Status::Closed => Color::Red,
    }
}

/// The mark and color of a thread: needs you, waits for the other person, or resolved.
fn thread_mark(t: &Thread) -> (&'static str, Style) {
    if t.resolved {
        ("✓", Style::default().fg(Color::Green))
    } else if t.needs_you() {
        ("●", Style::default().fg(Color::Yellow).bold())
    } else if t.involved {
        ("○", Style::default().fg(Color::Blue))
    } else {
        ("·", dim())
    }
}

fn file_line(path: &str, line: u32) -> String {
    format!("{}:{line}", path.rsplit('/').next().unwrap_or(path))
}

fn first_line(s: &str) -> String {
    s.trim().lines().next().unwrap_or("").replace("**", "").replace('`', "")
}

fn tail(s: &str, width: usize) -> String {
    let n = s.chars().count();
    s.chars().skip(n.saturating_sub(width)).collect()
}

/// The zen column: centered, at most `width` cells wide (like the nvim Zen mode), with one blank row on top.
fn zen(area: Rect, width: u16) -> Rect {
    let width = if width == 0 { area.width } else { width.min(area.width.saturating_sub(4)).max(1) };
    let x = area.x + area.width.saturating_sub(width) / 2;
    Rect { x, y: area.y + 1, width, height: area.height.saturating_sub(1) }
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

fn status_line(app: &App, key: Option<&str>, fallback: &str) -> Line<'static> {
    if let Some(busy) = key.and_then(|k| app.busy.get(k)) {
        let spin = SPINNER[app.tick % SPINNER.len()];
        return Line::styled(format!("{spin} {busy}"), Style::default().fg(Color::Yellow));
    }
    if let Some(t) = app.toast.as_ref().filter(|t| t.at.elapsed() < TOAST_FOR) {
        let style = if t.error { Style::default().fg(Color::Red).bold() } else { Style::default().fg(Color::Green) };
        return Line::styled(t.text.clone(), style);
    }
    Line::styled(fallback.to_string(), dim())
}

/// Key hints: the key in the accent color, the action dimmed.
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

fn main_view(f: &mut Frame, app: &App, area: Rect) {
    let [header, _, body, status, help] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(area);
    let keys = app.visible_keys();
    let attention = app.store.prs.values().filter(|pr| pr.status.needs_you() && pr.status != Status::New).count();
    let fresh = app.store.prs.values().filter(|pr| pr.status == Status::New).count();
    let total = app.store.prs.len();
    let count = if keys.len() == total { format!("  {total} PRs") } else { format!("  {} of {total} PRs", keys.len()) };
    let mut spans = vec![Span::styled("review-deck", Style::default().fg(Color::Cyan).bold()), Span::styled(count, dim())];
    if attention > 0 {
        spans.push(Span::styled(format!("  ● {attention} need you"), Style::default().fg(Color::Yellow)));
    }
    if fresh > 0 {
        spans.push(Span::styled(format!("  ● {fresh} new"), Style::default().fg(Color::Blue)));
    }
    if app.polling {
        spans.push(Span::styled(format!("  {} polling", SPINNER[app.tick % SPINNER.len()]), Style::default().fg(Color::Yellow)));
    } else {
        spans.push(Span::styled(format!("  polled {}", app.last_poll_label), dim()));
    }
    if !app.busy.is_empty() {
        spans.push(Span::styled(format!("  {} working", app.busy.len()), Style::default().fg(Color::Yellow)));
    }
    if app.show != Show::All {
        spans.push(Span::styled(format!("  showing {}", app.show.label()), Style::default().fg(Color::Cyan)));
    }
    f.render_widget(Line::from(spans), header);

    if keys.is_empty() {
        let text = if total == 0 {
            "No PRs yet. Press r to look for review requests, or a to add a PR."
        } else {
            "No PRs match. Press esc to show all."
        };
        f.render_widget(Paragraph::new(text).style(dim()), body);
    } else {
        let prs: Vec<&Pr> = keys.iter().filter_map(|k| app.store.prs.get(k)).collect();
        let activity_w = prs
            .iter()
            .map(|pr| app.busy.get(&pr.key).unwrap_or(&pr.note).chars().count())
            .max()
            .unwrap_or(0)
            .min(36);
        let width = body.width.saturating_sub(2) as usize;
        let (status_w, num_w, author_w) = (16, 7, 14);
        let fixed = status_w + num_w + author_w + if activity_w > 0 { activity_w + 2 } else { 0 } + 6;
        let title_w = width.saturating_sub(fixed).max(10);
        let (mut items, mut selected, mut repo) = (Vec::new(), 0, "");
        for (i, pr) in prs.iter().enumerate() {
            if pr.repo != repo {
                repo = &pr.repo;
                let n = prs.iter().filter(|p| p.repo == pr.repo).count();
                if !items.is_empty() {
                    items.push(ListItem::new(""));
                }
                let name = pr.repo.rsplit('/').next().unwrap_or(&pr.repo).to_string();
                let fill = width.saturating_sub(name.chars().count() + n.to_string().len() + 4);
                items.push(ListItem::new(Line::from(vec![
                    Span::styled(name, Style::default().fg(Color::Gray).bold()),
                    Span::styled(format!(" {n} "), dim()),
                    Span::styled("─".repeat(fill), Style::default().fg(Color::Indexed(238))),
                ])));
            }
            if i == app.main_sel {
                selected = items.len();
            }
            let busy = app.busy.get(&pr.key);
            let status = match busy {
                Some(_) => Span::styled(pad(&format!("{} working", SPINNER[app.tick % SPINNER.len()]), status_w), Style::default().fg(Color::Yellow)),
                None => Span::styled(pad(&format!("● {}", pr.status.label()), status_w), status_style(pr.status)),
            };
            let draft = if pr.is_draft { " draft" } else { "" };
            let title = pad(&pr.title, title_w.saturating_sub(draft.len()));
            let author = pr.author.trim_end_matches("_LinkedIn");
            let activity = busy.cloned().unwrap_or_else(|| pr.note.clone());
            items.push(ListItem::new(Line::from(vec![
                status,
                Span::raw("  "),
                Span::styled(pad(&format!("#{}", pr.number), num_w), dim()),
                Span::raw("  "),
                Span::raw(title),
                Span::styled(draft, dim()),
                Span::raw("  "),
                Span::styled(pad(author, author_w), dim()),
                Span::styled(if activity_w > 0 { format!("  {}", pad(&activity, activity_w)) } else { String::new() }, dim()),
            ])));
        }
        let list = List::new(items)
            .highlight_symbol("▌ ")
            .highlight_spacing(HighlightSpacing::Always)
            .highlight_style(SELECTED.bg(CAP_BG));
        let mut state = ListState::default().with_selected(Some(selected));
        f.render_stateful_widget(list, body, &mut state);
    }
    if app.filter_input || !app.filter.is_empty() {
        let cursor = if app.filter_input { "▏" } else { "" };
        f.render_widget(Line::styled(format!("/ {}{cursor}", app.filter), Style::default().fg(Color::Cyan)), status);
    } else {
        f.render_widget(status_line(app, None, ""), status);
    }
    let show = format!("show {}", app.show.next_label());
    let pairs = [("enter", "open"), ("R", "review"), ("/", "filter"), ("f", show.as_str()), ("r", "poll"), ("a", "add"), ("w", "browser"), ("X", "untrack"), ("?", "help"), ("q", "quit")];
    f.render_widget(keys_line(&pairs), help);
}

/// `text` cut or padded to exactly `width` characters.
fn pad(text: &str, width: usize) -> String {
    let n = text.chars().count();
    if n > width {
        text.chars().take(width.saturating_sub(1)).collect::<String>() + "…"
    } else {
        format!("{text}{}", " ".repeat(width - n))
    }
}

fn pr_view(f: &mut Frame, app: &App, pr: &Pr, area: Rect) {
    let chat_height = if app.chat_focus { 2 } else { 1 };
    let [title, _, steps, next, line, body, _, status, help] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(4),
        Constraint::Length(1),
        Constraint::Length(chat_height),
        Constraint::Length(1),
    ])
    .areas(area);

    let mut spans = vec![
        Span::styled(format!("#{} ", pr.number), Style::default().fg(Color::Cyan).bold()),
        Span::styled(pr.title.clone(), Style::default().bold()),
        Span::styled(format!("  {}", pr.author.trim_end_matches("_LinkedIn")), dim()),
    ];
    if pr.is_draft {
        spans.push(Span::styled("  draft", dim()));
    }
    spans.push(Span::raw("  "));
    spans.push(badge(pr.status.label(), status_color(pr.status)));
    f.render_widget(Paragraph::new(Line::from(spans)), title);

    let drafts = app.drafts_mode(pr);
    let overview = app.overview_mode(pr);
    let threads = app.threads_mode(pr);
    let log = app.transcript || (!overview && !threads && pr.findings.is_empty() && pr.drafts.is_empty());
    f.render_widget(steps_line(pr, overview, drafts, threads, log), steps);
    f.render_widget(rule(line.width), line);
    f.render_widget(
        Line::from(vec![Span::styled("Next  ", dim().bold()), Span::styled(next_step(app, pr), Style::default().fg(Color::Yellow))]),
        next,
    );

    if log {
        scrolled(f, app, &transcript(pr), body);
    } else if overview {
        let text = if pr.overview.is_empty() { "The agent is writing the overview…" } else { &pr.overview };
        scrolled(f, app, text, body);
    } else if threads {
        threads_view(f, app, pr, body);
    } else if drafts {
        drafts_view(f, app, pr, body);
    } else {
        finding_card(f, app, pr, body);
    }

    if app.chat_focus {
        let width = status.width.saturating_sub(4) as usize * 2;
        let shown = tail(&app.chat.replace('\n', " ↵ "), width.max(1));
        let line = Line::from(vec![Span::styled("› ", Style::default().fg(Color::Cyan).bold()), Span::raw(shown), Span::raw("█")]);
        f.render_widget(Paragraph::new(line).wrap(Wrap { trim: false }), status);
    } else {
        f.render_widget(status_line(app, Some(&pr.key), &pr.note), status);
    }

    let pairs: &[(&str, &str)] = if app.chat_focus {
        &[("enter", "send"), ("esc", "leave"), ("ctrl-e", "$EDITOR"), ("ctrl-u", "clear"), ("ctrl-w", "word")]
    } else if app.transcript {
        &[("t", "close log"), ("J/K", "section"), ("i", "chat"), ("esc", "back"), ("?", "keys")]
    } else if log {
        &[("R", "review"), ("i", "chat"), ("A", "approve"), ("w", "browser"), ("esc", "back"), ("?", "keys")]
    } else if overview {
        &[("j/k", "scroll"), ("J/K", "section"), ("enter", "findings"), ("i", "chat"), ("esc", "back"), ("?", "keys")]
    } else if threads {
        &[("j/k", "thread"), ("d", "agent reply"), ("enter", "edit reply"), ("P", "post"), ("s", "resolve"), ("f", "file"), ("r", "refresh"), ("esc", "back"), ("?", "keys")]
    } else if drafts {
        &[("j/k", "draft"), ("enter", "edit"), ("space", "include"), ("p", "priority"), ("P", "post"), ("1", "findings"), ("esc", "back"), ("?", "keys")]
    } else {
        &[("j/k", "finding"), ("tab", "explanation"), ("v", "real"), ("x", "not real"), ("e", "explain"), ("d", "draft"), ("2", "drafts"), ("esc", "back"), ("?", "keys")]
    };
    f.render_widget(keys_line(pairs), help);
}

/// The review steps. The current step is a pill; a done step has a check mark.
fn steps_line(pr: &Pr, overview: bool, drafts: bool, threads: bool, log: bool) -> Line<'static> {
    let decided = pr.findings.iter().filter(|x| x.decision != Decision::Undecided).count();
    let included = pr.drafts.iter().filter(|d| d.include).count();
    let posted = !pr.posted_at.is_empty() || matches!(pr.status, Status::Ready | Status::Approved);
    let need = pr.threads.iter().filter(|t| t.needs_you()).count();
    let open = pr.threads.iter().filter(|t| !t.resolved).count();
    let thread_note = match (need, open) {
        (0, 0) if pr.threads.is_empty() => String::new(),
        (0, 0) => "  all resolved".into(),
        (0, _) => format!("  {open} open"),
        _ => format!("  {need} need you"),
    };
    let steps = [
        ("0 Overview".to_string(), overview && !log, !pr.overview.is_empty()),
        (format!("1 Findings  {decided}/{}", pr.findings.len()), !overview && !drafts && !threads && !log, !pr.findings.is_empty() && decided == pr.findings.len()),
        (format!("2 Drafts  {included}/{}", pr.drafts.len()), drafts && !log, posted),
        (format!("3 Threads{thread_note}"), threads && !log, posted && open == 0 && !pr.threads.is_empty()),
    ];
    let mut spans = Vec::new();
    for (i, (text, current, done)) in steps.into_iter().enumerate() {
        if i > 0 {
            spans.push(Span::styled("  ›  ", dim()));
        }
        let text = if done { format!("✓ {text}") } else { text };
        spans.push(if current {
            badge(&text, Color::Cyan)
        } else if done {
            Span::styled(format!(" {text} "), Style::default().fg(Color::Green))
        } else if i == 3 && need > 0 {
            Span::styled(format!(" {text} "), Style::default().fg(Color::Yellow))
        } else {
            Span::styled(format!(" {text} "), dim())
        });
    }
    if log {
        spans.push(Span::styled("  ·  ", dim()));
        spans.push(badge("Log", Color::Cyan));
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
    let undecided = pr.findings.iter().filter(|x| x.decision == Decision::Undecided).count();
    let real = pr.findings.iter().filter(|x| x.decision == Decision::Valid).count();
    match pr.status {
        Status::Merged | Status::Closed => return "Nothing to do. The PR is closed.".into(),
        Status::Approved => return "Nothing to do. You approved this PR.".into(),
        Status::Replied => return "Someone answered your comments. Press 3 to read the threads.".into(),
        Status::Updated => return "The PR changed. Press R to review the new commits.".into(),
        Status::Ready => return "The re-review found no problems. Press A to approve.".into(),
        Status::Posted => return "Your comments are posted. review-deck tells you about replies and new commits.".into(),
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
    if undecided > 0 {
        return format!("Decide each finding: v if it is real, x if not ({undecided} left). Press e if you need an explanation.");
    }
    if pr.drafts.is_empty() {
        return if real > 0 {
            format!("Press d to draft comments for the {real} real finding(s).")
        } else {
            "No finding is real. Press A to approve.".into()
        };
    }
    if app.drafts_mode(pr) {
        "Check each draft (enter to edit, space to include), then press P to post.".into()
    } else {
        "Press 2 to check the drafts.".into()
    }
}

fn decision_mark(d: Decision) -> (&'static str, Style) {
    match d {
        Decision::Valid => ("✓", Style::default().fg(Color::Green)),
        Decision::Invalid => ("✗", Style::default().fg(Color::Red)),
        Decision::Undecided => ("·", dim()),
    }
}

/// A row of numbered items with a mark each. The current item is in reverse video.
fn strip(label: String, marks: Vec<(&'static str, Style)>, current: usize) -> Line<'static> {
    let mut spans = vec![Span::styled(label, Style::default().bold()), Span::raw("   ")];
    for (i, (mark, style)) in marks.into_iter().enumerate() {
        let text = format!(" {} {mark} ", i + 1);
        let style = if i == current { style.add_modifier(Modifier::REVERSED | Modifier::BOLD) } else { style };
        spans.push(Span::styled(text, style));
        spans.push(Span::raw(" "));
    }
    Line::from(spans)
}

fn finding_card(f: &mut Frame, app: &App, pr: &Pr, area: Rect) {
    let Some(x) = pr.findings.get(app.f_sel) else { return };
    let sev = match x.severity {
        Severity::Critical => Color::Red,
        Severity::Important => Color::Yellow,
        Severity::Minor => Color::Gray,
    };
    let mut chips = vec![badge(x.severity.label(), sev)];
    if !x.category.is_empty() {
        chips.push(Span::styled(format!(" {} ", x.category), Style::default().fg(Color::Magenta)));
    }
    match x.confidence.as_str() {
        "" => {}
        "low" => chips.push(Span::styled("· low confidence ", Style::default().fg(Color::Yellow))),
        level => chips.push(Span::styled(format!("· {level} confidence "), dim())),
    }
    chips.push(Span::styled(format!(" {}", x.title), Style::default().bold()));
    let heading = Line::from(chips);
    let heading_h = (Paragraph::new(heading.clone()).wrap(Wrap { trim: false }).line_count(area.width) as u16).clamp(1, 3);
    let [strip_area, _, head, meta, _, tabs, _, content] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(heading_h),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Fill(1),
    ])
    .areas(area);
    let marks = pr.findings.iter().map(|x| decision_mark(x.decision)).collect();
    f.render_widget(strip(format!("Finding {} of {}", app.f_sel + 1, pr.findings.len()), marks, app.f_sel), strip_area);
    f.render_widget(Paragraph::new(heading).wrap(Wrap { trim: false }), head);
    let decision = match x.decision {
        Decision::Valid => Span::styled("✓ real, will be drafted", Style::default().fg(Color::Green)),
        Decision::Invalid => Span::styled("✗ not real, dropped", Style::default().fg(Color::Red)),
        Decision::Undecided => Span::styled("not decided", Style::default().fg(Color::Yellow)),
    };
    f.render_widget(
        Line::from(vec![
            Span::styled(format!("{}:{}", x.path, x.line), Style::default().fg(Color::Yellow)),
            Span::styled("   Your decision: ", dim()),
            decision,
        ]),
        meta,
    );
    let tab = |name: &str, on: bool| {
        if on {
            Span::styled(name.to_string(), Style::default().fg(Color::Cyan).bold().underlined())
        } else {
            Span::styled(name.to_string(), dim())
        }
    };
    let problem = app.section == Section::Problem;
    let explanation_name = if x.explanation.is_empty() { "Explanation (none yet)" } else { "Explanation" };
    f.render_widget(
        Line::from(vec![tab("Problem", problem), Span::raw("    "), tab(explanation_name, !problem), Span::styled("    tab switches", dim())]),
        tabs,
    );
    let text = if problem {
        let diff = match app.hunk(pr, &x.path, x.line, x.id) {
            Some(hunk) if !hunk.is_empty() => hunk,
            Some(_) => "The PR does not show this line.".into(),
            None => "The code shows here when the PR worktree is ready.".into(),
        };
        match in_short(&x.explanation) {
            Some(short) => format!("**In short:** {short}\n\n{}\n\n{diff}", x.summary),
            None => format!("{}\n\n{diff}", x.summary),
        }
    } else if x.explanation.is_empty() {
        "No explanation yet. Press **e** and the agent explains this finding with an example.".into()
    } else {
        x.explanation.clone()
    };
    scrolled(f, app, &text, content);
}

/// The text under the `## In short` heading of an explanation.
fn in_short(explanation: &str) -> Option<String> {
    let rest = explanation.split_once("## In short")?.1;
    let text = rest.split("\n#").next()?.split_whitespace().collect::<Vec<_>>().join(" ");
    (!text.is_empty()).then_some(text)
}

fn drafts_view(f: &mut Frame, app: &App, pr: &Pr, area: Rect) {
    let nd = pr.drafts.len();
    let list_h = (nd as u16).min(area.height / 3).max(1);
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
    if nd == 0 {
        f.render_widget(Line::styled("The agent is writing the drafts…", dim()), strip_area);
        return;
    }
    let marks = pr
        .drafts
        .iter()
        .map(|d| if d.include { ("✓", Style::default().fg(Color::Green)) } else { ("·", dim()) })
        .collect();
    f.render_widget(strip(format!("Draft {} of {nd}", app.d_sel + 1), marks, app.d_sel), strip_area);
    let rows = pr.drafts.iter().map(|d| {
        let (mark, style) = if d.include { ("✓", Style::default().fg(Color::Green)) } else { ("·", dim()) };
        let prio = if d.priority == Priority::Blocking { Style::default().fg(Color::Red) } else { dim() };
        Row::new(vec![
            Cell::from(Span::styled(mark, style)),
            Cell::from(first_line(&d.body)),
            Cell::from(Span::styled(file_line(&d.path, d.line), dim())),
            Cell::from(Span::styled(d.priority.label(), prio)),
        ])
    });
    let table = Table::new(rows, [Constraint::Length(1), Constraint::Fill(3), Constraint::Fill(1), Constraint::Length(10)])
        .highlight_symbol("▌")
        .highlight_spacing(HighlightSpacing::Always)
        .row_highlight_style(SELECTED);
    let mut state = TableState::default().with_selected(Some(app.d_sel));
    f.render_stateful_widget(table, list, &mut state);
    let Some(d) = pr.drafts.get(app.d_sel) else { return };
    let included = if d.include {
        Span::styled("✓ included, P posts it", Style::default().fg(Color::Green))
    } else {
        Span::styled("not included, space includes it", Style::default().fg(Color::Yellow))
    };
    f.render_widget(
        Line::from(vec![
            Span::styled(format!("{}:{}", d.path, d.line), Style::default().fg(Color::Yellow)),
            Span::styled(format!("   {}   ", d.priority.label()), dim()),
            included,
        ]),
        meta,
    );
    scrolled(f, app, &d.body, content);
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
        f.render_widget(Paragraph::new(text).style(dim()).wrap(Wrap { trim: false }), strip_area.union(list));
        return;
    }
    let marks = pr.threads.iter().map(thread_mark).collect();
    f.render_widget(strip(format!("Thread {} of {n}", app.t_sel + 1), marks, app.t_sel), strip_area);
    let me = crate::gh::me_cached().unwrap_or_default();
    let who = |user: &str| if user == me { "you".to_string() } else { user.trim_end_matches("_LinkedIn").to_string() };
    let rows = pr.threads.iter().map(|t| {
        let (mark, style) = thread_mark(t);
        let place = if t.conversation() { "conversation".to_string() } else { file_line(&t.path, t.line) };
        let last = t.comments.last().cloned().unwrap_or_default();
        let draft = if t.reply.is_empty() { Span::raw("") } else { Span::styled("✎ reply", Style::default().fg(Color::Cyan)) };
        Row::new(vec![
            Cell::from(Span::styled(mark, style)),
            Cell::from(Span::styled(place, Style::default().fg(Color::Yellow))),
            Cell::from(Span::styled(who(&last.user), dim())),
            Cell::from(first_line(&last.body)),
            Cell::from(draft),
        ])
    });
    let widths = [Constraint::Length(1), Constraint::Length(28), Constraint::Length(14), Constraint::Fill(1), Constraint::Length(7)];
    let table = Table::new(rows, widths)
        .highlight_symbol("▌")
        .highlight_spacing(HighlightSpacing::Always)
        .row_highlight_style(SELECTED.bg(CAP_BG));
    let mut state = TableState::default().with_selected(Some(app.t_sel));
    f.render_stateful_widget(table, list, &mut state);

    let Some(t) = pr.threads.get(app.t_sel) else { return };
    let state = if t.resolved {
        badge("resolved", Color::Green)
    } else if t.needs_you() {
        badge("needs you", Color::Yellow)
    } else if t.involved {
        badge("waiting for them", Color::Blue)
    } else {
        badge("others", Color::Gray)
    };
    let mut spans = vec![
        Span::styled(
            if t.conversation() { "PR conversation".to_string() } else { format!("{}:{}", t.path, t.line) },
            Style::default().fg(Color::Yellow),
        ),
        Span::raw("   "),
        state,
    ];
    if t.outdated {
        spans.push(Span::styled("  outdated", dim()));
    }
    spans.push(Span::styled(format!("   {} comment(s)", t.comments.len()), dim()));
    f.render_widget(Line::from(spans), meta);

    let mut text = String::new();
    for c in &t.comments {
        let date = c.at.get(..10).unwrap_or("");
        text.push_str(&format!("### {} · {date}\n\n{}\n\n", who(&c.user), c.body));
    }
    if t.reply.is_empty() && !t.resolved {
        text.push_str("---\n\nNo reply yet. Press **d** and the agent drafts one in your style, or **enter** to write it.\n\n");
    } else if !t.reply.is_empty() {
        text.push_str(&format!("---\n\n### ✎ Your reply (not posted, P posts it)\n\n{}\n\n", t.reply));
    }
    if !t.conversation() {
        if let Some(hunk) = app.hunk(pr, &t.path, t.line, 100_000 + app.t_sel as u32).filter(|h| !h.is_empty()) {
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
        .map(|&m| Paragraph::new(lines[..m].to_vec()).wrap(Wrap { trim: false }).line_count(area.width) as u16)
        .collect();
    *app.sections.borrow_mut() = offsets;
    let text = Paragraph::new(lines).wrap(Wrap { trim: false });
    app.max_scroll.set((text.line_count(area.width) as u16).saturating_sub(area.height));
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
    let [row] = Layout::vertical([Constraint::Length(height.min(area.height))]).flex(Flex::Center).areas(area);
    let [cell] = Layout::horizontal([Constraint::Length(width.min(area.width))]).flex(Flex::Center).areas(row);
    cell
}


type Group = (&'static str, &'static [(&'static str, &'static str)]);

const LIST_KEYS: &[Group] = &[
    ("Move", &[("j / k", "next or previous PR"), ("g / G", "first or last PR"), ("enter", "open the PR")]),
    ("Filter", &[("/", "filter by title, repo, author, number, or status"), ("f", "show all → need you → started → new"), ("esc", "show all again")]),
    ("Act", &[("R", "run the local review"), ("r", "check GitHub now"), ("a", "add a PR by URL or number"), ("w", "open the PR in the browser"), ("X", "stop tracking the PR")]),
    ("App", &[("q", "quit")]),
];

const FINDING_KEYS: &[Group] = &[
    ("Move", &[("j / k", "next or previous finding"), ("tab", "Problem ↔ Explanation"), ("J / K", "next or previous section"), ("wheel", "scroll"), ("0 / 1 / 2 / 3", "overview, findings, drafts, threads"), ("esc", "back to the list")]),
    ("Decide", &[("e", "the agent explains the finding with an example"), ("v", "real: it becomes a draft comment"), ("x", "not real: dropped, and later reviews skip this kind"), ("d", "draft comments for the real findings")]),
    ("Read the code", &[("f", "this file in nvim, at the line"), ("n", "the full diff in nvim, with the agent session"), ("w", "the PR in the browser")]),
    ("Agent", &[("i", "ask the agent a question"), ("I", "write the question in $EDITOR"), ("t", "show the agent log"), ("o", "open the agent session in tmux")]),
    ("GitHub (asks first)", &[("R", "review again"), ("A", "approve")]),
];

const DRAFT_KEYS: &[Group] = &[
    ("Move", &[("j / k", "next or previous draft"), ("J / K", "next or previous section"), ("wheel", "scroll"), ("0 / 1", "overview, findings"), ("esc", "back to the list")]),
    ("Edit", &[("enter", "edit the draft in $EDITOR"), ("space", "include or exclude it"), ("p", "change its priority")]),
    ("Read the code", &[("f", "this file in nvim, at the line"), ("n", "the full diff in nvim")]),
    ("Agent", &[("i", "ask the agent to change the drafts"), ("t", "show the agent log")]),
    ("GitHub (asks first)", &[("P", "post the included drafts as one review"), ("A", "approve")]),
];

const THREAD_KEYS: &[Group] = &[
    ("Move", &[("j / k", "next or previous thread"), ("J / K", "next or previous section"), ("wheel", "scroll"), ("0 / 1 / 2", "overview, findings, drafts"), ("esc", "back to the list")]),
    ("Reply", &[("d", "the agent drafts a reply in your style"), ("enter", "write or edit the reply in $EDITOR"), ("r", "get the threads from GitHub again")]),
    ("Read the code", &[("f", "this file in nvim, at the line"), ("n", "the full diff in nvim"), ("w", "the PR in the browser")]),
    ("Agent", &[("i", "ask the agent a question"), ("t", "show the agent log")]),
    ("GitHub (asks first)", &[("P", "post the reply"), ("s", "resolve the thread, or reopen it"), ("A", "approve")]),
];

const OVERVIEW_KEYS: &[Group] = &[
    ("Move", &[("j / k", "scroll"), ("J / K", "next or previous section"), ("enter / 1", "go to the findings"), ("2", "go to the drafts"), ("esc", "back to the list")]),
    ("Agent", &[("i", "ask the agent a question"), ("t", "show the agent log")]),
];

const LOG_KEYS: &[Group] = &[
    ("Move", &[("J / K", "next or previous section"), ("wheel", "scroll"), ("t", "close the log"), ("esc", "back to the list")]),
    ("Agent", &[("R", "run the local review"), ("i", "ask the agent a question"), ("I", "write the question in $EDITOR")]),
    ("GitHub (asks first)", &[("A", "approve"), ("w", "open the PR in the browser")]),
];

/// The keys for the screen that is under the help, one key on each line.
fn help_view(f: &mut Frame, app: &App) {
    let (name, groups) = match app.current_pr() {
        None => ("PR list", LIST_KEYS),
        Some(pr)
            if app.transcript
                || (!app.overview_mode(pr) && !app.threads_mode(pr) && pr.findings.is_empty() && pr.drafts.is_empty()) =>
        {
            ("Agent log", LOG_KEYS)
        }
        Some(pr) if app.overview_mode(pr) => ("Overview", OVERVIEW_KEYS),
        Some(pr) if app.threads_mode(pr) => ("Threads", THREAD_KEYS),
        Some(pr) if app.drafts_mode(pr) => ("Drafts", DRAFT_KEYS),
        Some(_) => ("Findings", FINDING_KEYS),
    };
    let mut lines = vec![
        Line::from(vec![Span::styled("Keys  ", Style::default().bold()), Span::styled(name, Style::default().fg(Color::Cyan).bold())]),
        Line::raw(""),
    ];
    for (title, keys) in groups {
        lines.push(Line::styled(*title, Style::default().fg(Color::Magenta).bold()));
        for (key, what) in *keys {
            let caps: Vec<Span> = key.split(" / ").flat_map(|k| [cap(k), Span::raw(" ")]).collect();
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
    let [body] = Layout::vertical([Constraint::Length(height.min(area.height))]).flex(Flex::Center).areas(area);
    let [body] = Layout::horizontal([Constraint::Length(70.min(body.width))]).flex(Flex::Center).areas(body);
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
                .border_style(Style::default().fg(Color::Cyan));
            let lines = vec![Line::from(vec![Span::raw(format!("› {text}")), Span::raw("█")]), Line::styled("enter add · esc cancel", dim())];
            f.render_widget(Paragraph::new(lines).block(block), rect);
        }
        Modal::Confirm { title, body, scroll, .. } => {
            let lines = md::render(body);
            let height = (lines.len() as u16 + 4).clamp(6, area.height.saturating_mul(4) / 5);
            let rect = centered(area, 110, height);
            f.render_widget(Clear, rect);
            let block = Block::bordered()
                .border_type(BorderType::Rounded)
                .title(Span::styled(format!(" {title} "), Style::default().bold()))
                .title_bottom(Line::styled(" y yes · n/esc no · j/k scroll ", Style::default().fg(Color::Yellow)))
                .border_style(Style::default().fg(Color::Yellow));
            f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }).scroll((*scroll, 0)).block(block), rect);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn in_short_reads_the_first_section() {
        let text = "## In short\nSaving adds a button\nto shared posts.\n\n## Picture\n```text\na\n```";
        assert_eq!(in_short(text).as_deref(), Some("Saving adds a button to shared posts."));
        assert_eq!(in_short("no headings"), None);
    }
}

//! Rendering. Reads the app state and never changes it.

use crate::app::{App, Modal, Pane, Show, View};
use crate::md;
use crate::store::{Decision, Pr, Priority, Role, Severity, Status};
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

fn severity_style(sev: Severity) -> Style {
    match sev {
        Severity::Critical => Style::default().fg(Color::Red).bold(),
        Severity::Important => Style::default().fg(Color::Yellow),
        Severity::Minor => Style::default().fg(Color::DarkGray),
    }
}

fn dim() -> Style {
    Style::default().fg(Color::DarkGray)
}

fn file_line(path: &str, line: u32) -> String {
    format!("{}:{line}", path.rsplit('/').next().unwrap_or(path))
}

fn first_line(s: &str) -> String {
    s.trim().lines().next().unwrap_or("").to_string()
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
    if let Some(modal) = &app.modal {
        modal_view(f, modal);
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
            spans.push(Span::styled("  ", dim()));
        }
        spans.push(Span::styled(k.to_string(), Style::default().fg(Color::Cyan)));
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
                items.push(ListItem::new(Line::from(vec![
                    Span::styled(name, dim().bold()),
                    Span::styled(format!("  {n}"), dim()),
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
            .highlight_style(SELECTED);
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

fn section(title: &str, count: usize, focused: bool) -> Line<'static> {
    let style = if focused { Style::default().fg(Color::Cyan).bold() } else { dim().bold() };
    Line::from(vec![Span::styled(title.to_string(), style), Span::styled(format!(" {count}"), dim())])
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

    let mut spans = vec![
        Span::styled(format!("#{} ", pr.number), Style::default().fg(Color::Cyan).bold()),
        Span::styled(pr.title.clone(), Style::default().bold()),
        Span::styled(format!("  {}", pr.author), dim()),
    ];
    if pr.is_draft {
        spans.push(Span::styled("  draft", dim()));
    }
    spans.push(Span::styled(format!("  ● {}", pr.status.label()), status_style(pr.status)));
    f.render_widget(Paragraph::new(Line::from(spans)), title);

    let (nf, nd) = (pr.findings.len(), pr.drafts.len());
    let detail_area = if nf + nd > 0 {
        let list_h = (nf.max(1) + 1 + if nd > 0 { nd + 2 } else { 0 }) as u16;
        let list_h = list_h.min(body.height * 2 / 5).max(2);
        let [list, rule, rest] =
            Layout::vertical([Constraint::Length(list_h), Constraint::Length(3), Constraint::Fill(1)]).areas(body);
        list_column(f, app, pr, list);
        let line = "─".repeat(rule.width as usize);
        f.render_widget(Line::styled(line, Style::default().fg(Color::Rgb(60, 64, 80))), Rect { y: rule.y + 1, height: 1, ..rule });
        rest
    } else {
        body
    };

    let (heading, text) = detail(app, pr);
    let head_h = if heading.is_empty() { 0 } else { 2 };
    let [head_area, text_area] = Layout::vertical([Constraint::Length(head_h), Constraint::Fill(1)]).areas(detail_area);
    let head_style = if app.transcript { Style::default().fg(Color::Cyan).bold() } else { dim().bold() };
    f.render_widget(Line::styled(heading, head_style), head_area);
    let para = Paragraph::new(md::render(&text)).wrap(Wrap { trim: false }).scroll((app.scroll, 0));
    f.render_widget(para, text_area);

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
    } else if pr.findings.is_empty() && pr.drafts.is_empty() {
        &[("R", "review"), ("i", "chat"), ("n", "diff"), ("o", "session"), ("w", "browser"), ("esc", "back"), ("?", "help")]
    } else if app.pane == Pane::Findings {
        &[("e", "explain"), ("v", "real"), ("x", "drop"), ("d", "draft"), ("i", "chat"), ("tab", "drafts"), ("t", "log"), ("R", "re-review"), ("A", "approve"), ("n", "diff"), ("f", "file diff"), ("?", "help")]
    } else {
        &[("enter", "edit"), ("space", "include"), ("p", "priority"), ("P", "post"), ("i", "chat"), ("tab", "findings"), ("t", "log"), ("A", "approve"), ("?", "help")]
    };
    f.render_widget(keys_line(pairs), help);
}

fn list_column(f: &mut Frame, app: &App, pr: &Pr, area: Rect) {
    let (nf, nd) = (pr.findings.len(), pr.drafts.len());
    let findings_h = if nd == 0 { area.height } else { (nf.max(1) as u16 + 1).min(area.height * 3 / 5) };
    let [f_area, _, d_area] =
        Layout::vertical([Constraint::Length(findings_h), Constraint::Length(u16::from(nd > 0)), Constraint::Fill(1)]).areas(area);

    let [f_head, f_rows] = Layout::vertical([Constraint::Length(1), Constraint::Fill(1)]).areas(f_area);
    let focused = app.pane == Pane::Findings && !app.transcript;
    f.render_widget(section("Findings", nf, focused), f_head);
    if nf == 0 {
        f.render_widget(Line::styled("  none yet", dim()), f_rows);
    } else {
        let rows = pr.findings.iter().map(|x| {
            let decision = match x.decision {
                Decision::Valid => Span::styled("✓", Style::default().fg(Color::Green)),
                Decision::Invalid => Span::styled("✗", Style::default().fg(Color::Red)),
                Decision::Undecided => Span::styled("·", dim()),
            };
            let title = if x.decision == Decision::Invalid { Span::styled(x.title.clone(), dim()) } else { Span::raw(x.title.clone()) };
            Row::new(vec![
                Cell::from(decision),
                Cell::from(Span::styled("●", severity_style(x.severity))),
                Cell::from(title),
                Cell::from(Span::styled(file_line(&x.path, x.line), dim())),
            ])
        });
        let table = Table::new(rows, [Constraint::Length(1), Constraint::Length(1), Constraint::Fill(3), Constraint::Fill(2)])
            .highlight_symbol(if focused { "▌" } else { " " })
            .highlight_spacing(HighlightSpacing::Always)
            .row_highlight_style(if focused { SELECTED } else { Style::default() });
        let mut state = TableState::default().with_selected(Some(app.f_sel));
        f.render_stateful_widget(table, f_rows, &mut state);
    }

    if nd == 0 {
        return;
    }
    let [d_head, d_rows] = Layout::vertical([Constraint::Length(1), Constraint::Fill(1)]).areas(d_area);
    let focused = app.pane == Pane::Drafts && !app.transcript;
    f.render_widget(section("Drafts", nd, focused), d_head);
    let rows = pr.drafts.iter().map(|d| {
        let mark = if d.include { Span::styled("✓", Style::default().fg(Color::Green)) } else { Span::styled("·", dim()) };
        let prio = if d.priority == Priority::Blocking { Style::default().fg(Color::Red) } else { dim() };
        Row::new(vec![
            Cell::from(mark),
            Cell::from(first_line(&d.body)),
            Cell::from(Span::styled(d.priority.label(), prio)),
        ])
    });
    let table = Table::new(rows, [Constraint::Length(1), Constraint::Fill(1), Constraint::Length(10)])
        .highlight_symbol(if focused { "▌" } else { " " })
        .highlight_spacing(HighlightSpacing::Always)
        .row_highlight_style(if focused { SELECTED } else { Style::default() });
    let mut state = TableState::default().with_selected(Some(app.d_sel));
    f.render_stateful_widget(table, d_rows, &mut state);
}

fn detail(app: &App, pr: &Pr) -> (String, String) {
    if app.transcript || (pr.findings.is_empty() && pr.drafts.is_empty()) {
        return ("Log".into(), transcript(pr));
    }
    if app.pane == Pane::Drafts {
        if let Some(d) = pr.drafts.get(app.d_sel) {
            let included = if d.include { "Included" } else { "**Not included**" };
            let text = format!("## Draft {} · {} · `{}:{}`\n\n{included}\n\n---\n\n{}", d.id, d.priority.label(), d.path, d.line, d.body);
            return (String::new(), text);
        }
    }
    let Some(x) = pr.findings.get(app.f_sel) else { return ("Log".into(), transcript(pr)) };
    let decision = match x.decision {
        Decision::Valid => "✅ post",
        Decision::Invalid => "❌ drop",
        Decision::Undecided => "undecided",
    };
    let explanation =
        if x.explanation.is_empty() { "_Press **e** for an explanation with an example._" } else { &x.explanation };
    let diff = match app.hunk(pr, &x.path, x.line, x.id) {
        Some(hunk) if !hunk.is_empty() => format!("\n\n{hunk}"),
        Some(_) => String::new(),
        None => "\n\n_No diff yet: the PR worktree is not ready._".into(),
    };
    let text = format!(
        "## #{} [{}] {}\n\n`{}:{}` · {decision}{diff}\n\n{}\n\n---\n\n{explanation}",
        x.id,
        x.severity.label(),
        x.title,
        x.path,
        x.line,
        x.summary
    );
    (String::new(), text)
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

const HELP: &str = "## Main list
enter open · R review or re-review · r poll now · a add PR · w browser · X untrack · q quit
/ filter by title, repo, author, number, or status (enter keeps it, esc clears it)
f show all → need you → started → new · esc shows all again

## PR view
j/k move · tab findings ↔ drafts · J/K or ctrl-d/ctrl-u scroll the right pane · t log · esc back

## Review loop
R  run the local review (incremental re-review after you post)
e  explain the finding with an example (enter does the same the first time)
v  mark the finding as real (post) · x mark it as not real (drop)
d  draft comments for the findings you marked v, in your style (style.md)
enter/E  edit a draft in $EDITOR · space include or exclude · p change the priority
P  post the included drafts as one COMMENT review (asks first)
A  approve (asks first; only when the agent reviewed the current head)

## Chat and tools
i  chat with the agent in this PR's session · I write the message in $EDITOR · paste starts a message
n  open nvim CodeDiff in the PR worktree in tmux, with the Copilot session in a split
f  open CodeDiff for only the file of the selected finding
o  open this PR's Copilot session in a tmux window · c move the worktree to the PR head · w browser";

fn modal_view(f: &mut Frame, modal: &Modal) {
    let area = f.area();
    match modal {
        Modal::Help => {
            let rect = centered(area, 100, 26);
            f.render_widget(Clear, rect);
            let block = Block::bordered().border_type(BorderType::Rounded).title(" Keys ").border_style(dim());
            f.render_widget(Paragraph::new(md::render(HELP)).wrap(Wrap { trim: false }).block(block), rect);
        }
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

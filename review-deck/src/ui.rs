//! Rendering. Reads the app state and never changes it.

use crate::app::{App, Modal, Pane, View};
use crate::md;
use crate::store::{Decision, Pr, Priority, Role, Severity, Status};
use ratatui::layout::{Constraint, Flex, Layout, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Cell, Clear, Paragraph, Row, Table, TableState, Wrap};
use ratatui::Frame;
use std::time::Duration;

const SPINNER: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
const TOAST_FOR: Duration = Duration::from_secs(8);

fn status_style(status: Status) -> Style {
    let s = Style::default();
    match status {
        Status::New => s.fg(Color::Cyan).bold(),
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

pub fn draw(f: &mut Frame, app: &App) {
    match &app.view {
        View::Main => main_view(f, app),
        View::Pr(key) => {
            if let Some(pr) = app.store.prs.get(key) {
                pr_view(f, app, pr)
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
        return Line::styled(format!(" {spin} {busy}"), Style::default().fg(Color::Yellow));
    }
    if let Some(t) = app.toast.as_ref().filter(|t| t.at.elapsed() < TOAST_FOR) {
        let style = if t.error { Style::default().fg(Color::Red).bold() } else { Style::default().fg(Color::Green) };
        return Line::styled(format!(" {}", t.text), style);
    }
    Line::styled(format!(" {fallback}"), dim())
}

fn help_line(text: &str) -> Paragraph<'static> {
    Paragraph::new(Line::styled(format!(" {text}"), dim()))
}

fn main_view(f: &mut Frame, app: &App) {
    let [header, body, status, help] =
        Layout::vertical([Constraint::Length(1), Constraint::Min(3), Constraint::Length(1), Constraint::Length(1)])
            .areas(f.area());
    let attention = app.store.prs.values().filter(|pr| pr.status.needs_you()).count();
    let mut spans = vec![
        Span::styled(" review-deck ", Style::default().fg(Color::Black).bg(Color::Cyan).bold()),
        Span::styled(
            format!("  {attention} need you"),
            if attention > 0 { Style::default().fg(Color::Yellow).bold() } else { dim() },
        ),
        Span::styled(format!(" · last poll {} · every {} min", app.last_poll_label, app.cfg.poll_minutes), dim()),
    ];
    if app.polling {
        spans.push(Span::styled(format!("  {} polling", SPINNER[app.tick % SPINNER.len()]), Style::default().fg(Color::Yellow)));
    }
    if !app.busy.is_empty() {
        spans.push(Span::styled(format!("  {} agent turn(s) running", app.busy.len()), Style::default().fg(Color::Yellow)));
    }
    f.render_widget(Line::from(spans), header);

    let keys = app.store.sorted_keys();
    if keys.is_empty() {
        let text = "No PRs yet. Press r to poll GitHub for review requests, or a to add a PR.";
        f.render_widget(Paragraph::new(text).style(dim()).block(Block::bordered().border_type(BorderType::Rounded)), body);
    } else {
        let rows = keys.iter().filter_map(|k| app.store.prs.get(k)).map(|pr| {
            let busy = app.busy.get(&pr.key);
            let status = match busy {
                Some(_) => Span::styled(format!("{} working", SPINNER[app.tick % SPINNER.len()]), Style::default().fg(Color::Yellow)),
                None => Span::styled(pr.status.label(), status_style(pr.status)),
            };
            let title = if pr.is_draft { format!("[draft] {}", pr.title) } else { pr.title.clone() };
            let activity = busy.cloned().unwrap_or_else(|| pr.note.clone());
            Row::new(vec![
                Cell::from(format!("#{}", pr.number)),
                Cell::from(title),
                Cell::from(pr.author.clone()).style(dim()),
                Cell::from(status),
                Cell::from(activity).style(dim()),
            ])
        });
        let table = Table::new(
            rows,
            [Constraint::Length(7), Constraint::Percentage(45), Constraint::Length(16), Constraint::Length(17), Constraint::Fill(1)],
        )
        .header(Row::new(["PR", "Title", "Author", "Status", "Activity"]).style(Style::default().bold()))
        .row_highlight_style(Style::default().bg(Color::Rgb(45, 50, 70)).bold())
        .block(Block::bordered().border_type(BorderType::Rounded).border_style(dim()));
        let mut state = TableState::default().with_selected(Some(app.main_sel));
        f.render_stateful_widget(table, body, &mut state);
    }
    f.render_widget(status_line(app, None, ""), status);
    f.render_widget(help_line("enter open · R review · r poll · a add · w browser · X untrack · ? help · q quit"), help);
}

fn pane_block(title: String, focused: bool) -> Block<'static> {
    let style = if focused { Style::default().fg(Color::Cyan) } else { dim() };
    Block::bordered().border_type(BorderType::Rounded).border_style(style).title(Span::styled(title, style.bold()))
}

fn pr_view(f: &mut Frame, app: &App, pr: &Pr) {
    let chat_height = if app.chat_focus { 3 } else { 1 };
    let [title, body, status, chat, help] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(6),
        Constraint::Length(1),
        Constraint::Length(chat_height),
        Constraint::Length(1),
    ])
    .areas(f.area());

    let mut spans = vec![
        Span::styled(format!(" #{} {}", pr.number, pr.title), Style::default().bold()),
        Span::styled(format!("  by {}", pr.author), dim()),
    ];
    if pr.is_draft {
        spans.push(Span::styled("  [draft PR]", dim()));
    }
    spans.push(Span::raw("  "));
    spans.push(Span::styled(pr.status.label(), status_style(pr.status)));
    f.render_widget(Line::from(spans), title);

    let [left, right] = Layout::horizontal([Constraint::Percentage(45), Constraint::Percentage(55)]).areas(body);
    let [top, bottom] = Layout::vertical([Constraint::Percentage(55), Constraint::Percentage(45)]).areas(left);

    let rows = pr.findings.iter().map(|x| {
        let decision = match x.decision {
            Decision::Valid => Span::styled("post", Style::default().fg(Color::Green)),
            Decision::Invalid => Span::styled("drop", Style::default().fg(Color::Red)),
            Decision::Undecided => Span::styled("?", dim()),
        };
        Row::new(vec![
            Cell::from(x.id.to_string()),
            Cell::from(Span::styled(x.severity.label(), severity_style(x.severity))),
            Cell::from(file_line(&x.path, x.line)),
            Cell::from(x.title.clone()),
            Cell::from(decision),
        ])
    });
    let focused = app.pane == Pane::Findings && !app.transcript;
    let table = Table::new(
        rows,
        [Constraint::Length(3), Constraint::Length(9), Constraint::Percentage(30), Constraint::Fill(1), Constraint::Length(4)],
    )
    .row_highlight_style(Style::default().bg(Color::Rgb(45, 50, 70)).bold())
    .block(pane_block(format!(" Findings ({}) ", pr.findings.len()), focused));
    let mut state = TableState::default().with_selected((!pr.findings.is_empty()).then_some(app.f_sel));
    f.render_stateful_widget(table, top, &mut state);

    let rows = pr.drafts.iter().map(|d| {
        let mark = if d.include { Span::styled("✓", Style::default().fg(Color::Green)) } else { Span::styled("·", dim()) };
        let prio = if d.priority == Priority::Blocking { Style::default().fg(Color::Red).bold() } else { Style::default() };
        Row::new(vec![
            Cell::from(d.id.to_string()),
            Cell::from(mark),
            Cell::from(file_line(&d.path, d.line)),
            Cell::from(Span::styled(d.priority.label(), prio)),
            Cell::from(first_line(&d.body)),
        ])
    });
    let focused = app.pane == Pane::Drafts && !app.transcript;
    let table = Table::new(
        rows,
        [Constraint::Length(3), Constraint::Length(1), Constraint::Percentage(28), Constraint::Length(10), Constraint::Fill(1)],
    )
    .row_highlight_style(Style::default().bg(Color::Rgb(45, 50, 70)).bold())
    .block(pane_block(format!(" Drafts ({}) ", pr.drafts.len()), focused));
    let mut state = TableState::default().with_selected((!pr.drafts.is_empty()).then_some(app.d_sel));
    f.render_stateful_widget(table, bottom, &mut state);

    let (heading, text) = detail(app, pr);
    let para = Paragraph::new(md::render(&text))
        .wrap(Wrap { trim: false })
        .scroll((app.scroll, 0))
        .block(pane_block(heading, app.transcript));
    f.render_widget(para, right);

    f.render_widget(status_line(app, Some(&pr.key), &pr.note), status);

    let chat_widget = if app.chat_focus {
        let width = chat.width.saturating_sub(4) as usize * 2;
        let shown = tail(&app.chat.replace('\n', " ↵ "), width.max(1));
        Paragraph::new(Line::from(vec![Span::styled("› ", Style::default().fg(Color::Cyan)), Span::raw(shown), Span::raw("█")]))
            .wrap(Wrap { trim: false })
            .block(Block::bordered().border_type(BorderType::Rounded).border_style(Style::default().fg(Color::Cyan)))
    } else {
        let hint = " i chat · I chat in $EDITOR · paste notes to start a message";
        Paragraph::new(Line::styled(hint, dim()))
    };
    let chat_area = if app.chat_focus { chat } else { Rect { height: 1, ..chat } };
    f.render_widget(chat_widget, chat_area);

    let keys = if app.chat_focus {
        "enter send · esc leave · ctrl-e open in $EDITOR · ctrl-u clear · ctrl-w delete word"
    } else if app.pane == Pane::Findings {
        "e explain · v post · x drop · d draft · tab drafts · J/K scroll · t transcript · R review · A approve · n diff · o session · ? help"
    } else {
        "enter/E edit · space include · p priority · P post · tab findings · J/K scroll · t transcript · A approve · ? help"
    };
    f.render_widget(help_line(keys), help);
}

fn detail(app: &App, pr: &Pr) -> (String, String) {
    if app.transcript || (pr.findings.is_empty() && pr.drafts.is_empty()) {
        return (" Transcript (t) ".into(), transcript(pr));
    }
    if app.pane == Pane::Drafts {
        if let Some(d) = pr.drafts.get(app.d_sel) {
            let included = if d.include { "Included" } else { "**Not included**" };
            let text = format!("## Draft {} · {} · `{}:{}`\n\n{included}\n\n---\n\n{}", d.id, d.priority.label(), d.path, d.line, d.body);
            return (format!(" Draft {} ", d.id), text);
        }
    }
    let Some(x) = pr.findings.get(app.f_sel) else { return (" Transcript (t) ".into(), transcript(pr)) };
    let decision = match x.decision {
        Decision::Valid => "✅ post",
        Decision::Invalid => "❌ drop",
        Decision::Undecided => "undecided",
    };
    let explanation =
        if x.explanation.is_empty() { "_Press **e** for an explanation with an example._" } else { &x.explanation };
    let text = format!(
        "## #{} [{}] {}\n\n`{}:{}` · {decision}\n\n{}\n\n---\n\n{explanation}",
        x.id,
        x.severity.label(),
        x.title,
        x.path,
        x.line,
        x.summary
    );
    (format!(" Finding #{} ", x.id), text)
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

## PR view
j/k move · tab findings ↔ drafts · J/K or ctrl-d/ctrl-u scroll the right pane · t transcript · esc back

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
n  check out the PR and open nvim CodeDiff in tmux, with the Copilot session in a split
o  open this PR's Copilot session in a tmux window · c check out the PR branch · w browser";

fn modal_view(f: &mut Frame, modal: &Modal) {
    let area = f.area();
    match modal {
        Modal::Help => {
            let rect = centered(area, 100, 26);
            f.render_widget(Clear, rect);
            let block = Block::bordered().border_type(BorderType::Rounded).title(" Keys ").border_style(Style::default().fg(Color::Cyan));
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

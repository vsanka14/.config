use super::model::{self, AgentEntry, Filter, SessionEntry, Snapshot, Sort};
use super::projects::{self, Project};
use crate::{RadarConfig, Status};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use std::path::PathBuf;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// Material circle slices that fill and empty, one frame per 100 ms.
const SPINNER: [&str; 14] = [
    "\u{f0a9e}",
    "\u{f0a9f}",
    "\u{f0aa0}",
    "\u{f0aa1}",
    "\u{f0aa2}",
    "\u{f0aa3}",
    "\u{f0aa4}",
    "\u{f0aa5}",
    "\u{f0aa4}",
    "\u{f0aa3}",
    "\u{f0aa2}",
    "\u{f0aa1}",
    "\u{f0aa0}",
    "\u{f0a9f}",
];
const SESSION_ICON: &str = "\u{f489}";
const BRANCH_ICON: &str = "\u{e725}";
const PANE_ICON: &str = "\u{f489}";
const CLOCK_ICON: &str = "\u{f0150}";
const COLLAPSED_ICON: &str = "\u{f0142}";
const EXPANDED_ICON: &str = "\u{f0140}";
const SEARCH_ICON: &str = "\u{f0349}";
const PROJECT_ICON: &str = "\u{f0256}";

#[derive(Clone, Debug)]
pub struct Palette {
    text: Color,
    subtext: Color,
    overlay: Color,
    detail: Color,
    rule: Color,
    active_bg: Color,
    selection_bg: Color,
    accent: Color,
    branch: Color,
    awaiting: Color,
    working: Color,
    done: Color,
    idle: Color,
}

impl Palette {
    pub fn from_theme(theme: &RadarConfig) -> Self {
        Self {
            text: hex("#c0caf5"),
            subtext: hex("#a9b1d6"),
            overlay: hex(&theme.color_muted),
            detail: hex("#737aa2"),
            rule: hex("#3b4261"),
            active_bg: hex("#292e42"),
            selection_bg: hex("#283457"),
            accent: hex(&theme.color_accent),
            branch: hex("#bb9af7"),
            awaiting: hex(&theme.color_awaiting),
            working: hex(&theme.color_working),
            done: hex(&theme.color_done),
            idle: hex(&theme.color_idle),
        }
    }

    fn status(&self, status: Status) -> Color {
        match status {
            Status::Awaiting => self.awaiting,
            Status::Working => self.working,
            Status::Done => self.done,
            Status::Idle => self.idle,
            Status::Unknown | Status::Removed => self.overlay,
        }
    }
}

fn hex(value: &str) -> Color {
    let digits = value.trim_start_matches('#');
    match (digits.len(), u32::from_str_radix(digits, 16).ok()) {
        (6, Some(rgb)) => Color::Rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8),
        _ => Color::Reset,
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Item {
    Session(String),
    Agent(String),
    /// The summary line of the other sessions.
    Others,
    /// A project folder without a session; activating it creates one.
    Project(PathBuf),
}

/// How much the sidebar shows about sessions other than the current one.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Expand {
    /// One summary line.
    #[default]
    Summary,
    /// One line for each session that has agents.
    Sessions,
    /// Every session with its agents.
    Agents,
}

impl Expand {
    pub fn parse(value: &str) -> Self {
        match value.trim() {
            "sessions" => Self::Sessions,
            "agents" => Self::Agents,
            _ => Self::Summary,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Summary => "summary",
            Self::Sessions => "sessions",
            Self::Agents => "agents",
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Self::Summary => Self::Sessions,
            Self::Sessions => Self::Agents,
            Self::Agents => Self::Summary,
        }
    }

    pub const fn previous(self) -> Self {
        match self {
            Self::Summary => Self::Agents,
            Self::Sessions => Self::Summary,
            Self::Agents => Self::Sessions,
        }
    }
}

#[derive(Debug, Default)]
pub struct ViewState {
    pub sort: Sort,
    pub filter: Filter,
    pub expand: Expand,
    pub selected: Option<Item>,
    /// The search query while search mode is on.
    pub search: Option<String>,
    /// The sidebar pane has keyboard focus.
    pub focused: bool,
    /// Hide the branch, the rule, and the key hints.
    pub zen: bool,
    /// Scroll the selection into view on the next render.
    pub reveal: bool,
    pub scroll: usize,
    pub frame: usize,
}

enum Row<'a> {
    Agent(&'a AgentEntry),
    Note(&'static str),
    Gap,
    Others(usize, [usize; 4]),
    Session(&'a SessionEntry, [usize; 4]),
    Quiet(usize),
    Project(&'a Project),
}

impl Row<'_> {
    fn height(&self) -> u16 {
        match self {
            Row::Agent(_) => 2,
            _ => 1,
        }
    }

    fn item(&self) -> Option<Item> {
        match self {
            Row::Agent(agent) => Some(Item::Agent(agent.pane_id.clone())),
            Row::Others(..) => Some(Item::Others),
            Row::Session(session, _) => Some(Item::Session(session.name.clone())),
            Row::Project(project) => Some(Item::Project(project.dir.clone())),
            _ => None,
        }
    }
}

const COUNTED: [Status; 4] = [
    Status::Awaiting,
    Status::Working,
    Status::Done,
    Status::Idle,
];

fn counts<'a>(agents: impl Iterator<Item = &'a AgentEntry>) -> [usize; 4] {
    let mut counts = [0; 4];
    for agent in agents {
        let status = if agent.status == Status::Unknown {
            Status::Idle
        } else {
            agent.status
        };
        if let Some(index) = COUNTED.iter().position(|counted| *counted == status) {
            counts[index] += 1;
        }
    }
    counts
}

/// The current session's agents first; other sessions only as far as `state.expand` asks.
fn rows<'a>(snapshot: &'a Snapshot, state: &ViewState) -> Vec<Row<'a>> {
    if let Some(query) = &state.search {
        return search_rows(snapshot, query);
    }
    let current = snapshot
        .current_session()
        .map(|session| session.name.as_str());
    let visible = snapshot.visible_agents(state.sort, state.filter);
    let mut rows: Vec<Row> = visible
        .iter()
        .filter(|agent| current.is_none() || Some(agent.session.as_str()) == current)
        .map(|agent| Row::Agent(agent))
        .collect();
    if rows.is_empty() {
        rows.push(Row::Note(if state.filter == Filter::All {
            " no agents in this session"
        } else {
            " no matching agents here"
        }));
    }
    let Some(current) = current else {
        return rows;
    };
    let mut others: Vec<(&SessionEntry, [usize; 4])> = snapshot
        .sessions
        .iter()
        .filter(|session| session.name != current)
        .map(|session| {
            let agents = visible
                .iter()
                .copied()
                .filter(|a| a.session == session.name);
            (session, counts(agents))
        })
        // A filter hides the sessions that have no matching agent.
        .filter(|(_, counts)| state.filter == Filter::All || counts.iter().sum::<usize>() > 0)
        .collect();
    if others.is_empty() {
        return rows;
    }
    others.sort_by_key(|(session, _)| {
        (
            session.status.map_or(u8::MAX, model::attention),
            session.number,
        )
    });
    let total = visible.iter().copied().filter(|a| a.session != current);
    rows.push(Row::Gap);
    rows.push(Row::Others(others.len(), counts(total)));
    if state.expand == Expand::Summary {
        return rows;
    }
    let quiet = others
        .iter()
        .filter(|(session, _)| session.status.is_none())
        .count();
    for (session, counts) in &others {
        if session.status.is_none() && state.expand == Expand::Sessions {
            continue;
        }
        rows.push(Row::Session(session, *counts));
        if state.expand == Expand::Agents {
            rows.extend(
                visible
                    .iter()
                    .filter(|agent| agent.session == session.name)
                    .map(|agent| Row::Agent(agent)),
            );
        }
    }
    if quiet > 0 && state.expand == Expand::Sessions {
        rows.push(Row::Quiet(quiet));
    }
    rows
}

/// Search mode: every session in creation order with its matching agents, then project folders without a session.
fn search_rows<'a>(snapshot: &'a Snapshot, query: &str) -> Vec<Row<'a>> {
    let mut rows = Vec::new();
    for session in &snapshot.sessions {
        let agents = || snapshot.agents.iter().filter(|a| a.session == session.name);
        let hits: Vec<_> = if query.trim().is_empty() {
            Vec::new()
        } else {
            agents()
                .filter(|a| projects::matches(query, &a.title))
                .collect()
        };
        if hits.is_empty() && !projects::matches(query, &session.name) {
            continue;
        }
        rows.push(Row::Session(session, counts(agents())));
        rows.extend(hits.into_iter().map(Row::Agent));
    }
    // Folders join the list only after the user types, as in a launcher.
    if !query.trim().is_empty() {
        rows.extend(
            snapshot
                .projects
                .iter()
                .filter(|project| projects::matches(query, &project.label))
                .filter(|project| !snapshot.sessions.iter().any(|s| s.name == project.session))
                .map(Row::Project),
        );
    }
    if rows.is_empty() {
        rows.push(Row::Note(" no matches"));
    }
    rows
}

/// Keyboard order: the rows that can take the selection, top to bottom.
pub fn items(snapshot: &Snapshot, state: &ViewState) -> Vec<Item> {
    rows(snapshot, state).iter().filter_map(Row::item).collect()
}

pub fn status_text(status: Status) -> &'static str {
    match status {
        Status::Awaiting => "awaiting",
        Status::Working => "working",
        Status::Done => "done",
        Status::Idle => "idle",
        Status::Unknown | Status::Removed => "unknown",
    }
}

fn status_icon(status: Status, frame: usize) -> String {
    match status {
        Status::Working => SPINNER[frame % SPINNER.len()].to_owned(),
        _ => status.glyph().to_string(),
    }
}

fn icon_style(status: Status, palette: &Palette) -> Style {
    Style::default()
        .fg(palette.status(status))
        .add_modifier(Modifier::BOLD)
}

pub fn render(
    area: Rect,
    buf: &mut Buffer,
    snapshot: &Snapshot,
    state: &mut ViewState,
    palette: &Palette,
) {
    if area.width < 12 || area.height < 8 {
        put(
            buf,
            area.x,
            area.y,
            area.width,
            " agents",
            Style::default().fg(palette.overlay),
        );
        return;
    }
    let selected = state.selected.clone();
    let (focused, frame) = (state.focused, state.frame);
    let background = |item: &Item, active: bool| {
        if focused && selected.as_ref() == Some(item) {
            Some(palette.selection_bg)
        } else if active {
            Some(palette.active_bg)
        } else {
            None
        }
    };

    let current = snapshot.current_session();
    let zen = state.zen;
    let rule_y = if let Some(query) = &state.search {
        render_prompt(buf, area, query, palette);
        area.y + 1
    } else {
        render_header(buf, area, current, state.filter, zen, palette);
        if zen {
            area.y + 1
        } else {
            area.y + 2
        }
    };
    if !zen {
        put(
            buf,
            area.x,
            rule_y,
            area.width,
            &"─".repeat(area.width as usize),
            Style::default().fg(palette.rule),
        );
    }

    let footer_y = area.bottom() - 1;
    let top = rule_y + 1;
    let hints = focused && !zen;
    let bottom = if hints { footer_y - 1 } else { area.bottom() };
    let body = Rect::new(area.x, top, area.width, bottom.saturating_sub(top));
    let rows = rows(snapshot, state);
    let heights: Vec<u16> = rows.iter().map(Row::height).collect();
    let reveal = state.reveal.then(|| {
        selected.as_ref().and_then(|item| {
            rows.iter()
                .position(|row| row.item().as_ref() == Some(item))
        })
    });
    let expand = state.expand;
    render_list(
        buf,
        body,
        &heights,
        &mut state.scroll,
        reveal.flatten(),
        palette,
        |buf, rect, index| match &rows[index] {
            Row::Agent(agent) => {
                let item = Item::Agent(agent.pane_id.clone());
                let mine = current.is_some_and(|session| session.name == agent.session);
                let indent = u16::from(!mine) * 2;
                render_agent(
                    buf,
                    rect,
                    indent,
                    agent,
                    snapshot.now,
                    frame,
                    background(&item, agent.focused),
                    palette,
                );
            }
            Row::Note(text) => {
                put(
                    buf,
                    rect.x,
                    rect.y,
                    rect.width,
                    text,
                    Style::default()
                        .fg(palette.overlay)
                        .add_modifier(Modifier::DIM),
                );
            }
            Row::Gap => {}
            Row::Others(count, counts) => {
                if let Some(color) = background(&Item::Others, false) {
                    buf.set_style(rect, Style::default().bg(color));
                }
                let chevron = if expand == Expand::Summary {
                    COLLAPSED_ICON
                } else {
                    EXPANDED_ICON
                };
                let noun = if *count == 1 { "session" } else { "sessions" };
                let label = format!(" {chevron} {count} other {noun}");
                let width = counts_width(counts);
                put(
                    buf,
                    rect.x,
                    rect.y,
                    rect.width.saturating_sub(width + 1),
                    &label,
                    Style::default()
                        .fg(palette.subtext)
                        .add_modifier(Modifier::BOLD),
                );
                render_counts(buf, rect, counts, frame, palette);
            }
            Row::Session(session, counts) => {
                let item = Item::Session(session.name.clone());
                if let Some(color) = background(&item, false) {
                    buf.set_style(rect, Style::default().bg(color));
                }
                let width = counts_width(counts);
                let x = put(
                    buf,
                    rect.x,
                    rect.y,
                    4,
                    &format!("  {}", session.number),
                    Style::default().fg(palette.detail),
                );
                put(
                    buf,
                    x + 1,
                    rect.y,
                    rect.right().saturating_sub(x + 2 + width),
                    &session.name,
                    Style::default()
                        .fg(if session.current {
                            palette.done
                        } else {
                            palette.subtext
                        })
                        .add_modifier(Modifier::BOLD),
                );
                render_counts(buf, rect, counts, frame, palette);
            }
            Row::Project(project) => {
                let item = Item::Project(project.dir.clone());
                if let Some(color) = background(&item, false) {
                    buf.set_style(rect, Style::default().bg(color));
                }
                let x = put(
                    buf,
                    rect.x + 2,
                    rect.y,
                    3,
                    &format!("{PROJECT_ICON} "),
                    Style::default().fg(palette.branch),
                );
                put(
                    buf,
                    x + 1,
                    rect.y,
                    rect.right().saturating_sub(x + 2),
                    &project.label,
                    Style::default().fg(palette.detail),
                );
            }
            Row::Quiet(count) => {
                put(
                    buf,
                    rect.x,
                    rect.y,
                    rect.width,
                    &format!("    + {count} without agents"),
                    Style::default()
                        .fg(palette.overlay)
                        .add_modifier(Modifier::DIM),
                );
            }
        },
    );
    state.reveal = false;

    if hints {
        let more = if state.expand == Expand::Agents {
            "less"
        } else {
            "more"
        };
        let hints: &[(&str, &str)] = if state.search.is_some() {
            &[("↵", "open"), ("^x", "kill"), ("esc", "back"), ("?", "zen")]
        } else {
            &[
                ("↵", "jump"),
                ("/", "search"),
                ("o", more),
                ("a/w/d/i", "filter"),
                ("?", "zen"),
            ]
        };
        let mut x = area.x + 1;
        for (key, word) in hints {
            let room = area.right().saturating_sub(x);
            if room < (key.width() + word.width() + 1) as u16 {
                break;
            }
            x = put(
                buf,
                x,
                footer_y,
                room,
                key,
                Style::default()
                    .fg(palette.accent)
                    .add_modifier(Modifier::BOLD),
            );
            x = put(
                buf,
                x + 1,
                footer_y,
                area.right().saturating_sub(x + 1),
                word,
                Style::default().fg(palette.detail),
            ) + 2;
        }
    }
}

fn render_header(
    buf: &mut Buffer,
    area: Rect,
    current: Option<&SessionEntry>,
    filter: Filter,
    zen: bool,
    palette: &Palette,
) {
    let title = current.map_or("agents", |session| session.name.as_str());
    let filter = filter.label();
    let filter_width = filter.map_or(0, |label| label.width() as u16 + 2);
    put(
        buf,
        area.x + 1,
        area.y,
        area.width.saturating_sub(2 + filter_width),
        &format!("{SESSION_ICON} {title}"),
        Style::default()
            .fg(palette.text)
            .add_modifier(Modifier::BOLD),
    );
    if let Some(label) = filter {
        put(
            buf,
            area.right() - filter_width + 1,
            area.y,
            filter_width - 1,
            label,
            Style::default()
                .fg(palette.accent)
                .add_modifier(Modifier::BOLD),
        );
    }
    if zen {
        return;
    }
    let branch = current.and_then(|session| session.branch.as_deref());
    put(
        buf,
        area.x + 1,
        area.y + 1,
        area.width.saturating_sub(2),
        branch
            .map_or_else(String::new, |branch| format!("{BRANCH_ICON} {branch}"))
            .as_str(),
        Style::default().fg(palette.branch),
    );
}

/// The search line: an icon, the query and a cursor, or a hint while the query is empty.
fn render_prompt(buf: &mut Buffer, area: Rect, query: &str, palette: &Palette) {
    let x = put(
        buf,
        area.x + 1,
        area.y,
        3,
        &format!("{SEARCH_ICON} "),
        Style::default()
            .fg(palette.accent)
            .add_modifier(Modifier::BOLD),
    );
    let room = area.right().saturating_sub(x + 2);
    let width = query.width() as u16;
    // Keep the end of a long query, where the user types, in view.
    let shown: String = if width > room {
        let mut tail: Vec<char> = Vec::new();
        let mut used = 0;
        for character in query.chars().rev() {
            used += character.width().unwrap_or(0) as u16;
            if used > room {
                break;
            }
            tail.push(character);
        }
        tail.into_iter().rev().collect()
    } else {
        query.to_owned()
    };
    let x = put(
        buf,
        x + 1,
        area.y,
        room,
        &shown,
        Style::default()
            .fg(palette.text)
            .add_modifier(Modifier::BOLD),
    );
    put(buf, x, area.y, 1, "▏", Style::default().fg(palette.accent));
    if query.is_empty() {
        put(
            buf,
            x + 1,
            area.y,
            area.right().saturating_sub(x + 2),
            "sessions, agents, projects",
            Style::default().fg(palette.overlay),
        );
    }
}

fn counts_width(counts: &[usize; 4]) -> u16 {
    counts
        .iter()
        .filter(|count| **count > 0)
        .map(|count| count.to_string().width() as u16 + 3)
        .sum::<u16>()
        .saturating_sub(1)
}

/// Right-aligned `●2 ⠋1 ✓3` status counts.
fn render_counts(
    buf: &mut Buffer,
    rect: Rect,
    counts: &[usize; 4],
    frame: usize,
    palette: &Palette,
) {
    let mut x = rect.right().saturating_sub(counts_width(counts) + 1);
    for (status, count) in COUNTED.iter().zip(counts) {
        if *count == 0 {
            continue;
        }
        let text = format!("{} {count}", status_icon(*status, frame));
        let style = icon_style(*status, palette).remove_modifier(Modifier::BOLD);
        x = put(buf, x, rect.y, rect.right().saturating_sub(x), &text, style) + 1;
    }
}

/// Renders the rows that fit from the scroll offset, with a scrollbar when they overflow.
fn render_list(
    buf: &mut Buffer,
    body: Rect,
    heights: &[u16],
    scroll: &mut usize,
    reveal: Option<usize>,
    palette: &Palette,
    mut render_row: impl FnMut(&mut Buffer, Rect, usize),
) {
    if body.is_empty() || heights.is_empty() {
        *scroll = 0;
        return;
    }
    let total: u16 = heights.iter().sum();
    let mut max_scroll = heights.len();
    let mut tail = 0;
    while max_scroll > 0 && tail + heights[max_scroll - 1] <= body.height {
        max_scroll -= 1;
        tail += heights[max_scroll];
    }
    if let Some(target) = reveal {
        if target < *scroll {
            *scroll = target;
        }
        while *scroll < target && heights[*scroll..=target].iter().sum::<u16>() > body.height {
            *scroll += 1;
        }
    }
    *scroll = (*scroll).min(max_scroll);
    let scrollbar = max_scroll > 0;
    let width = body.width - u16::from(scrollbar);
    let mut y = body.y;
    for (index, height) in heights.iter().enumerate().skip(*scroll) {
        if y + height > body.bottom() {
            break;
        }
        render_row(buf, Rect::new(body.x, y, width, *height), index);
        y += height;
    }
    if scrollbar {
        let x = body.right() - 1;
        let thumb =
            (u32::from(body.height) * u32::from(body.height) / u32::from(total)).max(1) as u16;
        let top = (u32::from(body.height - thumb) * *scroll as u32 / max_scroll as u32) as u16;
        for row in 0..body.height {
            let (symbol, color) = if (top..top + thumb).contains(&row) {
                ("┃", palette.overlay)
            } else {
                ("│", palette.rule)
            };
            put(buf, x, body.y + row, 1, symbol, Style::default().fg(color));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_agent(
    buf: &mut Buffer,
    rect: Rect,
    indent: u16,
    agent: &AgentEntry,
    now: i64,
    frame: usize,
    background: Option<Color>,
    palette: &Palette,
) {
    if let Some(color) = background {
        buf.set_style(rect, Style::default().bg(color));
    }
    let status_color = palette.status(agent.status);
    let label = status_text(agent.status);
    let label_x = rect.right().saturating_sub(label.width() as u16 + 1);
    put(
        buf,
        label_x,
        rect.y,
        rect.right() - label_x,
        label,
        Style::default()
            .fg(status_color)
            .add_modifier(Modifier::BOLD),
    );
    let x = put(
        buf,
        rect.x + 1 + indent,
        rect.y,
        2,
        &status_icon(agent.status, frame),
        icon_style(agent.status, palette),
    );
    let title_color = if agent.focused {
        palette.text
    } else {
        palette.subtext
    };
    put(
        buf,
        x + 1,
        rect.y,
        label_x.saturating_sub(x + 2),
        &agent.title,
        Style::default()
            .fg(title_color)
            .add_modifier(Modifier::BOLD),
    );
    if rect.height > 1 {
        let age = crate::render::age(now, agent.since);
        let detail = if age.is_empty() {
            format!("{PANE_ICON} {}", agent.location())
        } else {
            format!("{PANE_ICON} {}  {CLOCK_ICON} {age}", agent.location())
        };
        put(
            buf,
            rect.x + 3 + indent,
            rect.y + 1,
            rect.width.saturating_sub(4 + indent),
            &detail,
            Style::default().fg(palette.detail),
        );
    }
}

/// Writes `text` clipped to `width` cells with a trailing ellipsis; returns the next column.
fn put(buf: &mut Buffer, x: u16, y: u16, width: u16, text: &str, style: Style) -> u16 {
    let text = fit(text, width as usize);
    buf.set_stringn(x, y, &text, width as usize, style);
    x + text.width() as u16
}

fn fit(text: &str, width: usize) -> String {
    if text.width() <= width {
        return text.to_owned();
    }
    if width == 0 {
        return String::new();
    }
    let mut out = String::new();
    let mut used = 0;
    for character in text.chars() {
        let cells = character.width().unwrap_or(0);
        if used + cells > width - 1 {
            break;
        }
        out.push(character);
        used += cells;
    }
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot() -> Snapshot {
        Snapshot {
            sessions: vec![
                SessionEntry {
                    name: "api".into(),
                    number: 1,
                    branch: Some("main".into()),
                    status: Some(Status::Awaiting),
                    current: true,
                },
                SessionEntry {
                    name: "notes".into(),
                    number: 2,
                    branch: None,
                    status: None,
                    current: false,
                },
            ],
            agents: vec![AgentEntry {
                pane_id: "%1".into(),
                session: "api".into(),
                session_number: 1,
                window: "1".into(),
                pane: "2".into(),
                title: "Refactor the sidebar renderer".into(),
                status: Status::Awaiting,
                since: 880,
                focused: true,
            }],
            now: 1000,
            projects: Vec::new(),
        }
    }

    fn lines(buf: &Buffer) -> Vec<String> {
        (0..buf.area.height)
            .map(|y| {
                (0..buf.area.width)
                    .map(|x| buf[(x, y)].symbol())
                    .collect::<String>()
                    .trim_end()
                    .to_owned()
            })
            .collect()
    }

    #[test]
    fn shows_the_current_session_first_and_summarises_the_others() {
        let area = Rect::new(0, 0, 30, 16);
        let mut buf = Buffer::empty(area);
        let mut state = ViewState::default();
        let palette = Palette::from_theme(&RadarConfig::default());

        render(area, &mut buf, &snapshot(), &mut state, &palette);
        let text = lines(&buf);

        assert_eq!(text[0], " \u{f489} api");
        assert_eq!(text[1], " \u{e725} main");
        assert!(text[2].starts_with("───"));
        assert_eq!(text[3], " \u{f03e6} Refactor the sid… awaiting");
        assert_eq!(text[4], "   \u{f489} 1.2  \u{f0150} 2m");
        assert_eq!(text[6], " \u{f0142} 1 other session");
        assert_eq!(text[7], "");
        assert_eq!(buf[(20, 3)].bg, palette.active_bg);
    }

    #[test]
    fn expanding_shows_other_sessions_then_their_agents() {
        let mut snapshot = snapshot();
        let mut other = snapshot.agents[0].clone();
        other.pane_id = "%9".into();
        other.session = "notes".into();
        other.title = "Write notes".into();
        other.focused = false;
        snapshot.agents.push(other);
        snapshot.sessions[1].status = Some(Status::Awaiting);
        snapshot.sessions.push(SessionEntry {
            name: "empty".into(),
            number: 3,
            branch: None,
            status: None,
            current: false,
        });
        let area = Rect::new(0, 0, 30, 16);
        let palette = Palette::from_theme(&RadarConfig::default());
        let mut state = ViewState::default();
        let text = |state: &mut ViewState| {
            let mut buf = Buffer::empty(area);
            render(area, &mut buf, &snapshot, state, &palette);
            lines(&buf)
        };

        let summary = text(&mut state);

        assert_eq!(summary[6], " \u{f0142} 2 other sessions       \u{f03e6} 1");
        state.expand = Expand::Sessions;
        let sessions = text(&mut state);
        assert_eq!(sessions[6], " \u{f0140} 2 other sessions       \u{f03e6} 1");
        assert_eq!(sessions[7], "  2 notes                 \u{f03e6} 1");
        assert_eq!(sessions[8], "    + 1 without agents");
        state.expand = Expand::Agents;
        let agents = text(&mut state);
        assert_eq!(agents[8], "   \u{f03e6} Write notes     awaiting");
        assert_eq!(agents[9], "     \u{f489} 1.2  \u{f0150} 2m");
        assert_eq!(agents[10], "  3 empty");
        assert_eq!(
            items(&snapshot, &state),
            vec![
                Item::Agent("%1".into()),
                Item::Others,
                Item::Session("notes".into()),
                Item::Agent("%9".into()),
                Item::Session("empty".into()),
            ]
        );
    }

    #[test]
    fn a_filter_counts_and_lists_only_matching_agents_in_other_sessions() {
        let mut snapshot = snapshot();
        for (pane, session, status) in [
            ("%8", "notes", Status::Working),
            ("%9", "idle", Status::Idle),
        ] {
            let mut agent = snapshot.agents[0].clone();
            agent.pane_id = pane.into();
            agent.session = session.into();
            agent.status = status;
            agent.focused = false;
            snapshot.agents.push(agent);
        }
        snapshot.sessions[1].status = Some(Status::Working);
        snapshot.sessions.push(SessionEntry {
            name: "idle".into(),
            number: 3,
            branch: None,
            status: Some(Status::Idle),
            current: false,
        });
        let state = ViewState {
            filter: Filter::Working,
            expand: Expand::Sessions,
            ..ViewState::default()
        };

        assert_eq!(
            items(&snapshot, &state),
            vec![Item::Others, Item::Session("notes".into())]
        );
    }

    #[test]
    fn search_lists_sessions_matching_agents_and_new_projects() {
        let mut snapshot = snapshot();
        snapshot.projects = ["api", "web.app"]
            .iter()
            .map(|label| Project {
                dir: PathBuf::from("/code").join(label),
                label: (*label).into(),
                session: label.replace('.', "_"),
            })
            .collect();
        let mut state = ViewState {
            search: Some(String::new()),
            ..ViewState::default()
        };

        assert_eq!(
            items(&snapshot, &state),
            vec![Item::Session("api".into()), Item::Session("notes".into())]
        );
        state.search = Some("SIDEBAR".into());
        assert_eq!(
            items(&snapshot, &state),
            vec![Item::Session("api".into()), Item::Agent("%1".into())]
        );
        state.search = Some("app".into());
        assert_eq!(
            items(&snapshot, &state),
            vec![Item::Project(PathBuf::from("/code/web.app"))]
        );
        state.search = Some("zzz".into());
        assert!(items(&snapshot, &state).is_empty());
    }

    #[test]
    fn focus_shows_the_selection_and_hints_and_reveals_scrolled_rows() {
        let mut snapshot = snapshot();
        for index in 2..=12 {
            let mut agent = snapshot.agents[0].clone();
            agent.pane_id = format!("%{index}");
            agent.title = format!("agent {index}");
            agent.focused = false;
            agent.status = Status::Working;
            snapshot.agents.push(agent);
        }
        let area = Rect::new(0, 0, 30, 16);
        let mut buf = Buffer::empty(area);
        let mut state = ViewState {
            focused: true,
            reveal: true,
            selected: Some(Item::Agent("%12".into())),
            ..ViewState::default()
        };
        let palette = Palette::from_theme(&RadarConfig::default());

        render(area, &mut buf, &snapshot, &mut state, &palette);
        let text = lines(&buf);

        assert!(state.scroll > 0);
        let row = text
            .iter()
            .position(|line| line.contains("agent 12"))
            .expect("selected agent is visible");
        assert_eq!(buf[(5, row as u16)].bg, palette.selection_bg);
        assert!(text[15].starts_with(" ↵ jump  / search  o more"));
        assert!(["│", "┃"].contains(&buf[(29, row as u16)].symbol()));
    }

    #[test]
    fn zen_hides_the_branch_the_rule_and_the_hints() {
        let snapshot = snapshot();
        let area = Rect::new(0, 0, 40, 12);
        let mut buf = Buffer::empty(area);
        let mut state = ViewState {
            focused: true,
            zen: true,
            ..ViewState::default()
        };
        let palette = Palette::from_theme(&RadarConfig::default());

        render(area, &mut buf, &snapshot, &mut state, &palette);
        let text = lines(&buf).join("\n");

        assert!(!text.contains('─'));
        assert!(!text.contains("jump"));
        assert!(lines(&buf)[1].trim().is_empty());
        assert!(!lines(&buf)[2].trim().is_empty());
    }
}

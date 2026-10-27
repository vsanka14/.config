use super::fuzzy;
use super::model::{self, AgentEntry, Filter, SessionEntry, Snapshot, Sort};
use super::projects::{self, Project};
use crate::{RadarConfig, Status};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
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
/// Session names, agent icons, and project names start here; numbers sit right-aligned before it.
const NAME_X: u16 = 4;
/// Agent titles and their detail lines start here.
const TITLE_X: u16 = 7;
const BRANCH_ICON: &str = "\u{e725}";
const PANE_ICON: &str = "\u{f489}";
const CLOCK_ICON: &str = "\u{f0150}";
const COLLAPSED_ICON: &str = "\u{f0142}";
const EXPANDED_ICON: &str = "\u{f0140}";
const SEARCH_ICON: &str = "\u{f0349}";
const PROJECT_ICON: &str = "\u{f0256}";
/// The preview shows only when it gets at least this many columns.
const MIN_PREVIEW: u16 = 20;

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
    /// Matched characters in search results, as fzf shows them.
    highlight: Color,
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
            highlight: hex("#ff9e64"),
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

/// Which agents search lists below each session.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SearchAgents {
    /// No agents. A session still shows when one of its agents matches.
    #[default]
    None,
    /// Only the matching agents.
    Matching,
    /// Every agent of each listed session.
    All,
}

impl SearchAgents {
    pub const fn next(self) -> Self {
        match self {
            Self::None => Self::Matching,
            Self::Matching => Self::All,
            Self::All => Self::None,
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
    /// The search lists only agents, best fuzzy match first, instead of sessions and projects.
    pub agent_search: bool,
    /// The captured lines of the selected pane while the preview is on; `None` when it is off.
    pub preview: Option<Vec<Line<'static>>>,
    /// The list width when the preview shows at its right.
    pub list_width: u16,
    /// The sidebar pane has keyboard focus.
    pub focused: bool,
    /// Hide the branch, the rule, and the key hints.
    pub zen: bool,
    /// Which agents search lists below each session.
    pub search_agents: SearchAgents,
    /// Scroll the selection into view on the next render.
    pub reveal: bool,
    pub scroll: usize,
    pub frame: usize,
    /// The order of the other sessions, fixed while the panel is open; empty means by attention.
    pub session_order: Vec<String>,
}

enum Row<'a> {
    Agent(&'a AgentEntry),
    /// An agent search result and the matched characters of its title.
    Found(&'a AgentEntry, Vec<usize>),
    Note(&'static str),
    Gap,
    Others(usize, [usize; 4]),
    Session(&'a SessionEntry, [usize; 4]),
    Quiet(usize),
    Project(&'a Project),
    /// The current session's git branch, below its row.
    Branch(&'a str),
}

impl Row<'_> {
    fn height(&self) -> u16 {
        match self {
            Row::Agent(_) | Row::Found(..) => 2,
            _ => 1,
        }
    }

    fn item(&self) -> Option<Item> {
        match self {
            Row::Agent(agent) | Row::Found(agent, _) => Some(Item::Agent(agent.pane_id.clone())),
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

/// Pushes a session row, its branch when asked, and its agents.
fn push_block<'a>(
    rows: &mut Vec<Row<'a>>,
    session: &'a SessionEntry,
    agents: &[&'a AgentEntry],
    branch: bool,
) {
    let own: Vec<_> = agents
        .iter()
        .copied()
        .filter(|agent| agent.session == session.name)
        .collect();
    rows.push(Row::Session(session, counts(own.iter().copied())));
    if let Some(name) = session.branch.as_deref().filter(|_| branch) {
        rows.push(Row::Branch(name));
    }
    rows.extend(own.into_iter().map(Row::Agent));
}

/// The current session first, then the other sessions as far as `state.expand` asks.
/// With a filter, every session that has a matching agent, with its agents.
fn rows<'a>(snapshot: &'a Snapshot, state: &ViewState) -> Vec<Row<'a>> {
    if let Some(query) = &state.search {
        if state.agent_search {
            return agent_search_rows(snapshot, query, state.sort);
        }
        return search_rows(snapshot, query, state.search_agents);
    }
    let visible = snapshot.visible_agents(state.sort, state.filter);
    let current = snapshot.current_session();
    let mut others: Vec<&SessionEntry> = snapshot
        .sessions
        .iter()
        .filter(|session| !session.current)
        .collect();
    others.sort_by_key(|session| {
        (
            state
                .session_order
                .iter()
                .position(|name| *name == session.name)
                .unwrap_or(usize::MAX),
            session.status.map_or(u8::MAX, model::attention),
            session.number,
        )
    });
    let mut rows = Vec::new();

    if state.filter != Filter::All {
        for session in current.into_iter().chain(others) {
            if visible.iter().any(|agent| agent.session == session.name) {
                push_block(&mut rows, session, &visible, false);
            }
        }
        if rows.is_empty() {
            rows.push(Row::Note(state.filter.empty_note()));
        }
        return rows;
    }

    if let Some(session) = current {
        push_block(&mut rows, session, &visible, !state.zen);
        if !visible.iter().any(|agent| agent.session == session.name) {
            rows.push(Row::Note("    no agents in this session"));
        }
    }
    if others.is_empty() {
        if rows.is_empty() {
            rows.push(Row::Note(" no sessions"));
        }
        return rows;
    }
    if current.is_some() {
        rows.push(Row::Gap);
        let total = visible
            .iter()
            .copied()
            .filter(|agent| current.is_none_or(|c| c.name != agent.session));
        rows.push(Row::Others(others.len(), counts(total)));
        if state.expand == Expand::Summary {
            return rows;
        }
    }
    let quiet = others
        .iter()
        .filter(|session| session.status.is_none())
        .count();
    for session in others {
        if state.expand == Expand::Agents || current.is_none() {
            push_block(&mut rows, session, &visible, false);
        } else if session.status.is_some() {
            let own = visible
                .iter()
                .copied()
                .filter(|agent| agent.session == session.name);
            rows.push(Row::Session(session, counts(own)));
        }
    }
    if quiet > 0 && state.expand == Expand::Sessions && current.is_some() {
        rows.push(Row::Quiet(quiet));
    }
    rows
}

/// Search mode: every matching session in creation order, with the agents that `shown` asks for, then project
/// folders without a session.
fn search_rows<'a>(snapshot: &'a Snapshot, query: &str, shown: SearchAgents) -> Vec<Row<'a>> {
    let mut rows = Vec::new();
    let typed = !query.trim().is_empty();
    for session in &snapshot.sessions {
        let agents = || snapshot.agents.iter().filter(|a| a.session == session.name);
        let agent_hit = typed && agents().any(|a| projects::matches(query, &a.title));
        if !agent_hit && !projects::matches(query, &session.name) {
            continue;
        }
        rows.push(Row::Session(session, counts(agents())));
        match shown {
            SearchAgents::None => {}
            SearchAgents::Matching if typed => rows.extend(
                agents()
                    .filter(|a| projects::matches(query, &a.title))
                    .map(Row::Agent),
            ),
            SearchAgents::Matching => {}
            SearchAgents::All => rows.extend(agents().map(Row::Agent)),
        }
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

/// Agent search: the agents of every session whose title, session, or branch matches, best match first.
fn agent_search_rows<'a>(snapshot: &'a Snapshot, query: &str, sort: Sort) -> Vec<Row<'a>> {
    let agents = snapshot.visible_agents(sort, Filter::All);
    let entries: Vec<_> = agents
        .iter()
        .map(|agent| {
            let branch = snapshot
                .sessions
                .iter()
                .find(|session| session.name == agent.session)
                .and_then(|session| session.branch.as_deref())
                .unwrap_or_default();
            (agent.title.as_str(), format!("{} {branch}", agent.session))
        })
        .collect();
    let mut rows: Vec<_> = fuzzy::rank(query, &entries)
        .into_iter()
        .map(|hit| Row::Found(agents[hit.index], hit.marks))
        .collect();
    if rows.is_empty() {
        rows.push(Row::Note(if agents.is_empty() {
            " no agents"
        } else {
            " no matching agents"
        }));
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
    let area = match &state.preview {
        Some(lines) if state.list_width > 0 && area.width >= state.list_width + MIN_PREVIEW => {
            let side = Rect {
                x: area.x + state.list_width,
                width: area.width - state.list_width,
                ..area
            };
            let note = !matches!(selected, Some(Item::Agent(_) | Item::Session(_)));
            render_preview(buf, side, lines, note, palette);
            Rect {
                width: state.list_width,
                ..area
            }
        }
        _ => area,
    };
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

    let zen = state.zen;
    let header = if let Some(query) = &state.search {
        let hint = if state.agent_search {
            "agents"
        } else {
            "sessions, agents, projects"
        };
        render_prompt(buf, area, query, hint, palette);
        true
    } else if let Some(status) = state.filter.status() {
        let count = snapshot.visible_agents(state.sort, state.filter).len();
        render_filter(buf, area, status, count, frame, palette);
        true
    } else {
        false
    };
    if header && !zen {
        put(
            buf,
            area.x,
            area.y + 1,
            area.width,
            &"─".repeat(area.width as usize),
            Style::default().fg(palette.rule),
        );
    }

    let footer_y = area.bottom() - 1;
    let top = if header { area.y + 2 } else { area.y };
    let filtered = state.filter != Filter::All && state.search.is_none();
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
                render_agent(
                    buf,
                    rect,
                    !filtered,
                    agent,
                    None,
                    snapshot.now,
                    frame,
                    background(&item, agent.focused),
                    palette,
                );
            }
            Row::Found(agent, marks) => {
                let item = Item::Agent(agent.pane_id.clone());
                render_agent(
                    buf,
                    rect,
                    true,
                    agent,
                    Some(marks),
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
            Row::Branch(name) => {
                put(
                    buf,
                    rect.x + NAME_X,
                    rect.y,
                    rect.width.saturating_sub(NAME_X + 1),
                    &format!("{BRANCH_ICON} {name}"),
                    Style::default().fg(palette.branch),
                );
            }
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
                let label = format!("{chevron}  {count} other {noun}");
                let width = counts_width(counts);
                put(
                    buf,
                    rect.x + 1,
                    rect.y,
                    rect.width.saturating_sub(width + 2),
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
                let number = if session.number < 100 {
                    format!("{:>2}", session.number)
                } else {
                    String::new()
                };
                let (number_style, name_color) = if session.current {
                    (
                        Style::default()
                            .fg(palette.done)
                            .add_modifier(Modifier::BOLD),
                        palette.done,
                    )
                } else {
                    (Style::default().fg(palette.detail), palette.text)
                };
                put(buf, rect.x, rect.y, 2, &number, number_style);
                put(
                    buf,
                    rect.x + NAME_X,
                    rect.y,
                    rect.width.saturating_sub(NAME_X + 2 + width),
                    &session.name,
                    Style::default().fg(name_color).add_modifier(Modifier::BOLD),
                );
                render_counts(buf, rect, counts, frame, palette);
            }
            Row::Project(project) => {
                let item = Item::Project(project.dir.clone());
                if let Some(color) = background(&item, false) {
                    buf.set_style(rect, Style::default().bg(color));
                }
                put(
                    buf,
                    rect.x + 1,
                    rect.y,
                    2,
                    PROJECT_ICON,
                    Style::default().fg(palette.branch),
                );
                put(
                    buf,
                    rect.x + NAME_X,
                    rect.y,
                    rect.width.saturating_sub(NAME_X + 1),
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
                    &format!(
                        "{:width$}+ {count} without agents",
                        "",
                        width = NAME_X as usize
                    ),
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
        let hints: &[(&str, &str)] = if state.agent_search && state.search.is_some() {
            &[("↵", "jump"), ("esc", "back")]
        } else if state.search.is_some() {
            &[
                ("↵", "open"),
                ("tab", "agents"),
                ("^x", "kill"),
                ("esc", "back"),
            ]
        } else {
            &[
                ("↵", "jump"),
                ("/", "search"),
                ("o", more),
                ("a/w/d/i", "filter"),
                ("p", "preview"),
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

/// The filter line: the status icon, its name, and how many agents match.
fn render_filter(
    buf: &mut Buffer,
    area: Rect,
    status: Status,
    count: usize,
    frame: usize,
    palette: &Palette,
) {
    put(
        buf,
        area.x + 1,
        area.y,
        2,
        &status_icon(status, frame),
        icon_style(status, palette),
    );
    let x = put(
        buf,
        area.x + 4,
        area.y,
        area.width.saturating_sub(5),
        status_text(status),
        Style::default()
            .fg(palette.status(status))
            .add_modifier(Modifier::BOLD),
    );
    put(
        buf,
        x + 2,
        area.y,
        area.right().saturating_sub(x + 3),
        &count.to_string(),
        Style::default().fg(palette.detail),
    );
}

/// The pane preview at the right of the list, after a thin rule. The last lines show when they do not fit.
fn render_preview(
    buf: &mut Buffer,
    area: Rect,
    lines: &[Line<'static>],
    note: bool,
    palette: &Palette,
) {
    for y in area.top()..area.bottom() {
        put(buf, area.x, y, 1, "│", Style::default().fg(palette.rule));
    }
    let inner = Rect {
        x: area.x + 2,
        width: area.width.saturating_sub(3),
        ..area
    };
    if note {
        put(
            buf,
            inner.x,
            inner.y,
            inner.width,
            "select an agent or a session",
            Style::default()
                .fg(palette.overlay)
                .add_modifier(Modifier::DIM),
        );
        return;
    }
    let start = lines.len().saturating_sub(inner.height as usize);
    for (y, line) in (inner.y..).zip(&lines[start..]) {
        buf.set_line(inner.x, y, line, inner.width);
    }
}

/// The search line: an icon, the query and a cursor, or a hint while the query is empty.
fn render_prompt(buf: &mut Buffer, area: Rect, query: &str, hint: &str, palette: &Palette) {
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
            hint,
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
    show_status: bool,
    agent: &AgentEntry,
    marks: Option<&[usize]>,
    now: i64,
    frame: usize,
    background: Option<Color>,
    palette: &Palette,
) {
    if let Some(color) = background {
        buf.set_style(rect, Style::default().bg(color));
    }
    let status_color = palette.status(agent.status);
    let label = if show_status {
        status_text(agent.status)
    } else {
        ""
    };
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
    put(
        buf,
        rect.x + NAME_X,
        rect.y,
        2,
        &status_icon(agent.status, frame),
        icon_style(agent.status, palette),
    );
    let x = rect.x + TITLE_X - 1;
    let title_color = if agent.focused {
        palette.text
    } else {
        palette.subtext
    };
    let room = label_x.saturating_sub(x + 2);
    let end = put(
        buf,
        x + 1,
        rect.y,
        room,
        &agent.title,
        Style::default()
            .fg(title_color)
            .add_modifier(Modifier::BOLD),
    );
    if let Some(marks) = marks {
        // A cut title ends in an ellipsis that no mark may colour.
        let end = end - u16::from(agent.title.width() > room as usize);
        let mut column = x + 1;
        for (index, character) in agent.title.chars().enumerate() {
            let cells = character.width().unwrap_or(0) as u16;
            if column + cells > end {
                break;
            }
            if marks.contains(&index) {
                buf[(column, rect.y)].set_fg(palette.highlight);
            }
            column += cells;
        }
    }
    if rect.height > 1 {
        let age = crate::render::age(now, agent.since);
        // Search results come from every session, so they name theirs.
        let location = match marks {
            Some(_) => format!("{}:{}", agent.session, agent.location()),
            None => agent.location(),
        };
        let detail = if age.is_empty() {
            format!("{PANE_ICON} {location}")
        } else {
            format!("{PANE_ICON} {location}  {CLOCK_ICON} {age}")
        };
        put(
            buf,
            rect.x + TITLE_X,
            rect.y + 1,
            rect.width.saturating_sub(TITLE_X + 1),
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
                    active_pane: None,
                },
                SessionEntry {
                    name: "notes".into(),
                    number: 2,
                    branch: None,
                    status: None,
                    current: false,
                    active_pane: None,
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
    fn every_session_uses_one_grid_and_the_current_one_comes_first() {
        let area = Rect::new(0, 0, 30, 16);
        let mut buf = Buffer::empty(area);
        let mut state = ViewState::default();
        let palette = Palette::from_theme(&RadarConfig::default());

        render(area, &mut buf, &snapshot(), &mut state, &palette);
        let text = lines(&buf);

        assert!(text[0].starts_with(" 1  api"));
        assert!(text[0].ends_with("\u{f03e6} 1"));
        assert_eq!(text[1], "    \u{e725} main");
        assert!(text[2].starts_with("    \u{f03e6}  Refactor"));
        assert!(text[2].ends_with("awaiting"));
        assert_eq!(text[3], "       \u{f489} 1.2  \u{f0150} 2m");
        assert_eq!(text[4], "");
        assert_eq!(text[5], " \u{f0142}  1 other session");
        assert_eq!(buf[(20, 2)].bg, palette.active_bg);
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
            active_pane: None,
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
        assert!(summary[5].starts_with(" \u{f0142}  2 other sessions"));
        assert!(summary[5].ends_with("\u{f03e6} 1"));
        state.expand = Expand::Sessions;
        let sessions = text(&mut state);
        assert!(sessions[5].starts_with(" \u{f0140}  2 other sessions"));
        assert!(sessions[6].starts_with(" 2  notes"));
        assert_eq!(sessions[7], "    + 1 without agents");
        state.expand = Expand::Agents;
        let agents = text(&mut state);
        assert!(agents[6].starts_with(" 2  notes"));
        assert!(agents[7].starts_with("    \u{f03e6}  Write notes"));
        assert_eq!(agents[8], "       \u{f489} 1.2  \u{f0150} 2m");
        assert_eq!(agents[9], " 3  empty");
        assert_eq!(
            items(&snapshot, &state),
            vec![
                Item::Session("api".into()),
                Item::Agent("%1".into()),
                Item::Others,
                Item::Session("notes".into()),
                Item::Agent("%9".into()),
                Item::Session("empty".into()),
            ]
        );
    }

    #[test]
    fn a_filter_lists_every_session_with_a_match_and_drops_the_status_word() {
        let mut snapshot = snapshot();
        for (pane, session, status) in [
            ("%8", "notes", Status::Working),
            ("%9", "idle", Status::Idle),
        ] {
            let mut agent = snapshot.agents[0].clone();
            agent.pane_id = pane.into();
            agent.session = session.into();
            agent.title = "Build".into();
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
            active_pane: None,
        });
        let area = Rect::new(0, 0, 30, 12);
        let palette = Palette::from_theme(&RadarConfig::default());
        let mut state = ViewState {
            filter: Filter::Working,
            zen: true,
            ..ViewState::default()
        };
        let mut buf = Buffer::empty(area);
        render(area, &mut buf, &snapshot, &mut state, &palette);
        let text = lines(&buf);

        assert_eq!(
            items(&snapshot, &state),
            vec![Item::Session("notes".into()), Item::Agent("%8".into())]
        );
        assert!(text[0].contains("working  1"));
        assert!(text[2].starts_with(" 2  notes"));
        assert!(text[3].ends_with("Build"));
        state.filter = Filter::Done;
        assert!(items(&snapshot, &state).is_empty());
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
        assert_eq!(items(&snapshot, &state), vec![Item::Session("api".into())]);
        state.search_agents = SearchAgents::Matching;
        assert_eq!(
            items(&snapshot, &state),
            vec![Item::Session("api".into()), Item::Agent("%1".into())]
        );
        state.search_agents = SearchAgents::None;
        state.search = Some("app".into());
        assert_eq!(
            items(&snapshot, &state),
            vec![Item::Project(PathBuf::from("/code/web.app"))]
        );
        state.search = Some("zzz".into());
        assert!(items(&snapshot, &state).is_empty());
    }

    #[test]
    fn agent_search_lists_only_agents_with_word_matches_first() {
        let mut snapshot = snapshot();
        snapshot.projects = vec![Project {
            dir: PathBuf::from("/code/sidebar"),
            label: "sidebar".into(),
            session: "sidebar".into(),
        }];
        for (pane, session, title) in [
            ("%8", "notes", "Side bar notes"),
            ("%9", "notes", "Unrelated"),
        ] {
            let mut agent = snapshot.agents[0].clone();
            agent.pane_id = pane.into();
            agent.session = session.into();
            agent.title = title.into();
            agent.focused = false;
            snapshot.agents.push(agent);
        }
        let mut state = ViewState {
            search: Some(String::new()),
            agent_search: true,
            ..ViewState::default()
        };
        let agents = |state: &ViewState| {
            items(&snapshot, state)
                .into_iter()
                .map(|item| match item {
                    Item::Agent(pane) => pane,
                    other => panic!("not an agent: {other:?}"),
                })
                .collect::<Vec<_>>()
        };

        assert_eq!(agents(&state), ["%1", "%8", "%9"]);
        // "%1" contains the word "sidebar"; "%8" matches only as a fuzzy match.
        state.search = Some("sidebar".into());
        assert_eq!(agents(&state), ["%1", "%8"]);
        // The session name matches too.
        state.search = Some("notes unrel".into());
        assert_eq!(agents(&state), ["%9"]);
        state.search = Some("zzz".into());
        assert!(agents(&state).is_empty());

        let area = Rect::new(0, 0, 60, 8);
        let palette = Palette::from_theme(&RadarConfig::default());
        let mut buf = Buffer::empty(area);
        state.search = Some("sidebar".into());
        render(area, &mut buf, &snapshot, &mut state, &palette);
        let text = lines(&buf);
        let row = text
            .iter()
            .position(|line| line.contains("Refactor the sidebar renderer"))
            .unwrap_or_else(|| panic!("no agent row: {text:?}"));
        assert!(text[row + 1].contains("api:1.2"), "{text:?}");
        assert!(text.iter().all(|line| !line.contains("/code")), "{text:?}");
        let marked: String = (0..area.width)
            .filter(|x| buf[(*x, row as u16)].fg == palette.highlight)
            .map(|x| buf[(x, row as u16)].symbol().to_owned())
            .collect();
        assert_eq!(marked, "sidebar");
    }

    #[test]
    fn the_preview_shows_the_last_lines_at_the_right_of_the_list() {
        let area = Rect::new(0, 0, 60, 8);
        let palette = Palette::from_theme(&RadarConfig::default());
        let mut state = ViewState {
            selected: Some(Item::Agent("%1".into())),
            list_width: 30,
            preview: Some((1..=9).map(|n| Line::raw(format!("line {n}"))).collect()),
            ..ViewState::default()
        };
        let mut buf = Buffer::empty(area);
        render(area, &mut buf, &snapshot(), &mut state, &palette);
        let text = lines(&buf);
        assert!(text[0].starts_with(" 1  api"), "{text:?}");
        assert_eq!(buf[(30, 0)].symbol(), "│");
        assert!(text[0].ends_with("│ line 2"), "{text:?}");
        assert!(text[7].ends_with("│ line 9"), "{text:?}");

        // Too narrow: the list keeps the whole width.
        let narrow = Rect::new(0, 0, 40, 8);
        let mut buf = Buffer::empty(narrow);
        render(narrow, &mut buf, &snapshot(), &mut state, &palette);
        assert!(lines(&buf).iter().all(|line| !line.contains("line")));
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
        assert!(!text.contains("main"), "zen hides the branch");
        assert!(lines(&buf)[1].contains("Refactor"));
    }
}

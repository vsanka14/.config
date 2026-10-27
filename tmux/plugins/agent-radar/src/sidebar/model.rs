use super::projects::Project;
use crate::{clean_field, clean_title, PaneRow, Status};

/// One `list-panes -a` line per pane; the path is last so it may contain tabs.
pub const PANE_INFO_FORMAT: &str = "#{pane_id}\t#{session_name}\t#{window_id}\t#{window_active}\t#{pane_active}\t#{pane_last}\t#{@agent-radar-sidebar-pane}\t#{pane_current_path}";

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Sort {
    #[default]
    Priority,
    Grouped,
}

impl Sort {
    pub fn parse(value: &str) -> Self {
        match value.trim() {
            "grouped" => Self::Grouped,
            _ => Self::Priority,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Priority => "priority",
            Self::Grouped => "grouped",
        }
    }

    pub const fn toggled(self) -> Self {
        match self {
            Self::Priority => Self::Grouped,
            Self::Grouped => Self::Priority,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Filter {
    #[default]
    All,
    Awaiting,
    Working,
    Done,
    Idle,
}

impl Filter {
    /// The status a filter shows, for its icon and colour.
    pub const fn status(self) -> Option<Status> {
        match self {
            Self::All => None,
            Self::Awaiting => Some(Status::Awaiting),
            Self::Working => Some(Status::Working),
            Self::Done => Some(Status::Done),
            Self::Idle => Some(Status::Idle),
        }
    }

    pub const fn empty_note(self) -> &'static str {
        match self {
            Self::All => " no agents",
            Self::Awaiting => " no agents are awaiting you",
            Self::Working => " no agents are working",
            Self::Done => " no agents are done",
            Self::Idle => " no agents are idle",
        }
    }

    pub fn matches(self, status: Status) -> bool {
        match self {
            Self::All => true,
            Self::Awaiting => status == Status::Awaiting,
            Self::Working => status == Status::Working,
            Self::Done => status == Status::Done,
            Self::Idle => matches!(status, Status::Idle | Status::Unknown),
        }
    }
}

/// Session roll-up order: the state that most needs the user wins.
pub const fn attention(status: Status) -> u8 {
    match status {
        Status::Awaiting => 0,
        Status::Done => 1,
        Status::Working => 2,
        Status::Idle => 3,
        Status::Unknown | Status::Removed => 4,
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PaneInfo {
    pub pane_id: String,
    pub session: String,
    pub window_id: String,
    pub window_active: bool,
    pub pane_active: bool,
    pub pane_last: bool,
    pub sidebar: bool,
    pub path: String,
}

pub fn parse_pane_info(input: &str) -> Vec<PaneInfo> {
    input
        .lines()
        .filter_map(|line| {
            let values: Vec<_> = line.splitn(8, '\t').collect();
            if values.len() != 8 || !crate::valid_pane_id(values[0]) {
                return None;
            }
            Some(PaneInfo {
                pane_id: values[0].into(),
                session: clean_field(values[1]),
                window_id: values[2].into(),
                window_active: values[3] == "1",
                pane_active: values[4] == "1",
                pane_last: values[5] == "1",
                sidebar: values[6] == "1",
                path: values[7].into(),
            })
        })
        .collect()
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SessionEntry {
    pub name: String,
    pub number: usize,
    pub branch: Option<String>,
    /// Rolled-up agent status; `None` when the session has no agents.
    pub status: Option<Status>,
    pub current: bool,
    /// The pane the session shows, for the preview.
    pub active_pane: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AgentEntry {
    pub pane_id: String,
    pub session: String,
    pub session_number: usize,
    pub window: String,
    pub pane: String,
    pub title: String,
    pub status: Status,
    pub since: i64,
    /// The pane the user works in, or worked in last when the sidebar has focus.
    pub focused: bool,
}

impl AgentEntry {
    pub fn location(&self) -> String {
        format!("{}.{}", self.window, self.pane)
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Snapshot {
    pub sessions: Vec<SessionEntry>,
    /// Engine priority order: most urgent first, longest waiting first.
    pub agents: Vec<AgentEntry>,
    pub now: i64,
    /// Project folders for search; the app fills them in.
    pub projects: Vec<Project>,
}

impl Snapshot {
    pub fn visible_agents(&self, sort: Sort, filter: Filter) -> Vec<&AgentEntry> {
        let mut agents: Vec<_> = self
            .agents
            .iter()
            .filter(|agent| filter.matches(agent.status))
            .collect();
        if sort == Sort::Grouped {
            agents.sort_by_key(|agent| {
                (
                    agent.session_number,
                    agent.window.parse::<u64>().unwrap_or(u64::MAX),
                    agent.pane.parse::<u64>().unwrap_or(u64::MAX),
                )
            });
        }
        agents
    }

    /// Puts the agents in `order` first, in that order; new agents follow in engine order.
    /// Returns the order to keep for the next snapshot.
    pub fn keep_agent_order(&mut self, order: &[String]) -> Vec<String> {
        let rank = |pane: &str| order.iter().position(|id| id == pane).unwrap_or(usize::MAX);
        self.agents.sort_by_key(|agent| rank(&agent.pane_id));
        self.agents
            .iter()
            .map(|agent| agent.pane_id.clone())
            .collect()
    }

    /// The other sessions most-needing-attention first; on later snapshots the sessions
    /// in `order` keep their place and new ones follow.
    pub fn keep_session_order(&self, order: &[String]) -> Vec<String> {
        let mut sessions: Vec<_> = self.sessions.iter().collect();
        sessions.sort_by_key(|session| {
            (
                order
                    .iter()
                    .position(|name| *name == session.name)
                    .unwrap_or(usize::MAX),
                session.status.map_or(u8::MAX, attention),
                session.number,
            )
        });
        sessions
            .into_iter()
            .map(|session| session.name.clone())
            .collect()
    }

    pub fn current_session(&self) -> Option<&SessionEntry> {
        self.sessions.iter().find(|session| session.current)
    }

    pub fn focused_agent(&self) -> Option<&AgentEntry> {
        self.agents.iter().find(|agent| agent.focused)
    }
}

/// Builds the sidebar view of the tmux server from `me`'s point of view.
pub fn build(
    rows: &[PaneRow],
    sessions: &[String],
    panes: &[PaneInfo],
    me: Option<&str>,
    now: i64,
    branch: impl Fn(&str) -> Option<String>,
) -> Snapshot {
    let mine = me.and_then(|me| panes.iter().find(|pane| pane.pane_id == me));
    let focused = mine.and_then(|mine| {
        let window = panes
            .iter()
            .filter(|pane| pane.window_id == mine.window_id && !pane.sidebar);
        let window: Vec<_> = window.collect();
        window
            .iter()
            .find(|pane| pane.pane_active)
            .or_else(|| window.iter().find(|pane| pane.pane_last))
            .map(|pane| pane.pane_id.clone())
    });
    let number = |session: &str| {
        sessions
            .iter()
            .position(|name| name == session)
            .map_or(usize::MAX, |index| index + 1)
    };
    let agents: Vec<_> = rows
        .iter()
        .map(|row| AgentEntry {
            pane_id: row.pane_id.clone(),
            session: row.session.clone(),
            session_number: number(&row.session),
            window: row.window_index.clone(),
            pane: row.pane_index.clone(),
            title: clean_title(&row.title),
            status: row.status,
            since: row.since,
            focused: focused.as_deref() == Some(row.pane_id.as_str()),
        })
        .collect();
    let sessions = sessions
        .iter()
        .enumerate()
        .map(|(index, name)| {
            let candidates: Vec<_> = panes
                .iter()
                .filter(|pane| &pane.session == name && !pane.sidebar)
                .collect();
            let active = candidates
                .iter()
                .find(|pane| pane.window_active && pane.pane_active)
                .or_else(|| {
                    candidates
                        .iter()
                        .find(|pane| pane.window_active && pane.pane_last)
                })
                .or_else(|| candidates.first());
            SessionEntry {
                name: name.clone(),
                number: index + 1,
                branch: active.and_then(|pane| branch(&pane.path)),
                status: agents
                    .iter()
                    .filter(|agent| &agent.session == name)
                    .map(|agent| agent.status)
                    .min_by_key(|status| attention(*status)),
                current: mine.is_some_and(|mine| &mine.session == name),
                active_pane: active.map(|pane| pane.pane_id.clone()),
            }
        })
        .collect();
    Snapshot {
        sessions,
        agents,
        now,
        projects: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(pane: &str, session: &str, window: &str, index: &str, status: Status) -> PaneRow {
        PaneRow {
            pane_id: pane.into(),
            session: session.into(),
            window_index: window.into(),
            pane_index: index.into(),
            title: format!("{pane} task - GitHub Copilot"),
            status,
            since: 0,
        }
    }

    fn panes() -> Vec<PaneInfo> {
        parse_pane_info(concat!(
            "%1\tapi\t@1\t1\t0\t1\t\t/src/api\n",
            "%2\tapi\t@1\t1\t0\t0\t\t/src/api/sub\n",
            "%9\tapi\t@1\t1\t1\t0\t1\t/\n",
            "%3\tweb\t@2\t1\t1\t0\t\t/src/web\twith tab\n",
        ))
    }

    #[test]
    fn rolls_up_sessions_and_tracks_focus_while_the_sidebar_is_active() {
        let rows = vec![
            row("%1", "api", "1", "1", Status::Working),
            row("%2", "api", "1", "2", Status::Done),
            row("%3", "web", "1", "1", Status::Idle),
        ];
        let sessions = vec!["api".to_owned(), "web".to_owned(), "notes".to_owned()];
        let snapshot = build(&rows, &sessions, &panes(), Some("%9"), 0, |path| {
            Some(format!("branch:{path}"))
        });

        let api = &snapshot.sessions[0];
        assert!(api.current);
        assert_eq!(api.status, Some(Status::Done));
        // The sidebar is active, so the last active pane names the branch.
        assert_eq!(api.branch.as_deref(), Some("branch:/src/api"));
        assert_eq!(api.active_pane.as_deref(), Some("%1"));
        assert_eq!(
            snapshot.sessions[1].branch.as_deref(),
            Some("branch:/src/web\twith tab")
        );
        assert_eq!(snapshot.sessions[2].status, None);
        assert_eq!(
            snapshot.focused_agent().map(|agent| agent.pane_id.as_str()),
            Some("%1")
        );
        assert_eq!(snapshot.agents[0].title, "%1 task");
    }

    #[test]
    fn open_panel_keeps_agent_and_session_order_when_statuses_change() {
        let sessions = vec!["api".to_owned(), "web".to_owned(), "notes".to_owned()];
        let first = vec![
            row("%3", "web", "1", "1", Status::Awaiting),
            row("%1", "api", "1", "1", Status::Working),
        ];
        let mut snapshot = build(&first, &sessions, &panes(), None, 0, |_| None);
        let agents = snapshot.keep_agent_order(&[]);
        let order = snapshot.keep_session_order(&[]);
        assert_eq!(agents, ["%3", "%1"]);
        assert_eq!(order, ["web", "api", "notes"]);

        // %1 now needs the user and a new agent %2 appears: the old rows stay put.
        let second = vec![
            row("%1", "api", "1", "1", Status::Awaiting),
            row("%2", "notes", "1", "1", Status::Awaiting),
            row("%3", "web", "1", "1", Status::Idle),
        ];
        let mut snapshot = build(&second, &sessions, &panes(), None, 0, |_| None);
        assert_eq!(snapshot.keep_agent_order(&agents), ["%3", "%1", "%2"]);
        assert_eq!(snapshot.keep_session_order(&order), ["web", "api", "notes"]);
        assert_eq!(snapshot.agents[1].status, Status::Awaiting);
    }

    #[test]
    fn grouped_sort_and_filters_reorder_only_the_visible_agents() {
        let rows = vec![
            row("%3", "web", "1", "1", Status::Awaiting),
            row("%2", "api", "1", "10", Status::Working),
            row("%1", "api", "1", "2", Status::Working),
        ];
        let sessions = vec!["api".to_owned(), "web".to_owned()];
        let snapshot = build(&rows, &sessions, &panes(), None, 0, |_| None);
        let ids = |agents: Vec<&AgentEntry>| {
            agents
                .into_iter()
                .map(|agent| agent.pane_id.clone())
                .collect::<Vec<_>>()
        };

        assert_eq!(
            ids(snapshot.visible_agents(Sort::Priority, Filter::All)),
            ["%3", "%2", "%1"]
        );
        assert_eq!(
            ids(snapshot.visible_agents(Sort::Grouped, Filter::All)),
            ["%1", "%2", "%3"]
        );
        assert_eq!(
            ids(snapshot.visible_agents(Sort::Priority, Filter::Working)),
            ["%2", "%1"]
        );
        assert!(snapshot.current_session().is_none());
    }
}

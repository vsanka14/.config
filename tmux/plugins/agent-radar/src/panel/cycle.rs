//! Global keys that move between agents without opening the panel.

use super::model::{self, AgentEntry, Snapshot, PANE_INFO_FORMAT};
use crate::{epoch_now, rows, Config, RowMode, Status, Tmux};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Cycle {
    Next,
    Previous,
    /// The next agent that needs you: awaiting first, then done.
    Attention,
}

impl Cycle {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "next" => Some(Self::Next),
            "prev" => Some(Self::Previous),
            "attention" => Some(Self::Attention),
            _ => None,
        }
    }
}

/// Where a pane sits: session number, window index, pane index.
type Position = (usize, u64, u64);

fn position(session_number: usize, window: &str, pane: &str) -> Position {
    let index = |text: &str| text.parse().unwrap_or(u64::MAX);
    (session_number, index(window), index(pane))
}

fn agent_position(agent: &AgentEntry) -> Position {
    position(agent.session_number, &agent.window, &agent.pane)
}

/// The agent to go to from the pane at `current`, or `None` when there is no other one.
pub fn pick<'a>(
    snapshot: &'a Snapshot,
    pane: &str,
    current: Position,
    cycle: Cycle,
) -> Option<&'a AgentEntry> {
    let target = match cycle {
        Cycle::Attention => {
            // The engine order is most urgent first, longest waiting first.
            let waiting: Vec<_> = snapshot
                .agents
                .iter()
                .filter(|agent| matches!(agent.status, Status::Awaiting | Status::Done))
                .collect();
            let here = waiting.iter().position(|agent| agent.pane_id == pane);
            here.map_or(waiting.first(), |index| {
                waiting.get((index + 1) % waiting.len())
            })
            .copied()
        }
        Cycle::Next | Cycle::Previous => {
            let mut agents: Vec<_> = snapshot
                .agents
                .iter()
                .filter(|agent| agent.session_number != usize::MAX)
                .collect();
            agents.sort_by_key(|agent| agent_position(agent));
            if cycle == Cycle::Next {
                agents
                    .iter()
                    .find(|agent| agent_position(agent) > current)
                    .or(agents.first())
                    .copied()
            } else {
                agents
                    .iter()
                    .rev()
                    .find(|agent| agent_position(agent) < current)
                    .or(agents.last())
                    .copied()
            }
        }
    };
    target.filter(|agent| agent.pane_id != pane)
}

pub fn run(config: &Config, cycle: Cycle, pane: &str) -> Result<(), String> {
    let tmux = Tmux::new(config.tmux.clone());
    let rows = rows(config, RowMode::Full).map_err(|error| error.to_string())?;
    let sessions = tmux.sessions().map_err(|error| error.to_string())?;
    let panes = tmux
        .output(&["list-panes", "-a", "-F", PANE_INFO_FORMAT])
        .map_err(|error| error.to_string())?;
    let panes = model::parse_pane_info(&panes);
    let snapshot = model::build(&rows, &sessions, &panes, Some(pane), epoch_now(), |_| None);
    let here = tmux
        .output(&[
            "display-message",
            "-p",
            "-t",
            pane,
            "#{session_name}\t#{window_index}\t#{pane_index}",
        ])
        .unwrap_or_default();
    let mut fields = here.trim().split('\t');
    let (session, window, index) = (
        fields.next().unwrap_or_default(),
        fields.next().unwrap_or_default(),
        fields.next().unwrap_or_default(),
    );
    let number = sessions
        .iter()
        .position(|name| name == session)
        .map_or(0, |index| index + 1);
    let current = position(number, window, index);

    let result = match pick(&snapshot, pane, current, cycle) {
        Some(agent) => tmux.run(&[
            "switch-client",
            "-t",
            &agent.pane_id,
            ";",
            "select-window",
            "-t",
            &agent.pane_id,
            ";",
            "select-pane",
            "-t",
            &agent.pane_id,
        ]),
        None => {
            let message = match cycle {
                Cycle::Attention => "󰚩 no agent needs you",
                Cycle::Next | Cycle::Previous => "󰚩 no other agent",
            };
            tmux.run(&["display-message", message])
        }
    };
    result.map(|_| ()).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agent(pane: &str, session: usize, window: &str, index: &str, status: Status) -> AgentEntry {
        AgentEntry {
            pane_id: pane.into(),
            session: format!("s{session}"),
            session_number: session,
            window: window.into(),
            pane: index.into(),
            title: String::new(),
            status,
            since: 0,
            focused: false,
        }
    }

    fn snapshot() -> Snapshot {
        Snapshot {
            agents: vec![
                agent("%5", 2, "1", "2", Status::Awaiting),
                agent("%9", 3, "1", "1", Status::Awaiting),
                agent("%1", 1, "1", "2", Status::Done),
                agent("%7", 2, "10", "1", Status::Working),
                agent("%3", 1, "2", "1", Status::Idle),
            ],
            ..Snapshot::default()
        }
    }

    fn pane(snapshot: &Snapshot, from: &str, at: Position, cycle: Cycle) -> Option<String> {
        pick(snapshot, from, at, cycle).map(|agent| agent.pane_id.clone())
    }

    #[test]
    fn next_and_previous_follow_session_window_and_pane_order_and_wrap() {
        let snapshot = snapshot();
        let next = |from, at| pane(&snapshot, from, at, Cycle::Next);
        let prev = |from, at| pane(&snapshot, from, at, Cycle::Previous);

        assert_eq!(next("%1", (1, 1, 2)), Some("%3".into()));
        assert_eq!(
            next("%5", (2, 1, 2)),
            Some("%7".into()),
            "window 10 is after window 1"
        );
        assert_eq!(next("%9", (3, 1, 1)), Some("%1".into()));
        assert_eq!(prev("%1", (1, 1, 2)), Some("%9".into()));
        // From a pane that is not an agent, go to the nearest agent in that direction.
        assert_eq!(next("%0", (2, 1, 1)), Some("%5".into()));
        assert_eq!(prev("%0", (2, 1, 1)), Some("%3".into()));
    }

    #[test]
    fn attention_visits_awaiting_then_done_agents_and_wraps() {
        let snapshot = snapshot();
        let go = |from, at| pane(&snapshot, from, at, Cycle::Attention);

        assert_eq!(go("%0", (1, 1, 1)), Some("%5".into()));
        assert_eq!(go("%5", (2, 1, 2)), Some("%9".into()));
        assert_eq!(go("%9", (3, 1, 1)), Some("%1".into()));
        assert_eq!(go("%1", (1, 1, 2)), Some("%5".into()));
    }

    #[test]
    fn there_is_no_target_when_the_only_agent_is_the_current_pane() {
        let snapshot = Snapshot {
            agents: vec![agent("%5", 1, "1", "1", Status::Awaiting)],
            ..Snapshot::default()
        };

        assert_eq!(pane(&snapshot, "%5", (1, 1, 1), Cycle::Next), None);
        assert_eq!(pane(&snapshot, "%5", (1, 1, 1), Cycle::Attention), None);
        assert_eq!(
            pane(&Snapshot::default(), "%5", (1, 1, 1), Cycle::Attention),
            None
        );
    }
}

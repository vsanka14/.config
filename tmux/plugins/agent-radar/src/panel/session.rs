//! Global keys that move between sessions in the order that the panel numbers them.

use crate::{Config, Tmux};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SessionMove {
    /// The session with this panel number, from 1.
    Go(usize),
    Next,
    Previous,
}

impl SessionMove {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "next" => Some(Self::Next),
            "prev" => Some(Self::Previous),
            number => number.parse().ok().filter(|n| *n > 0).map(Self::Go),
        }
    }
}

/// The session to go to from `current`, or `None` when there is no other one.
fn target<'a>(sessions: &'a [String], current: &str, to: SessionMove) -> Option<&'a String> {
    let here = sessions.iter().position(|name| name == current);
    let index = match to {
        SessionMove::Go(number) => number.checked_sub(1)?,
        SessionMove::Next => (here? + 1) % sessions.len(),
        SessionMove::Previous => (here? + sessions.len() - 1) % sessions.len(),
    };
    sessions.get(index).filter(|name| *name != current)
}

pub fn run(config: &Config, to: SessionMove, pane: &str) -> Result<(), String> {
    let tmux = Tmux::new(config.tmux.clone());
    let sessions = tmux.sessions().map_err(|error| error.to_string())?;
    let current = tmux
        .output(&["display-message", "-p", "-t", pane, "#{session_name}"])
        .map_err(|error| error.to_string())?;
    match target(&sessions, current.trim(), to) {
        Some(name) => tmux
            .run(&["switch-client", "-t", &format!("={name}")])
            .map(|_| ())
            .map_err(|error| error.to_string()),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn goes_to_a_session_number_and_wraps_next_and_previous() {
        let sessions: Vec<String> = ["api", "web", "notes"].map(String::from).into();
        let go = |current, to| target(&sessions, current, to).map(String::as_str);

        assert_eq!(go("api", SessionMove::Go(3)), Some("notes"));
        assert_eq!(go("api", SessionMove::Go(1)), None);
        assert_eq!(go("api", SessionMove::Go(0)), None);
        assert_eq!(go("api", SessionMove::Go(4)), None);
        assert_eq!(go("api", SessionMove::Next), Some("web"));
        assert_eq!(go("notes", SessionMove::Next), Some("api"));
        assert_eq!(go("api", SessionMove::Previous), Some("notes"));
        assert_eq!(go("gone", SessionMove::Next), None);

        let alone = vec!["api".to_owned()];
        assert_eq!(target(&alone, "api", SessionMove::Next), None);
    }
}

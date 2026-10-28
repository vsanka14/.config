use crate::state;
use crate::{clean_field, copilot_pane_pids, Config, FlashKind, PaneRow, PaneState, Status, Tmux};
use std::collections::BTreeSet;
use std::io;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RowMode {
    Full,
    Lean,
    Notify,
}

impl From<&str> for RowMode {
    fn from(value: &str) -> Self {
        match value {
            "full" => Self::Full,
            "notify" => Self::Notify,
            _ => Self::Lean,
        }
    }
}

pub fn effective_status(
    state: &PaneState,
    now: i64,
    acknowledged_flash_id: Option<&str>,
    notifications: bool,
) -> Status {
    let Some(flash) = &state.flash else {
        return state.status;
    };
    if state.status != Status::Idle || flash.kind != FlashKind::Done {
        return state.status;
    }
    let flash_id = flash
        .id
        .as_deref()
        .map(str::to_owned)
        .unwrap_or_else(|| flash.until_epoch.to_string());
    if acknowledged_flash_id == Some(flash_id.as_str()) {
        return Status::Idle;
    }
    if !notifications || flash.until_epoch > now {
        Status::Done
    } else {
        Status::Idle
    }
}

pub fn rows(config: &Config, mode: impl Into<RowMode>) -> io::Result<Vec<PaneRow>> {
    rows_excluding(config, mode.into(), &BTreeSet::new())
}

pub(crate) fn rows_excluding(
    config: &Config,
    mode: RowMode,
    excluded_panes: &BTreeSet<String>,
) -> io::Result<Vec<PaneRow>> {
    let tmux = Tmux::new(config.tmux.clone());
    let panes = tmux.panes()?;
    let live = copilot_pane_pids(&panes, &crate::tmux::snapshot(config)?);
    let mut result = Vec::new();
    for pane in panes
        .iter()
        .filter(|pane| live.contains(&pane.pid) && !excluded_panes.contains(&pane.pane_id))
    {
        let path = config
            .state_dir
            .join(format!("{}.json", &pane.pane_id[1..]));
        let state = crate::read_state(&path, Some(&pane.pane_id), config.now)?;
        let since = state.as_ref().map_or(0, |state| state.updated_epoch);
        let status = match state.as_ref() {
            Some(state) => effective_status(
                state,
                config.now,
                state::acknowledged(config, &pane.pane_id).as_deref(),
                mode == RowMode::Notify,
            ),
            None => match std::fs::symlink_metadata(&path) {
                Err(error) if error.kind() == io::ErrorKind::NotFound => Status::Idle,
                Err(error) => return Err(error),
                Ok(_) => Status::Unknown,
            },
        };
        result.push(PaneRow {
            pane_id: pane.pane_id.clone(),
            session: clean_field(&pane.session),
            window_index: pane.window.clone(),
            pane_index: pane.index.clone(),
            title: pane.title.clone(),
            status,
            since,
        });
    }
    state::prune(
        config,
        &panes
            .iter()
            .map(|pane| pane.pane_id[1..].to_owned())
            .collect(),
    )?;
    // Most urgent first; within a status, the longest-waiting first.
    result.sort_by_cached_key(|row| {
        (
            row.status.rank().map_or(5, |rank| rank as u8),
            row.since,
            row.session.clone(),
            row.target(),
        )
    });
    Ok(result)
}

pub fn rows_text(config: &Config, mode: impl Into<RowMode>, color: bool) -> io::Result<String> {
    let mode = mode.into();
    let rows = rows(config, mode)?;
    let shared = |session: &str| {
        rows.iter()
            .filter(|row| row.session == session)
            .nth(1)
            .is_some()
    };
    Ok(rows
        .iter()
        .map(|row| match mode {
            RowMode::Full => row.full_tsv(config.now, shared(&row.session), color),
            RowMode::Lean | RowMode::Notify => row.lean_tsv(),
        })
        .collect::<Vec<_>>()
        .join("\n"))
}

use crate::state;
use crate::{render_status, rows_excluding, Config, RowMode, Tmux};
use std::collections::BTreeSet;
use std::env;
use std::io;
use std::process::{Command, Stdio};

pub fn refresh(config: &Config, notify: bool) -> io::Result<()> {
    refresh_excluding(config, notify, None)
}

pub(crate) fn refresh_excluding(
    config: &Config,
    notify: bool,
    excluded_pane: Option<&str>,
) -> io::Result<()> {
    let directory = config.refresh_dir();
    state::secure_dir(&directory)?;
    let pending = directory.join(".pending");
    let notify_pending = directory.join(".notify-pending");
    state::mark(&pending)?;
    if notify {
        state::mark(&notify_pending)?;
    }
    if let Some(pane) = excluded_pane {
        state::mark_excluded_pane(&directory, pane)?;
    }
    let lock = state::DirectoryLock::acquire(
        directory.join(".refresh.lock"),
        config.now,
        config.status_lock_stale,
    )?;
    if !lock.held() {
        return Ok(());
    }
    let mut should_notify = false;
    let mut excluded_panes = BTreeSet::new();
    while pending.exists() || notify_pending.exists() || state::has_excluded_panes(&directory)? {
        state::take_marker(&pending)?;
        should_notify |= state::take_marker(&notify_pending)?;
        excluded_panes.extend(state::take_excluded_panes(&directory)?);
        publish(config, &excluded_panes)?;
    }
    drop(lock);
    if should_notify {
        notify_change(config);
    } else {
        let _ = Tmux::new(config.tmux.clone()).run(&["refresh-client", "-S"]);
    }
    crate::panel::poke(config);
    if pending.exists() || notify_pending.exists() || state::has_excluded_panes(&directory)? {
        refresh(config, false)?;
    }
    Ok(())
}

/// Sets the session option `@agent-radar-status-text` to the rendered status text of each session.
fn publish(config: &Config, excluded_panes: &BTreeSet<String>) -> io::Result<()> {
    let tmux = Tmux::new(config.tmux.clone());
    let sessions = tmux.sessions()?;
    let rows = rows_excluding(config, RowMode::Lean, excluded_panes)?;
    for session in &sessions {
        let rendered = render_status(&config.theme, session, &sessions, &rows);
        let _ = tmux.run(&[
            "set-option",
            "-q",
            "-t",
            session,
            "@agent-radar-status-text",
            &rendered,
        ]);
    }
    Ok(())
}

fn notify_change(config: &Config) {
    let _ = Tmux::new(config.tmux.clone()).run(&["refresh-client", "-S"]);
    if env::var("AGENT_RADAR_NOTIFY").ok().as_deref() != Some("0") {
        if let Ok(command) = env::var("AGENT_RADAR_ON_CHANGE") {
            if !command.is_empty() {
                let _ = Command::new("/bin/sh")
                    .args(["-c", &command])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn();
            }
        }
    }
}

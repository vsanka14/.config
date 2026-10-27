use crate::support::{parse_rows, Scenario, StatusBar, NOW};

#[test]
fn list_reports_only_live_copilot_panes_in_status_order() {
    let scenario = Scenario::new("cli-list")
        .session("alpha", 100)
        .session("beta", 200)
        .copilot_pane("%1", "alpha", 1, 1, 1000, "Awaiting Hook - GitHub Copilot")
        .copilot_pane("%2", "beta", 1, 2, 2000, "Working Hook - GitHub Copilot")
        .ordinary_pane("%3", "beta", 1, 3, 3000, "Regular shell")
        .build();
    scenario.write_state("%1", "awaiting");
    scenario.write_state("%2", "working");

    let rows = parse_rows(&scenario.run_text(&["--list"]));

    assert_eq!(rows.len(), 2, "rows: {rows:?}");
    assert_eq!(rows[0].pane, "%1");
    assert_eq!(rows[0].rank, 1);
    assert_eq!(rows[0].target, "alpha:1.1");
    assert_eq!(rows[0].title, "Awaiting Hook");
    assert_eq!(rows[1].pane, "%2");
    assert_eq!(rows[1].rank, 2);
}

#[test]
fn list_prunes_state_for_panes_that_no_longer_exist() {
    let scenario = Scenario::new("cli-prune")
        .session("alpha", 100)
        .copilot_pane("%1", "alpha", 1, 1, 1000, "Agent")
        .build();
    scenario.write_state("%1", "idle");
    scenario.write_state("%99", "working");

    scenario.run(&["--list"]);

    assert!(!scenario.state_path("%99").exists());
}

#[test]
fn status_commands_return_the_same_user_visible_rendering() {
    let scenario = Scenario::new("cli-status")
        .session("alpha", 100)
        .session("beta", 200)
        .copilot_pane("%1", "alpha", 1, 1, 1000, "Agent")
        .copilot_pane("%2", "beta", 1, 2, 2000, "Agent")
        .build();
    scenario.write_state("%1", "awaiting");
    scenario.write_state("%2", "working");

    let direct = scenario.run_text(&["--tmux-status", "alpha"]);
    scenario.run(&["--refresh"]);
    let cached = scenario.run_text(&["--tmux-status-cached", "alpha"]);

    assert_eq!(cached, direct);
    let bar = StatusBar::new(&cached);
    assert!(bar.has_only_sessions());
    assert!(bar.has_current_session("1", "#f7768e"));
    assert!(bar.has_session_signal("2", "#e0af68"));
}

#[test]
fn invalid_command_returns_usage_error() {
    let scenario = Scenario::new("cli-invalid").build();

    let output = scenario
        .command()
        .arg("--not-a-command")
        .output()
        .expect("run invalid command");

    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("usage: agent-radar"));
}

#[test]
fn no_arguments_return_the_usage_error_and_open_nothing() {
    let scenario = Scenario::new("cli-no-arguments")
        .session("alpha", 100)
        .copilot_pane("%1", "alpha", 1, 1, 1000, "Agent")
        .build();

    let output = scenario.command().output().expect("run without arguments");

    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("usage: agent-radar"));
    assert!(scenario.tmux_calls().is_empty());
}

#[test]
fn pinned_clock_does_not_create_the_shared_row_cache() {
    let scenario = Scenario::new("cli-pinned-cache")
        .session("alpha", 100)
        .copilot_pane("%1", "alpha", 1, 1, 1000, "Agent")
        .now(NOW)
        .build();
    scenario.write_state("%1", "working");

    scenario.run(&["--tmux-status", "alpha"]);

    assert!(!scenario.state_dir().join(".tmux-status.cache").exists());
}

#[test]
fn real_clock_populates_the_shared_row_cache() {
    let scenario = Scenario::new("cli-real-cache")
        .session("alpha", 100)
        .copilot_pane("%1", "alpha", 1, 1, 1000, "Agent")
        .build();
    scenario.write_state_value(
        "%1",
        serde_json::json!({
            "pane_id": "%1",
            "session_id": "test",
            "status": "working",
            "event": "test",
            "updated_at": "test",
            "updated_epoch": NOW
        }),
    );
    let mut command = scenario.command();
    command
        .env_remove("TMUX_AGENT_ENGINE_NOW")
        .env("TMUX_AGENT_ENGINE_CACHE_TTL", "3600")
        .args(["--tmux-status", "alpha"]);

    let output = command.output().expect("run status with real clock");

    assert!(output.status.success());
    assert!(scenario.state_dir().join(".tmux-status.cache").exists());
}

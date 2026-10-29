use crate::support::{parse_rows, Scenario};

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

    let rows = parse_rows(&scenario.run_text(&["list"]));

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

    scenario.run(&["list"]);

    assert!(!scenario.state_path("%99").exists());
}

#[test]
fn live_pane_without_hook_state_is_idle_until_a_prompt_arrives() {
    let scenario = Scenario::new("cli-initial-idle")
        .session("alpha", 100)
        .copilot_pane("%1", "alpha", 1, 1, 1000, "Agent")
        .build();

    let rows = parse_rows(&scenario.run_text(&["list"]));

    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].label, "✓ idle");
    assert!(!scenario.state_path("%1").exists());
    assert!(!scenario.run_text(&["notifications"]).contains("LINE\t"));

    scenario.hook("%1", "userPromptSubmitted", serde_json::json!({}));

    let rows = parse_rows(&scenario.run_text(&["list"]));
    assert_eq!(rows[0].label, "⚙ working");
}

#[test]
fn invalid_hook_state_stays_unknown() {
    let scenario = Scenario::new("cli-invalid-state")
        .session("alpha", 100)
        .copilot_pane("%1", "alpha", 1, 1, 1000, "Agent")
        .build();
    std::fs::write(scenario.state_path("%1"), b"{invalid").expect("write invalid state");

    let rows = parse_rows(&scenario.run_text(&["list"]));

    assert_eq!(rows[0].label, "? unknown");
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
    assert!(String::from_utf8_lossy(&output.stderr).contains("usage: radar"));
}

#[test]
fn no_arguments_inside_tmux_press_the_panel_key() {
    let scenario = Scenario::new("cli-no-arguments")
        .session("alpha", 100)
        .copilot_pane("%1", "alpha", 1, 1, 1000, "Agent")
        .build();

    let output = scenario
        .command()
        .env("TMUX", "/tmp/fake,1,0")
        .output()
        .expect("run without arguments");

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(scenario.tmux_calls().contains("send-keys -K M-Space"));
}

use crate::support::Scenario;
use std::fs;

#[test]
fn contended_refresh_leaves_work_for_the_next_lock_owner() {
    let scenario = Scenario::new("concurrency-pending")
        .session("work", 100)
        .session("notes", 200)
        .copilot_pane("%1", "work", 1, 1, 1000, "Agent")
        .env("TMUX_AGENT_ENGINE_STATUS_LOCK_STALE", "999999999")
        .build();
    scenario.write_state("%1", "working");
    let refresh_dir = scenario.state_dir().join(".refresh");
    fs::create_dir_all(refresh_dir.join(".refresh.lock")).expect("create held lock");

    scenario.run(&["refresh"]);

    assert!(refresh_dir.join(".pending").exists());

    fs::remove_dir(refresh_dir.join(".refresh.lock")).expect("release lock");
    scenario.run(&["refresh"]);

    assert!(!refresh_dir.join(".pending").exists());
    assert!(!scenario.session_option("work").is_empty());
}

#[test]
fn multiple_refresh_requests_publish_the_latest_state() {
    let scenario = Scenario::new("concurrency-latest")
        .session("work", 100)
        .session("notes", 200)
        .copilot_pane("%1", "work", 1, 1, 1000, "Agent")
        .build();
    scenario.write_state("%1", "working");
    scenario.run(&["refresh"]);

    scenario.write_state("%1", "awaiting");
    scenario.run(&["refresh"]);

    let status = scenario.session_option("work");
    assert!(
        status.contains("#[fg=#f7768e,bg=#292e42,bold] 1 #[default]"),
        "{status}"
    );
}

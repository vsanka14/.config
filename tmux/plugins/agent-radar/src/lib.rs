mod config;
mod hooks;
mod model;
mod notify;
mod refresh;
mod render;
mod scan;
mod setup;
mod sidebar;
mod state;
mod status;
mod tmux;

pub use config::{epoch_now, Config, RadarConfig};
pub use hooks::{
    fold_hook_event, format_iso_utc, hook, limit_metadata, sanitize_session_id, FlashAction,
    HookDetails, HookEvent, HookTransition,
};
pub use model::{Flash, FlashKind, PaneRow, PaneState, SessionPriority, Status, StatusRank};
pub use notify::{notification_records, notification_text, NotificationRecord};
pub use refresh::refresh;
pub use render::{
    badge_color, clean_field, clean_title, radar_label, status_label, truncate_utf8_bytes,
    COPILOT_TITLE_SUFFIX,
};
pub use scan::{effective_status, rows, rows_text, RowMode};
pub use setup::{descriptor, doctor, doctor_default, install, install_default};
pub use state::{ack_token, acknowledge, read_state, valid_pane_id, valid_state, write_state};
pub use status::{cached_status, session_key, status};
pub use tmux::{copilot_pane_pids, parse_panes, parse_process_snapshot, Process, Tmux, TmuxPane};

pub(crate) use config::env_path;
pub(crate) use render::render_status;
pub(crate) use scan::rows_excluding;

pub use sidebar::{cycle, poke as sidebar_poke, run as sidebar, Cycle};

pub mod boundary {
    pub use super::{
        ack_token, acknowledge, cached_status, copilot_pane_pids, cycle, descriptor, doctor,
        doctor_default, hook, install, install_default, notification_text, parse_panes,
        parse_process_snapshot, read_state, refresh, rows, rows_text, session_key, sidebar,
        sidebar_poke, status, valid_pane_id, valid_state, write_state, Config, Cycle, Process,
        RowMode, Tmux, TmuxPane,
    };
}

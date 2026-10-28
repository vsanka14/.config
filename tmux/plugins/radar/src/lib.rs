mod config;
mod hooks;
mod model;
mod notify;
mod panel;
mod refresh;
mod render;
mod scan;
mod setup;
mod state;
mod tmux;

pub(crate) use config::{epoch_now, Config, RadarConfig};
pub(crate) use model::{Flash, FlashKind, PaneRow, PaneState, SessionPriority, Status};
pub(crate) use refresh::refresh;
pub(crate) use render::{clean_field, clean_title, render_status, truncate_utf8_bytes};
pub(crate) use scan::{rows, rows_excluding, RowMode};
pub(crate) use state::{read_state, valid_pane_id, write_state};
pub(crate) use tmux::{copilot_pane_pids, Tmux};

/// The only public surface. `main.rs` is its only user.
pub mod boundary {
    pub use crate::config::Config;
    pub use crate::hooks::hook;
    pub use crate::notify::notification_text;
    pub use crate::panel::{cycle, poke as panel_poke, run as panel, session, Cycle, SessionMove};
    pub use crate::refresh::refresh;
    pub use crate::scan::{rows_text, RowMode};
    pub use crate::setup::{doctor_default, install_default};
    pub use crate::state::{acknowledge, valid_pane_id};
}

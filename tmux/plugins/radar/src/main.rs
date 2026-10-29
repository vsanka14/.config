use radar::boundary::{self, Config, Cycle, RowMode, SessionMove};
use std::env;
use std::io;
use std::process::ExitCode;

#[derive(Debug, Eq, PartialEq)]
enum Command {
    Search,
    List,
    Notifications,
    Ack(String),
    Refresh { notify: bool },
    Hook(Option<String>),
    SetupInstall,
    SetupDoctor,
    Panel,
    Cycle(Cycle, String),
    Session(SessionMove, String),
}

const USAGE: &str = "usage: radar [command]
  (no command)                       open the panel; outside tmux, find mode, then attach
  list                               print the detected agents
  notifications                      print the agents that need attention, one per line
  ack PANE_ID                        mark the done agent in PANE_ID as seen
  refresh [--notify]                 render the status bar text again
  hook [EVENT]                       read a Copilot hook event on stdin
  setup install|doctor               install or check the Copilot hook
  panel                              open the agents panel
  cycle next|prev|attention PANE_ID  go to another agent
  session next|prev|NUMBER PANE_ID   go to another session, in panel order";

fn parse_command(args: &[String]) -> Result<Command, String> {
    match args {
        [] => Ok(Command::Search),
        [command] if command == "list" => Ok(Command::List),
        [command] if command == "notifications" => Ok(Command::Notifications),
        [command, pane] if command == "ack" && boundary::valid_pane_id(pane) => {
            Ok(Command::Ack(pane.clone()))
        }
        [command] if command == "refresh" => Ok(Command::Refresh { notify: false }),
        [command, notify] if command == "refresh" && notify == "--notify" => {
            Ok(Command::Refresh { notify: true })
        }
        [command] if command == "hook" => Ok(Command::Hook(None)),
        [command, event] if command == "hook" => Ok(Command::Hook(Some(event.clone()))),
        [command, action] if command == "setup" && action == "install" => Ok(Command::SetupInstall),
        [command, action] if command == "setup" && action == "doctor" => Ok(Command::SetupDoctor),
        [command] if command == "panel" => Ok(Command::Panel),
        [command, cycle, pane] if command == "cycle" => match Cycle::parse(cycle) {
            Some(cycle) if boundary::valid_pane_id(pane) => Ok(Command::Cycle(cycle, pane.clone())),
            _ => Err("usage: radar cycle <next|prev|attention> PANE_ID".into()),
        },
        [command, to, pane] if command == "session" => match SessionMove::parse(to) {
            Some(to) if boundary::valid_pane_id(pane) => Ok(Command::Session(to, pane.clone())),
            _ => Err("usage: radar session <next|prev|NUMBER> PANE_ID".into()),
        },
        _ => Err(USAGE.into()),
    }
}

fn dispatch(command: Command, config: &Config) -> Result<(), String> {
    match command {
        Command::Search => boundary::panel(config),
        Command::List => print_line(
            boundary::rows_text(
                config,
                RowMode::Full,
                env::var("NO_COLOR").ok().as_deref() != Some("1"),
            )
            .map_err(|error| error.to_string())?,
        ),
        Command::Notifications => {
            print_line(boundary::notification_text(config).map_err(|error| error.to_string())?)
        }
        Command::Ack(pane) => {
            if boundary::acknowledge(config, &pane).map_err(|error| error.to_string())? {
                boundary::refresh(config, true).map_err(|error| error.to_string())?;
            } else {
                boundary::panel_poke(config);
            }
            Ok(())
        }
        Command::Refresh { notify } => {
            boundary::refresh(config, notify).map_err(|error| error.to_string())
        }
        Command::Hook(event) => match boundary::hook(config, event.as_deref(), &mut io::stdin()) {
            Ok(()) => Ok(()),
            Err(error) if env::var_os("RADAR_HOOK_DEBUG").is_some() => Err(error.to_string()),
            Err(_) => Ok(()),
        },
        Command::SetupInstall => {
            let descriptor = boundary::install_default(config)?;
            println!("installed {}", descriptor.display());
            Ok(())
        }
        Command::Panel => boundary::panel(config),
        Command::Cycle(cycle, pane) => boundary::cycle(config, cycle, &pane),
        Command::Session(to, pane) => boundary::session(config, to, &pane),
        Command::SetupDoctor => {
            let (output, ok) = boundary::doctor_default(config)?;
            println!("{output}");
            ok.then_some(())
                .ok_or_else(|| "doctor found problems".into())
        }
    }
}

fn print_line(value: String) -> Result<(), String> {
    if !value.is_empty() {
        println!("{value}");
    }
    Ok(())
}

/// The tmux options that `radar.tmux` passes to the runtime as `RADAR_*` variables.
const OPTION_ENV: [(&str, &str); 12] = [
    ("@radar-state-dir", "RADAR_STATE_DIR"),
    ("@radar-done-ttl", "RADAR_DONE_TTL"),
    ("@radar-on-change", "RADAR_ON_CHANGE"),
    ("@radar-color-awaiting", "RADAR_COLOR_AWAITING"),
    ("@radar-color-working", "RADAR_COLOR_WORKING"),
    ("@radar-color-done", "RADAR_COLOR_DONE"),
    ("@radar-color-idle", "RADAR_COLOR_IDLE"),
    ("@radar-color-accent", "RADAR_COLOR_ACCENT"),
    ("@radar-color-muted", "RADAR_COLOR_MUTED"),
    ("@radar-color-dim", "RADAR_COLOR_DIM"),
    ("@radar-color-pill-bg", "RADAR_COLOR_PILL_BG"),
    ("@radar-color-status-bg", "RADAR_COLOR_STATUS_BG"),
];

/// When you run `radar` yourself, no `RADAR_*` variables are set: read them from the tmux options with one call.
/// Key bindings and Copilot hooks always set `RADAR_STATE_DIR`, so they do not pay for this call.
fn env_from_tmux_options(tmux: &str) {
    if env::var_os("RADAR_STATE_DIR").is_some() {
        return;
    }
    let format = OPTION_ENV
        .map(|(option, _)| format!("#{{{option}}}"))
        .join("\t");
    let Ok(output) = std::process::Command::new(tmux)
        .args(["display-message", "-p", &format])
        .output()
    else {
        return;
    };
    if !output.status.success() {
        return;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    for ((_, name), value) in OPTION_ENV
        .iter()
        .zip(text.trim_end_matches('\n').split('\t'))
    {
        if !value.is_empty() && env::var_os(name).is_none() {
            env::set_var(name, value);
        }
    }
}

/// Plain `radar`: inside tmux, press the panel key for this client. Outside tmux, start the server (it loads
/// tmux.conf), keep it alive with no sessions, and show the search here. The panel attaches to the selection.
fn search(tmux: &str) -> Result<(), String> {
    let run = |args: &[&str]| {
        std::process::Command::new(tmux)
            .args(args)
            .output()
            .map_err(|error| format!("cannot run {tmux}: {error}"))
    };
    if env::var_os("TMUX").is_some() {
        let key = run(&["display-message", "-p", "#{@radar-panel-key}"])?;
        let key = String::from_utf8_lossy(&key.stdout).trim().to_owned();
        let sent = run(&[
            "send-keys",
            "-K",
            if key.is_empty() { "M-Space" } else { &key },
        ])?;
        return if sent.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&sent.stderr).trim().to_owned())
        };
    }
    run(&["start-server", ";", "set-option", "-s", "exit-empty", "off"])?;
    env_from_tmux_options(tmux);
    env::set_var("RADAR_SEARCH", "1");
    let result = boundary::panel(&Config::from_env());
    // The panel returns only when you close it without a selection: let an empty server exit again.
    let _ = run(&["set-option", "-s", "exit-empty", "on"]);
    result
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let tmux = env::var("RADAR_TMUX_BIN").unwrap_or_else(|_| "tmux".into());
    let result = parse_command(&args).and_then(|command| match command {
        Command::Search => search(&tmux),
        command => {
            env_from_tmux_options(&tmux);
            dispatch(command, &Config::from_env())
        }
    });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("radar: {message}");
            ExitCode::from(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_the_complete_contract_command_shape() {
        assert_eq!(parse_command(&[]), Ok(Command::Search));
        assert!(parse_command(&["preview".into(), "%1".into()]).is_err());
        assert!(parse_command(&["--refresh".into()]).is_err());
        assert!(parse_command(&["list".into(), "--order".into(), "f".into()]).is_err());
        assert!(parse_command(&["ack".into(), "3".into()]).is_err());
        assert_eq!(parse_command(&["panel".into()]), Ok(Command::Panel));
        assert!(parse_command(&["panel".into(), "toggle".into()]).is_err());
        assert!(parse_command(&["panel".into(), "open".into()]).is_err());
        assert_eq!(
            parse_command(&["cycle".into(), "attention".into(), "%3".into()]),
            Ok(Command::Cycle(Cycle::Attention, "%3".into()))
        );
        assert!(parse_command(&["cycle".into(), "up".into(), "%3".into()]).is_err());
        assert_eq!(
            parse_command(&["session".into(), "3".into(), "%1".into()]),
            Ok(Command::Session(SessionMove::Go(3), "%1".into()))
        );
        assert!(parse_command(&["session".into(), "0".into(), "%1".into()]).is_err());
        assert!(parse_command(&["cycle".into(), "next".into(), "3".into()]).is_err());
        assert_eq!(
            parse_command(&["refresh".into(), "--notify".into()]),
            Ok(Command::Refresh { notify: true })
        );
        assert_eq!(parse_command(&["hook".into()]), Ok(Command::Hook(None)));
        assert_eq!(
            parse_command(&["setup".into(), "doctor".into()]),
            Ok(Command::SetupDoctor)
        );
    }
}

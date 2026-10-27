use agent_radar::boundary::{self, Config, Cycle, RowMode, SessionMove};
use std::env;
use std::io;
use std::process::ExitCode;

#[derive(Debug, Eq, PartialEq)]
enum Command {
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

const USAGE: &str = "usage: agent-radar <command>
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
            _ => Err("usage: agent-radar cycle <next|prev|attention> PANE_ID".into()),
        },
        [command, to, pane] if command == "session" => match SessionMove::parse(to) {
            Some(to) if boundary::valid_pane_id(pane) => Ok(Command::Session(to, pane.clone())),
            _ => Err("usage: agent-radar session <next|prev|NUMBER> PANE_ID".into()),
        },
        _ => Err(USAGE.into()),
    }
}

fn dispatch(command: Command, config: &Config) -> Result<(), String> {
    match command {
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
            Err(error) if env::var_os("AGENT_RADAR_HOOK_DEBUG").is_some() => Err(error.to_string()),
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

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    match parse_command(&args).and_then(|command| dispatch(command, &Config::from_env())) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("agent-radar: {message}");
            ExitCode::from(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_the_complete_contract_command_shape() {
        assert!(parse_command(&[]).is_err());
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

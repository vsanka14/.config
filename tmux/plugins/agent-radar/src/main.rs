use agent_radar::boundary::{self, Config, Cycle, RowMode};
use std::env;
use std::io;
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Debug, Eq, PartialEq)]
enum Command {
    Popup,
    Preview(String),
    List,
    OrderedList(PathBuf),
    TmuxStatus(String),
    TmuxStatusCached(String),
    NotifyLines,
    AcknowledgePane(String),
    Refresh { notify: bool },
    Hook(Option<String>),
    SetupInstall,
    SetupDoctor,
    Sidebar,
    Cycle(Cycle, String),
}

fn parse_command(args: &[String]) -> Result<Command, String> {
    match args {
        [] => Ok(Command::Popup),
        [command, pane] if command == "preview" => Ok(Command::Preview(pane.clone())),
        [command] if command == "--list" => Ok(Command::List),
        [command, flag, order] if command == "--list" && flag == "--order" => {
            Ok(Command::OrderedList(PathBuf::from(order)))
        }
        [command, session] if command == "--tmux-status" => Ok(Command::TmuxStatus(session.clone())),
        [command, session] if command == "--tmux-status-cached" => {
            Ok(Command::TmuxStatusCached(session.clone()))
        }
        [command] if command == "--notify-lines" => Ok(Command::NotifyLines),
        [command, pane] if command == "--ack-pane" => Ok(Command::AcknowledgePane(pane.clone())),
        [command] if command == "--refresh" => Ok(Command::Refresh { notify: false }),
        [command, notify] if command == "--refresh" && notify == "--notify" => {
            Ok(Command::Refresh { notify: true })
        }
        [command] if command == "hook" => Ok(Command::Hook(None)),
        [command, event] if command == "hook" => Ok(Command::Hook(Some(event.clone()))),
        [command, action] if command == "setup" && action == "install" => Ok(Command::SetupInstall),
        [command, action] if command == "setup" && action == "doctor" => Ok(Command::SetupDoctor),
        [command] if command == "sidebar" => Ok(Command::Sidebar),
        [command, cycle, pane] if command == "cycle" => match Cycle::parse(cycle) {
            Some(cycle) if boundary::valid_pane_id(pane) => Ok(Command::Cycle(cycle, pane.clone())),
            _ => Err("usage: agent-radar cycle <next|prev|attention> PANE_ID".into()),
        },
        _ => Err("usage: agent-radar [preview PANE_ID|--list [--order FILE]|--tmux-status SESSION|--tmux-status-cached SESSION|--notify-lines|--ack-pane PANE_ID|--refresh [--notify]|hook EVENT|setup <install|doctor>|sidebar|cycle <next|prev|attention> PANE_ID]".into()),
    }
}

fn dispatch(command: Command, config: &Config) -> Result<(), String> {
    match command {
        Command::Popup => boundary::open_popup(config),
        Command::Preview(pane) => {
            print!("{}", boundary::preview(config, &pane)?);
            Ok(())
        }
        Command::List => print_line(
            boundary::rows_text(
                config,
                RowMode::Full,
                env::var("NO_COLOR").ok().as_deref() != Some("1"),
            )
            .map_err(|error| error.to_string())?,
        ),
        Command::OrderedList(order) => print_line(
            boundary::ordered_rows_text(
                config,
                &order,
                env::var("NO_COLOR").ok().as_deref() != Some("1"),
            )
            .map_err(|error| error.to_string())?,
        ),
        Command::TmuxStatus(session) => print_value(boundary::status(config, &session)),
        Command::TmuxStatusCached(session) => {
            print_value(boundary::cached_status(config, &session))
        }
        Command::NotifyLines => {
            print_line(boundary::notification_text(config).map_err(|error| error.to_string())?)
        }
        Command::AcknowledgePane(pane) => {
            if boundary::acknowledge(config, &pane).map_err(|error| error.to_string())? {
                boundary::refresh(config, true).map_err(|error| error.to_string())?;
            } else {
                boundary::sidebar_poke(config);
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
        Command::Sidebar => boundary::sidebar(config),
        Command::Cycle(cycle, pane) => boundary::cycle(config, cycle, &pane),
        Command::SetupDoctor => {
            let (output, ok) = boundary::doctor_default(config)?;
            println!("{output}");
            ok.then_some(())
                .ok_or_else(|| "doctor found problems".into())
        }
    }
}

fn print_value(value: io::Result<String>) -> Result<(), String> {
    print!("{}", value.map_err(|error| error.to_string())?);
    Ok(())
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
        assert_eq!(parse_command(&[]), Ok(Command::Popup));
        assert_eq!(parse_command(&["sidebar".into()]), Ok(Command::Sidebar));
        assert!(parse_command(&["sidebar".into(), "toggle".into()]).is_err());
        assert!(parse_command(&["sidebar".into(), "open".into()]).is_err());
        assert_eq!(
            parse_command(&["cycle".into(), "attention".into(), "%3".into()]),
            Ok(Command::Cycle(Cycle::Attention, "%3".into()))
        );
        assert!(parse_command(&["cycle".into(), "up".into(), "%3".into()]).is_err());
        assert!(parse_command(&["cycle".into(), "next".into(), "3".into()]).is_err());
        assert_eq!(
            parse_command(&["--refresh".into(), "--notify".into()]),
            Ok(Command::Refresh { notify: true })
        );
        assert_eq!(parse_command(&["hook".into()]), Ok(Command::Hook(None)));
        assert_eq!(
            parse_command(&["setup".into(), "doctor".into()]),
            Ok(Command::SetupDoctor)
        );
    }
}

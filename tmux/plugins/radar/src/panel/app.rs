use super::model::{self, Filter, Snapshot, Sort, PANE_INFO_FORMAT};
use super::poke::Listener;
use super::projects::{self, Project};
use super::view::{self, Item, Palette, ViewState};
use crate::{epoch_now, rows, Config, RowMode, Status, Tmux};
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use std::cell::RefCell;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

const RESCAN: Duration = Duration::from_secs(2);
const SORT_OPTION: &str = "@radar-panel-sort";
const ZEN_OPTION: &str = "@radar-panel-zen";
const VIEW_OPTION: &str = "@radar-panel-view";
const PROJECTS_OPTION: &str = "@radar-projects";
const NEW_SESSION_OPTION: &str = "@radar-new-session";
const ZOXIDE_OPTION: &str = "@radar-projects-zoxide";
const DEFAULT_PROJECTS: &str = "~/code/*";
const DEFAULT_NEW_SESSION: &str = r#"tmux new-session -ds "$1" -c "$2""#;

struct App {
    tmux: Tmux,
    snapshot: Snapshot,
    state: ViewState,
    palette: Palette,
    projects: Vec<Project>,
    /// Shell command that creates a session: `$1` is the name, `$2` the folder.
    new_session: String,
    /// Agent order, fixed while the panel is open so rows do not move under the cursor.
    agent_order: Vec<String>,
    /// The panel runs in a plain terminal, not in a tmux popup: there is no client to switch.
    outside: bool,
    /// Outside tmux, the target to attach to after the panel closes.
    attach: RefCell<Option<Target>>,
}

/// Where the panel moves the client: a session by name, or an agent by pane ID.
#[derive(Clone)]
enum Target {
    Session(String),
    Pane(String),
}

/// Scans tmux and the process table on a background thread, so keys never wait for them.
struct Scanner {
    wake: mpsc::Sender<()>,
    results: mpsc::Receiver<Result<Snapshot, String>>,
}

impl Scanner {
    fn spawn(mut config: Config, tmux: Tmux, me: Option<String>) -> Self {
        let (wake, wakes) = mpsc::channel();
        let (send, results) = mpsc::channel();
        std::thread::spawn(move || loop {
            if send.send(scan(&mut config, &tmux, me.as_deref())).is_err() {
                return;
            }
            match wakes.recv_timeout(RESCAN) {
                Ok(()) | Err(RecvTimeoutError::Timeout) => while wakes.try_recv().is_ok() {},
                Err(RecvTimeoutError::Disconnected) => return,
            }
        });
        Self { wake, results }
    }

    fn rescan(&self) {
        let _ = self.wake.send(());
    }

    fn first(&self) -> Result<Snapshot, String> {
        self.results
            .recv()
            .map_err(|error| error.to_string())
            .and_then(|result| result)
    }

    fn latest(&self) -> Option<Result<Snapshot, String>> {
        self.results.try_iter().last()
    }
}

/// One scan: the agent rows (tmux and ps) run in parallel with the session and pane lists.
fn scan(config: &mut Config, tmux: &Tmux, me: Option<&str>) -> Result<Snapshot, String> {
    if !config.now_overridden {
        config.now = epoch_now();
    }
    let config = &*config;
    let (rows, lists) = std::thread::scope(|scope| {
        let rows = scope.spawn(|| rows(config, RowMode::Full).map_err(|error| error.to_string()));
        let lists = tmux.sessions().and_then(|sessions| {
            let panes = tmux.all_panes(PANE_INFO_FORMAT)?;
            Ok((sessions, model::parse_pane_info(&panes)))
        });
        let rows = rows
            .join()
            .unwrap_or_else(|_| Err("the scan thread failed".to_owned()));
        (rows, lists.map_err(|error| error.to_string()))
    });
    let (rows, (sessions, panes)) = (rows?, lists?);
    Ok(model::build(&rows, &sessions, &panes, me, config.now))
}

/// Reads the panel options with one tmux call. An empty value means the default.
fn read_options<const N: usize>(tmux: &Tmux, names: [&str; N]) -> [String; N] {
    let format = names.map(|name| format!("#{{{name}}}")).join("\t");
    let output = tmux
        .output(&["display-message", "-p", &format])
        .unwrap_or_default();
    let mut values = output.trim_end_matches('\n').split('\t');
    std::array::from_fn(|_| values.next().unwrap_or_default().trim().to_owned())
}

enum Flow {
    Continue,
    Rescan,
    Quit,
}

impl App {
    fn apply(&mut self, snapshot: Snapshot) {
        self.snapshot = snapshot;
        self.agent_order = self.snapshot.keep_agent_order(&self.agent_order);
        self.snapshot.projects.clone_from(&self.projects);
        self.keep_selection();
    }

    /// Moves a selection whose item vanished: a hidden agent passes it to its session. Seeds one when focus
    /// arrives: the focused agent, else the current session.
    fn keep_selection(&mut self) {
        let items = view::items(&self.snapshot, &self.state);
        if let Some(item) = self
            .state
            .selected
            .as_ref()
            .filter(|item| !items.contains(item))
        {
            let session = match item {
                Item::Agent(pane) => self
                    .snapshot
                    .agents
                    .iter()
                    .find(|agent| agent.pane_id == *pane)
                    .map(|agent| Item::Session(agent.session.clone())),
                _ => None,
            };
            self.state.selected = session.filter(|session| items.contains(session));
            self.state.reveal = true;
        }
        if self.state.selected.is_none() && self.state.focused {
            let current = self
                .snapshot
                .current_session()
                .map(|session| Item::Session(session.name.clone()));
            self.state.selected = self
                .snapshot
                .focused_agent()
                .filter(|agent| self.state.filter.matches(agent.status))
                .map(|agent| Item::Agent(agent.pane_id.clone()))
                .filter(|item| items.contains(item))
                .or_else(|| current.filter(|item| items.contains(item)))
                .or_else(|| items.first().cloned());
            self.state.reveal = true;
        }
    }

    fn step(&mut self, delta: isize) {
        let items = view::items(&self.snapshot, &self.state);
        if items.is_empty() {
            return;
        }
        let index = self
            .state
            .selected
            .as_ref()
            .and_then(|selected| items.iter().position(|item| item == selected));
        let next = match index {
            Some(index) => (index as isize + delta).clamp(0, items.len() as isize - 1) as usize,
            None if delta < 0 => items.len() - 1,
            None => 0,
        };
        self.select(items[next].clone());
    }

    fn select(&mut self, item: Item) {
        self.state.selected = Some(item);
        self.state.reveal = true;
    }

    fn toggle_agents(&mut self) {
        if self.state.flat {
            return;
        }
        self.state.agents = !self.state.agents;
        self.state.reveal = true;
        self.keep_selection();
    }

    fn toggle_view(&mut self) {
        self.state.flat = !self.state.flat;
        if self.state.flat {
            if let Some(Item::Session(name)) = &self.state.selected {
                self.state.selected = self
                    .snapshot
                    .visible_agents(self.state.sort, self.state.filter)
                    .into_iter()
                    .find(|agent| agent.session == *name)
                    .map(|agent| Item::Agent(agent.pane_id.clone()));
            }
        }
        self.state.scroll = 0;
        self.state.reveal = true;
        self.keep_selection();
        let value = if self.state.flat {
            "agents"
        } else {
            "sessions"
        };
        let _ = self.tmux.run(&["set-option", "-g", VIEW_OPTION, value]);
    }

    fn toggle_zen(&mut self) {
        self.state.zen = !self.state.zen;
        self.state.reveal = true;
        let value = if self.state.zen { "on" } else { "off" };
        let _ = self.tmux.run(&["set-option", "-g", ZEN_OPTION, value]);
    }

    /// Move the client to `target`. Outside tmux, keep it for `attach` after the panel closes.
    fn go(&self, target: Target) -> std::io::Result<()> {
        if self.outside {
            *self.attach.borrow_mut() = Some(target);
            return Ok(());
        }
        match target {
            Target::Pane(pane) => self.tmux.run(&[
                "switch-client",
                "-t",
                &pane,
                ";",
                "select-window",
                "-t",
                &pane,
                ";",
                "select-pane",
                "-t",
                &pane,
            ]),
            Target::Session(name) => self.tmux.run(&["switch-client", "-t", &format!("={name}")]),
        }
    }

    fn activate(&self) {
        let _ = match &self.state.selected {
            Some(Item::Agent(pane)) => self.go(Target::Pane(pane.clone())),
            Some(Item::Session(name)) => self.go(Target::Session(name.clone())),
            Some(Item::Project(dir)) => self.open_project(dir),
            None => Ok(()),
        };
    }

    fn open_project(&self, dir: &std::path::Path) -> std::io::Result<()> {
        let Some(project) = self.projects.iter().find(|project| project.dir == dir) else {
            return Ok(());
        };
        let exists = self
            .tmux
            .run(&["has-session", "-t", &format!("={}", project.session)])
            .is_ok();
        if !exists {
            std::process::Command::new("sh")
                .args(["-c", &self.new_session, "sh", &project.session])
                .arg(&project.dir)
                .status()?;
        }
        self.go(Target::Session(project.session.clone()))
    }

    fn set_search(&mut self, search: Option<String>) {
        self.state.search = search;
        self.state.scroll = 0;
        self.state.selected = None;
        let items = view::items(&self.snapshot, &self.state);
        let empty = self
            .state
            .search
            .as_deref()
            .is_some_and(|q| q.trim().is_empty());
        self.state.selected = if empty {
            // An empty query starts on the current session, as a switcher does.
            self.snapshot
                .current_session()
                .map(|session| Item::Session(session.name.clone()))
                .filter(|item| items.contains(item))
                .or_else(|| items.first().cloned())
        } else {
            view::best_match(&self.snapshot, &self.state).or_else(|| items.first().cloned())
        };
        self.state.reveal = true;
        if self.state.selected.is_none() {
            self.keep_selection();
        }
    }

    fn search_key(&mut self, key: KeyEvent) -> Flow {
        let query = self.state.search.clone().unwrap_or_default();
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            match key.code {
                KeyCode::Char('c') => return Flow::Quit,
                KeyCode::Char('j' | 'n') => self.step(1),
                KeyCode::Char('k' | 'p') => self.step(-1),
                KeyCode::Char('u') => self.set_search(Some(String::new())),
                KeyCode::Char('w') => {
                    let trimmed = query.trim_end();
                    let cut = trimmed.rfind(' ').map_or(0, |index| index + 1);
                    self.set_search(Some(trimmed[..cut].to_owned()));
                }
                _ => {}
            }
            return Flow::Continue;
        }
        if key.modifiers.contains(KeyModifiers::ALT) {
            return match key.code {
                KeyCode::Char('a' | 's' | ' ') => Flow::Quit,
                _ => Flow::Continue,
            };
        }
        match key.code {
            KeyCode::Down => self.step(1),
            KeyCode::Up => self.step(-1),
            KeyCode::Tab => self.toggle_agents(),
            KeyCode::Enter if self.state.selected.is_some() => {
                self.activate();
                return Flow::Quit;
            }
            KeyCode::Esc if self.state.search_only => return Flow::Quit,
            KeyCode::Esc => self.leave_search(),
            KeyCode::Backspace if query.is_empty() && !self.state.search_only => {
                self.leave_search()
            }
            KeyCode::Backspace => {
                let mut query = query;
                query.pop();
                self.set_search(Some(query));
            }
            KeyCode::Char('?') if query.is_empty() => self.toggle_zen(),
            // On an empty query, 1–9 and 0 jump to a session, as M-1…M-9 do.
            KeyCode::Char(digit @ '0'..='9') if query.is_empty() => {
                return self.jump_to_session(digit)
            }
            KeyCode::Char(character) => self.set_search(Some(query + &character.to_string())),
            _ => {}
        }
        Flow::Continue
    }

    /// Back to the agents view.
    fn leave_search(&mut self) {
        self.state.search = None;
        self.state.scroll = 0;
        self.state.selected = None;
        self.keep_selection();
    }

    fn jump_to_session(&self, digit: char) -> Flow {
        let number = digit
            .to_digit(10)
            .map_or(0, |n| if n == 0 { 10 } else { n as usize });
        match self.snapshot.sessions.iter().find(|s| s.number == number) {
            Some(session) => {
                let _ = self.go(Target::Session(session.name.clone()));
                Flow::Quit
            }
            None => Flow::Continue,
        }
    }

    fn set_filter(&mut self, filter: Filter) {
        self.state.filter = if self.state.filter == filter {
            Filter::All
        } else {
            filter
        };
        self.state.scroll = 0;
        self.keep_selection();
    }

    fn key(&mut self, key: KeyEvent) -> Flow {
        if key.kind != KeyEventKind::Press {
            return Flow::Continue;
        }
        if self.state.search.is_some() {
            return self.search_key(key);
        }
        if self.state.help {
            self.state.help = false;
            return match key.code {
                KeyCode::Char('q') => Flow::Quit,
                _ => Flow::Continue,
            };
        }
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            // As in search, so one pair of keys moves in both views.
            match key.code {
                KeyCode::Char('c') => return Flow::Quit,
                KeyCode::Char('j' | 'n') => self.step(1),
                KeyCode::Char('k' | 'p') => self.step(-1),
                KeyCode::Char('x') => {
                    if let Some(Item::Session(name)) = &self.state.selected {
                        let _ = self.tmux.run(&["kill-session", "-t", &format!("={name}")]);
                        return Flow::Rescan;
                    }
                }
                _ => {}
            }
            return Flow::Continue;
        }
        // The key that opens the popup also closes it.
        if key.modifiers.contains(KeyModifiers::ALT) {
            return match key.code {
                KeyCode::Char('a' | 's' | ' ') => Flow::Quit,
                _ => Flow::Continue,
            };
        }
        match key.code {
            KeyCode::Char('/') => {
                // Find mode starts where the list was, so Enter at once goes to the same row.
                let previous = self.state.selected.clone();
                self.set_search(Some(String::new()));
                if let Some(item) =
                    previous.filter(|item| view::items(&self.snapshot, &self.state).contains(item))
                {
                    self.state.selected = Some(item);
                }
            }
            KeyCode::Char('?') => self.state.help = true,
            KeyCode::Char('z') => self.toggle_zen(),
            KeyCode::Char('v') => self.toggle_view(),
            KeyCode::Char('j') | KeyCode::Down => self.step(1),
            KeyCode::Char('k') | KeyCode::Up => self.step(-1),
            KeyCode::Char('g') | KeyCode::Home => self.step(isize::MIN / 2),
            KeyCode::Char('G') | KeyCode::End => self.step(isize::MAX / 2),
            KeyCode::Tab => self.toggle_agents(),
            KeyCode::Enter | KeyCode::Char('l') if self.state.selected.is_some() => {
                self.activate();
                return Flow::Quit;
            }
            KeyCode::Esc => return Flow::Quit,
            KeyCode::Char('s') => {
                self.state.sort = self.state.sort.toggled();
                self.state.scroll = 0;
                self.state.reveal = true;
                let _ = self
                    .tmux
                    .run(&["set-option", "-g", SORT_OPTION, self.state.sort.label()]);
            }
            KeyCode::Char('a') => self.set_filter(Filter::Awaiting),
            KeyCode::Char('w') => self.set_filter(Filter::Working),
            KeyCode::Char('d') => self.set_filter(Filter::Done),
            KeyCode::Char('i') => self.set_filter(Filter::Idle),
            KeyCode::Char('r') => return Flow::Rescan,
            KeyCode::Char('q') => return Flow::Quit,
            KeyCode::Char(digit @ '0'..='9') => return self.jump_to_session(digit),
            _ => {}
        }
        Flow::Continue
    }
}

/// The pane the popup opened over: `RADAR_PANE` from the key binding, or the client's current pane.
fn target_pane(tmux: &Tmux) -> Option<String> {
    std::env::var("RADAR_PANE")
        .ok()
        .filter(|pane| crate::valid_pane_id(pane))
        .or_else(|| {
            tmux.output(&["display-message", "-p", "#{pane_id}"])
                .ok()
                .map(|pane| pane.trim().to_owned())
                .filter(|pane| crate::valid_pane_id(pane))
        })
}

pub fn run(config: &Config) -> Result<(), String> {
    let tmux = Tmux::new(config.tmux.clone());
    let outside = std::env::var_os("TMUX").is_none();
    let me = if outside { None } else { target_pane(&tmux) };
    let scanner = Scanner::spawn(config.clone(), tmux.clone(), me);
    let [sort, projects, new_session, zen, zoxide, view] = read_options(
        &tmux,
        [
            SORT_OPTION,
            PROJECTS_OPTION,
            NEW_SESSION_OPTION,
            ZEN_OPTION,
            ZOXIDE_OPTION,
            VIEW_OPTION,
        ],
    );
    let or = |value: String, default: &str| {
        if value.is_empty() {
            default.to_owned()
        } else {
            value
        }
    };
    let home = std::env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_default();
    let mut projects = projects::discover(&or(projects, DEFAULT_PROJECTS), &home);
    if zoxide != "off" && !projects.is_empty() {
        projects::by_frecency(&mut projects, &projects::zoxide_ranking());
    }
    let search_only = std::env::var("RADAR_SEARCH").is_ok_and(|value| value == "1");
    let mut app = App {
        projects,
        new_session: or(new_session, DEFAULT_NEW_SESSION),
        agent_order: Vec::new(),
        outside,
        attach: RefCell::new(None),
        palette: Palette::from_theme(&config.theme),
        tmux,
        snapshot: Snapshot::default(),
        state: ViewState {
            sort: Sort::parse(&sort),
            flat: view == "agents",
            focused: true,
            zen: zen != "off",
            search_only,
            ..ViewState::default()
        },
    };
    app.apply(scanner.first()?);
    if search_only {
        app.set_search(Some(String::new()));
    }
    let listener = Listener::bind(config);

    let mut terminal = ratatui::init();
    let started = Instant::now();
    let result = loop {
        app.state.frame = (started.elapsed().as_millis() / 100) as usize;
        let snapshot = &app.snapshot;
        let state = &mut app.state;
        let palette = &app.palette;
        if let Err(error) = terminal
            .draw(|frame| view::render(frame.area(), frame.buffer_mut(), snapshot, state, palette))
        {
            break Err(error.to_string());
        }
        let busy = app
            .snapshot
            .agents
            .iter()
            .any(|agent| agent.status == Status::Working);
        let timeout = Duration::from_millis(if busy { 100 } else { 250 });
        let mut flow = Flow::Continue;
        match event::poll(timeout) {
            Ok(true) => match event::read() {
                Ok(Event::Key(key)) => flow = app.key(key),
                Ok(Event::Resize(..)) => {}
                Ok(_) => {}
                Err(error) => break Err(error.to_string()),
            },
            Ok(false) => {}
            Err(error) => break Err(error.to_string()),
        }
        if matches!(flow, Flow::Quit) {
            break Ok(());
        }
        let woken = listener.as_ref().is_some_and(Listener::take);
        if matches!(flow, Flow::Rescan) || woken {
            scanner.rescan();
        }
        match scanner.latest() {
            Some(Ok(snapshot)) => app.apply(snapshot),
            Some(Err(error)) => break Err(error),
            None => {}
        }
    };
    ratatui::restore();
    drop(listener);
    result?;
    match app.attach.into_inner() {
        Some(target) => attach(&config.tmux, target),
        None => Ok(()),
    }
}

/// Replace this process with a tmux client attached to `target`.
fn attach(bin: &str, target: Target) -> Result<(), String> {
    use std::os::unix::process::CommandExt;
    let mut command = std::process::Command::new(bin);
    // `radar` turned exit-empty off to keep a server with no sessions alive while the search was open.
    command.args(["set-option", "-s", "exit-empty", "on", ";"]);
    match target {
        Target::Session(name) => command.args(["attach-session", "-t", &format!("={name}")]),
        Target::Pane(pane) => command.args([
            "select-window",
            "-t",
            &pane,
            ";",
            "select-pane",
            "-t",
            &pane,
            ";",
            "attach-session",
            "-t",
            &pane,
        ]),
    };
    Err(format!("cannot run {bin}: {}", command.exec()))
}

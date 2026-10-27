use super::git;
use super::model::{self, Filter, Snapshot, Sort, PANE_INFO_FORMAT};
use super::poke::Listener;
use super::preview::Previewer;
use super::projects::{self, Project};
use super::view::{self, Expand, Item, Palette, ViewState};
use crate::{epoch_now, rows, Config, RowMode, Status, Tmux};
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

const RESCAN: Duration = Duration::from_secs(2);
/// A working agent's output moves, so the preview captures its pane again this often.
const PREVIEW_REFRESH: Duration = Duration::from_secs(1);
const SORT_OPTION: &str = "@agent-radar-sidebar-sort";
const EXPAND_OPTION: &str = "@agent-radar-sidebar-expand";
const ZEN_OPTION: &str = "@agent-radar-sidebar-zen";
const PREVIEW_OPTION: &str = "@agent-radar-sidebar-preview";
/// The item to select when the panel opens again after a preview toggle.
const SELECT_OPTION: &str = "@agent-radar-sidebar-select";
/// The `display-popup` arguments that open the panel, set by agent-radar.tmux.
const OPEN_OPTION: &str = "@agent-radar-sidebar-open";
const WIDTH_OPTION: &str = "@agent-radar-sidebar-width";
const DEFAULT_WIDTH: u16 = 60;
const PROJECTS_OPTION: &str = "@agent-radar-projects";
const NEW_SESSION_OPTION: &str = "@agent-radar-new-session";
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
    /// The popup opened in search mode, so leaving search closes it.
    search_only: bool,
    /// Agent order, fixed while the panel is open so rows do not move under the cursor.
    agent_order: Vec<String>,
    /// The pane the popup opened over.
    me: Option<String>,
    /// The tmux client that shows the popup, to open it again at a new size.
    client: String,
    /// The `display-popup` arguments that open the panel; empty when unknown.
    open_command: String,
    /// Captures the selected pane; started at the first capture, so it costs nothing while the preview is off.
    previewer: Option<Previewer>,
    /// The pane of the last capture request, and when it was made.
    preview_for: Option<String>,
    preview_at: Instant,
    /// A capture is on its way, so the loop polls faster.
    preview_pending: bool,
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
            let panes = tmux.output(&["list-panes", "-a", "-F", PANE_INFO_FORMAT])?;
            Ok((sessions, model::parse_pane_info(&panes)))
        });
        let rows = rows
            .join()
            .unwrap_or_else(|_| Err("the scan thread failed".to_owned()));
        (rows, lists.map_err(|error| error.to_string()))
    });
    let (rows, (sessions, panes)) = (rows?, lists?);
    Ok(model::build(
        &rows,
        &sessions,
        &panes,
        me,
        config.now,
        |path| git::branch(std::path::Path::new(path)),
    ))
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
    /// Closes the popup and runs these tmux arguments, which open it again.
    Reopen(Vec<String>),
}

/// The item as text for `@agent-radar-sidebar-select`.
fn encode(item: Option<&Item>) -> String {
    match item {
        Some(Item::Agent(pane)) => format!("agent:{pane}"),
        Some(Item::Session(name)) => format!("session:{name}"),
        Some(Item::Others) => "others".to_owned(),
        Some(Item::Project(_)) | None => String::new(),
    }
}

fn decode(text: &str) -> Option<Item> {
    if text == "others" {
        return Some(Item::Others);
    }
    if let Some(pane) = text.strip_prefix("agent:") {
        return crate::valid_pane_id(pane).then(|| Item::Agent(pane.to_owned()));
    }
    text.strip_prefix("session:")
        .filter(|name| !name.is_empty())
        .map(|name| Item::Session(name.to_owned()))
}

/// A tmux client name such as `/dev/ttys003`, safe to put in a tmux command.
fn valid_client(client: &str) -> bool {
    !client.is_empty()
        && client
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '.' | '_' | '-'))
}

/// The list width inside the popup border: `@agent-radar-sidebar-width` in columns or percent of the client.
fn list_width(width: &str, client_width: &str) -> u16 {
    let columns = match width.strip_suffix('%') {
        Some(percent) => percent
            .parse::<u32>()
            .ok()
            .zip(client_width.parse::<u32>().ok())
            .map(|(percent, client)| (client * percent / 100).min(u32::from(u16::MAX)) as u16),
        None => width.parse().ok(),
    };
    columns.unwrap_or(DEFAULT_WIDTH).saturating_sub(2)
}

impl App {
    fn apply(&mut self, snapshot: Snapshot) {
        self.snapshot = snapshot;
        self.agent_order = self.snapshot.keep_agent_order(&self.agent_order);
        self.state.session_order = self.snapshot.keep_session_order(&self.state.session_order);
        self.snapshot.projects.clone_from(&self.projects);
        self.keep_selection();
    }

    /// Drops a selection whose item vanished, and seeds one when focus arrives.
    fn keep_selection(&mut self) {
        let items = view::items(&self.snapshot, &self.state);
        if self
            .state
            .selected
            .as_ref()
            .is_some_and(|item| !items.contains(item))
        {
            self.state.selected = None;
        }
        if self.state.selected.is_none() && self.state.focused {
            self.state.selected = self
                .snapshot
                .focused_agent()
                .filter(|agent| self.state.filter.matches(agent.status))
                .map(|agent| Item::Agent(agent.pane_id.clone()))
                .filter(|item| items.contains(item))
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

    fn set_expand(&mut self, expand: Expand) {
        self.state.expand = expand;
        self.state.reveal = true;
        self.keep_selection();
        let _ = self
            .tmux
            .run(&["set-option", "-g", EXPAND_OPTION, expand.label()]);
    }

    fn toggle_zen(&mut self) {
        self.state.zen = !self.state.zen;
        self.state.reveal = true;
        let value = if self.state.zen { "on" } else { "off" };
        let _ = self.tmux.run(&["set-option", "-g", ZEN_OPTION, value]);
    }

    /// Turns the preview on or off. The popup cannot change its size, so when it can, the panel closes and opens
    /// again at the new size with the same selection. Otherwise the change applies here and the next time.
    fn toggle_preview(&mut self) -> Flow {
        let on = self.state.preview.is_none();
        self.state.preview = on.then(Vec::new);
        self.preview_for = None;
        let value = if on { "on" } else { "off" };
        if self.open_command.is_empty() || !valid_client(&self.client) {
            let _ = self.tmux.run(&["set-option", "-g", PREVIEW_OPTION, value]);
            return Flow::Continue;
        }
        let client = &self.client;
        let mut args = vec![
            "set-option".to_owned(),
            "-g".to_owned(),
            PREVIEW_OPTION.to_owned(),
            value.to_owned(),
            ";".to_owned(),
            "set-option".to_owned(),
            "-g".to_owned(),
            SELECT_OPTION.to_owned(),
            encode(self.state.selected.as_ref()),
            ";".to_owned(),
            "run-shell".to_owned(),
            "-b".to_owned(),
        ];
        if let Some(me) = &self.me {
            args.extend(["-t".to_owned(), me.clone()]);
        }
        // -C expands the stored arguments in tmux, so the new popup gets the size for the new option value.
        args.extend([
            "-C".to_owned(),
            format!(
                "display-popup -C -c {client} ; \
                 display-popup -c {client} -e AGENT_RADAR_REOPEN=1 #{{E:{OPEN_OPTION}}}"
            ),
        ]);
        Flow::Reopen(args)
    }

    /// The pane the preview shows: the selected agent, or the active pane of the selected session.
    fn preview_target(&self) -> Option<String> {
        match self.state.selected.as_ref()? {
            Item::Agent(pane) => Some(pane.clone()),
            Item::Session(name) => self
                .snapshot
                .sessions
                .iter()
                .find(|session| &session.name == name)
                .and_then(|session| session.active_pane.clone()),
            Item::Project(_) | Item::Others => None,
        }
    }

    /// Takes a finished capture and asks for a new one when the selection changed, when `force` is set, or
    /// when the last one is old. Does nothing while the preview is off.
    fn refresh_preview(&mut self, force: bool) {
        if self.state.preview.is_none() {
            return;
        }
        let target = self.preview_target();
        if let Some((pane, lines)) = self.previewer.as_ref().and_then(Previewer::latest) {
            if target.as_ref() == Some(&pane) {
                self.state.preview = Some(lines);
                self.preview_pending = false;
            }
        }
        let Some(target) = target else {
            self.state.preview = Some(Vec::new());
            self.preview_for = None;
            self.preview_pending = false;
            return;
        };
        let moved = self.preview_for.as_ref() != Some(&target);
        if moved {
            self.state.preview = Some(Vec::new());
        }
        if moved || force || self.preview_at.elapsed() >= PREVIEW_REFRESH {
            let tmux = &self.tmux;
            self.previewer
                .get_or_insert_with(|| Previewer::spawn(tmux.clone()))
                .request(&target);
            self.preview_for = Some(target);
            self.preview_at = Instant::now();
            self.preview_pending = true;
        }
    }

    fn activate(&self) {
        let _ = match &self.state.selected {
            Some(Item::Agent(pane)) => self.tmux.run(&[
                "switch-client",
                "-t",
                pane,
                ";",
                "select-window",
                "-t",
                pane,
                ";",
                "select-pane",
                "-t",
                pane,
            ]),
            Some(Item::Session(name)) => {
                self.tmux.run(&["switch-client", "-t", &format!("={name}")])
            }
            Some(Item::Project(dir)) => self.open_project(dir),
            Some(Item::Others) | None => Ok(()),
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
        self.tmux
            .run(&["switch-client", "-t", &format!("={}", project.session)])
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
        self.state.selected = if empty && self.state.agent_search {
            self.snapshot
                .focused_agent()
                .map(|agent| Item::Agent(agent.pane_id.clone()))
                .filter(|item| items.contains(item))
                .or_else(|| items.first().cloned())
        } else if empty {
            // An empty query starts on the current session, as a switcher does.
            self.snapshot
                .current_session()
                .map(|session| Item::Session(session.name.clone()))
                .filter(|item| items.contains(item))
                .or_else(|| items.first().cloned())
        } else {
            items.first().cloned()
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
                KeyCode::Char('n' | 'j') => self.step(1),
                KeyCode::Char('p' | 'k') => self.step(-1),
                KeyCode::Char('u') => self.set_search(Some(String::new())),
                KeyCode::Char('w') => {
                    let trimmed = query.trim_end();
                    let cut = trimmed.rfind(' ').map_or(0, |index| index + 1);
                    self.set_search(Some(trimmed[..cut].to_owned()));
                }
                KeyCode::Char('x') if !self.state.agent_search => {
                    if let Some(Item::Session(name)) = &self.state.selected {
                        let _ = self.tmux.run(&["kill-session", "-t", &format!("={name}")]);
                        return Flow::Rescan;
                    }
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
            KeyCode::Tab if !self.state.agent_search => {
                self.state.search_agents = self.state.search_agents.next();
                self.keep_selection();
            }
            KeyCode::Enter if self.state.selected.is_some() => {
                self.activate();
                return Flow::Quit;
            }
            KeyCode::Esc if self.search_only => return Flow::Quit,
            KeyCode::Esc => self.leave_search(),
            KeyCode::Backspace if query.is_empty() && !self.search_only => self.leave_search(),
            KeyCode::Backspace => {
                let mut query = query;
                query.pop();
                self.set_search(Some(query));
            }
            KeyCode::Char('?') if query.is_empty() && !self.state.agent_search => self.toggle_zen(),
            // On an empty query, 1–9 and 0 jump to a session, as M-1…M-9 do.
            KeyCode::Char(digit @ '0'..='9') if query.is_empty() && !self.state.agent_search => {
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
        self.state.agent_search = false;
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
                let _ = self
                    .tmux
                    .run(&["switch-client", "-t", &format!("={}", session.name)]);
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
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            return match key.code {
                KeyCode::Char('c') => Flow::Quit,
                _ => Flow::Continue,
            };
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
                self.state.agent_search = true;
                self.set_search(Some(String::new()));
            }
            KeyCode::Char('?') => self.toggle_zen(),
            KeyCode::Char('p') => return self.toggle_preview(),
            KeyCode::Char('j') | KeyCode::Down => self.step(1),
            KeyCode::Char('k') | KeyCode::Up => self.step(-1),
            KeyCode::Char('g') | KeyCode::Home => self.step(isize::MIN / 2),
            KeyCode::Char('G') | KeyCode::End => self.step(isize::MAX / 2),
            KeyCode::Tab | KeyCode::Char('o') => self.set_expand(self.state.expand.next()),
            KeyCode::BackTab | KeyCode::Char('O') => {
                self.set_expand(self.state.expand.previous());
            }
            KeyCode::Enter | KeyCode::Char('l') if self.state.selected == Some(Item::Others) => {
                let expand = if self.state.expand == Expand::Summary {
                    Expand::Sessions
                } else {
                    Expand::Summary
                };
                self.set_expand(expand);
            }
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

/// The pane the popup opened over: `AGENT_RADAR_PANE` from the key binding, or the client's current pane.
fn target_pane(tmux: &Tmux) -> Option<String> {
    std::env::var("AGENT_RADAR_PANE")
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
    let me = target_pane(&tmux);
    let scanner = Scanner::spawn(config.clone(), tmux.clone(), me.clone());
    let [sort, expand, projects, new_session, zen, preview, select, open_command, width, client_width, client] =
        read_options(
            &tmux,
            [
                SORT_OPTION,
                EXPAND_OPTION,
                PROJECTS_OPTION,
                NEW_SESSION_OPTION,
                ZEN_OPTION,
                PREVIEW_OPTION,
                SELECT_OPTION,
                OPEN_OPTION,
                WIDTH_OPTION,
                "client_width",
                "client_name",
            ],
        );
    let client = std::env::var("AGENT_RADAR_CLIENT")
        .ok()
        .filter(|client| valid_client(client))
        .unwrap_or(client);
    let reopened = std::env::var("AGENT_RADAR_REOPEN").is_ok_and(|value| value == "1");
    if reopened {
        let _ = tmux.run(&["set-option", "-gu", SELECT_OPTION]);
    }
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
    let projects = projects::discover(&or(projects, DEFAULT_PROJECTS), &home);
    let search_only = std::env::var("AGENT_RADAR_SEARCH").is_ok_and(|value| value == "1");
    let mut app = App {
        projects,
        new_session: or(new_session, DEFAULT_NEW_SESSION),
        search_only,
        agent_order: Vec::new(),
        palette: Palette::from_theme(&config.theme),
        tmux,
        snapshot: Snapshot::default(),
        state: ViewState {
            sort: Sort::parse(&sort),
            expand: Expand::parse(&expand),
            focused: true,
            zen: zen != "off",
            preview: (preview == "on" && !search_only).then(Vec::new),
            list_width: list_width(&width, &client_width),
            ..ViewState::default()
        },
        me,
        client,
        open_command,
        previewer: None,
        preview_for: None,
        preview_at: Instant::now(),
        preview_pending: false,
    };
    app.apply(scanner.first()?);
    if let Some(item) = decode(&select).filter(|_| reopened) {
        if view::items(&app.snapshot, &app.state).contains(&item) {
            app.select(item);
        }
    }
    app.refresh_preview(true);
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
        let timeout = Duration::from_millis(match (app.preview_pending, busy) {
            (true, _) => 30,
            (false, true) => 100,
            (false, false) => 250,
        });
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
        match flow {
            Flow::Quit => break Ok(None),
            Flow::Reopen(args) => break Ok(Some(args)),
            Flow::Continue | Flow::Rescan => {}
        }
        let woken = listener.as_ref().is_some_and(Listener::take);
        let rescan = matches!(flow, Flow::Rescan);
        if rescan || woken {
            scanner.rescan();
        }
        let applied = match scanner.latest() {
            Some(Ok(snapshot)) => {
                app.apply(snapshot);
                true
            }
            Some(Err(error)) => break Err(error),
            None => false,
        };
        app.refresh_preview(applied || woken || rescan);
    };
    ratatui::restore();
    drop(listener);
    // The reopen closes this popup, so it runs after the terminal is restored.
    if let Some(args) = result? {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let _ = app.tmux.run(&args);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;

    /// A fake tmux that appends its arguments to `calls` in a new folder.
    fn fake_tmux(label: &str) -> (PathBuf, Tmux) {
        let dir =
            std::env::temp_dir().join(format!("agent-radar-app-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let bin = dir.join("tmux");
        std::fs::write(
            &bin,
            format!(
                "#!/bin/sh\necho \"$*\" >> '{}'\n",
                dir.join("calls").display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        (dir, Tmux::new(bin.display().to_string()))
    }

    fn app(tmux: Tmux) -> App {
        App {
            tmux,
            snapshot: Snapshot::default(),
            state: ViewState {
                selected: Some(Item::Agent("%3".into())),
                ..ViewState::default()
            },
            palette: Palette::from_theme(&Default::default()),
            projects: Vec::new(),
            new_session: String::new(),
            search_only: false,
            agent_order: Vec::new(),
            me: Some("%1".into()),
            client: String::new(),
            open_command: String::new(),
            previewer: None,
            preview_for: None,
            preview_at: Instant::now(),
            preview_pending: false,
        }
    }

    fn calls(dir: &std::path::Path) -> String {
        std::fs::read_to_string(dir.join("calls")).unwrap_or_default()
    }

    #[test]
    fn the_preview_captures_nothing_while_it_is_off() {
        let (dir, tmux) = fake_tmux("off");
        let mut app = app(tmux);
        app.refresh_preview(true);
        app.preview_at = Instant::now() - PREVIEW_REFRESH * 2;
        app.refresh_preview(false);
        assert!(app.previewer.is_none());
        assert!(!app.preview_pending);
        assert_eq!(calls(&dir), "");

        app.state.preview = Some(Vec::new());
        app.refresh_preview(false);
        assert!(app.previewer.is_some());
        assert_eq!(app.preview_for.as_deref(), Some("%3"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn toggling_the_preview_keeps_the_option() {
        let (dir, tmux) = fake_tmux("toggle");
        let mut app = app(tmux);
        assert!(matches!(app.toggle_preview(), Flow::Continue));
        assert!(app.state.preview.is_some());
        assert!(matches!(app.toggle_preview(), Flow::Continue));
        assert!(app.state.preview.is_none());
        assert_eq!(
            calls(&dir),
            "set-option -g @agent-radar-sidebar-preview on\n\
             set-option -g @agent-radar-sidebar-preview off\n"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn toggling_the_preview_reopens_the_panel_with_the_same_selection() {
        let (dir, tmux) = fake_tmux("reopen");
        let mut app = app(tmux);
        app.client = "/dev/ttys001".into();
        app.open_command = "-E 'agent-radar sidebar'".into();
        let Flow::Reopen(args) = app.toggle_preview() else {
            panic!("the panel does not reopen");
        };
        assert_eq!(
            args[..10],
            [
                "set-option",
                "-g",
                PREVIEW_OPTION,
                "on",
                ";",
                "set-option",
                "-g",
                SELECT_OPTION,
                "agent:%3",
                ";"
            ]
        );
        assert_eq!(args[10..14], ["run-shell", "-b", "-t", "%1"]);
        assert_eq!(
            args[15],
            "display-popup -C -c /dev/ttys001 ; display-popup -c /dev/ttys001 \
             -e AGENT_RADAR_REOPEN=1 #{E:@agent-radar-sidebar-open}"
        );
        // The caller runs the arguments after it restores the terminal.
        assert_eq!(calls(&dir), "");

        app.client = "/dev/tty; kill-server".into();
        assert!(matches!(app.toggle_preview(), Flow::Continue));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn selections_survive_the_reopen() {
        for item in [
            Item::Agent("%12".into()),
            Item::Session("api work".into()),
            Item::Others,
        ] {
            assert_eq!(decode(&encode(Some(&item))), Some(item));
        }
        assert_eq!(decode(""), None);
        assert_eq!(decode("agent:12"), None);
    }

    #[test]
    fn the_list_width_follows_the_sidebar_width() {
        assert_eq!(list_width("", "200"), 58);
        assert_eq!(list_width("40", "200"), 38);
        assert_eq!(list_width("30%", "200"), 58);
        assert_eq!(list_width("30%", ""), 58);
    }
}

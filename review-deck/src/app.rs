//! App state, key handling, and background jobs. Only this module changes GitHub, and only after a confirm.

use crate::agent::{self, AgentResult};
use crate::config::Config;
use crate::gh::{self, Found};
use crate::prompts;
use crate::store::{
    apply_agent_json, apply_poll, extract_json, mark_posted, merge_threads, pr_key, short,
    strip_json, Decision, Group, Kind, Pr, PrInfo, Role, Status, Store, Thread,
};
use crate::worktree;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::thread;
use std::time::{Duration, Instant};

pub enum Msg {
    Progress(String, String),
    AgentDone {
        key: String,
        kind: Kind,
        label: String,
        result: AgentResult,
        finding: Option<u32>,
        prev: Status,
    },
    Polled(Result<Poll, String>),
    Checked {
        key: String,
        action: Action,
        result: Result<PrInfo, String>,
    },
    Worktree {
        key: String,
        diff: bool,
        result: Result<(PathBuf, String), String>,
    },
    Removed {
        key: String,
        result: Result<(), String>,
    },
    Done {
        key: String,
        action: Action,
        head: String,
        result: Result<String, String>,
    },
    /// Fresh threads; `done` names the GitHub action that ran before the fetch.
    Threads {
        key: String,
        result: Result<Vec<Thread>, String>,
        done: Option<String>,
    },
}

/// One row of the inbox: a group header or a PR.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum MainRow {
    Group {
        group: Group,
        count: usize,
        open: bool,
    },
    Pr(String),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    Post,
    Approve,
}

pub struct Poll {
    found: Vec<Found>,
    infos: Vec<(String, PrInfo, usize)>,
    errors: Vec<String>,
}

pub enum Confirm {
    Post {
        key: String,
        head: String,
    },
    Approve {
        key: String,
        head: String,
    },
    Untrack(String),
    Reply {
        key: String,
        id: String,
    },
    Resolve {
        key: String,
        id: String,
        resolve: bool,
    },
    Quit,
}

pub enum Modal {
    Confirm {
        title: String,
        body: String,
        action: Confirm,
        scroll: u16,
    },
    AddPr {
        text: String,
    },
    Help,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Pane {
    Overview,
    Findings,
    /// The last card: the comments to post, and approve.
    Submit,
    Threads,
}

/// The tab of the finding card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Section {
    Problem,
    Explanation,
}

#[derive(Clone, PartialEq, Eq)]
pub enum View {
    Main,
    Pr(String),
}

pub enum EditorJob {
    Draft { key: String, index: usize },
    Chat { key: String },
    Reply { key: String, id: String },
    Approve { key: String },
}

enum PromptSpec {
    Text(String),
    Rereview,
}

pub struct Toast {
    pub text: String,
    pub error: bool,
    pub at: Instant,
}

pub struct App {
    pub cfg: Config,
    clones: BTreeMap<String, PathBuf>,
    removing: Vec<String>,
    pub store: Store,
    pub busy: HashMap<String, String>,
    tx: Sender<Msg>,
    pub view: View,
    pub main_sel: usize,
    /// Inbox groups that show only their header.
    pub collapsed: BTreeSet<Group>,
    pub filter: String,
    pub filter_input: bool,
    /// Diff excerpts for findings, by "key|finding id|path:line".
    hunks: RefCell<HashMap<String, String>>,
    /// Scroll offsets of the sections in the detail text, from the last render.
    pub sections: RefCell<Vec<u16>>,
    /// The largest useful scroll of the detail text, from the last render.
    pub max_scroll: Cell<u16>,
    /// The file and line for the next CodeDiff window; `None` shows the full PR.
    diff_path: Option<(String, u32)>,
    pub pane: Pane,
    pub section: Section,
    pub f_sel: usize,
    pub d_sel: usize,
    pub t_sel: usize,
    /// PRs whose threads are being fetched.
    pub fetching: Vec<String>,
    pub scroll: u16,
    pub transcript: bool,
    pub chat: String,
    pub chat_focus: bool,
    pub modal: Option<Modal>,
    pub toast: Option<Toast>,
    pub polling: bool,
    last_poll: Option<Instant>,
    pub last_poll_label: String,
    pub editor: Option<EditorJob>,
    pub quit: bool,
    pub bell: bool,
    pub tick: usize,
}

/// A Lua command that runs the Ex `command` when CodeDiff is loaded. Plugins can load after `-c` runs.
fn when_loaded(command: &str) -> String {
    format!(
        "lua local function go(n) if vim.fn.exists(':CodeDiff') == 2 then vim.cmd([==[{command}]==]) \
         elseif n > 0 then vim.defer_fn(function() go(n - 1) end, 50) end end go(100)"
    )
}

/// A Lua command that waits for the new side of the CodeDiff view to show `path`, then puts the cursor on `line`.
fn jump_to(path: &str, line: u32) -> String {
    format!(
        "lua local P, L = [==[/{path}]==], {line} \
         local function ends(w) return w and vim.api.nvim_win_is_valid(w) \
         and vim.api.nvim_buf_get_name(vim.api.nvim_win_get_buf(w)):sub(-#P) == P end \
         local function go(n) \
         local ok, s = pcall(function() return require('codediff.ui.lifecycle').get_session(vim.api.nvim_get_current_tabpage()) end) \
         local win = ok and s and s.modified_win or nil \
         if not ends(win) then win = nil for _, w in ipairs(vim.api.nvim_tabpage_list_wins(0)) do if ends(w) then win = w end end end \
         local buf = win and vim.api.nvim_win_get_buf(win) \
         if buf and vim.api.nvim_buf_line_count(buf) >= L then \
         vim.api.nvim_set_current_win(win) vim.api.nvim_win_set_cursor(win, {{L, 0}}) vim.cmd('normal! zz') \
         elseif n > 0 then vim.defer_fn(function() go(n - 1) end, 100) end end go(150)"
    )
}

const CONTEXT: u32 = 6;

/// Lines near `line` as a `diff` block: from the hunk that holds it, else from the file (unchanged code).
/// Each line is `<sign><number> │ <text>`, and the finding's line has `▶` after the number.
pub fn excerpt(diff: &str, source: &str, line: u32) -> String {
    let mut rows: Vec<(char, u32, String)> = Vec::new();
    let (mut old, mut new, mut best) = (0u32, 0u32, (u32::MAX, 0usize, 0usize));
    let mut hunk_start = 0;
    for raw in diff.lines() {
        if let Some(rest) = raw.strip_prefix("@@ ") {
            let num = |tag: char| -> u32 {
                rest.split_whitespace()
                    .find_map(|w| w.strip_prefix(tag))
                    .and_then(|w| w.split(',').next()?.parse().ok())
                    .unwrap_or(0)
            };
            (old, new) = (num('-'), num('+'));
            hunk_start = rows.len();
            continue;
        }
        if new == 0 || raw.starts_with("\\") {
            continue;
        }
        let (sign, text) = raw.split_at(raw.len().min(1));
        let sign = sign.chars().next().unwrap_or(' ');
        let number = if sign == '-' { old } else { new };
        if sign != '+' && sign != '-' && sign != ' ' {
            continue;
        }
        let distance = if sign == '-' {
            u32::MAX - 1
        } else {
            new.abs_diff(line)
        };
        if distance < best.0 {
            best = (distance, rows.len(), hunk_start);
        }
        rows.push((sign, number, text.replace('\t', "    ")));
        match sign {
            '-' => old += 1,
            '+' => new += 1,
            _ => (old, new) = (old + 1, new + 1),
        }
    }
    let mut out = String::new();
    if best.0 <= CONTEXT * 2 {
        let at = best.1;
        let from = at.saturating_sub(CONTEXT as usize).max(best.2);
        let to = (at + CONTEXT as usize + 1).min(rows.len());
        for (i, (sign, number, text)) in rows[from..to].iter().enumerate() {
            let mark = if from + i == at { '▶' } else { ' ' };
            out.push_str(&format!("{sign}{number:>5}{mark}│ {text}\n"));
        }
    } else {
        let lines: Vec<&str> = source.lines().collect();
        if line == 0 || line as usize > lines.len() {
            return String::new();
        }
        let from = line.saturating_sub(CONTEXT).max(1);
        let to = (line + CONTEXT).min(lines.len() as u32);
        out.push_str("@ unchanged in this PR\n");
        for n in from..=to {
            let mark = if n == line { '▶' } else { ' ' };
            out.push_str(&format!(
                " {n:>5}{mark}│ {}\n",
                lines[n as usize - 1].replace('\t', "    ")
            ));
        }
    }
    format!("```diff\n{out}```")
}

fn trunc(s: &str, max: usize) -> String {
    let one_line = s.trim().replace('\n', " ");
    if one_line.chars().count() <= max {
        return one_line;
    }
    one_line
        .chars()
        .take(max.saturating_sub(1))
        .collect::<String>()
        + "…"
}

impl App {
    pub fn new(cfg: Config, store: Store, tx: Sender<Msg>) -> Self {
        App {
            clones: cfg.clones(),
            removing: Vec::new(),
            cfg,
            store,
            busy: HashMap::new(),
            tx,
            view: View::Main,
            main_sel: 0,
            collapsed: BTreeSet::from([Group::New, Group::Done]),
            filter: String::new(),
            filter_input: false,
            hunks: RefCell::new(HashMap::new()),
            diff_path: None,
            max_scroll: Cell::new(u16::MAX),
            sections: RefCell::new(Vec::new()),
            pane: Pane::Findings,
            section: Section::Problem,
            f_sel: 0,
            d_sel: 0,
            t_sel: 0,
            fetching: Vec::new(),
            scroll: 0,
            transcript: false,
            chat: String::new(),
            chat_focus: false,
            modal: None,
            toast: None,
            polling: false,
            last_poll: None,
            last_poll_label: "never".into(),
            editor: None,
            quit: false,
            bell: false,
            tick: 0,
        }
    }

    pub fn notify(&mut self, text: impl Into<String>, error: bool) {
        self.toast = Some(Toast {
            text: text.into(),
            error,
            at: Instant::now(),
        });
    }

    /// The base for diffs: the PR's base branch on origin, else `base_branch` from config.
    pub fn base(&self, pr: &Pr) -> String {
        if pr.base_ref.is_empty() {
            self.cfg.base_branch.clone()
        } else {
            format!("origin/{}", pr.base_ref)
        }
    }

    /// The local clone for `owner/repo`. Scan `code_dir` again when the repo is not known.
    fn clone_of(&mut self, repo: &str) -> Option<PathBuf> {
        let repo = repo.to_lowercase();
        if !self.clones.contains_key(&repo) {
            self.clones = self.cfg.clones();
        }
        self.clones.get(&repo).cloned()
    }

    fn worktree_of(&self, pr: &Pr) -> PathBuf {
        worktree::path(&self.cfg.worktree_root, &pr.repo, pr.number)
    }

    fn no_clone(&mut self, repo: &str) {
        let text = format!(
            "No clone of {repo} in {}; clone it there or add it to [repos]",
            self.cfg.code_dir.display()
        );
        self.notify(text, true);
    }

    fn save(&mut self) {
        if let Err(e) = self.store.save() {
            self.notify(format!("Cannot save state: {e}"), true);
        }
    }

    pub fn current_pr(&self) -> Option<&Pr> {
        match &self.view {
            View::Pr(key) => self.store.prs.get(key),
            View::Main => None,
        }
    }

    /// True when the PR view shows the submit card.
    pub fn submit_mode(&self, _pr: &Pr) -> bool {
        self.pane == Pane::Submit
    }

    /// The overview shows when you select it and it exists, or while the agent writes it.
    pub fn overview_mode(&self, pr: &Pr) -> bool {
        self.pane == Pane::Overview && (!pr.overview.is_empty() || self.busy.contains_key(&pr.key))
    }

    /// The threads step shows when you select it.
    pub fn threads_mode(&self, _pr: &Pr) -> bool {
        self.pane == Pane::Threads
    }

    /// Keys of the PRs that match the `/` filter.
    pub fn matching_keys(&self) -> Vec<String> {
        let words: Vec<String> = self
            .filter
            .to_lowercase()
            .split_whitespace()
            .map(String::from)
            .collect();
        self.store
            .sorted_keys()
            .into_iter()
            .filter(|k| {
                let Some(pr) = self.store.prs.get(k) else {
                    return false;
                };
                let text = format!(
                    "{} #{} {} {} {}",
                    pr.title,
                    pr.number,
                    pr.repo,
                    pr.author,
                    pr.status.label()
                )
                .to_lowercase();
                words.iter().all(|w| text.contains(w.as_str()))
            })
            .collect()
    }

    /// The inbox rows: each group that has PRs, then its PRs unless it is collapsed. A filter opens all groups.
    pub fn main_rows(&self) -> Vec<MainRow> {
        let keys = self.matching_keys();
        let mut rows = Vec::new();
        for group in Group::ALL {
            let in_group: Vec<&String> = keys
                .iter()
                .filter(|k| {
                    self.store
                        .prs
                        .get(*k)
                        .is_some_and(|pr| self.group_of(pr) == group)
                })
                .collect();
            if in_group.is_empty() {
                continue;
            }
            let open = !self.filter.is_empty() || !self.collapsed.contains(&group);
            rows.push(MainRow::Group {
                group,
                count: in_group.len(),
                open,
            });
            if open {
                rows.extend(in_group.into_iter().map(|k| MainRow::Pr(k.clone())));
            }
        }
        rows
    }

    /// The group of a PR. A PR that the agent works on needs you soon, so it goes to the top.
    pub fn group_of(&self, pr: &Pr) -> Group {
        if self.busy.contains_key(&pr.key) {
            Group::NeedsYou
        } else {
            pr.status.group()
        }
    }

    fn main_key_at_cursor(&self) -> Option<String> {
        match self.main_rows().get(self.main_sel) {
            Some(MainRow::Pr(key)) => Some(key.clone()),
            _ => None,
        }
    }

    /// Keep cursors inside their lists.
    pub fn clamp(&mut self) {
        let fit = |sel: &mut usize, len: usize| *sel = (*sel).min(len.saturating_sub(1));
        let visible = self.main_rows().len();
        fit(&mut self.main_sel, visible);
        let (nf, nd, nt) = self
            .current_pr()
            .map(|pr| (pr.findings.len(), pr.drafts.len(), pr.threads.len()))
            .unwrap_or((0, 0, 0));
        fit(&mut self.f_sel, nf);
        fit(&mut self.d_sel, nd);
        fit(&mut self.t_sel, nt);
        self.scroll = self.scroll.min(self.max_scroll.get());
        if let View::Pr(key) = &self.view {
            if !self.store.prs.contains_key(key) {
                self.view = View::Main;
            }
        }
    }

    pub fn tick(&mut self) {
        self.tick = self.tick.wrapping_add(1);
        let every = Duration::from_secs(self.cfg.poll_minutes * 60);
        if !self.polling && self.last_poll.map_or(true, |t| t.elapsed() >= every) {
            self.poll();
        }
    }

    // ---------- GitHub polling ----------

    pub fn poll(&mut self) {
        if self.polling {
            return;
        }
        self.polling = true;
        let tracked: Vec<(String, String, u64, String)> = self
            .store
            .prs
            .values()
            .filter(|pr| !pr.status.done() && !self.busy.contains_key(&pr.key))
            .map(|pr| {
                let since = if pr.status == Status::Posted {
                    pr.posted_at.clone()
                } else {
                    String::new()
                };
                (pr.key.clone(), pr.repo.clone(), pr.number, since)
            })
            .collect();
        let (tx, teams, ignore) = (
            self.tx.clone(),
            self.cfg.team_requests,
            self.cfg.ignore.clone(),
        );
        thread::spawn(move || {
            let result = (|| {
                let login = gh::me()?;
                let mut found = gh::review_requested(teams)?;
                found.retain(|f| !ignore.skips(&f.repo, &f.author));
                let mut targets = tracked;
                for f in &found {
                    let key = pr_key(&f.repo, f.number);
                    if !targets.iter().any(|t| t.0 == key) {
                        targets.push((key, f.repo.clone(), f.number, String::new()));
                    }
                }
                let (mut infos, mut errors) = (Vec::new(), Vec::new());
                for (key, repo, number, since) in targets {
                    match gh::pr_info(&repo, number) {
                        Ok(info) => {
                            let replies =
                                gh::activity_since(&repo, number, &since, &login).map(|a| a.len());
                            infos.push((
                                key,
                                info,
                                replies.unwrap_or_else(|e| {
                                    errors.push(format!("#{number}: {e}"));
                                    0
                                }),
                            ));
                        }
                        Err(e) => errors.push(format!("#{number}: {e}")),
                    }
                }
                Ok(Poll {
                    found,
                    infos,
                    errors,
                })
            })();
            let _ = tx.send(Msg::Polled(result));
        });
    }

    fn on_polled(&mut self, result: Result<Poll, String>) {
        self.polling = false;
        self.last_poll = Some(Instant::now());
        self.last_poll_label = chrono::Local::now().format("%H:%M").to_string();
        let poll = match result {
            Ok(poll) => poll,
            Err(e) => return self.notify(format!("GitHub poll failed: {}", trunc(&e, 120)), true),
        };
        let mut notices = Vec::new();
        let requested: HashSet<String> = poll
            .found
            .iter()
            .map(|f| pr_key(&f.repo, f.number))
            .collect();
        let stale: Vec<Pr> = self
            .store
            .prs
            .values()
            .filter(|pr| {
                pr.untouched() && !requested.contains(&pr.key) && !self.busy.contains_key(&pr.key)
            })
            .cloned()
            .collect();
        for pr in &stale {
            self.remove_worktree(pr);
            self.store.prs.remove(&pr.key);
        }
        for f in poll.found {
            let prev = self
                .store
                .prs
                .get(&pr_key(&f.repo, f.number))
                .map(|pr| pr.status);
            let pr = self.store.upsert(&f.repo, f.number);
            pr.title = f.title;
            pr.author = f.author;
            pr.is_draft = f.is_draft;
            if !f.url.is_empty() {
                pr.url = f.url;
            }
            match prev {
                None => {
                    notices.push(format!("#{}: new review request", f.number));
                    pr.touch();
                }
                Some(s) if s == Status::Approved || s.done() => {
                    pr.status = Status::Updated;
                    pr.note = "your review was requested again".into();
                    notices.push(format!("#{}: review requested again", f.number));
                    pr.touch();
                }
                _ => {}
            }
        }
        for (key, info, replies) in poll.infos {
            if self.busy.contains_key(&key) {
                continue;
            }
            if let Some(pr) = self.store.prs.get_mut(&key) {
                if let Some(notice) = apply_poll(pr, &info, replies) {
                    pr.touch();
                    notices.push(format!("#{}: {notice}", pr.number));
                }
            }
        }
        self.save();
        self.clean_worktrees();
        if let Some(e) = poll.errors.first() {
            self.notify(format!("Poll warning: {}", trunc(e, 120)), true);
        }
        if !notices.is_empty() {
            self.bell = true;
            self.notify(notices.join(" · "), false);
        }
    }

    fn add_pr(&mut self, value: &str) {
        let value = value.trim().trim_end_matches('/');
        let parsed = if let Some(rest) = value.split("github.com/").nth(1) {
            let parts: Vec<&str> = rest.split('/').collect();
            match (parts.get(2), parts.get(3).and_then(|n| n.parse().ok())) {
                (Some(&"pull"), Some(n)) => Some((format!("{}/{}", parts[0], parts[1]), n)),
                _ => None,
            }
        } else {
            let n = value.trim_start_matches('#').parse().ok();
            let repo = self
                .main_key_at_cursor()
                .and_then(|k| self.store.prs.get(&k))
                .map(|pr| pr.repo.clone());
            n.zip(repo).map(|(n, repo)| (repo, n))
        };
        let Some((repo, number)) = parsed else {
            return self.notify(
                "Give a PR URL, or a number in the repo of the selected PR",
                true,
            );
        };
        let pr = self.store.upsert(&repo, number);
        pr.pinned = true;
        pr.touch();
        self.save();
        self.notify(format!("Tracking {repo}#{number}"), false);
        self.poll();
    }

    // ---------- agent turns ----------

    fn ensure_ready(&mut self, key: &str) -> Option<PathBuf> {
        let (repo, number) = self
            .store
            .prs
            .get(key)
            .map(|pr| (pr.repo.clone(), pr.number))?;
        let Some(clone) = self.clone_of(&repo) else {
            self.no_clone(&repo);
            return None;
        };
        if self.busy.contains_key(key) {
            self.notify("The agent is still working on this PR", true);
            return None;
        }
        if gh::pr_window_open(number) {
            self.notify(
                format!("The session is open in tmux window rd-{number}-*; close it first"),
                true,
            );
            return None;
        }
        if self.removing.iter().any(|k| k == key) {
            self.notify("The worktree is being removed; try again in a moment", true);
            return None;
        }
        Some(clone)
    }

    fn start_review(&mut self, key: &str) {
        let Some(pr) = self.store.prs.get(key) else {
            return;
        };
        let incremental = !pr.reviewed_sha.is_empty()
            && matches!(
                pr.status,
                Status::Posted
                    | Status::Updated
                    | Status::Replied
                    | Status::Ready
                    | Status::Approved
            );
        if incremental {
            self.agent_turn(
                key,
                Kind::Rereview,
                PromptSpec::Rereview,
                "Incremental re-review of the new changes",
                None,
            );
        } else {
            let prompt = prompts::review(pr, &self.base(pr), &self.store.lessons_for(&pr.repo));
            self.agent_turn(
                key,
                Kind::Review,
                PromptSpec::Text(prompt),
                "Run the full local review",
                None,
            );
        }
    }

    fn agent_turn(
        &mut self,
        key: &str,
        kind: Kind,
        spec: PromptSpec,
        label: &str,
        finding: Option<u32>,
    ) {
        let Some(clone) = self.ensure_ready(key) else {
            return;
        };
        let pr = &self.store.prs[key];
        let (base, model, wt) = (self.base(pr), self.cfg.model.clone(), self.worktree_of(pr));
        let update = matches!(kind, Kind::Review | Kind::Rereview);
        let pr = self
            .store
            .prs
            .get_mut(key)
            .expect("checked by ensure_ready");
        let prev = pr.status;
        if matches!(kind, Kind::Review | Kind::Rereview) {
            pr.status = Status::Reviewing;
        }
        pr.add_transcript(Role::You, label);
        let snapshot = pr.clone();
        let name = format!(
            "review-deck {}#{}",
            pr.repo.rsplit('/').next().unwrap_or(""),
            pr.number
        );
        self.busy.insert(key.to_string(), trunc(label, 60));
        self.save();
        let (tx, key, label) = (self.tx.clone(), key.to_string(), label.to_string());
        thread::spawn(move || {
            let _ = tx.send(Msg::Progress(key.clone(), "Preparing the worktree…".into()));
            if let Err(e) = worktree::sync(&clone, &wt, snapshot.number, &snapshot.base_ref, update)
            {
                let result = AgentResult {
                    error: format!("worktree: {e}"),
                    ..Default::default()
                };
                let _ = tx.send(Msg::AgentDone {
                    key,
                    kind,
                    label,
                    result,
                    finding,
                    prev,
                });
                return;
            }
            let path = wt;
            let prompt = match spec {
                PromptSpec::Text(prompt) => prompt,
                PromptSpec::Rereview => {
                    let since = if snapshot.posted_at.is_empty() {
                        snapshot
                            .verdict
                            .as_ref()
                            .map(|v| v.at.clone())
                            .unwrap_or_default()
                    } else {
                        snapshot.posted_at.clone()
                    };
                    let activity = gh::me()
                        .and_then(|login| {
                            gh::activity_since(&snapshot.repo, snapshot.number, &since, &login)
                        })
                        .unwrap_or_default();
                    prompts::rereview(&snapshot, &base, &activity)
                }
            };
            let cmd = agent::build_command(
                &prompt,
                &snapshot.session_id,
                snapshot.session_started,
                &path,
                &model,
                &name,
            );
            let progress_tx = tx.clone();
            let progress_key = key.clone();
            let result = agent::run_turn(&cmd, &path, |line| {
                let _ = progress_tx.send(Msg::Progress(progress_key.clone(), line));
            });
            let _ = tx.send(Msg::AgentDone {
                key,
                kind,
                label,
                result,
                finding,
                prev,
            });
        });
    }

    fn on_agent_done(
        &mut self,
        key: String,
        kind: Kind,
        label: String,
        result: AgentResult,
        finding: Option<u32>,
        prev: Status,
    ) {
        self.busy.remove(&key);
        let Some(pr) = self.store.prs.get_mut(&key) else {
            return;
        };
        pr.session_started |= result.messages > 0;
        let number = pr.number;
        let (text, error) = if !result.error.is_empty() && result.text.is_empty() {
            pr.status = prev;
            pr.note = format!("agent failed: {}", trunc(&result.error, 80));
            pr.add_transcript(Role::Error, &result.error);
            (format!("#{number}: agent failed"), true)
        } else {
            let data = extract_json(&result.text);
            if matches!(
                kind,
                Kind::Review | Kind::Rereview | Kind::Draft | Kind::Overview | Kind::Reply
            ) && data.is_none()
            {
                pr.status = prev;
                pr.note = "the agent reply had no review-deck-json block; ask it to resend".into();
            } else {
                if let Some(data) = &data {
                    apply_agent_json(pr, data, kind);
                }
                pr.note = match kind {
                    Kind::Rereview => pr
                        .verdict
                        .as_ref()
                        .map(|v| v.summary.clone())
                        .unwrap_or_default(),
                    _ => String::new(),
                };
            }
            let mut text = strip_json(&result.text);
            if text.is_empty() {
                text = "_(structured update only)_".into();
            }
            pr.add_transcript(Role::Agent, &text);
            if let Some(id) = finding {
                if let Some(f) = pr.findings.iter_mut().find(|f| f.id == id) {
                    f.explanation = text;
                }
            }
            (format!("#{number}: {} — done", trunc(&label, 50)), false)
        };
        pr.touch();
        self.save();
        self.bell = true;
        self.notify(text, error);
    }

    fn send_chat(&mut self, key: &str, message: &str) {
        let Some(pr) = self.store.prs.get(key) else {
            return;
        };
        let prompt = prompts::chat(pr, &self.base(pr), message);
        self.transcript = true;
        self.scroll = 0;
        self.agent_turn(key, Kind::Chat, PromptSpec::Text(prompt), message, None);
    }

    // ---------- GitHub actions: check, confirm, then act ----------

    fn check(&mut self, key: &str, action: Action) {
        let Some(pr) = self.store.prs.get(key) else {
            return;
        };
        let (repo, number) = (pr.repo.clone(), pr.number);
        self.notify("Checking the PR head on GitHub…", false);
        let (tx, key) = (self.tx.clone(), key.to_string());
        thread::spawn(move || {
            let result = gh::pr_info(&repo, number);
            let _ = tx.send(Msg::Checked {
                key,
                action,
                result,
            });
        });
    }

    fn on_checked(&mut self, key: String, action: Action, result: Result<PrInfo, String>) {
        let info = match result {
            Ok(ok) => ok,
            Err(e) => return self.notify(format!("GitHub check failed: {}", trunc(&e, 120)), true),
        };
        let Some(pr) = self.store.prs.get(&key) else {
            return;
        };
        let head = info.head.clone();
        match action {
            Action::Post => {
                if !pr.draft_sha.is_empty() && head != pr.draft_sha {
                    let text = format!(
                        "The PR head moved ({} → {}). Press d to re-draft so the line numbers match.",
                        short(&pr.draft_sha),
                        short(&head)
                    );
                    return self.notify(text, true);
                }
                let drafts: Vec<_> = pr.drafts.iter().filter(|d| d.include).collect();
                let body = drafts
                    .iter()
                    .map(|d| format!("[{}] {}:{}\n{}", d.priority.label(), d.path, d.line, d.body))
                    .collect::<Vec<_>>()
                    .join("\n\n────────\n\n");
                let title = format!(
                    "Post {} inline comment(s) to #{} as one COMMENT review?",
                    drafts.len(),
                    pr.number
                );
                let head = if pr.draft_sha.is_empty() {
                    head
                } else {
                    pr.draft_sha.clone()
                };
                self.modal = Some(Modal::Confirm {
                    title,
                    body,
                    action: Confirm::Post { key, head },
                    scroll: 0,
                });
            }
            Action::Approve => {
                if head != pr.reviewed_sha {
                    return self.notify(
                        "There are commits that the agent did not review. Press R first.",
                        true,
                    );
                }
                let drafts: Vec<_> = pr.drafts.iter().filter(|d| d.include).collect();
                if !drafts.is_empty() && !pr.draft_sha.is_empty() && head != pr.draft_sha {
                    let text = format!(
                        "The PR head moved ({} → {}). Press d to re-draft so the line numbers match.",
                        short(&pr.draft_sha),
                        short(&head)
                    );
                    return self.notify(text, true);
                }
                let mut body = format!("Body: {}", self.approve_body(pr));
                if !drafts.is_empty() {
                    body.push_str(&format!("\n\nWith {} inline comment(s):\n\n", drafts.len()));
                    body.push_str(
                        &drafts
                            .iter()
                            .map(|d| {
                                format!(
                                    "[{}] {}:{}\n{}",
                                    d.priority.label(),
                                    d.path,
                                    d.line,
                                    d.body
                                )
                            })
                            .collect::<Vec<_>>()
                            .join("\n\n────────\n\n"),
                    );
                }
                if let Some(v) = &pr.verdict {
                    body.push_str(&format!("\n\nVerdict: {}", v.summary));
                }
                let open = pr
                    .findings
                    .iter()
                    .filter(|f| {
                        f.severity != crate::store::Severity::Minor
                            && f.decision != Decision::Invalid
                    })
                    .count();
                if open > 0 {
                    body.push_str(&format!(
                        "\n\n⚠ {open} important finding(s) are not dropped."
                    ));
                }
                if pr.status != Status::Ready {
                    body.push_str(&format!(
                        "\n\n⚠ The status is '{}', not 'ready to approve'.",
                        pr.status.label()
                    ));
                }
                let title = match drafts.len() {
                    0 => format!("Approve #{} at {}?", pr.number, short(&head)),
                    n => format!(
                        "Approve #{} at {} with {n} comment(s), as one review?",
                        pr.number,
                        short(&head)
                    ),
                };
                self.modal = Some(Modal::Confirm {
                    title,
                    body,
                    action: Confirm::Approve { key, head },
                    scroll: 0,
                });
            }
        }
    }

    fn confirmed(&mut self, action: Confirm) {
        let (key, act, head) = match action {
            Confirm::Quit => return self.quit = true,
            Confirm::Untrack(key) => {
                if let Some(pr) = self.store.prs.remove(&key) {
                    self.remove_worktree(&pr);
                }
                self.view = View::Main;
                self.save();
                return self.notify(format!("Stopped tracking {key}"), false);
            }
            Confirm::Reply { key, id } => return self.thread_action(key, id, None),
            Confirm::Resolve { key, id, resolve } => {
                return self.thread_action(key, id, Some(resolve))
            }
            Confirm::Post { key, head } => (key, Action::Post, head),
            Confirm::Approve { key, head } => (key, Action::Approve, head),
        };
        let Some(pr) = self.store.prs.get(&key) else {
            return;
        };
        let (repo, number) = (pr.repo.clone(), pr.number);
        let drafts: Vec<_> = pr.drafts.iter().filter(|d| d.include).cloned().collect();
        let body = self.approve_body(pr);
        self.notify("Working on GitHub…", false);
        let tx = self.tx.clone();
        thread::spawn(move || {
            let result = match act {
                Action::Post => gh::post_review(&repo, number, &head, "COMMENT", "", &drafts),
                Action::Approve => gh::post_review(&repo, number, &head, "APPROVE", &body, &drafts),
            };
            let _ = tx.send(Msg::Done {
                key,
                action: act,
                head,
                result,
            });
        });
    }

    fn on_done(
        &mut self,
        key: String,
        action: Action,
        head: String,
        result: Result<String, String>,
    ) {
        let out = match result {
            Ok(out) => out,
            Err(e) => return self.notify(format!("{action:?} failed: {}", trunc(&e, 150)), true),
        };
        let Some(pr) = self.store.prs.get_mut(&key) else {
            return;
        };
        let text = if action == Action::Post {
            let count = pr.drafts.iter().filter(|d| d.include).count();
            if pr.reviewed_sha.is_empty() {
                pr.reviewed_sha = head;
            }
            mark_posted(pr, &out);
            let text = format!("Posted {count} comment(s) to #{}", pr.number);
            pr.add_transcript(Role::You, &format!("{text}: {out}"));
            text
        } else {
            let count = pr.drafts.iter().filter(|d| d.include).count();
            if count > 0 {
                mark_posted(pr, &out);
            }
            pr.status = Status::Approved;
            pr.note = format!("approved {}", short(&head));
            let text = match count {
                0 => format!("Approved #{} at {}", pr.number, short(&head)),
                n => format!(
                    "Approved #{} at {} with {n} comment(s)",
                    pr.number,
                    short(&head)
                ),
            };
            pr.add_transcript(Role::You, &text);
            text
        };
        self.save();
        self.notify(text, false);
    }

    // ---------- threads ----------

    fn is_bot(&self) -> impl Fn(&str) -> bool + Send + 'static {
        let patterns = self.cfg.ignore.authors.clone();
        move |user: &str| patterns.iter().any(|p| crate::config::glob(p, user))
    }

    /// Get the threads from GitHub in the background.
    fn fetch_threads(&mut self, key: &str) {
        let Some(pr) = self.store.prs.get(key) else {
            return;
        };
        if self.fetching.iter().any(|k| k == key) {
            return;
        }
        let (repo, number, bot) = (pr.repo.clone(), pr.number, self.is_bot());
        self.fetching.push(key.to_string());
        let (tx, key) = (self.tx.clone(), key.to_string());
        thread::spawn(move || {
            let result = gh::threads(&repo, number, bot);
            let _ = tx.send(Msg::Threads {
                key,
                result,
                done: None,
            });
        });
    }

    /// Post the reply (`resolve` is None), or resolve or open the thread. Then get the threads again.
    fn thread_action(&mut self, key: String, id: String, resolve: Option<bool>) {
        let Some(pr) = self.store.prs.get(&key) else {
            return;
        };
        let Some(t) = pr.threads.iter().find(|t| t.id == id).cloned() else {
            return;
        };
        let (repo, number, bot) = (pr.repo.clone(), pr.number, self.is_bot());
        self.notify("Working on GitHub…", false);
        self.fetching.push(key.clone());
        let tx = self.tx.clone();
        thread::spawn(move || {
            let (result, done) = match resolve {
                None => (gh::reply(&repo, number, &t, &t.reply), "Reply posted"),
                Some(true) => (gh::resolve(&t.id, true), "Thread resolved"),
                Some(false) => (gh::resolve(&t.id, false), "Thread reopened"),
            };
            let result = result.and_then(|_| gh::threads(&repo, number, bot));
            let _ = tx.send(Msg::Threads {
                key,
                result,
                done: Some(done.into()),
            });
        });
    }

    fn on_threads(
        &mut self,
        key: String,
        result: Result<Vec<Thread>, String>,
        done: Option<String>,
    ) {
        self.fetching.retain(|k| k != &key);
        let new = match result {
            Ok(new) => new,
            Err(e) => return self.notify(format!("GitHub threads: {}", trunc(&e, 150)), true),
        };
        let Some(pr) = self.store.prs.get_mut(&key) else {
            return;
        };
        let selected = pr.threads.get(self.t_sel).map(|t| t.id.clone());
        let posted = done.as_deref() == Some("Reply posted");
        let mut old = std::mem::take(&mut pr.threads);
        if posted {
            if let Some(t) = old.iter_mut().find(|t| Some(&t.id) == selected.as_ref()) {
                t.reply.clear();
            }
        }
        pr.threads = merge_threads(&old, new);
        if pr.status == Status::Replied && !pr.threads.iter().any(Thread::needs_you) {
            pr.status = Status::Posted;
            pr.note.clear();
        }
        if let Some(i) = selected.and_then(|id| pr.threads.iter().position(|t| t.id == id)) {
            self.t_sel = i;
        }
        if let Some(text) = done {
            pr.add_transcript(Role::You, &text);
            self.notify(text, false);
        }
        self.save();
    }

    fn selected_thread(&self, key: &str) -> Option<Thread> {
        self.store.prs.get(key)?.threads.get(self.t_sel).cloned()
    }

    fn draft_reply(&mut self, key: &str) {
        let Some(t) = self.selected_thread(key) else {
            return;
        };
        let Some(pr) = self.store.prs.get(key) else {
            return;
        };
        let prompt = prompts::reply(pr, &t, &self.cfg.style());
        let place = if t.conversation() {
            "the conversation".to_string()
        } else {
            format!("{}:{}", t.path, t.line)
        };
        self.agent_turn(
            key,
            Kind::Reply,
            PromptSpec::Text(prompt),
            &format!("Draft a reply in {place}"),
            None,
        );
    }

    fn ask_reply(&mut self, key: &str) {
        let Some(t) = self.selected_thread(key) else {
            return;
        };
        if t.reply.trim().is_empty() {
            return self.notify(
                "There is no reply yet. Press d (agent) or enter (you) to write one.",
                true,
            );
        }
        let place = if t.conversation() {
            "the PR conversation".to_string()
        } else {
            format!("{}:{}", t.path, t.line)
        };
        let title = format!("Post this reply in {place}?");
        self.modal = Some(Modal::Confirm {
            title,
            body: t.reply,
            action: Confirm::Reply {
                key: key.into(),
                id: t.id,
            },
            scroll: 0,
        });
    }

    fn ask_resolve(&mut self, key: &str) {
        let Some(t) = self.selected_thread(key) else {
            return;
        };
        if t.conversation() {
            return self.notify("The PR conversation cannot be resolved", true);
        }
        let resolve = !t.resolved;
        let title = format!(
            "{} the thread at {}:{}?",
            if resolve { "Resolve" } else { "Reopen" },
            t.path,
            t.line
        );
        let body = t
            .comments
            .last()
            .map(|c| format!("Last comment by {}:\n\n{}", c.user, c.body))
            .unwrap_or_default();
        self.modal = Some(Modal::Confirm {
            title,
            body,
            action: Confirm::Resolve {
                key: key.into(),
                id: t.id,
                resolve,
            },
            scroll: 0,
        });
    }

    // ---------- worktrees ----------

    /// Make the PR worktree (and move it to the latest head when `update`), then open CodeDiff when `diff`.
    fn prepare_worktree(&mut self, key: &str, update: bool, diff: bool) {
        let Some(clone) = self.ensure_ready(key) else {
            return;
        };
        let pr = &self.store.prs[key];
        let (wt, number, base_ref) = (self.worktree_of(pr), pr.number, pr.base_ref.clone());
        self.notify(
            if update {
                "Moving the worktree to the PR head…"
            } else {
                "Preparing the worktree…"
            },
            false,
        );
        let (tx, key) = (self.tx.clone(), key.to_string());
        thread::spawn(move || {
            let result =
                worktree::sync(&clone, &wt, number, &base_ref, update).map(|head| (wt, head));
            let _ = tx.send(Msg::Worktree { key, diff, result });
        });
    }

    fn on_worktree(&mut self, key: String, diff: bool, result: Result<(PathBuf, String), String>) {
        match result {
            Err(e) => self.notify(format!("Worktree: {}", trunc(&e, 150)), true),
            Ok((wt, head)) => {
                self.hunks.borrow_mut().clear();
                self.notify(
                    format!("Worktree at {} in {}", short(&head), wt.display()),
                    false,
                );
                if diff {
                    self.open_diff_window(&key);
                }
            }
        }
    }

    fn remove_worktree(&mut self, pr: &Pr) {
        let wt = self.worktree_of(pr);
        if !wt.exists() || self.removing.contains(&pr.key) {
            return;
        }
        let Some(clone) = self.clone_of(&pr.repo) else {
            return;
        };
        self.removing.push(pr.key.clone());
        let (tx, key, number) = (self.tx.clone(), pr.key.clone(), pr.number);
        thread::spawn(move || {
            let _ = tx.send(Msg::Removed {
                key,
                result: worktree::remove(&clone, &wt, number),
            });
        });
    }

    /// Remove the worktrees of merged and closed PRs that nothing uses.
    fn clean_worktrees(&mut self) {
        let done: Vec<Pr> = self
            .store
            .prs
            .values()
            .filter(|pr| {
                pr.status.done()
                    && !self.busy.contains_key(&pr.key)
                    && !gh::pr_window_open(pr.number)
            })
            .cloned()
            .collect();
        for pr in &done {
            self.remove_worktree(pr);
        }
    }

    fn on_removed(&mut self, key: String, result: Result<(), String>) {
        self.removing.retain(|k| k != &key);
        if let Err(e) = result {
            self.notify(
                format!("Worktree for {key} stays: {}", trunc(&e, 120)),
                true,
            );
        }
    }

    /// The PR diff near a finding's line, from the worktree, as a `diff` code block. Cached until the worktree moves.
    pub fn hunk(&self, pr: &Pr, path: &str, line: u32, id: u32) -> Option<String> {
        let cache = format!("{}|{id}|{path}:{line}", pr.key);
        if let Some(text) = self.hunks.borrow().get(&cache) {
            return Some(text.clone());
        }
        let wt = self.worktree_of(pr);
        if !wt.exists() || path.is_empty() {
            return None;
        }
        let range = format!("{}...HEAD", self.base(pr));
        let out = std::process::Command::new("git")
            .arg("-C")
            .arg(&wt)
            .args([
                "diff",
                "--no-color",
                "--no-ext-diff",
                "-U3",
                &range,
                "--",
                path,
            ])
            .output()
            .ok()?;
        let diff = String::from_utf8_lossy(&out.stdout);
        let source = std::fs::read_to_string(wt.join(path)).unwrap_or_default();
        let text = excerpt(&diff, &source, line);
        self.hunks.borrow_mut().insert(cache, text.clone());
        Some(text)
    }

    /// The folder for tmux windows: the worktree when it exists, else the clone.
    fn window_dir(&mut self, pr: &Pr) -> Option<String> {
        let wt = self.worktree_of(pr);
        let dir = if wt.exists() {
            Some(wt)
        } else {
            self.clone_of(&pr.repo)
        };
        dir.map(|d| d.display().to_string())
    }

    // ---------- tmux and browser ----------

    fn open_diff_window(&mut self, key: &str) {
        let Some(pr) = self.store.prs.get(key).cloned() else {
            return;
        };
        let Some(path) = self.window_dir(&pr) else {
            return;
        };
        if gh::pr_window_open(pr.number) {
            return self.notify(format!("Window rd-{}-* is already open", pr.number), true);
        }
        let with_session = pr.session_started && !self.busy.contains_key(key);
        let name = format!(
            "rd-{}-{}",
            pr.number,
            if with_session { "diff" } else { "code" }
        );
        let target = self.diff_path.take();
        let scope = target
            .as_ref()
            .map(|(p, _)| format!(" -- {p}"))
            .unwrap_or_default();
        let mut nvim = format!(
            "nvim -c {}",
            gh::shell_quote(&when_loaded(&format!(
                "CodeDiff {}...HEAD{scope}",
                self.base(&pr)
            )))
        );
        if let Some((p, line)) = target.filter(|(_, line)| *line > 0) {
            nvim = format!("{nvim} -c {}", gh::shell_quote(&jump_to(&p, line)));
        }
        let mut result = gh::tmux(&["new-window", "-n", &name, "-c", &path, &nvim]);
        if with_session && result.is_ok() {
            let copilot = interactive_copilot(&pr.session_id);
            result = gh::tmux(&[
                "split-window",
                "-h",
                "-l",
                "40%",
                "-t",
                &name,
                "-c",
                &path,
                &copilot,
            ])
            .and_then(|_| gh::tmux(&["select-pane", "-t", &name, "-L"]));
        }
        if let Err(e) = result {
            self.notify(format!("tmux: {e}"), true);
        }
    }

    fn open_session_window(&mut self, key: &str) {
        let Some(pr) = self.store.prs.get(key).cloned() else {
            return;
        };
        let Some(path) = self.window_dir(&pr) else {
            return;
        };
        let problem = if !gh::in_tmux() {
            Some("Run review-deck inside tmux to open windows".to_string())
        } else if self.busy.contains_key(key) {
            Some("Wait for the agent to finish first".into())
        } else if !pr.session_started {
            Some("There is no session yet; press R to start the review".into())
        } else if gh::pr_window_open(pr.number) {
            Some(format!("Window rd-{}-* is already open", pr.number))
        } else {
            None
        };
        if let Some(problem) = problem {
            return self.notify(problem, true);
        }
        let name = format!("rd-{}-chat", pr.number);
        let copilot = interactive_copilot(&pr.session_id);
        if let Err(e) = gh::tmux(&["new-window", "-n", &name, "-c", &path, &copilot]) {
            self.notify(format!("tmux: {e}"), true);
        }
    }

    fn open_web(&mut self, key: &str) {
        if let Some(pr) = self.store.prs.get(key) {
            let _ = std::process::Command::new("open").arg(&pr.url).spawn();
        }
    }

    /// The approval text: the text you wrote for this PR, else the config default.
    fn approve_body(&self, pr: &Pr) -> String {
        if pr.approve_body.trim().is_empty() {
            self.cfg.approve_body.clone()
        } else {
            pr.approve_body.clone()
        }
    }

    // ---------- editor ----------

    pub fn editor_text(&self, job: &EditorJob) -> String {
        match job {
            EditorJob::Draft { key, index } => self
                .store
                .prs
                .get(key)
                .and_then(|pr| pr.drafts.get(*index))
                .map(|d| d.body.clone())
                .unwrap_or_default(),
            EditorJob::Chat { .. } => self.chat.clone(),
            EditorJob::Approve { key } => self
                .store
                .prs
                .get(key)
                .map(|pr| self.approve_body(pr))
                .unwrap_or_default(),
            EditorJob::Reply { key, id } => self
                .store
                .prs
                .get(key)
                .and_then(|pr| pr.threads.iter().find(|t| &t.id == id))
                .map(|t| t.reply.clone())
                .unwrap_or_default(),
        }
    }

    pub fn editor_done(&mut self, job: EditorJob, text: String) {
        let text = text.trim().to_string();
        match job {
            EditorJob::Draft { key, index } => {
                if let Some(d) = self
                    .store
                    .prs
                    .get_mut(&key)
                    .and_then(|pr| pr.drafts.get_mut(index))
                {
                    d.body = text;
                    self.save();
                }
            }
            EditorJob::Reply { key, id } => {
                if let Some(t) = self
                    .store
                    .prs
                    .get_mut(&key)
                    .and_then(|pr| pr.threads.iter_mut().find(|t| t.id == id))
                {
                    t.reply = text;
                    self.save();
                }
            }
            EditorJob::Approve { key } => {
                if let Some(pr) = self.store.prs.get_mut(&key) {
                    pr.approve_body = text;
                    self.save();
                    self.check(&key, Action::Approve);
                }
            }
            EditorJob::Chat { key } => {
                self.chat.clear();
                if !text.is_empty() {
                    self.send_chat(&key, &text);
                }
            }
        }
    }

    // ---------- events ----------

    pub fn on_msg(&mut self, msg: Msg) {
        match msg {
            Msg::Progress(key, line) => {
                if let Some(label) = self.busy.get_mut(&key) {
                    let head = label.split(" · ").next().unwrap_or("").to_string();
                    *label = format!("{head} · {}", trunc(&line, 100));
                }
            }
            Msg::AgentDone {
                key,
                kind,
                label,
                result,
                finding,
                prev,
            } => self.on_agent_done(key, kind, label, result, finding, prev),
            Msg::Polled(result) => self.on_polled(result),
            Msg::Checked {
                key,
                action,
                result,
            } => self.on_checked(key, action, result),
            Msg::Worktree { key, diff, result } => self.on_worktree(key, diff, result),
            Msg::Removed { key, result } => self.on_removed(key, result),
            Msg::Done {
                key,
                action,
                head,
                result,
            } => self.on_done(key, action, head, result),
            Msg::Threads { key, result, done } => self.on_threads(key, result, done),
        }
    }

    pub fn on_paste(&mut self, text: &str) {
        match &mut self.modal {
            Some(Modal::AddPr { text: input }) => input.push_str(text.trim()),
            Some(_) => {}
            None if matches!(self.view, View::Pr(_)) => {
                self.chat_focus = true;
                self.chat.push_str(text);
            }
            None => {}
        }
    }

    fn ask_quit(&mut self) {
        if self.busy.is_empty() {
            self.quit = true;
        } else {
            let body = "The running agent turns stop and their replies are lost. The sessions stay on disk.".into();
            let title = format!(
                "{} agent turn(s) are running. Quit anyway?",
                self.busy.len()
            );
            self.modal = Some(Modal::Confirm {
                title,
                body,
                action: Confirm::Quit,
                scroll: 0,
            });
        }
    }

    /// The mouse wheel scrolls the text in the PR view and a confirm box, and moves the cursor in the list.
    pub fn on_wheel(&mut self, down: bool) {
        let step = |n: u16| {
            if down {
                n.saturating_add(3)
            } else {
                n.saturating_sub(3)
            }
        };
        match (&mut self.modal, &self.view) {
            (Some(Modal::Confirm { scroll, .. }), _) => *scroll = step(*scroll),
            (Some(_), _) => {}
            (None, View::Pr(_)) => self.scroll = step(self.scroll),
            (None, View::Main) => {
                self.main_sel = if down {
                    self.main_sel + 1
                } else {
                    self.main_sel.saturating_sub(1)
                };
            }
        }
    }

    pub fn on_key(&mut self, k: KeyEvent) {
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        if ctrl && k.code == KeyCode::Char('c') {
            return self.ask_quit();
        }
        if self.modal.is_some() {
            return self.modal_key(k, ctrl);
        }
        if self.chat_focus {
            return self.chat_key(k, ctrl);
        }
        if self.filter_input {
            return self.filter_key(k);
        }
        match self.view.clone() {
            View::Main => self.main_key(k),
            View::Pr(key) => self.pr_key(&key, k, ctrl),
        }
    }

    fn modal_key(&mut self, k: KeyEvent, ctrl: bool) {
        let Some(modal) = self.modal.as_mut() else {
            return;
        };
        match modal {
            Modal::Help => self.modal = None,
            Modal::Confirm { scroll, .. } => match k.code {
                KeyCode::Char('y') | KeyCode::Char('Y') => {
                    if let Some(Modal::Confirm { action, .. }) = self.modal.take() {
                        self.confirmed(action);
                    }
                }
                KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc | KeyCode::Char('q') => {
                    self.modal = None
                }
                KeyCode::Char('e') => {
                    if let Some(Modal::Confirm {
                        action: Confirm::Approve { key, .. },
                        ..
                    }) = &self.modal
                    {
                        let key = key.clone();
                        self.modal = None;
                        self.editor = Some(EditorJob::Approve { key });
                    }
                }
                KeyCode::Char('j') | KeyCode::Down => *scroll = scroll.saturating_add(1),
                KeyCode::Char('k') | KeyCode::Up => *scroll = scroll.saturating_sub(1),
                KeyCode::Char('d') | KeyCode::PageDown => *scroll = scroll.saturating_add(10),
                KeyCode::Char('u') | KeyCode::PageUp => *scroll = scroll.saturating_sub(10),
                _ => {}
            },
            Modal::AddPr { text } => match k.code {
                KeyCode::Esc => self.modal = None,
                KeyCode::Enter => {
                    let value = std::mem::take(text);
                    self.modal = None;
                    self.add_pr(&value);
                }
                KeyCode::Backspace => {
                    text.pop();
                }
                KeyCode::Char('u') if ctrl => text.clear(),
                KeyCode::Char(c) if !ctrl => text.push(c),
                _ => {}
            },
        }
    }

    fn chat_key(&mut self, k: KeyEvent, ctrl: bool) {
        match k.code {
            KeyCode::Esc => self.chat_focus = false,
            KeyCode::Enter => {
                let message = self.chat.trim().to_string();
                if message.is_empty() {
                    return;
                }
                if let View::Pr(key) = self.view.clone() {
                    if !self.busy.contains_key(&key) {
                        self.chat.clear();
                        self.chat_focus = false;
                    }
                    self.send_chat(&key, &message);
                }
            }
            KeyCode::Backspace => {
                self.chat.pop();
            }
            KeyCode::Char('u') if ctrl => self.chat.clear(),
            KeyCode::Char('w') if ctrl => {
                let trimmed = self.chat.trim_end().len();
                let cut = self.chat[..trimmed]
                    .rfind(char::is_whitespace)
                    .map_or(0, |i| i + 1);
                self.chat.truncate(cut);
            }
            KeyCode::Char('e') if ctrl => {
                if let View::Pr(key) = self.view.clone() {
                    self.chat_focus = false;
                    self.editor = Some(EditorJob::Chat { key });
                }
            }
            KeyCode::Char(c) if !ctrl => self.chat.push(c),
            _ => {}
        }
    }

    fn filter_key(&mut self, k: KeyEvent) {
        match k.code {
            KeyCode::Esc => {
                self.filter.clear();
                self.filter_input = false;
            }
            KeyCode::Enter | KeyCode::Down | KeyCode::Up => self.filter_input = false,
            KeyCode::Backspace => {
                self.filter.pop();
            }
            KeyCode::Char(c) => self.filter.push(c),
            _ => return,
        }
        self.main_sel = 0;
    }

    fn main_key(&mut self, k: KeyEvent) {
        let key = self.main_key_at_cursor();
        match k.code {
            KeyCode::Char('q') => self.ask_quit(),
            KeyCode::Char('j') | KeyCode::Down => self.main_sel += 1,
            KeyCode::Char('k') | KeyCode::Up => self.main_sel = self.main_sel.saturating_sub(1),
            KeyCode::Char('g') | KeyCode::Home => self.main_sel = 0,
            KeyCode::Char('G') | KeyCode::End => self.main_sel = usize::MAX,
            KeyCode::Char('r') => {
                self.notify("Polling GitHub…", false);
                self.poll();
            }
            KeyCode::Char('a') => {
                self.modal = Some(Modal::AddPr {
                    text: String::new(),
                })
            }
            KeyCode::Char('?') => self.modal = Some(Modal::Help),
            KeyCode::Char('/') => self.filter_input = true,
            KeyCode::Esc if !self.filter.is_empty() => {
                self.filter.clear();
                self.main_sel = 0;
            }
            _ => {}
        }
        if let Some(MainRow::Group { group, open, .. }) =
            self.main_rows().get(self.main_sel).cloned()
        {
            if matches!(
                k.code,
                KeyCode::Enter | KeyCode::Char('l') | KeyCode::Right | KeyCode::Char(' ')
            ) {
                if open {
                    self.collapsed.insert(group);
                } else {
                    self.collapsed.remove(&group);
                }
            }
            return;
        }
        let Some(key) = key else { return };
        match k.code {
            KeyCode::Enter | KeyCode::Char('l') | KeyCode::Right => {
                let needs_worktree = self.store.prs.get(&key).is_some_and(|pr| {
                    !pr.findings.is_empty()
                        && !self.worktree_of(pr).exists()
                        && !self.busy.contains_key(&pr.key)
                });
                if needs_worktree {
                    self.prepare_worktree(&key, false, false);
                }
                let fresh = self.store.prs.get(&key).is_some_and(|pr| {
                    !pr.overview.is_empty()
                        && pr.drafts.is_empty()
                        && pr
                            .findings
                            .iter()
                            .all(|f| f.decision == Decision::Undecided)
                });
                let replied = self
                    .store
                    .prs
                    .get(&key)
                    .is_some_and(|pr| pr.status == Status::Replied);
                if replied
                    || self
                        .store
                        .prs
                        .get(&key)
                        .is_some_and(|pr| !pr.posted_at.is_empty())
                {
                    self.fetch_threads(&key);
                }
                self.view = View::Pr(key);
                self.pane = if replied {
                    Pane::Threads
                } else if fresh {
                    Pane::Overview
                } else {
                    Pane::Findings
                };
                self.section = Section::Problem;
                (self.f_sel, self.d_sel, self.t_sel, self.scroll) = (0, 0, 0, 0);
                self.transcript = false;
                self.chat.clear();
            }
            KeyCode::Char('R') => self.start_review(&key),
            KeyCode::Char('w') => self.open_web(&key),
            KeyCode::Char('X') => {
                let title = format!("Stop tracking {key}?");
                let body = "Local state, findings, and drafts for this PR are deleted, and its clean worktree is removed. GitHub is not changed.".into();
                self.modal = Some(Modal::Confirm {
                    title,
                    body,
                    action: Confirm::Untrack(key),
                    scroll: 0,
                });
            }
            _ => {}
        }
    }

    fn pr_key(&mut self, key: &str, k: KeyEvent, ctrl: bool) {
        let Some(pr) = self.store.prs.get(key) else {
            return;
        };
        let (nf, nd) = (pr.findings.len(), pr.drafts.len());
        let submit = self.submit_mode(pr);
        let overview = self.overview_mode(pr);
        let threads = self.threads_mode(pr);
        let nt = pr.threads.len();
        let (has_overview, reviewed) = (
            !pr.overview.is_empty(),
            !pr.reviewed_sha.is_empty() || nf > 0,
        );
        let has_explanation = pr
            .findings
            .get(self.f_sel)
            .is_some_and(|f| !f.explanation.is_empty());
        // The draft that the current card shows: the finding's draft, or the selected draft on the submit card.
        let card_draft = if submit {
            (self.d_sel < nd).then_some(self.d_sel)
        } else {
            pr.draft_for(self.f_sel)
        };
        let moved = |app: &mut App| {
            app.scroll = 0;
            app.transcript = false;
        };
        match k.code {
            KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('h') | KeyCode::Left => {
                self.view = View::Main
            }
            KeyCode::Char('j') | KeyCode::Down if overview => {
                self.scroll = self.scroll.saturating_add(1)
            }
            KeyCode::Char('k') | KeyCode::Up if overview => {
                self.scroll = self.scroll.saturating_sub(1)
            }
            KeyCode::Enter if overview => {
                self.pane = Pane::Findings;
                moved(self);
            }
            KeyCode::Char('3') => {
                self.pane = Pane::Threads;
                self.t_sel = 0;
                moved(self);
                self.fetch_threads(key);
            }
            KeyCode::Char('j') | KeyCode::Down if threads => {
                self.t_sel = (self.t_sel + 1).min(nt.saturating_sub(1));
                moved(self);
            }
            KeyCode::Char('k') | KeyCode::Up if threads => {
                self.t_sel = self.t_sel.saturating_sub(1);
                moved(self);
            }
            KeyCode::Char('d') if threads && !ctrl => self.draft_reply(key),
            KeyCode::Enter | KeyCode::Char('E') if threads => {
                if let Some(t) = pr.threads.get(self.t_sel) {
                    self.editor = Some(EditorJob::Reply {
                        key: key.to_string(),
                        id: t.id.clone(),
                    });
                }
            }
            KeyCode::Char('P') if threads => self.ask_reply(key),
            KeyCode::Char('s') if threads => self.ask_resolve(key),
            KeyCode::Char('r') if threads => {
                self.notify("Getting the threads…", false);
                self.fetch_threads(key);
            }
            KeyCode::Char('x')
            | KeyCode::Char('v')
            | KeyCode::Char('e')
            | KeyCode::Tab
            | KeyCode::Char(' ')
            | KeyCode::Char('p')
                if threads => {}
            KeyCode::Char('0') if has_overview => {
                self.pane = Pane::Overview;
                moved(self);
            }
            KeyCode::Char('0') if reviewed => self.write_overview(key),
            KeyCode::Char('0') => {
                self.notify("There is no overview yet. Press R to review the PR.", true)
            }
            // j past the last finding goes to the submit card; k above the first draft goes back.
            KeyCode::Char('j') | KeyCode::Down if submit => {
                self.d_sel = (self.d_sel + 1).min(nd.saturating_sub(1));
                moved(self);
            }
            KeyCode::Char('k') | KeyCode::Up if submit => {
                if self.d_sel == 0 && nf > 0 {
                    self.pane = Pane::Findings;
                    self.f_sel = nf - 1;
                } else {
                    self.d_sel = self.d_sel.saturating_sub(1);
                }
                moved(self);
            }
            KeyCode::Char('j') | KeyCode::Down => {
                if self.f_sel + 1 >= nf {
                    self.pane = Pane::Submit;
                    self.d_sel = 0;
                } else {
                    self.f_sel += 1;
                }
                self.section = Section::Problem;
                moved(self);
            }
            KeyCode::Char('k') | KeyCode::Up => {
                self.f_sel = self.f_sel.saturating_sub(1);
                self.section = Section::Problem;
                moved(self);
            }
            KeyCode::Char('1') => {
                self.pane = Pane::Findings;
                moved(self);
            }
            KeyCode::Char('s') | KeyCode::Char('2') => {
                self.pane = Pane::Submit;
                moved(self);
            }
            KeyCode::Char('d') if ctrl => self.scroll = self.scroll.saturating_add(15),
            KeyCode::Char('u') if ctrl => self.scroll = self.scroll.saturating_sub(15),
            KeyCode::Char('J') | KeyCode::Char('}') | KeyCode::Char(']') => {
                let next = self
                    .sections
                    .borrow()
                    .iter()
                    .copied()
                    .find(|&s| s > self.scroll);
                self.scroll = next.unwrap_or(self.scroll.saturating_add(5));
            }
            KeyCode::Char('K') | KeyCode::Char('{') | KeyCode::Char('[') => {
                let prev = self
                    .sections
                    .borrow()
                    .iter()
                    .copied()
                    .filter(|&s| s < self.scroll)
                    .last();
                self.scroll = prev.unwrap_or(0);
            }
            KeyCode::PageDown => self.scroll = self.scroll.saturating_add(15),
            KeyCode::PageUp => self.scroll = self.scroll.saturating_sub(15),
            KeyCode::Char('t') => {
                self.transcript = !self.transcript;
                self.scroll = 0;
            }
            KeyCode::Char('?') => self.modal = Some(Modal::Help),
            KeyCode::Char('R') => self.start_review(key),
            // Enter edits the card's comment; without one it opens the explanation.
            KeyCode::Enter | KeyCode::Char('E') if card_draft.is_some() => {
                if let Some(index) = card_draft {
                    self.editor = Some(EditorJob::Draft {
                        key: key.to_string(),
                        index,
                    });
                }
            }
            KeyCode::Enter | KeyCode::Char('E') if submit => {}
            KeyCode::Char('e') | KeyCode::Enter | KeyCode::Tab | KeyCode::BackTab
                if has_explanation && !submit =>
            {
                self.section = match self.section {
                    Section::Problem => Section::Explanation,
                    Section::Explanation => Section::Problem,
                };
                moved(self);
            }
            KeyCode::Char('e') | KeyCode::Enter if !submit => self.explain(key),
            KeyCode::Char('v') if !submit => self.decide(key, Decision::Valid),
            KeyCode::Char('x') if !submit => self.decide(key, Decision::Invalid),
            KeyCode::Char('d') => self.draft(key),
            KeyCode::Char(' ') => self.with_draft(key, card_draft, |d| d.include = !d.include),
            KeyCode::Char('p') => {
                self.with_draft(key, card_draft, |d| d.priority = d.priority.next())
            }
            KeyCode::Char('P') => {
                if self.store.prs[key].drafts.iter().any(|d| d.include) {
                    self.check(key, Action::Post);
                } else {
                    self.notify("There are no included comments to post", true);
                }
            }
            KeyCode::Char('A') => self.check(key, Action::Approve),
            KeyCode::Char('i') => self.chat_focus = true,
            KeyCode::Char('I') => {
                self.editor = Some(EditorJob::Chat {
                    key: key.to_string(),
                })
            }
            KeyCode::Char('n') => {
                if gh::in_tmux() {
                    self.prepare_worktree(key, false, true);
                } else {
                    self.notify("Run review-deck inside tmux to open windows", true);
                }
            }
            KeyCode::Char('f') => {
                let target = if threads {
                    pr.threads.get(self.t_sel).map(|t| (t.path.clone(), t.line))
                } else if submit {
                    pr.drafts.get(self.d_sel).map(|d| (d.path.clone(), d.line))
                } else {
                    pr.findings
                        .get(self.f_sel)
                        .map(|x| (x.path.clone(), x.line))
                };
                match target.filter(|(path, _)| !path.is_empty()) {
                    Some(target) if gh::in_tmux() => {
                        self.diff_path = Some(target);
                        self.prepare_worktree(key, false, true);
                    }
                    Some(_) => self.notify("Run review-deck inside tmux to open windows", true),
                    None => self.notify("This item has no file", true),
                }
            }
            KeyCode::Char('o') => self.open_session_window(key),
            KeyCode::Char('c') => self.prepare_worktree(key, true, false),
            KeyCode::Char('w') => self.open_web(key),
            _ => {}
        }
    }

    fn explain(&mut self, key: &str) {
        let Some(f) = self
            .store
            .prs
            .get(key)
            .and_then(|pr| pr.findings.get(self.f_sel))
            .cloned()
        else {
            return;
        };
        self.transcript = false;
        self.scroll = 0;
        self.section = Section::Explanation;
        let label = format!("Explain #{}: {}", f.id, f.title);
        self.agent_turn(
            key,
            Kind::Explain,
            PromptSpec::Text(prompts::explain(&f)),
            &label,
            Some(f.id),
        );
    }

    fn write_overview(&mut self, key: &str) {
        let Some(pr) = self.store.prs.get(key) else {
            return;
        };
        let prompt = prompts::overview(pr);
        self.pane = Pane::Overview;
        self.transcript = false;
        self.scroll = 0;
        self.agent_turn(
            key,
            Kind::Overview,
            PromptSpec::Text(prompt),
            "Write the PR overview",
            None,
        );
    }

    fn decide(&mut self, key: &str, decision: Decision) {
        let sel = self.f_sel;
        let Some(pr) = self.store.prs.get_mut(key) else {
            return;
        };
        let Some(f) = pr.findings.get_mut(sel) else {
            return;
        };
        f.decision = if f.decision == decision {
            Decision::Undecided
        } else {
            decision
        };
        let (lesson, invalid, repo) = (f.clone(), f.decision == Decision::Invalid, pr.repo.clone());
        let n = pr.findings.len();
        self.store.learn(&repo, &lesson, invalid);
        self.f_sel = (sel + 1).min(n.saturating_sub(1));
        self.scroll = 0;
        self.transcript = false;
        self.save();
    }

    fn draft(&mut self, key: &str) {
        let Some(pr) = self.store.prs.get(key) else {
            return;
        };
        let none_valid = !pr.findings.iter().any(|f| f.decision == Decision::Valid);
        let prompt = prompts::draft(pr, &self.cfg.style());
        if none_valid {
            self.notify(
                "No finding is marked v; the agent drafts from your chat notes only",
                false,
            );
        }
        self.agent_turn(
            key,
            Kind::Draft,
            PromptSpec::Text(prompt),
            "Draft the review comments",
            None,
        );
    }

    fn with_draft(
        &mut self,
        key: &str,
        index: Option<usize>,
        change: impl FnOnce(&mut crate::store::Draft),
    ) {
        let Some(index) = index else {
            return self.notify(
                "This card has no comment. Press d to draft the comments.",
                true,
            );
        };
        if let Some(d) = self
            .store
            .prs
            .get_mut(key)
            .and_then(|pr| pr.drafts.get_mut(index))
        {
            change(d);
            self.save();
        }
    }
}

/// An interactive Copilot command for a PR session, with the same safety rules as headless turns.
fn interactive_copilot(session_id: &str) -> String {
    let mut cmd = format!("copilot --resume={session_id}");
    for rule in agent::DENY_TOOLS {
        cmd.push(' ');
        cmd.push_str(&gh::shell_quote(&format!("--deny-tool={rule}")));
    }
    cmd
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIFF: &str = "diff --git a/x.js b/x.js\n--- a/x.js\n+++ b/x.js\n@@ -10,4 +10,5 @@ fn\n a\n-b\n+c\n+d\n e\n";

    #[test]
    fn jump_to_targets_the_path_and_line() {
        let lua = jump_to("app/a.js", 120);
        assert!(lua.starts_with("lua local P, L = [==[/app/a.js]==], 120 "));
        assert!(lua.contains("nvim_win_set_cursor(win, {L, 0})"));
    }

    #[test]
    fn excerpt_marks_the_changed_line() {
        let text = excerpt(DIFF, "", 12);
        assert!(text.starts_with("```diff\n"));
        assert!(text.contains("+   12▶│ d"), "{text}");
        assert!(text.contains("-   11 │ b"), "{text}");
    }

    #[test]
    fn excerpt_falls_back_to_the_file() {
        let source: String = (1..=50).map(|n| format!("line {n}\n")).collect();
        let text = excerpt(DIFF, &source, 40);
        assert!(text.contains("@ unchanged in this PR"));
        assert!(text.contains("    40▶│ line 40"), "{text}");
        assert_eq!(excerpt("", "", 3), "");
    }
}

# Radar

A tmux plugin that manages sessions and watches Copilot CLI agents.

- **Sessions**: numbered in creation order. Go by number, by previous and next, or by find mode. Find mode also
  lists project folders and makes a session for a folder.
- **Agents**: Copilot hooks report each pane as working, awaiting, done, or idle.
- **Status bar**: the session numbers, each colored by the most urgent agent in that session.

Radar is not a daemon. Each key, hook, or focus change runs one short `radar` process.

For diagrams of all features, open [`docs/index.html`](docs/index.html) (`open docs/index.html`).

## Start

```sh
radar        # outside tmux: start tmux if needed, find, attach to the selection
             # inside tmux: open the panel, as M-Space does
```

`~/.config/bin/radar` links to `bin/radar`.

## Keys

| Key            | Action                          |
| -------------- | ------------------------------- |
| `M-Space`      | Panel (left edge)               |
| `M-1` to `M-9` | Go to session N                 |
| `M-<` `M->`    | Previous or next session        |
| `M-;` `M-'`    | Previous or next agent          |
| `M-a`          | Next agent that needs attention |

Pairs mean previous and next. Shift goes one level up: `M-,` `M-.` windows, `M-<` `M->` sessions, `M-;` `M-'`
agents. `M-a` visits awaiting agents first (longest wait first), then done agents.

`M-Space` opens the panel at the left edge, in the list. `/` in the list starts find mode.

### In the panel

| Key             | Action                                          |
| --------------- | ----------------------------------------------- |
| `j` `k` `g` `G` | Move, first, last (`Ctrl-j` `Ctrl-k` also move) |
| `Enter` `l`     | Go to the selection and close                   |
| `1`–`9` `0`     | Go to session and close                         |
| `Tab`           | Show or hide the agents under the sessions      |
| `v`             | Switch between Sessions and flat Agents views  |
| `a` `w` `d` `i` | Filter: awaiting, working, done, idle           |
| `s`             | Sort by priority, or group by session           |
| `/`             | Find mode: sessions, agents, and directories    |
| `Ctrl-x`        | Kill the selected session                       |
| `?`             | Show all keys                                   |
| `z`             | Zen view (hides rule, hints)                    |
| `r` / `q` `Esc` | Rescan / close                                  |

The panel lists every session in number order, one line each, with its counts. It always opens with the agents
hidden; press `Tab` to show them under their sessions. When `Tab` hides the selected agent, its session takes the
selection. A filter (`a` `w` `d` `i`) always shows the matching agents. In find mode, `Tab` uses the same setting,
and agents whose titles match show also when the agents are hidden.

Press `v` in the list to switch to the Agents view. This view lists only agents across all sessions, without session
headers or tree guides. Each row shows the agent title and session name. Filters and sorting apply to the flat list.
Find mode searches agent titles and session names, and Enter goes to the selected agent. `Tab` has no effect in this
view. Press Escape to leave find mode, then `v` to return to Sessions. Radar remembers the view until tmux stops.

The panel is a table with a header row: each agent uses one line, and its status icon and age sit in fixed columns at
the right. Only awaiting, working, and done agents show an age, in their status color. Session counts align with the
status column: one count for each status in attention order (awaiting, done, working), and one idle icon with no
number when every agent is idle. Tree guides tie agents to their session, and agent titles use normal weight under
the bold session names. The selected agent has a bar at the left edge and shows its pane on a second line, with the
age of an idle agent.

Color shows meaning. A session number has the color of its most urgent status, as in the status bar, and the current
session is cyan. Idle is blue. In find mode, the **directories** header has a purple tinted row. Keys and icons that
you can use (`/`, the find icon, the pane icon) are cyan.

The top line is the find line. In the list it is dim and starts with `/`, so letters are keys. In find mode it has an
accent icon and a cursor, so letters are text.

### In find mode (`/`)

| Key                   | Action                                                 |
| --------------------- | ------------------------------------------------------ |
| Type                  | Find sessions, agents, and directories (fuzzy, as fzf) |
| `Enter`               | Go to session or agent, or make the folder session     |
| `Tab`                 | Show or hide the agents under the sessions             |
| `Ctrl-x`              | Kill the selected session                              |
| `Ctrl-u` / `Ctrl-w`   | Clear / delete a word                                  |
| `Ctrl-j` / `Ctrl-k`   | Move down / up (arrows also work)                      |
| `1`–`9` (empty query) | Go to that session                                     |
| `Esc`                 | Back to the list (`radar` outside tmux: close)         |

Sessions and agents are in one ranking, best match first, and the matched letters are colored. The results are a tree,
as in the list. Each session shows its matching agents. When `Tab` shows the agents, a session whose name matches
also shows all its agents.
The best match takes the selection. Folders show under **directories** after you type, or at once when no session
exists. A folder shows its parent path, cut at the left when the panel is too narrow. When zoxide is installed, the
folders that you use most come first: zoxide orders the folders before you type and breaks ties between equal matches.

## Status

| Color  | Status   | Meaning                                                        |
| ------ | -------- | -------------------------------------------------------------- |
| Red    | awaiting | A dialog or permission waits for you                           |
| Yellow | working  | The agent runs a turn                                          |
| Green  | done     | The turn finished and you did not look yet                     |
| Blue   | idle     | Nothing to do (status bar: grey, current session light green) |

A session shows its most urgent status: awaiting, then done, then working. Done stays until you go to the pane.
Numbers show only when there are two or more sessions.

A live Copilot pane with no hook state starts as idle until its first hook arrives. An invalid state file shows
unknown. Radar does not write an initial state file, so a scan cannot overwrite a hook update.

## Setup

```tmux
set -g @radar-on-change 'sketchybar --trigger agent_notify'
set -g @radar-projects '~/code/* ~/.config'
run-shell ~/.config/tmux/plugins/radar/radar.tmux
```

```sh
radar setup install   # write the Copilot hook descriptor
radar setup doctor    # check tmux, the descriptor, and the state folder
```

Run `setup install` again after you change `@radar-state-dir`. Cancellation (Esc) comes from the untracked
extension `~/.copilot/extensions/radar/extension.mjs`, because Copilot has no public hook for it.

### Options

| Option                         | Default                 | Purpose                              |
| ------------------------------ | ----------------------- | ------------------------------------ |
| `@radar-projects`              | `~/code/*`              | Folders to find (`DIR/*` or `DIR`)   |
| `@radar-projects-zoxide`       | `on`                    | Order folders by zoxide frecency     |
| `@radar-new-session`           | `tmux new-session -ds…` | Makes a session: `$1` name, `$2` dir |
| `@radar-on-change`             | (empty)                 | Runs after each status change        |
| `@radar-status`                | `on`                    | Add the status-right fragment        |
| `@radar-state-dir`             | `~/.local/state/radar`  | State files                          |
| `@radar-done-ttl`              | `3`                     | Seconds that SketchyBar shows done   |
| `@radar-panel-key`             | `M-Space`               | Panel key                            |
| `@radar-panel-width`           | `60`                    | Panel width                          |
| `@radar-panel-view`            | `sessions`              | `sessions` or flat `agents` view      |
| `@radar-session-jump-prefix`   | `M-`                    | Prefix for session numbers           |
| `@radar-session-next/prev-key` | `M->` / `M-<`           | Session keys                         |
| `@radar-cycle-next/prev-key`   | `M-'` / `M-;`           | Agent keys                           |
| `@radar-cycle-attention-key`   | `M-a`                   | Attention key                        |
| `@radar-color-*`               | Tokyo Night             | See `radar.tmux`                     |

An empty key option does not bind the key.

## Commands

```text
radar                                    find mode; outside tmux, attach to the selection
radar list                               print the agents (debug)
radar notifications                      agents that need attention, for SketchyBar
radar ack PANE_ID                        mark a done agent as seen (focus hooks)
radar refresh [--notify]                 write @radar-status-text for each session
radar hook [EVENT]                       read a Copilot hook event on stdin
radar setup install|doctor               install or check the Copilot hook
radar panel                              open the panel (RADAR_PANE; RADAR_SEARCH=1 for find mode)
radar cycle next|prev|attention PANE_ID  go to another agent
radar session next|prev|NUMBER PANE_ID   go to another session
```

`radar.tmux` reads the options one time and stores the `env RADAR_…=… bin/radar` prefix in
`@radar-runtime-command`. Keys and hooks use it. A manual `radar` reads the options with one tmux call.

## How it works

```text
Copilot hook ──> radar hook ──> state/<pane>.json ──> radar refresh ──> @radar-status-text ──> status bar
                                                            ├──> @radar-on-change (SketchyBar)
                                                            └──> poke open panels
focus change ──> radar ack ──> clears done ──> radar refresh
```

Radar never stores prompts or tool inputs.

## Code

| Path                          | Role                                          |
| ----------------------------- | --------------------------------------------- |
| `radar.tmux`                  | Options, keys, tmux hooks, status fragment    |
| `src/main.rs`                 | Command parser, plain `radar` entry           |
| `src/hooks.rs`                | Copilot event to status                       |
| `src/refresh.rs`, `render.rs` | Status bar text                               |
| `src/scan.rs`, `notify.rs`    | Pane state, notification policy               |
| `src/state.rs`, `tmux.rs`     | Files, tmux, processes                        |
| `src/setup.rs`                | Hook descriptor, doctor                       |
| `src/panel/app.rs`            | Panel loop, actions, attach from outside tmux |
| `src/panel/view.rs`           | Panel drawing                                 |
| `src/panel/cycle.rs`          | Agent keys                                    |
| `src/panel/session.rs`        | Session keys                                  |
| `src/panel/projects.rs`       | Project folders                               |

The old shell version is on the `vsankar/agent-radar-shell-legacy` branch.

## Tests

```sh
./scripts/dev-check                              # format, test, build, system tests
install -m 755 target/release/radar bin/radar    # after the check passes
```

- `tests/integration/`: the CLI against fake tmux and process fixtures.
- `tests/system/`: the entry script, the panel, and the keys on a real tmux server.

Test-only variables: `RADAR_TMUX_BIN`, `RADAR_PS_FILE`, `RADAR_NOW`, `RADAR_LOCK_STALE`, `RADAR_HOOK_PID`,
`RADAR_REFRESH=0`, `RADAR_HOOK_DEBUG`, `RADAR_NOTIFY=0`.

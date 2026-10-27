# Agent Radar

Local tmux plugin for detecting Copilot CLI panes, showing their status in
tmux, and jumping to them from a floating agents panel.

## Architecture

- `agent-radar.tmux` owns the panel bindings and one `status-right` fragment.
- `bin/agent-radar` is the single installed runtime binary. Each command is a subcommand, see
  [Commands](#commands).
- `src/model.rs` and `src/config.rs` define shared domain values and runtime
  configuration without performing I/O.
- `src/render.rs`, `src/scan.rs`, and `src/notify.rs` own presentation, pane-state assembly, and
  notification policy.
- `src/hooks.rs`, `src/refresh.rs`, and `src/setup.rs` coordinate the Copilot
  lifecycle, status publication, and installation workflows.
- `src/state.rs` and `src/tmux.rs` isolate filesystem, tmux, and process
  integration. `src/lib.rs` exports only the `boundary` module, which `src/main.rs` uses.
- `src/panel/` holds the ratatui agents panel: `model.rs` builds a snapshot,
  `view.rs` draws it, `app.rs` runs the keyboard loop, and `poke.rs` wakes open
  panels after each status refresh.
- The previous shell implementation is preserved on the
  `vsankar/agent-radar-shell-legacy` branch.
- Runtime state defaults to
  `${XDG_STATE_HOME:-$HOME/.local/state}/agent-radar`.

The plugin never stores prompts or tool inputs.

## Tmux setup

Load the plugin after the rest of the status-bar configuration:

```tmux
set -g @agent-radar-on-change 'sketchybar --trigger agent_notify'
run-shell ~/.config/tmux/plugins/agent-radar/agent-radar.tmux
```

Supported options include:

```tmux
set -g @agent-radar-panel-key 'M-Space'
set -g @agent-radar-status 'on' # 'off' removes the status-right fragment
set -g @agent-radar-done-ttl '3' # external notification duration
set -g @agent-radar-state-dir '/absolute/path/to/agent-radar'
```

Colors are configurable through the `@agent-radar-color-*` options defined in
`agent-radar.tmux`. The status fragment is `#{@agent-radar-status-text}`. `refresh` sets this session option. It shows
only the numbered sessions, coloured by
agent status. The current session is a badge on `@agent-radar-color-pill-bg`.
Completed panes remain `done` in the tmux status bar and the agents panel until their next
lifecycle event or until the pane is visited.
Pane/window/session selection and
pane focus acknowledge the completion automatically. `@agent-radar-done-ttl`
only controls how long external notification consumers such as SketchyBar
expose an unacknowledged completion.
Re-run setup after changing `@agent-radar-state-dir` so the Copilot hook
descriptor uses the same directory.

## Agents panel

`M-Space` opens a floating panel (a tmux popup) on the left edge of the client. It does not change your panes or
layouts. It shows the current session first: its number and name in green, and its Copilot agents with status,
pane, and age. One line below sums up the other sessions with status counts (for example
`▸ 3 other sessions ●2 ⠋1`). Press `o` to show one line for each other session that has agents. Press `o` again to
show every session and its agents. The level is kept in `@agent-radar-panel-expand`. The panel updates live while
it is open, but the order of agents and sessions does not change; new ones go at the end.

All rows use one grid: the session number is at the left edge, session names and agent icons align in one column,
and agent titles align in the next column.

A filter (`a`, `w`, `d`, `i`) shows a header with the status and the count. Below it, each session with a matching
agent shows with its matching agents, the current session first. The rows do not repeat the status word. If no
agent matches, a short note shows.

Keys (the panel has no mouse support):

- `j`/`k` or arrows: move. `g`/`G`: first or last item.
- `o` or `Tab`: show more of the other sessions. `O` or `Shift-Tab`: show less.
- `Enter` or `l`: jump to the agent or session and close the panel. On the summary line, open or close it.
- `1`–`9`, `0`: jump to a session and close the panel.
- `s`: sort agents by priority or group them by session. The choice is kept in
  `@agent-radar-panel-sort`.
- `a`, `w`, `d`, `i`: show only awaiting, working, done, or idle agents. Press
  the same key again to show all.
- `/`: search the agents of all sessions (see below). `r`: rescan. `q`, `Esc`, or `M-Space`: close.
- `?`: zen view on or off. Zen view (the default) hides the git branch, the rule, and the key hints. The choice is
  kept in `@agent-radar-panel-zen`.

The panel is 60 columns wide (`@agent-radar-panel-width`). Set `@agent-radar-panel-key` to change the key.

Earlier versions opened an fzf popup with `M-c`. That popup is removed. When the plugin loads, it unbinds `M-c` and
`@agent-radar-popup-key`, but only if they still run agent-radar.

### Agent search

Press `/` in the `M-Space` panel to search the agents of all sessions. The list shows only agents, not sessions or
project folders. The search is fuzzy, as in fzf. It matches the agent title, the session name, and the git branch.
Agents that contain all the words of the query show first, then the other fuzzy matches, best match first. The matched
characters of the title show in orange. An empty query shows all agents in the panel order.

- Type to search. Digits and `?` are part of the query. `Ctrl-u`: clear. `Ctrl-w`: delete a word.
- `Ctrl-n`/`Ctrl-p`, `Ctrl-j`/`Ctrl-k`, or arrows: move.
- `Enter`: jump to the agent and close the panel.
- `Esc`, or `Backspace` on an empty query: back to the agents. `M-Space` or `Ctrl-c`: close.

### Search

`M-s` opens the same panel ready to type, in the centre of the client (80 columns by 60%,
`@agent-radar-search-width` and `@agent-radar-search-height`). Use it to go to sessions and project folders. The
list shows every session in creation order (the numbers match `M-1`–`M-9`). Type words to keep only the sessions
whose name or agent titles contain all of them. Agents are hidden until you press `Tab`. Project folders that have
no session show after the sessions.

- Type to search. `Ctrl-u`: clear. `Ctrl-w`: delete a word. `Backspace` on an empty query: back to the agents.
- `Ctrl-n`/`Ctrl-p`, `Ctrl-j`/`Ctrl-k`, or arrows: move.
- `Enter`: jump to the session or agent, or make a session for the project folder. The panel closes.
- `1`–`9` with an empty query: jump to that session. `?` with an empty query: zen view on or off.
- `Tab`: cycle the agents below each listed session: none (the default), only the matching agents, or all agents.
  With none, a session still shows when one of its agents matches.
- `Ctrl-x`: kill the selected session.
- `Esc`: back to the agents (close if the panel opened with `M-s`). `M-Space`, `M-s`, or `Ctrl-c`: close.

Options:

- `@agent-radar-search-key` (default `M-s`; empty to not bind a key).
- `@agent-radar-projects`: the project folders, separated by spaces (default `~/code/*`). `DIR/*` gives each
  folder in `DIR`; `DIR` gives that folder. The session name is the folder name with `.` changed to `_`.
- `@agent-radar-new-session`: the shell command that makes a session. `$1` is the name and `$2` is the folder
  (default `tmux new-session -ds "$1" -c "$2"`).

## Agent and session keys

These keys move between agents and sessions without the panel:

- `M-u`: go to the next agent that needs you. Awaiting agents come first, longest waiting first, then done
  agents. A visit acknowledges a done agent, so repeated presses empty the list.
- `M-n` and `M-p`: go to the next or previous agent, in session, window, and pane order. They wrap.

If no agent is available, tmux shows a short message. Set `@agent-radar-cycle-attention-key`,
`@agent-radar-cycle-next-key`, or `@agent-radar-cycle-prev-key` to change a key, or to an empty value to not bind it.
The command is `agent-radar cycle <attention|next|prev> PANE_ID`.

- `M-1` to `M-9`: go to the session with that number in the panel.
- `M->` and `M-<`: go to the next or previous session, in panel order. They wrap.

Set `@agent-radar-session-jump-prefix` (default `M-`), `@agent-radar-session-next-key`, or
`@agent-radar-session-prev-key` to change the keys, or to an empty value to not bind them.
The command is `agent-radar session <next|prev|NUMBER> PANE_ID`.

## Copilot hook

Install or update the descriptor:

```bash
tmux/plugins/agent-radar/bin/agent-radar setup install
tmux/plugins/agent-radar/bin/agent-radar setup doctor
```

Setup creates the state directory and writes the descriptor with the absolute path of the plugin.

Copilot lifecycle events are the sole status source. Agent Radar uses public
tool and notification hooks for dialogs that need attention, completion hooks
to clear them, and session hooks to add or remove panes.

Copilot does not expose turn cancellation as a public hook. This setup
intentionally compensates with an untracked user extension at
`~/.copilot/extensions/agent-radar/extension.mjs`; it subscribes to the
Extension SDK's session `abort` event and forwards root-turn cancellation to
`agent-radar hook abort`.

## Commands

```text
agent-radar list                               print the detected agents (for debugging)
agent-radar notifications                      print the agents that need attention, for sketchybar
agent-radar ack PANE_ID                        mark the done agent in PANE_ID as seen (focus hooks)
agent-radar refresh [--notify]                 set @agent-radar-status-text for each session (session hooks)
agent-radar hook [EVENT]                       read a Copilot hook event on stdin
agent-radar setup install|doctor               install or check the Copilot hook
agent-radar panel                              open the agents panel; AGENT_RADAR_PANE names the target pane
agent-radar cycle next|prev|attention PANE_ID  go to another agent
agent-radar session next|prev|NUMBER PANE_ID   go to another session, in panel order
```

External consumers use these commands. They do not scan panes or compute status precedence again.

## Environment variables

All variables start with `AGENT_RADAR_`. The runtime does not read tmux options. `agent-radar.tmux` reads the options
one time and puts these variables in `@agent-radar-runtime-command`:

- `AGENT_RADAR_STATE_DIR`, `AGENT_RADAR_DONE_TTL`, and `AGENT_RADAR_ON_CHANGE`.
- `AGENT_RADAR_COLOR_*`, one for each `@agent-radar-color-*` option.

The panel gets `AGENT_RADAR_PANE` (the pane that opened it) and `AGENT_RADAR_SEARCH` (`1` opens the search). Other
variables:

- `AGENT_RADAR_BIN`: the binary that `agent-radar.tmux`, `setup`, and SketchyBar use.
- `AGENT_RADAR_COPILOT_DESCRIPTOR` and `AGENT_RADAR_COPILOT_HOOK_DIR`: where `setup` writes the hook descriptor.
- `AGENT_RADAR_HOOK_DEBUG`: `hook` reports errors instead of exiting with success.
- `AGENT_RADAR_NOTIFY=0`: `refresh --notify` does not run `AGENT_RADAR_ON_CHANGE`.

For tests only: `AGENT_RADAR_TMUX_BIN`, `AGENT_RADAR_PS_FILE`, `AGENT_RADAR_NOW`, `AGENT_RADAR_LOCK_STALE`,
`AGENT_RADAR_HOOK_PID`, and `AGENT_RADAR_REFRESH=0` (`hook` does not refresh).

## Tests

Run the complete development validation workflow from the required tmux pane:

```bash
cd tmux/plugins/agent-radar
./scripts/dev-check
```

The workflow formats, tests, builds, and runs every acceptance test against the
newly built `target/release/agent-radar`. It does not change the live plugin.
After validation passes, install the candidate separately:

```bash
install -m 755 target/release/agent-radar bin/agent-radar
```

Behavior tests under `tests/integration/` launch the compiled CLI against
reusable fake tmux, process, session, and pane fixtures. They assert public
commands, hook input, generated descriptors, and session-scoped status output
rather than calling implementation modules. Shell tests under `tests/system/`
remain only for the actual tmux entrypoint, live tmux integration of the agents
panel, and plugin relocation boundaries.

The suite also guards the hot paths: full scans must not resolve tmux options at runtime. Status paints read a
session-scoped tmux option directly, so switching sessions does not start a process or wait for an asynchronous `#()`
result.

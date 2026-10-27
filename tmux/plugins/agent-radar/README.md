# Agent Radar

Local tmux plugin that finds Copilot CLI panes, shows their status in tmux, and moves you to them from a floating
agents panel or with global keys.

## Architecture

- `agent-radar.tmux` reads the options one time, and sets the key bindings, the tmux hooks, and one `status-right`
  fragment.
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
- `src/panel/` holds the ratatui agents panel and the global keys:
  - `model.rs` builds a snapshot, `view.rs` draws it, and `app.rs` runs the keyboard loop.
  - `fuzzy.rs` matches the agent search, `projects.rs` finds the project folders, and `git.rs` reads branches.
  - `poke.rs` wakes the open panels after each status refresh.
  - `cycle.rs` and `session.rs` run the agent keys and the session keys.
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

The `@agent-radar-color-*` options in `agent-radar.tmux` set the colors.

The status fragment is `#{@agent-radar-status-text}`. `refresh` sets this session option. It shows only the numbered
sessions, colored by agent status. The current session is a badge on `@agent-radar-color-pill-bg`.

A completed pane stays `done` in the status bar and the agents panel until its next lifecycle event, or until you
go to the pane. When you select the pane, window, or session, or when the pane gets focus, the plugin acknowledges
the completion. `@agent-radar-done-ttl` only sets how long external consumers, such as SketchyBar, show a completion
that is not acknowledged.

After you change `@agent-radar-state-dir`, run setup again, so that the Copilot hook descriptor uses the same
directory.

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

Copilot lifecycle events are the only status source. Agent Radar uses the public tool and notification hooks for
dialogs that need attention, the completion hooks to clear them, and the session hooks to add or remove panes.

Copilot does not have a public hook for turn cancellation. To fill this gap, an untracked user extension at
`~/.copilot/extensions/agent-radar/extension.mjs` subscribes to the session `abort` event of the Extension SDK. It
sends the cancellation of a root turn to `agent-radar hook abort`.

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

Run the full development check in a tmux window:

```bash
cd tmux/plugins/agent-radar
./scripts/dev-check
```

The check formats, tests, and builds the code. Then it runs every acceptance test against the new
`target/release/agent-radar`. It does not change the live plugin. When the check passes, install the new binary:

```bash
install -m 755 target/release/agent-radar bin/agent-radar
```

The behavior tests in `tests/integration/` run the compiled CLI against fake tmux, process, session, and pane
fixtures. They check the public commands, the hook input, the descriptors, and the session status output. They do not
call internal modules.

The shell tests in `tests/system/` check only the real tmux parts:

- `entrypoint-test.sh`: the options, key bindings, hooks, and status fragment of `agent-radar.tmux`.
- `navigation-test.sh` and `panel-test.sh`: the agents panel and the search on a real tmux server.
- `cycle-test.sh` and `session-test.sh`: the agent keys and the session keys on a real tmux server.
- `boundary-test.sh`: the plugin does not depend on its location or on other parts of this repository.

The tests also guard the hot paths: a full scan must not read tmux options at runtime. The status bar reads a session
option directly, so a session switch does not start a process or wait for an asynchronous `#()` result.

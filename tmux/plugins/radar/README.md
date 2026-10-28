# Radar

Local tmux plugin that manages your sessions and watches your Copilot CLI agents. It has three parts:

- **Sessions.** Radar numbers the sessions in creation order. You go to a session by its number, by previous and
  next, or by search. The search also lists project folders, and Enter on a folder makes a session for it.
- **Agents.** Copilot hooks tell Radar the status of each Copilot pane: working, awaiting you, done, or idle. You go
  to an agent from a panel or with global keys.
- **Status bar.** `status-right` shows the session numbers. The color of each number is the most urgent status of
  the agents in that session. SketchyBar can show the same status in the macOS menu bar.

Run `radar` with no command to search. In a plain terminal, it starts tmux if needed, shows the search full
screen, and attaches to the session, agent, or folder that you select. Inside tmux, it opens the `M-s` popup.
`~/.config/bin/radar` links to `bin/radar`, so the command is on your `PATH`.

Radar is not a daemon. Each key, hook, or focus change runs one short `radar` process.

| Key            | What it does                                                  |
| -------------- | ------------------------------------------------------------- |
| `M-s`          | Search sessions, agents, and project folders                  |
| `M-Space`      | Agents panel for the current session, on the left edge        |
| `M-1` to `M-9` | Go to session N                                               |
| `M-<` `M->`    | Previous or next session                                      |
| `M-;` `M-'`    | Previous or next agent                                        |
| `M-a`          | Next agent that needs your attention                          |

## Architecture

- `radar.tmux` reads the options one time, and sets the key bindings, the tmux hooks, and one `status-right`
  fragment.
- `bin/radar` is the single installed runtime binary. Each command is a subcommand, see
  [Commands](#commands).
- `src/model.rs` and `src/config.rs` define shared domain values and runtime
  configuration without performing I/O.
- `src/render.rs`, `src/scan.rs`, and `src/notify.rs` own presentation, pane-state assembly, and
  notification policy.
- `src/hooks.rs`, `src/refresh.rs`, and `src/setup.rs` coordinate the Copilot
  lifecycle, status publication, and installation workflows.
- `src/state.rs` and `src/tmux.rs` isolate filesystem, tmux, and process
  integration. `src/lib.rs` exports only the `boundary` module, which `src/main.rs` uses.
- `src/panel/` holds the ratatui panel (agents and search) and the global session and agent keys:
  - `model.rs` builds a snapshot, `view.rs` draws it, and `app.rs` runs the keyboard loop.
  - `fuzzy.rs` matches the agent search, `projects.rs` finds the project folders, and `git.rs` reads branches.
  - `poke.rs` wakes the open panels after each status refresh.
  - `cycle.rs` and `session.rs` run the agent keys and the session keys.
- The previous shell implementation is preserved on the
  `vsankar/agent-radar-shell-legacy` branch.
- Runtime state defaults to
  `${XDG_STATE_HOME:-$HOME/.local/state}/radar`.

The plugin never stores prompts or tool inputs.

## Tmux setup

Load the plugin after the rest of the status-bar configuration:

```tmux
set -g @radar-on-change 'sketchybar --trigger agent_notify'
run-shell ~/.config/tmux/plugins/radar/radar.tmux
```

Supported options include:

```tmux
set -g @radar-panel-key 'M-Space'
set -g @radar-status 'on' # 'off' removes the status-right fragment
set -g @radar-done-ttl '3' # external notification duration
set -g @radar-state-dir '/absolute/path/to/radar'
```

The `@radar-color-*` options in `radar.tmux` set the colors.

The status fragment is `#{@radar-status-text}`. `refresh` sets this session option. It shows only the numbered
sessions, colored by agent status. The current session is a badge on `@radar-color-pill-bg`.

A completed pane stays `done` in the status bar and the agents panel until its next lifecycle event, or until you
go to the pane. When you select the pane, window, or session, or when the pane gets focus, the plugin acknowledges
the completion. `@radar-done-ttl` only sets how long external consumers, such as SketchyBar, show a completion
that is not acknowledged.

After you change `@radar-state-dir`, run setup again, so that the Copilot hook descriptor uses the same
directory.

## Agents panel

`M-Space` opens a floating panel (a tmux popup) on the left edge of the client. It does not change your panes or
layouts. It shows the current session first: its number and name in green, and its Copilot agents with status,
pane, and age. One line below sums up the other sessions with status counts (for example
`▸ 3 other sessions ●2 ⠋1`). Press `o` to show one line for each other session that has agents. Press `o` again to
show every session and its agents. The level is kept in `@radar-panel-expand`. The panel updates live while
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
  `@radar-panel-sort`.
- `a`, `w`, `d`, `i`: show only awaiting, working, done, or idle agents. Press
  the same key again to show all.
- `/`: search the agents of all sessions (see below). `r`: rescan. `q`, `Esc`, or `M-Space`: close.
- `?`: zen view on or off. Zen view (the default) hides the git branch, the rule, and the key hints. The choice is
  kept in `@radar-panel-zen`.

The panel is 60 columns wide (`@radar-panel-width`). Set `@radar-panel-key` to change the key.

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
`@radar-search-width` and `@radar-search-height`). Use it to go to sessions and project folders. The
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

- `@radar-search-key` (default `M-s`; empty to not bind a key).
- `@radar-projects`: the project folders, separated by spaces (default `~/code/*`). `DIR/*` gives each
  folder in `DIR`; `DIR` gives that folder. The session name is the folder name with `.` changed to `_`.
- `@radar-new-session`: the shell command that makes a session. `$1` is the name and `$2` is the folder
  (default `tmux new-session -ds "$1" -c "$2"`).

## Session and agent keys

These keys move between sessions and agents without the panel. Each pair of keys next to each other means previous
and next. Shift moves one level up: `M-,` `M-.` for windows (set in `bindings.conf`), `M-<` `M->` for sessions,
and `M-;` `M-'` for agents.

Sessions:

- `M-1` to `M-9`: go to the session with that number in the status bar and the panel.
- `M-<` and `M->`: go to the previous or next session, in panel order. They wrap.

Set `@radar-session-jump-prefix` (default `M-`), `@radar-session-next-key`, or
`@radar-session-prev-key` to change the keys, or to an empty value to not bind them.
The command is `radar session <next|prev|NUMBER> PANE_ID`.

Agents:

- `M-;` and `M-'`: go to the previous or next agent, in session, window, and pane order. They wrap.
- `M-a`: go to the next agent that needs your attention. Awaiting agents come first, longest waiting first, then
  done agents. A visit acknowledges a done agent, so repeated presses empty the list.

If no agent is available, tmux shows a short message. Set `@radar-cycle-attention-key`,
`@radar-cycle-next-key`, or `@radar-cycle-prev-key` to change a key, or to an empty value to not bind it.
The command is `radar cycle <attention|next|prev> PANE_ID`.

## Copilot hook

Install or update the descriptor:

```bash
tmux/plugins/radar/bin/radar setup install
tmux/plugins/radar/bin/radar setup doctor
```

Setup creates the state directory and writes the descriptor with the absolute path of the plugin.

Copilot lifecycle events are the only status source. Radar uses the public tool and notification hooks for
dialogs that need attention, the completion hooks to clear them, and the session hooks to add or remove panes.

Copilot does not have a public hook for turn cancellation. To fill this gap, an untracked user extension at
`~/.copilot/extensions/radar/extension.mjs` subscribes to the session `abort` event of the Extension SDK. It
sends the cancellation of a root turn to `radar hook abort`.

## Commands

```text
radar                                    search; outside tmux, attach to the selection
radar list                               print the detected agents (for debugging)
radar notifications                      print the agents that need attention, for sketchybar
radar ack PANE_ID                        mark the done agent in PANE_ID as seen (focus hooks)
radar refresh [--notify]                 set @radar-status-text for each session (session hooks)
radar hook [EVENT]                       read a Copilot hook event on stdin
radar setup install|doctor               install or check the Copilot hook
radar panel                              open the agents panel; RADAR_PANE names the target pane
radar cycle next|prev|attention PANE_ID  go to another agent
radar session next|prev|NUMBER PANE_ID   go to another session, in panel order
```

When `RADAR_STATE_DIR` is not set, for example when you run `radar` yourself, the binary reads the
`@radar-*` options with one tmux call. Key bindings and Copilot hooks set the variables, so they skip this call.

External consumers use these commands. They do not scan panes or compute status precedence again.

## Environment variables

All variables start with `RADAR_`. The runtime does not read tmux options. `radar.tmux` reads the options
one time and puts these variables in `@radar-runtime-command`:

- `RADAR_STATE_DIR`, `RADAR_DONE_TTL`, and `RADAR_ON_CHANGE`.
- `RADAR_COLOR_*`, one for each `@radar-color-*` option.

The panel gets `RADAR_PANE` (the pane that opened it) and `RADAR_SEARCH` (`1` opens the search). Other
variables:

- `RADAR_BIN`: the binary that `radar.tmux`, `setup`, and SketchyBar use.
- `RADAR_COPILOT_DESCRIPTOR` and `RADAR_COPILOT_HOOK_DIR`: where `setup` writes the hook descriptor.
- `RADAR_HOOK_DEBUG`: `hook` reports errors instead of exiting with success.
- `RADAR_NOTIFY=0`: `refresh --notify` does not run `RADAR_ON_CHANGE`.

For tests only: `RADAR_TMUX_BIN`, `RADAR_PS_FILE`, `RADAR_NOW`, `RADAR_LOCK_STALE`,
`RADAR_HOOK_PID`, and `RADAR_REFRESH=0` (`hook` does not refresh).

## Tests

Run the full development check in a tmux window:

```bash
cd tmux/plugins/radar
./scripts/dev-check
```

The check formats, tests, and builds the code. Then it runs every acceptance test against the new
`target/release/radar`. It does not change the live plugin. When the check passes, install the new binary:

```bash
install -m 755 target/release/radar bin/radar
```

The behavior tests in `tests/integration/` run the compiled CLI against fake tmux, process, session, and pane
fixtures. They check the public commands, the hook input, the descriptors, and the session status output. They do not
call internal modules.

The shell tests in `tests/system/` check only the real tmux parts:

- `entrypoint-test.sh`: the options, key bindings, hooks, and status fragment of `radar.tmux`.
- `navigation-test.sh` and `panel-test.sh`: the agents panel and the search on a real tmux server.
- `cycle-test.sh` and `session-test.sh`: the agent keys and the session keys on a real tmux server.
- `boundary-test.sh`: the plugin does not depend on its location or on other parts of this repository.

The tests also guard the hot paths: a full scan must not read tmux options at runtime. The status bar reads a session
option directly, so a session switch does not start a process or wait for an asynchronous `#()` result.

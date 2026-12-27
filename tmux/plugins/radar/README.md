# Radar

A session manager and a Copilot agent status watcher for tmux, in about 1,000 lines of TypeScript on
[Bun](https://bun.sh).

- No daemon. No resident process. Each command reads tmux, acts, and exits.
- No database. The state of an agent is in its tmux pane options.
- No framework. The panel is `fzf`. The status bar is a tmux format.
- You can read all of it in one sitting. Change it, fork it, or use it as a model for your own plugin.

## What you get

- A status bar fragment that shows the agents that are awaiting you, working, or done.
- A panel (`M-Space`) that lists your sessions and their agents. You can go to a session or an agent, find one, filter
  by status, make a session from a project folder, or kill a session.
- Alt keys to go to the next agent that needs you, and to cycle windows, sessions, and agents.

The rows in the panel do not move when an agent changes status. The selection stays on its row.

Run `radar` with no command to find a session, an agent, or a project folder. Outside tmux, it starts tmux when
necessary, then attaches to your selection.

## Requirements

- tmux 3.3 or later
- fzf 0.73 or later (the panel uses `change-ghost`, `change-with-nth`, and `every`)
- [Bun](https://bun.sh) 1.2 or later, and a POSIX `sh`
- `zoxide` (optional): it sorts the project folders by use

## Install

With TPM:

```tmux
set -g @plugin 'OWNER/radar'
```

Without TPM, add this line to `~/.tmux.conf`:

```tmux
run-shell ~/path/to/radar/radar.tmux
```

Then connect the Copilot CLI hooks:

```sh
~/path/to/radar/bin/radar setup install
```

`setup install` writes one hook file to `~/.copilot/hooks/tmux-agent-status.json`. Each hook runs
`radar hook EVENT`, which sets one pane option and exits. Set `COPILOT_HOME` to use a different folder.

## Keys

Global keys (no prefix). To add your own keys, bind the commands in
[Use it in your own flow](#use-it-in-your-own-flow).

| Key             | Action                              |
| --------------- | ----------------------------------- |
| `M-Space`       | Open the panel                      |
| `M-a`           | Go to the next agent that needs you |
| `M-;` and `M-'` | Go to the previous or next agent    |
| `M-<` and `M->` | Go to the previous or next session  |
| `M-1` to `M-9`  | Go to session 1 to 9                |

Panel keys:

| Key                 | Action                                       |
| ------------------- | -------------------------------------------- |
| `j` `k` `C-j` `C-k` | Move down or up                              |
| `g` `G`             | Go to the first or last row                  |
| `Enter` or `l`      | Go to the selected session, agent, or folder |
| `1` to `9`, `0`     | Go to session 1 to 10                        |
| `/`                 | Find sessions, agents, and project folders   |
| `Tab`               | Show or hide the agents                      |
| `v`                 | Sessions or agents view                      |
| `a` `w` `d` `i`     | Filter: awaiting, working, done, idle        |
| `C-x`               | Kill the selected session                    |
| `r`                 | Refresh                                      |
| `Esc`               | Back: find, filter, `v` view; else close     |
| `q`                 | Close the panel                              |

The top line of the panel shows the view and its count: sessions, and agents after `Tab`, or agents in the `v` view.
When a filter is on, it shows the filter and its count. `/` changes it into the find input.

Press `v` to show only the agents of all sessions: each row has the agent title, status, and age. Radar
remembers the view until tmux stops.

## Options

Set these in `~/.tmux.conf` before the plugin loads.

| Option               | Default       | Meaning                                                  |
| -------------------- | ------------- | -------------------------------------------------------- |
| `@radar-panel-width` | `60`          | The panel width in columns                               |
| `@radar-panel-view`  | `sessions`    | `sessions` or flat `agents` view                         |
| `@radar-projects`    | `~/code/*`    | Project folders for find. `DIR/*` means each subfolder.  |
| `@radar-new-session` | `tmux new...` | The command that makes a session. `$1` name, `$2` folder |
| `@radar-on-change`   | (empty)       | A shell command to run when the agent status changes     |

The colors are Tokyo Night, in `COLORS` in `lib/style.ts`. Radar adds `#{@radar-status-text}` to the end of
`status-right`.

## Use it in your own flow

Radar makes some assumptions, and it gives you some data and commands. The keys and the panel are only one way to
use them.

The assumptions:

- One agent runs in one tmux pane. The pane is the address of the agent.
- The agent CLI has hooks. A hook tells radar when the agent starts, works, asks, stops, or ends.
- You want to see the agent that needs you first: awaiting, then done, then working, then idle.
- A done agent stays done until you look at its pane.
  When the agent stops in the pane that you look at, it goes to idle and does not notify you. This needs
  `set -s focus-events on`, and the terminal must have focus: in another app, you get done.
- A session is a project. A session number is its place in creation order.

The data (tmux options, for your own formats):

| Option                         | Scope   | Value                                       |
| ------------------------------ | ------- | ------------------------------------------- |
| `@radar_state`, `@radar_since` | pane    | The agent state, and the time of the change |
| `@radar_session`               | pane    | The session ID of the agent, from its hooks |
| `@radar-status-text`           | session | The status bar fragment                     |

The commands (`bin/radar`):

| Command                                         | Action                                                  |
| ----------------------------------------------- | ------------------------------------------------------- |
| `event PANE start\|work\|ask\|stop\|error\|end` | Move the agent in PANE to a new state                   |
| `list`                                          | Print the agents, most urgent first (tab separated)     |
| `notifications`                                 | Print `COLOR` and `LINE` records for a bar (SketchyBar) |
| `cycle attention\|next\|prev PANE`              | Go to the next agent that needs you, or the next agent  |
| `session next\|prev\|N PANE`                    | Go to a session                                         |
| `panel`                                         | Open the panel in the current terminal                  |
| `refresh`                                       | Update the status bar                                   |
| `save`                                          | Write the agents and their session IDs to a file        |
| `restore`                                       | Resume the saved agents in their panes                  |

For example, a key that only goes to the next agent that needs you, with no panel:

```tmux
bind-key -n M-g run-shell -b '~/path/to/radar/bin/radar cycle attention "#{pane_id}"'
```

## Restore agents after tmux restarts

`radar save` writes one line for each agent to `$RADAR_STATE_DIR/agents.tsv` (default
`~/.local/state/radar/agents.tsv`): the pane address (`session:window.pane`) and the session ID. `radar restore`
reads the file and types `copilot --resume=ID` in the shell at each address. It types only into a shell, and only
an ID of letters, digits, `_`, and `-`.

Radar does not restore the layout. Use [tmux-resurrect](https://github.com/tmux-plugins/tmux-resurrect) for the
layout, and run radar from its hooks:

```tmux
set -g @resurrect-hook-post-save-all '~/path/to/radar/bin/radar save'
set -g @resurrect-hook-post-restore-all '~/path/to/radar/bin/radar restore'
```

The restored agents start as idle.

## Add an agent

`lib/copilot.ts` changes the Copilot CLI hooks into radar events. Another agent can call `radar event PANE EVENT` from
its own hooks.

## How it works

```text
Copilot CLI hook ──> radar hook EVENT ──> copilot.ts ──> state.ts: set @radar_state ──> refresh
                                                                                         │
          status-right: #{@radar-status-text} <──────────────────────────────────────────┘
          open panels: read tmux again each 2 s
```

Read the modules in this order. Each one starts with a comment, and the types show the data:

1. `lib/tmux.ts` runs tmux. One `tmux` call reads the options, the panes, and the clients: `Pane` and `Snapshot`.
2. `lib/model.ts` makes the model from it: `Agent` and `Model`. `lib/style.ts` supplies the colors and icons.
3. `lib/copilot.ts` changes a Copilot hook into an `Event`, and writes the hook file.
4. `lib/state.ts` is the state machine, the only writer of the pane state. It also writes the status bar.
5. `lib/query.ts` has the `list`, `notifications`, `cycle`, and `session` views.
6. `lib/view.ts` draws the panel rows from the `Model` and a `Panel`. `lib/panel.ts` runs fzf and does the keys.
7. `lib/projects.ts` is the sessionizer. `lib/resume.ts` saves the agents and resumes them.
8. `lib/main.ts` reads the command and calls the modules. `init` (from `radar.tmux`) sets the hooks and the keys.

Notes:

- An agent is a pane whose foreground command is `copilot`. tmux knows this, so a scan starts no `ps`.
- Typing and moving in the panel start no process. A command key runs `bin/radar _key`, which prints fzf actions. A
  key uses the last tmux read, so it starts no `tmux`. When the rows did not change, fzf does not reload. An open
  panel reads tmux again each 2 seconds.
- Working icons use a slow spinner with constant color, at 250 ms per frame. The spinner uses fzf field changes, with
  no extra process.

A hook starts `bun` and one `tmux` call to read, then one `tmux` call to write the state and the status bar. A done
agent becomes idle when you look at its pane. The check is a tmux format, so most focus changes start no process.

`bin/radar` loads the status hook separately from the CLI. A failed status update must not block a Copilot tool call.
Each hook limits each tmux call to 1.5 seconds, within Copilot's five-second deadline. Run `bin/radar list` to
see startup errors that the hook suppresses.

## Tests

The tests are a black-box suite in TypeScript on [Bun](https://bun.sh). Each test starts a private tmux server and does
a check of what you see. The suite does not change your tmux server or your Copilot config.

```sh
cd tests
bun install
bun run lint
bun run typecheck
bun run test
```

The lint rule requires explicit return types for all TypeScript functions and methods, including callbacks in
source files and tests. Constructors cannot have return type annotations.

## Known simplifications

- The panel does not show the pane address of an agent. To show it, the footer would start one process each time
  you move the selection, and the footer height would change.
- An agent under a wrapper process (for example `npx`) does not show: the foreground command must be `copilot`.
- A status change shows in an open panel within 2 seconds, not at once.

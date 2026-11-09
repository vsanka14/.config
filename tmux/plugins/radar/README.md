# Radar

A session manager and a Copilot agent status watcher for tmux, in about 1,200 lines of TypeScript on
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
- fzf 0.70 or later (the panel uses `--listen`, `--footer`, `change-ghost`, `change-with-nth`, and `every`)
- [Bun](https://bun.sh) 1.2 or later, `ps`, and a POSIX `sh`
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

Then connect the Copilot CLI hooks, and do a check of the install:

```sh
~/path/to/radar/bin/radar setup install
~/path/to/radar/bin/radar setup doctor
```

`setup install` writes one hook descriptor to `~/.copilot/hooks/tmux-agent-status.json`. Each hook runs
`radar hook EVENT`, which sets one pane option and exits. Set `COPILOT_HOME` or `RADAR_COPILOT_HOOK_DIR` to use a
different folder.

## Keys

The keys are defaults, not the design. Set `@radar-keys off` to bind no keys, then bind the commands in
[Use it in your own flow](#use-it-in-your-own-flow) to your own keys. Global keys (no prefix):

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
| `s`                 | Sort: priority or grouped                    |
| `z`                 | Show or hide the key hints (zen)             |
| `C-x`               | Kill the selected session                    |
| `r`                 | Refresh                                      |
| `?`                 | Help                                         |
| `Esc`               | Back: find, filter, `v` view; else close     |
| `q`                 | Close the panel                              |

The top line of the panel shows the view and its count: sessions, and agents after `Tab`, or agents in the `v` view.
When a filter is on, it shows the filter and its count. `/` changes it into the find input.

Press `v` to show only the agents of all sessions: each row has the agent title, status, and age. Radar
remembers the view until tmux stops.

## Options

Set these in `~/.tmux.conf` before the plugin loads.

| Option                       | Default       | Meaning                                                  |
| ---------------------------- | ------------- | -------------------------------------------------------- |
| `@radar-keys`                | `on`          | `off`: bind no keys. The hooks and the fragment stay.    |
| `@radar-panel-key`           | `M-Space`     | The key that opens the panel. Empty: no key.             |
| `@radar-panel-width`         | `60`          | The panel width in columns                               |
| `@radar-panel-zen`           | `on`          | Hide the key hints in the panel                          |
| `@radar-panel-sort`          | `priority`    | `priority` or `grouped`                                  |
| `@radar-panel-view`          | `sessions`    | `sessions` or flat `agents` view                         |
| `@radar-projects`            | `~/code/*`    | Project folders for find. `DIR/*` means each subfolder.  |
| `@radar-projects-zoxide`     | `on`          | Put the folders that zoxide knows first                  |
| `@radar-projects-command`    | (empty)       | A command that prints the project folders, one each line |
| `@radar-new-session`         | `tmux new...` | The command that makes a session. `$1` name, `$2` folder |
| `@radar-on-change`           | (empty)       | A shell command to run when the agent status changes     |
| `@radar-status`              | `on`          | Add the fragment to `status-right`                       |
| `@radar-session-jump-prefix` | `M-`          | The prefix for the session digit keys                    |
| `@radar-cycle-*-key`         | see Keys      | `attention`, `next`, `prev`                              |
| `@radar-session-*-key`       | see Keys      | `next`, `prev`                                           |
| `@radar-agent-commands`      | `copilot`     | The process names that make a pane an agent              |
| `@radar-color-*`             | Tokyo Night   | The 16 names in `lib/theme.conf`                         |

To put the fragment in a different place, set `@radar-status off` and use `#{@radar-status-text}` in your format.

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

| Option                                             | Scope   | Value                                       |
| -------------------------------------------------- | ------- | ------------------------------------------- |
| `@radar_state`, `@radar_since`                     | pane    | The agent state, and the time of the change |
| `@radar_top`                                       | session | The most urgent agent state in the session  |
| `@radar_num`                                       | session | The session number                          |
| `@radar_awaiting`, `@radar_working`, `@radar_done` | global  | The number of agents in each state          |
| `@radar-status-text`                               | session | The default fragment                        |

The commands (`bin/radar`):

| Command                                         | Action                                                  |
| ----------------------------------------------- | ------------------------------------------------------- |
| `event PANE start\|work\|ask\|stop\|error\|end` | Move the agent in PANE to a new state                   |
| `list`                                          | Print the agents, most urgent first (tab separated)     |
| `notifications`                                 | Print `COLOR` and `LINE` records for a bar (SketchyBar) |
| `cycle attention\|next\|prev PANE`              | Go to the next agent that needs you, or the next agent  |
| `session next\|prev\|N PANE`                    | Go to a session                                         |
| `projects`                                      | Print the project folders                               |
| `panel`                                         | Open the panel in the current terminal                  |
| `refresh`                                       | Update the data options and the open panels             |

For example, a key that only goes to the next agent that needs you, with no panel:

```tmux
set -g @radar-keys off
bind-key -n M-g run-shell -b '~/path/to/radar/bin/radar cycle attention "#{pane_id}"'
```

## Add an agent

An adapter changes the hook events of one agent CLI into the radar events. `lib/agents/copilot.ts` is the adapter for
the Copilot CLI. To add an agent, copy it to `lib/agents/NAME.ts`, change it, and set `RADAR_AGENT=NAME`. The interface
is in `lib/agents/adapter.ts`. An agent with
no adapter can call `radar event PANE EVENT` from its own hooks.

## How it works

```text
Copilot CLI hook ──> radar hook EVENT ──> adapter ──> state.ts: set @radar_state ──> refresh
                                                                                      │
          status-right: #{@radar-status-text} <───────────────────────────────────────┤
          open panels: POST to the fzf --listen socket <──────────────────────────────┘
```

- `radar.tmux` runs `bin/radar init`. `lib/init.ts` sets the option defaults and the tmux hooks, then the optional
  fragment and keys. Then it exits.
- `bin/radar` is the command line. It runs `lib/main.ts`, which reads the command and calls the modules.
- `lib/agents/copilot.ts` is the adapter. `lib/state.ts` is the state machine, the only writer of the pane state.
- `lib/tmux.ts` runs tmux. One `tmux` call reads the options, the panes, and the clients. `lib/model.ts` makes the
  model from it: the sessions, the agents, and the colors. The views read the model: `status.ts` (the data options),
  `query.ts` (list, notifications, cycle, session), and `panel-view.ts` (the panel rows).
- An agent is a pane whose foreground command is an agent command. tmux knows this, so most scans start no `ps`. `ps`
  runs only for a pane that has an agent state but another foreground command, such as a wrapper.
- `lib/panel.ts` drives fzf. Typing and moving start no process. A command key runs `bin/radar _key`, which prints fzf
  actions. A key uses the last scan, so it starts no `tmux`. When the rows did not change, fzf does not reload. An open
  panel scans again each 2 seconds and when a hook pokes its socket.
- Working icons use a slow spinner with constant color, at 250 ms per frame, on both the session row and the agent
  row. The spinner uses fzf field changes, with no extra process.
- `lib/projects.ts` is the sessionizer. `lib/setup.ts` writes and checks the hook descriptor. `lib/theme.conf` has the
  colors.

A hook starts `bun` and one `tmux` call to read, then one `tmux` call to write the state and the status bar. A done
agent becomes idle when you look at its pane. The check is a tmux format, so most focus changes start no process.

## Tests

The tests are a black-box suite in TypeScript on [Bun](https://bun.sh). Each test starts a private tmux server and does
a check of what you see. The suite does not change your tmux server or your Copilot config.

```sh
cd tests
bun install
bun run test
```

## Known simplifications

- The panel does not show the pane address of an agent. To show it, the footer would start one process each time
  you move the selection, and the footer height would change.
- An agent under a wrapper process (for example `npx`) shows only after its first hook gives it a state.

# Radar Lite

A session manager and a Copilot agent status watcher for tmux, in about 500 lines of POSIX `sh` and `awk`.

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

## Requirements

- tmux 3.3 or later
- fzf 0.70 or later (the panel uses `--listen`, `--footer`, `change-ghost`, `change-with-nth`, and `every`)
- `curl`, `awk`, `ps`, and a POSIX `sh`
- `zoxide` (optional): it sorts the project folders by use

## Install

With TPM:

```tmux
set -g @plugin 'OWNER/radar-lite'
```

Without TPM, add this line to `~/.tmux.conf`:

```tmux
run-shell ~/path/to/radar-lite/radar.tmux
```

Then connect the Copilot CLI hooks, and do a check of the install:

```sh
~/path/to/radar-lite/bin/radar setup install
~/path/to/radar-lite/bin/radar setup doctor
```

`setup install` writes one hook descriptor to `~/.copilot/hooks/radar.json`. Each hook runs `radar hook EVENT`, which
sets one pane option and exits. Set `COPILOT_HOME` or `RADAR_COPILOT_HOOK_DIR` to use a different folder.

## Keys

Global keys (no prefix):

| Key                 | Action                                      |
| ------------------- | ------------------------------------------- |
| `M-Space`           | Open the panel                              |
| `M-a`               | Go to the next agent that needs you         |
| `M-;` and `M-'`     | Go to the previous or next agent            |
| `M-<` and `M->`     | Go to the previous or next session          |
| `M-1` to `M-9`      | Go to session 1 to 9                        |

Panel keys:

| Key                      | Action                                           |
| ------------------------ | ------------------------------------------------ |
| `j` `k` `C-j` `C-k`      | Move down or up                                  |
| `g` `G`                  | Go to the first or last row                      |
| `Enter` or `l`           | Go to the selected session, agent, or folder     |
| `1` to `9`, `0`          | Go to session 1 to 10                            |
| `/`                      | Find sessions, agents, and project folders       |
| `Tab`                    | Show or hide the agents                          |
| `a` `w` `d` `i`          | Filter: awaiting, working, done, idle            |
| `s`                      | Sort: priority or grouped                        |
| `z`                      | Show or hide the key hints (zen)                 |
| `C-x`                    | Kill the selected session                        |
| `r`                      | Refresh                                          |
| `?`                      | Help                                             |
| `Esc` or `q`             | Close find, or close the panel                   |

## Options

Set these in `~/.tmux.conf` before the plugin loads.

| Option                    | Default         | Meaning                                                  |
| ------------------------- | --------------- | -------------------------------------------------------- |
| `@radar-panel-key`        | `M-Space`       | The key that opens the panel. Empty: no key.             |
| `@radar-panel-width`      | `60`            | The panel width in columns                               |
| `@radar-panel-zen`        | `on`            | Hide the key hints in the panel                          |
| `@radar-panel-sort`       | `priority`      | `priority` or `grouped`                                  |
| `@radar-projects`         | `~/code/*`      | Project folders for find. `DIR/*` means each subfolder.  |
| `@radar-projects-zoxide`  | `on`            | Put the folders that zoxide knows first                  |
| `@radar-new-session`      | `tmux new...`   | The command that makes a session. `$1` name, `$2` folder |
| `@radar-done-ttl`         | `3`             | Seconds that a new done status counts as a notification  |
| `@radar-on-change`        | (empty)         | A shell command to run when the agent status changes     |
| `@radar-status`           | `on`            | Add the fragment to `status-right`                       |
| `@radar-session-jump-prefix` | `M-`         | The prefix for the session digit keys                    |
| `@radar-cycle-*-key`      | see Keys        | `attention`, `next`, `prev`                              |
| `@radar-session-*-key`    | see Keys        | `next`, `prev`                                           |
| `@radar-color-*`          | Tokyo Night     | `awaiting working done idle accent muted dim pill-bg`    |

To put the fragment in a different place, set `@radar-status off` and use `#{@radar-status-text}` in your format.

## How it works

```text
Copilot CLI hook ──> radar hook EVENT ──> set-option -p @radar_state ──> radar refresh
                                                                          │
                     status-right: #{@radar-status-text} <────────────────┤
                     open panels: curl --unix-socket (fzf --listen) <─────┘
```

- `radar.tmux` sets the options, the tmux hooks, and the keys. Then it exits.
- `bin/radar` is the command line. It has one function for each command.
- `lib/radar.awk` is the scan. It reads one `tmux` output on stdin, plus `ps`, and writes the status, the agent
  list, or the panel rows.
- `lib/panel.sh` drives fzf. Each key sources `bin/radar` in fzf's shell and prints fzf actions. A key uses the last
  scan, so it starts only `awk`. When the rows did not change, fzf does not reload. An open panel scans again each
  2 seconds and when a hook pokes its socket.
- The working icon spins with no process: each agent row has one field for each spinner frame, and
  `every(0.1):change-with-nth(...)` shows the next field.
- `lib/setup.sh` writes and checks the hook descriptor.

A hook starts one `tmux` command: tmux formats read the old state, choose the new state, and add the time. A done
agent becomes idle when you look at its pane. The check is a tmux format, so most focus changes start no process.

## Tests

The tests are a black-box suite in TypeScript on [Bun](https://bun.sh). Each test starts a private tmux server and
does a check of what you see. The suite does not change your tmux server or your Copilot config.

```sh
cd tests
bun install
bun run test
```

## Known simplifications

- The spinner shows only in the agent rows, not in the session counts or the status bar.
- The agent detail (pane, status, and age) shows in the footer, not on a second row.

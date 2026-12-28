# Radar

Radar manages tmux sessions and shows which Copilot agents need your attention.

Run `radar` to search sessions, agents, and project folders. Outside tmux, Radar starts tmux if necessary
and attaches to your selection.

- **Manage sessions.** Switch sessions, start one from a project folder, or close a session from the panel.
- **Track agents.** Group agents by session or show all agents in one list. Filter by `awaiting`, `working`,
  `done`, or `idle`. The panel updates every two seconds without moving rows when an agent changes state.
- **Find work that needs attention.** `radar cycle attention` takes you to agents that need input first,
  then to agents with finished work. With multiple sessions, the status bar colors each session number
  by its most urgent agent state.
- **Resume after a restart.** `radar save` records Copilot session IDs and pane addresses.
  After tmux-resurrect restores the layout, `radar restore` resumes each agent only if its pane runs a shell.

## Architecture

```mermaid
flowchart LR
    Copilot[Copilot CLI hooks] --> Radar[Radar state updates]
    Focus[tmux focus events] --> Radar
    Radar --> Panes[tmux pane options]
    Radar --> Bar[tmux status bar]
    Panes --> Panel[fzf panel]
    Panes --> CLI[radar list and navigation]
    Panes --> Notify[radar notifications] --> SketchyBar
```

Radar stores each agent's state in `@radar_state` on its pane. It needs no daemon or database.
Radar recognizes an agent only when tmux reports `copilot` as the foreground command.

`radar list --json` returns agents in attention order with `pane`, `session`, `target`, `title`, `state`, `since`
and `path`. Use `radar list --json --session-of "$TMUX_PANE"` to limit the list to the caller's session.

When work finishes in another pane, the agent stays `done` until you view that pane.
With `set -s focus-events on`, work that finishes in the focused pane goes directly to `idle`.

## Setup

Use tmux 3.3+, fzf 0.73+, [Bun](https://bun.sh) 1.2+, and a POSIX `sh`. Optionally, install `zoxide`
to sort project folders by use.

[tmux.conf](../../tmux.conf) loads `radar.tmux` and configures project folders, new sessions, SketchyBar,
and tmux-resurrect. To install the Copilot hooks, run:

```sh
~/.config/tmux/plugins/radar/bin/radar setup install
```

This writes `~/.copilot/hooks/tmux-agent-status.json`. Set `COPILOT_HOME` to use a different directory.

## Tests

Follow the [hook safety rules](AGENTS.md) before editing Radar. From the root of the isolated dotfiles copy,
run the [Radar checks](../../../dotfiles/README.md#checks) with the copy's executable, not the one on `PATH`:

```sh
(cd tmux/plugins/radar/tests && bun install --frozen-lockfile)
./bin/dotfiles check shell radar
```

For a copy of the Radar directory alone, run `bun install --frozen-lockfile` in `tests/`, then
`bun run lint && bun run typecheck && bun run test`. The tests use private tmux servers.

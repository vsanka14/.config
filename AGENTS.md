# Working on these dotfiles

This checkout is the live macOS configuration in `~/.config`. Changes can affect running applications.
Check `git status` first. Keep unrelated edits out of the change and commit only on request.

## Before editing

- Read [SketchyBar instructions](sketchybar/AGENTS.md) before changing the bar or its event handlers.
- Read [Radar instructions](tmux/plugins/radar/AGENTS.md) before changing Radar, including generated colors.
  Copilot runs Radar hooks from this checkout. Test changes in an isolated copy before installing them.
- Follow the [Midnight palette guide](theme/README.md) for shared colors. Edit `theme/midnight.json`,
  not the generated values. Keep opacity in the application configuration.

## How the tools work together

- Kitty runs tmux. `tmux/tmux.conf` loads the theme, bindings, modes, and plugins in order.
  Reload the entry point, not just `tmux/theme.conf`, which resets `status-right`.
- Radar owns agent state. Use `@radar_state` for pane icons and `radar notifications` for SketchyBar.
  Do not add another pane scan or polling process.
- AeroSpace sends workspace changes to SketchyBar. Keep the laptop and external display profiles.
  Edit `aerospace/defaults.toml`, not the generated `aerospace/aerospace.toml`.
- Zsh loads `zsh/.zshrc`. Oh My Posh reads `ohmyposh-theme.json`.

## Changes and previews

- Keep the keyboard controls, transparent backgrounds, and Midnight colors unless the user requests a change.
  Preview one visual change at a time before applying it across tools.
- Prefer TypeScript on Bun for new tools. Keep macOS shell scripts compatible with Bash 3.2.
- Run checks in a separate tmux window in the current session. Use `tmux send-keys` and `tmux capture-pane`.
  Do not type into busy panes, restart the main tmux server, or replace a running shell.
- For tmux changes, use a private server (`tmux -L <unique-name> -f /dev/null new-session -d`).
  Use the same `-L` name for every command, including cleanup.
- Run `bash -n` on each changed Bash script. For plugin changes, run the checks in the
  [Radar](tmux/plugins/radar/README.md#tests) or [Pull Requests](tmux/plugins/prs/README.md#tests) guide.
- For palette changes, run `bun theme/generate.ts --check` and review the diff before reloading.
  See [reload instructions](theme/README.md#reload). For AeroSpace changes, press `Ctrl+Shift+R`.

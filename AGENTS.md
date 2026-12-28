# Working on these dotfiles

This checkout is the live macOS configuration in `~/.config`. Changes can affect running applications.
Check `git status` first. Keep unrelated edits out of the change and commit only on request.

## Before editing

- Read [Radar instructions](tmux/plugins/radar/AGENTS.md) before changing Radar, including generated colors.
  Copilot runs these hooks live. Test in an isolated copy first.
- Read [SketchyBar instructions](sketchybar/AGENTS.md) before changing the bar or its event handlers.
  Keep both display profiles. `display/profile.sh` owns monitor detection and the cached profile.
- Edit [AeroSpace defaults](aerospace/defaults.toml) and `theme/midnight.json`, not generated files.
  Follow the [palette guide](theme/README.md). Keep opacity in each application.
  Preserve keyboard controls, transparency and colors unless asked to change them.
- Use `@radar_state` for pane icons and `radar notifications` for SketchyBar. Do not add pane scans or polling.
  Query window pairs with `bash tmux/scripts/pair-window.sh status "$TMUX_PANE"`.
- Prefer TypeScript on Bun for new tools. Keep macOS shell scripts compatible with Bash 3.2.

## Verify without disrupting the desktop

- Run `dotfiles check` with the [relevant targets](dotfiles/README.md#checks). Use `dotfiles doctor` for setup issues.
  Run `bash -n` on changed Bash scripts not covered by `shell`.
- Use `tmux send-keys` and `tmux capture-pane` in a separate window in the current session.
  Never type into busy panes, replace a running shell or restart the main server.
- Test tmux changes on a private server: `tmux -L <unique-name> -f /dev/null new-session -d`.
  Use the same `-L` name for every command, including cleanup.
- Review the diff before a [live reload](theme/README.md#reload). Preview one visual change at a time.
  Use `Ctrl+Shift+R` for AeroSpace to preserve the current gaps.
  Reload `tmux/tmux.conf`, not `tmux/theme.conf` alone. The latter resets `status-right`.

# Editing SketchyBar

Keep the current appearance and both display profiles unless the user requests a change.
Use the [Midnight palette guide](../theme/README.md) for shared colors.
Use Bash 3.2 on macOS. Use indexed arrays, not associative arrays or `mapfile`.

## Display profiles

`../display/profile.sh` owns monitor detection and the cached profile. `../display/on-change.sh` updates the
cache and notifies Kitty and SketchyBar. Use `--startup` from `sketchybarrc` to avoid a recursive reload.
Keep the laptop bar smaller, with the battery instead of the front app.
`plugins/mode.sh` aligns the bar with the AeroSpace gaps.

## Workspaces

Edit [AeroSpace defaults](../aerospace/defaults.toml), not the generated `aerospace.toml`.
The `aerospace_workspace_change` event supplies `FOCUSED_WORKSPACE` and `PREV_WORKSPACE`.
Query AeroSpace for the focused workspace only when the event does not supply it, such as on startup or reload.

Keep one hidden `workspace_observer` for the workspace row. Do not subscribe each icon.
`plugins/aerospace.sh` updates all icons and the shared `workspace_highlight` in one `sketchybar` call.
Separate calls can cancel the animation in progress.

- `sketchybarrc` passes `SPACE_STEP` so the highlight moves by the tile width plus the gap on either display.
- On a workspace change, pan the highlight and lift the focused icon as the highlight arrives.
  Keep the base and accent layers together. Reset all vertical offsets to zero, even after rapid switches.
- On startup or reload, position the highlight without animation. SketchyBar durations use 60 Hz frames.

When adding a workspace, update the bindings and app assignments in AeroSpace. In `sketchybarrc`, update
`SPACE_ICONS` and the workspace loop. In `plugins/aerospace.sh`, update the ID check, loop and focused colors.
Update `workspace-muted.sh` for the initial and inactive colors. Only four-character glyphs use an accent layer.

## Agent notifications

[Radar](../tmux/plugins/radar/README.md) owns agent state. `tmux/tmux.conf` sets `@radar-on-change` to trigger
`agent_notify`. Keep SketchyBar out of Radar and do not add another pane scan.

The hidden `agent` item runs `plugins/agent.sh`. It counts `LINE` records from `radar notifications`, one per
session that needs attention. The periodic update also catches pane closures and process exits.
Keep `agent.awaiting` and `agent.done` separate. Hide each badge when its count reaches zero.
Do not hide a badge that became active again during its exit animation.

## Checks

Run from the repository root in a separate tmux window. Run ShellCheck if installed.

```bash
for file in sketchybar/sketchybarrc sketchybar/workspace-muted.sh sketchybar/plugins/*.sh; do
    bash -n "$file" || break
done
shellcheck sketchybar/sketchybarrc sketchybar/workspace-muted.sh sketchybar/plugins/*.sh
sketchybar --reload
focused="$(aerospace list-workspaces --focused)"
sketchybar --trigger aerospace_workspace_change "FOCUSED_WORKSPACE=$focused"
sketchybar --query workspace_observer
sketchybar --query workspace_highlight
sketchybar --query "space.$focused"
```

Check that the observer stays hidden and subscribed. The highlight must align with the focused icon.
After switching workspaces, check that the icon returns to `y_offset=0`.

For agent notification changes, follow the [Radar instructions](../tmux/plugins/radar/AGENTS.md) before editing
Radar. Compare the visible badges with the sessions in the notification output, not the hidden `agent` item.

```bash
sh -n tmux/plugins/radar/radar.tmux
bash -n sketchybar/plugins/agent.sh
(cd tmux/plugins/radar/tests && bun run test)
tmux/plugins/radar/bin/radar notifications
sketchybar --trigger agent_notify
sketchybar --query agent.awaiting
sketchybar --query agent.done
```

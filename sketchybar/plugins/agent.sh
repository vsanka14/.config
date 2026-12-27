#!/bin/bash

# Single owner of the agent menu-bar items: one pill for each kind that needs attention, each with the Copilot
# icon. The `agent` item is never drawn; it only runs this script.
#   - `agent.awaiting`: "⏸ N awaiting", red, on a red tint.
#   - `agent.done`:     "✓ M done", green, on a green tint.
# Each badge has its own color, so an awaiting and a done agent never merge into one color. A badge stays until its
# agents leave that state: a done agent stays until you look at its pane, the same as the tmux status bar. The
# items are hidden when no agent is awaiting or done.
# Radar runs `@radar-on-change` on real transitions. The counts and the icon color come from its `notifications`
# API (one LINE per session; the COLOR record is not used), so this plugin never duplicates the pane scan.
#
# Bash 3.2 (macOS) safe: indexed arrays only, no associative arrays / mapfile.

ITEM=${NAME:-agent}
ENGINE=${RADAR_BIN:-$HOME/.config/tmux/plugins/radar/bin/radar}

BADGE_PADDING=${BADGE_PADDING:-9}
out=$("$ENGINE" notifications 2>/dev/null) || out=

awaiting_count=0
done_count=0
while IFS=$'\t' read -r tag field_a field_b; do
  case "$tag" in
    LINE)
      case "$field_b" in
        awaiting) awaiting_count=$((awaiting_count + 1)) ;;
        done) done_count=$((done_count + 1)) ;;
      esac
      ;;
  esac
done <<EOF
$out
EOF

badge_states() {
  sketchybar --query "$ITEM.done" --query "$ITEM.awaiting" |
    jq -r '[.name,.geometry.drawing,.icon.highlight,.icon.highlight_color[-6:],
            .geometry.background.color[-6:],.label.value] | @tsv'
}

# SketchyBar changes the highlight flag at the start of the fade. Use it
# to distinguish an exit in progress from a badge that is still active.
args=()
closing=()
while IFS=$'\t' read -r name drawing active rgb tint label; do
  case "$name" in
    "$ITEM.awaiting") count=$awaiting_count; text="⏸ $count awaiting" ;;
    "$ITEM.done") count=$done_count; text="✓ $count done" ;;
    *) continue ;;
  esac
  if (( count > 0 )); then
    if [[ $drawing == on && $active == on ]]; then
      [[ $label == "$text" ]] || args+=(--animate linear 0 --set "$name" "label=$text")
      continue
    fi
    args+=(--animate tanh 11 --set "$name" drawing=on "label=$text"
           icon.width=dynamic label.width=dynamic "padding_left=$BADGE_PADDING"
           "background.color=0xcc$tint" "background.border_color=0x26$rgb"
           icon.highlight=on label.highlight=on)
  elif [[ $drawing == on && $active == on ]]; then
    args+=(--animate tanh 10 --set "$name" icon.width=0 label.width=0
           "padding_left=-$BADGE_PADDING" "background.color=0x00$tint" "background.border_color=0x00$rgb"
           --animate sin 6 --set "$name" icon.highlight=off label.highlight=off)
    closing+=("$name")
  fi
done < <(badge_states)

(( ${#args[@]} )) && sketchybar "${args[@]}"

# Drawing is not animatable. Do not hide a badge that reopened during the fade.
if (( ${#closing[@]} )); then
  sleep 0.22
  for name in "${closing[@]}"; do
    if sketchybar --query "$name" | jq -e '.icon.highlight == "off"' >/dev/null; then
      sketchybar --set "$name" drawing=off
    fi
  done
fi

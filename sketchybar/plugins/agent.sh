#!/bin/bash

# Single owner of the `agent` menu-bar items: the `agent` icon and one badge for each kind that needs attention,
# in one pill (the `agent_container` bracket; `agent.end` is its right margin).
#   - `agent.awaiting`: "⏸ N awaiting", red, on a red tint.
#   - `agent.done`:     "✓ M done", green, on a green tint.
# Each badge has its own color, so an awaiting and a done agent never merge into one color. A badge stays until its
# agents leave that state: a done agent stays until you look at its pane, the same as the tmux status bar. The
# items are hidden when no agent is awaiting or done.
# Radar runs `@radar-on-change` on real transitions. The counts and the icon color come from its `notifications`
# API (one LINE per session), so this plugin never duplicates the pane scan.
#
# Bash 3.2 (macOS) safe: indexed arrays only, no associative arrays / mapfile.

ITEM=${NAME:-agent}
ENGINE=${RADAR_BIN:-$HOME/.config/tmux/plugins/radar-lite/bin/radar}

# Tokyo Night Moon accents, aligned with the tmux pill/radar colours.
COLOR_AWAITING=0xfff7768e
COLOR_DONE=0xff3fb950
COLOR_OTHER=0xff7dcfff
# Badge backgrounds: a tint of the badge color.
BG_AWAITING=0x33f7768e
BG_DONE=0x333fb950

# `#rrggbb` (engine output) -> `0xffrrggbb` (SketchyBar).
hex_to_color() {
  local h=${1#\#}
  case "$h" in
    [0-9A-Fa-f][0-9A-Fa-f][0-9A-Fa-f][0-9A-Fa-f][0-9A-Fa-f][0-9A-Fa-f]) printf '0xff%s' "$h" ;;
    *) printf '%s' "$COLOR_OTHER" ;;
  esac
}

hide_item() {
  sketchybar --set "$ITEM" drawing=off --set "$ITEM.awaiting" drawing=off \
    --set "$ITEM.done" drawing=off --set "$ITEM.end" drawing=off >/dev/null 2>&1
}

[ -x "$ENGINE" ] || { hide_item; exit 0; }

runtime_command=
if [ -z "${RADAR_BIN:-}" ] &&
   [ -z "${RADAR_STATE_DIR:-}" ] &&
   command -v tmux >/dev/null 2>&1; then
  runtime_command=$(tmux show-option -gqv @radar-runtime-command 2>/dev/null) ||
    runtime_command=
fi
case "$runtime_command" in
  env\ */radar)
    out=$(/bin/sh -c "$runtime_command notifications" 2>/dev/null)
    ;;
  *)
    out=$("$ENGINE" notifications 2>/dev/null)
    ;;
esac
if [ -z "$out" ]; then
  hide_item
  exit 0
fi

color=
awaiting_count=0
done_count=0
while IFS=$'\t' read -r tag field_a field_b; do
  case "$tag" in
    COLOR) color=$field_a ;;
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

icon_color=$(hex_to_color "${color:-#7dcfff}")

if [ "$awaiting_count" -eq 0 ] && [ "$done_count" -eq 0 ]; then
  hide_item
  exit 0
fi

# badge KIND COUNT LABEL COLOR BACKGROUND: the sketchybar arguments that show the badge, or hide it when COUNT is 0.
badge() {
  if [ "$2" -gt 0 ]; then
    args+=(--set "$ITEM.$1" drawing=on "label=$3" "label.color=$4" "background.color=$5")
  else
    args+=(--set "$ITEM.$1" drawing=off)
  fi
}

args=()
badge awaiting "$awaiting_count" "⏸ $awaiting_count awaiting" "$COLOR_AWAITING" "$BG_AWAITING"
badge done "$done_count" "✓ $done_count done" "$COLOR_DONE" "$BG_DONE"

sketchybar --set "$ITEM" drawing=on "icon.color=$icon_color" "${args[@]}" --set "$ITEM.end" drawing=on >/dev/null 2>&1

exit 0

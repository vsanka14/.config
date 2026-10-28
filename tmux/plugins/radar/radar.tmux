#!/usr/bin/env bash

set -euo pipefail

CURRENT_DIR=$(CDPATH= cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
ENGINE=${RADAR_BIN:-$CURRENT_DIR/bin/radar}
[ -x "$ENGINE" ] || {
  printf 'radar: missing binary at %s\n' "$ENGINE" >&2
  exit 1
}

# The value of a global option, or the fallback when the option is not set. An empty value stays empty.
option() {
  local name=$1 fallback=$2
  if [ -n "$(tmux show-option -gq "$name")" ]; then
    tmux show-option -gqv "$name"
  else
    printf '%s' "$fallback"
  fi
}

shell_quote() {
  printf '%q' "$1"
}

background_hook() {
  local command=$1 failure=$2
  command="$command || tmux display-message $(shell_quote "Radar: $failure failed")"
  printf 'run-shell -b %s' "$(shell_quote "$command")"
}

set_default() {
  local name=$1 value=$2
  [ -n "$(tmux show-option -gqv "$name")" ] || tmux set-option -gq "$name" "$value"
}

set_default @radar-status 'on'
set_default @radar-done-ttl '3'
set_default @radar-state-dir "${XDG_STATE_HOME:-$HOME/.local/state}/radar"
set_default @radar-color-awaiting '#f7768e'
set_default @radar-color-working '#e0af68'
set_default @radar-color-done '#3fb950'
set_default @radar-color-idle '#9ece6a'
set_default @radar-color-accent '#7dcfff'
set_default @radar-color-muted '#565f89'
set_default @radar-color-dim '#414868'
set_default @radar-color-pill-bg '#292e42'
set_default @radar-color-status-bg '#050505'

engine_env="env"
engine_env="$engine_env RADAR_STATE_DIR=$(shell_quote "$(option @radar-state-dir "${XDG_STATE_HOME:-$HOME/.local/state}/radar")")"
engine_env="$engine_env RADAR_DONE_TTL=$(shell_quote "$(option @radar-done-ttl 3)")"
engine_env="$engine_env RADAR_ON_CHANGE=$(shell_quote "$(option @radar-on-change '')")"
engine_env="$engine_env RADAR_COLOR_AWAITING=$(shell_quote "$(option @radar-color-awaiting '#f7768e')")"
engine_env="$engine_env RADAR_COLOR_WORKING=$(shell_quote "$(option @radar-color-working '#e0af68')")"
engine_env="$engine_env RADAR_COLOR_DONE=$(shell_quote "$(option @radar-color-done '#3fb950')")"
engine_env="$engine_env RADAR_COLOR_IDLE=$(shell_quote "$(option @radar-color-idle '#9ece6a')")"
engine_env="$engine_env RADAR_COLOR_ACCENT=$(shell_quote "$(option @radar-color-accent '#7dcfff')")"
engine_env="$engine_env RADAR_COLOR_MUTED=$(shell_quote "$(option @radar-color-muted '#565f89')")"
engine_env="$engine_env RADAR_COLOR_DIM=$(shell_quote "$(option @radar-color-dim '#414868')")"
engine_env="$engine_env RADAR_COLOR_PILL_BG=$(shell_quote "$(option @radar-color-pill-bg '#292e42')")"
engine_env="$engine_env RADAR_COLOR_STATUS_BG=$(shell_quote "$(option @radar-color-status-bg '#050505')")"
engine_command="$engine_env $(shell_quote "$ENGINE")"
tmux set-option -gq @radar-runtime-command "$engine_command"

ack_command="#{@radar-runtime-command} ack #{pane_id}"
ack_hook=$(background_hook "$ack_command" 'pane acknowledgement')
tmux set-hook -g 'after-select-pane[90]' "$ack_hook"
tmux set-hook -g 'after-select-window[90]' "$ack_hook"
tmux set-hook -g 'client-session-changed[90]' "$ack_hook"
tmux set-hook -g 'pane-focus-in[90]' "$ack_hook"

refresh_command="#{@radar-runtime-command} refresh --notify"
refresh_hook=$(background_hook "$refresh_command" 'status refresh')
tmux set-hook -g 'session-created[90]' "$refresh_hook"
tmux set-hook -g 'session-closed[90]' "$refresh_hook"
tmux set-hook -g 'session-renamed[90]' "$refresh_hook"

# A floating panel on the left: the current session first, other sessions on demand.
# The search key opens the same panel ready to type: sessions, agents, and project folders.
panel_key=$(option @radar-panel-key 'M-Space')
search_key=$(option @radar-search-key 'M-s')
panel_width=$(option @radar-panel-width '60')
search_width=$(option @radar-search-width '80')
search_height=$(option @radar-search-height '60%')
# panel KEY SEARCH TITLE POSITION...
panel() {
  local key=$1 search=$2 title=$3
  shift 3
  tmux bind-key -n "$key" display-popup -E -b rounded "$@" \
    -S 'fg=#3b4261' -T "#[fg=#7aa2f7,bold] $title " -e 'RADAR_PANE=#{pane_id}' -e "RADAR_SEARCH=$search" \
    "$engine_command panel"
}
panel "$panel_key" 0 '󰚩 agents' -x 0 -y 0 -w "$panel_width" -h 100%
[ -n "$search_key" ] && panel "$search_key" 1 '󰍉 search' -w "$search_width" -h "$search_height"

# Bind KEY in the root table. tmux reads a trailing ';' in any argument as a command separator, so escape it.
bind_root() {
  local key=$1
  shift
  case "$key" in
    *\\\;) ;;
    *\;) key="${key%;}\\;" ;;
  esac
  tmux bind-key -n "$key" "$@"
}

# Global keys that move between agents: the next one that needs you, and the next or previous one.
# The keys continue the Alt ladder: M-, M-. (windows), M-< M-> (sessions), M-; M-' (agents).
for pair in "cycle-attention-key:M-a:attention" "cycle-next-key:M-':next" "cycle-prev-key:M-;:prev"; do
  IFS=: read -r name default direction <<<"$pair"
  key=$(option "@radar-$name" "$default")
  [ -n "$key" ] && bind_root "$key" run-shell -b "$engine_command cycle $direction '#{pane_id}'"
done

# Global keys that move between sessions in panel order: PREFIX1 to PREFIX9 go to that session number.
for pair in "session-next-key:M->:next" "session-prev-key:M-<:prev"; do
  IFS=: read -r name default direction <<<"$pair"
  key=$(option "@radar-$name" "$default")
  [ -n "$key" ] && bind_root "$key" run-shell -b "$engine_command session $direction '#{pane_id}'"
done
jump_prefix=$(option @radar-session-jump-prefix 'M-')
if [ -n "$jump_prefix" ]; then
  for number in 1 2 3 4 5 6 7 8 9; do
    tmux bind-key -n "$jump_prefix$number" run-shell -b "$engine_command session $number '#{pane_id}'"
  done
fi

fragment='#{@radar-status-text}'
status_right=$(tmux show-option -gqv status-right)
previous_fragment=$(tmux show-option -gqv @radar-fragment)
if [ -n "$previous_fragment" ]; then
  case "$status_right" in
    *"$previous_fragment") status_right=${status_right%"$previous_fragment"} ;;
  esac
fi
case "$status_right" in
  *"$fragment") status_right=${status_right%"$fragment"} ;;
esac
tmux set-option -gq @radar-fragment "$fragment"

if [ "$(option @radar-status 'on')" = on ]; then
  tmux set-option -g status-right "$status_right$fragment"
else
  tmux set-option -g status-right "$status_right"
fi

tmux run-shell -b "$engine_command refresh"

#!/usr/bin/env bash

set -euo pipefail

CURRENT_DIR=$(CDPATH= cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
ENGINE=${AGENT_RADAR_BIN:-$CURRENT_DIR/bin/agent-radar}
[ -x "$ENGINE" ] || {
  printf 'agent-radar: missing binary at %s\n' "$ENGINE" >&2
  exit 1
}

option() {
  local name=$1 fallback=$2 value
  value=$(tmux show-option -gqv "$name")
  printf '%s' "${value:-$fallback}"
}

shell_quote() {
  printf '%q' "$1"
}

# A tmux double-quoted string that keeps its text through one format expansion.
tmux_quote() {
  local text=$1
  text=${text//\\/\\\\}
  text=${text//\"/\\\"}
  text=${text//\$/\\\$}
  text=${text//#/##}
  printf '"%s"' "$text"
}

background_hook() {
  local command=$1 failure=$2
  command="$command || tmux display-message $(shell_quote "Agent Radar: $failure failed")"
  printf 'run-shell -b %s' "$(shell_quote "$command")"
}

set_default() {
  local name=$1 value=$2
  [ -n "$(tmux show-option -gqv "$name")" ] || tmux set-option -gq "$name" "$value"
}

set_default @agent-radar-status 'on'
set_default @agent-radar-done-ttl '3'
set_default @agent-radar-cache-ttl '2'
set_default @agent-radar-state-dir "${XDG_STATE_HOME:-$HOME/.local/state}/agent-radar"
set_default @agent-radar-color-awaiting '#f7768e'
set_default @agent-radar-color-working '#e0af68'
set_default @agent-radar-color-done '#3fb950'
set_default @agent-radar-color-idle '#9ece6a'
set_default @agent-radar-color-accent '#7dcfff'
set_default @agent-radar-color-muted '#565f89'
set_default @agent-radar-color-dim '#414868'
set_default @agent-radar-color-pill-bg '#292e42'
set_default @agent-radar-color-status-bg '#050505'
tmux set-option -gu @agent-radar-use-shell 2>/dev/null || true

engine_env="env"
engine_env="$engine_env AGENT_RADAR_STATE_DIR=$(shell_quote "$(option @agent-radar-state-dir "${XDG_STATE_HOME:-$HOME/.local/state}/agent-radar")")"
engine_env="$engine_env AGENT_RADAR_DONE_TTL=$(shell_quote "$(option @agent-radar-done-ttl 3)")"
engine_env="$engine_env AGENT_RADAR_CACHE_TTL=$(shell_quote "$(option @agent-radar-cache-ttl 2)")"
engine_env="$engine_env AGENT_RADAR_ON_CHANGE=$(shell_quote "$(option @agent-radar-on-change '')")"
engine_env="$engine_env AGENT_RADAR_COLOR_AWAITING=$(shell_quote "$(option @agent-radar-color-awaiting '#f7768e')")"
engine_env="$engine_env AGENT_RADAR_COLOR_WORKING=$(shell_quote "$(option @agent-radar-color-working '#e0af68')")"
engine_env="$engine_env AGENT_RADAR_COLOR_DONE=$(shell_quote "$(option @agent-radar-color-done '#3fb950')")"
engine_env="$engine_env AGENT_RADAR_COLOR_IDLE=$(shell_quote "$(option @agent-radar-color-idle '#9ece6a')")"
engine_env="$engine_env AGENT_RADAR_COLOR_ACCENT=$(shell_quote "$(option @agent-radar-color-accent '#7dcfff')")"
engine_env="$engine_env AGENT_RADAR_COLOR_MUTED=$(shell_quote "$(option @agent-radar-color-muted '#565f89')")"
engine_env="$engine_env AGENT_RADAR_COLOR_DIM=$(shell_quote "$(option @agent-radar-color-dim '#414868')")"
engine_env="$engine_env AGENT_RADAR_COLOR_PILL_BG=$(shell_quote "$(option @agent-radar-color-pill-bg '#292e42')")"
engine_env="$engine_env AGENT_RADAR_COLOR_STATUS_BG=$(shell_quote "$(option @agent-radar-color-status-bg '#050505')")"
engine_command="$engine_env $(shell_quote "$ENGINE")"
tmux set-option -gq @agent-radar-runtime-command "$engine_command"

case "${1:-}" in
  --refresh)
    exec /bin/sh -c "$engine_command --refresh --notify"
    ;;
  --ack-pane)
    [ $# -eq 2 ] || exit 1
    exec /bin/sh -c "$engine_command --ack-pane $(shell_quote "$2")"
    ;;
esac

ack_command="#{@agent-radar-runtime-command} --ack-pane #{pane_id}"
ack_hook=$(background_hook "$ack_command" 'pane acknowledgement')
tmux set-hook -g 'after-select-pane[90]' "$ack_hook"
tmux set-hook -g 'after-select-window[90]' "$ack_hook"
tmux set-hook -g 'client-session-changed[90]' "$ack_hook"
tmux set-hook -g 'pane-focus-in[90]' "$ack_hook"

refresh_command="#{@agent-radar-runtime-command} --refresh --notify"
refresh_hook=$(background_hook "$refresh_command" 'status refresh')
tmux set-hook -g 'session-created[90]' "$refresh_hook"
tmux set-hook -g 'session-closed[90]' "$refresh_hook"
tmux set-hook -g 'session-renamed[90]' "$refresh_hook"

# Earlier versions bound an fzf popup to M-c or @agent-radar-popup-key; remove what they left behind.
# Only a key that still runs agent-radar is unbound, so a key the user bound to something else stays.
unbind_radar_key() {
  # tmux 3.8 prints nothing for `list-keys -T root KEY`, so filter the whole table.
  case "$(tmux list-keys -T root 2>/dev/null | awk -v key="$1" '$4 == key' || true)" in
    *agent-radar*) tmux unbind-key -n "$1" ;;
  esac
}
unbind_radar_key M-c
old_popup_key=$(tmux show-option -gqv @agent-radar-popup-key)
[ -z "$old_popup_key" ] || unbind_radar_key "$old_popup_key"
tmux set-option -gqu @agent-radar-popup-key

# A floating panel on the left: the current session first, other sessions on demand.
# The search key opens the same panel ready to type: sessions, agents, and project folders.
sidebar_key=$(option @agent-radar-sidebar-key 'M-Space')
search_key=$(option @agent-radar-search-key 'M-s')
sidebar_width=$(option @agent-radar-sidebar-width '60')
preview_width=$(option @agent-radar-sidebar-preview-width '85%')
search_width=$(option @agent-radar-search-width '80')
search_height=$(option @agent-radar-search-height '60%')
# panel KEY SEARCH TITLE POSITION...
panel() {
  local key=$1 search=$2 title=$3
  shift 3
  tmux bind-key -n "$key" display-popup -E -b rounded "$@" \
    -S 'fg=#3b4261' -T "#[fg=#7aa2f7,bold] $title " -e 'AGENT_RADAR_PANE=#{pane_id}' -e "AGENT_RADAR_SEARCH=$search" \
    "$engine_command sidebar"
}
# The agents panel is wider while its pane preview is on. A popup cannot change its size, so the panel reopens
# itself with these arguments when `p` toggles the preview. run-shell -C expands the width and pane in tmux,
# without a shell, so the panel opens as fast as a plain display-popup.
preview_on='#{==:#{@agent-radar-sidebar-preview},on}'
tmux set-option -gq @agent-radar-sidebar-open "-E -b rounded -x 0 -y 0 \
-w '#{?$preview_on,$preview_width,$sidebar_width}' -h 100% -S 'fg=#3b4261' -T '#[fg=#7aa2f7,bold] 󰚩 agents ' \
-e 'AGENT_RADAR_PANE=#{pane_id}' -e 'AGENT_RADAR_CLIENT=#{client_name}' -e AGENT_RADAR_SEARCH=0 \
$(tmux_quote "$engine_command sidebar")"
tmux bind-key -n "$sidebar_key" run-shell -C 'display-popup #{E:@agent-radar-sidebar-open}'
[ -n "$search_key" ] && panel "$search_key" 1 '󰍉 search' -w "$search_width" -h "$search_height"

# Global keys that move between agents: the next one that needs you, and the next or previous one.
for pair in "cycle-attention-key:M-u:attention" "cycle-next-key:M-n:next" "cycle-prev-key:M-p:prev"; do
  IFS=: read -r name default direction <<<"$pair"
  key=$(option "@agent-radar-$name" "$default")
  [ -n "$key" ] && tmux bind-key -n "$key" run-shell -b "$engine_command cycle $direction '#{pane_id}'"
done

# Earlier versions kept the sidebar in a pane and moved it with hooks; remove what they left behind.
for event in session-window-changed client-session-changed client-attached pane-exited after-kill-pane; do
  tmux set-hook -gu "$event[91]"
done
tmux set-option -gqu @agent-radar-sidebar
for pane in $(tmux list-panes -a -F '#{?#{@agent-radar-sidebar-pane},#{pane_id},}'); do
  tmux kill-pane -t "$pane"
done

fragment='#{@agent-radar-status}'
status_right=$(tmux show-option -gqv status-right)
previous_fragment=$(tmux show-option -gqv @agent-radar-fragment)
if [ -n "$previous_fragment" ]; then
  case "$status_right" in
    *"$previous_fragment") status_right=${status_right%"$previous_fragment"} ;;
  esac
fi
case "$status_right" in
  *"$fragment") status_right=${status_right%"$fragment"} ;;
esac
tmux set-option -gq @agent-radar-fragment "$fragment"

if [ "$(option @agent-radar-status 'on')" = on ]; then
  tmux set-option -g status-right "$status_right$fragment"
else
  tmux set-option -g status-right "$status_right"
fi

tmux run-shell -b "$engine_command --refresh"

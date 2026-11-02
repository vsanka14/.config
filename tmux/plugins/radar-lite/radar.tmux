#!/bin/sh
# radar.tmux: load it with `run-shell PATH/radar.tmux`. It sets three parts, and you can turn off the optional ones:
#   required   the option defaults, and the hooks that keep the state and the status bar correct
#   @radar-status on|off   the default status fragment at the end of status-right
#   @radar-keys on|off     the default keys; an empty key option binds nothing
RADAR=$(cd -- "$(dirname -- "$0")" && pwd)/bin/radar
LIB=${RADAR%/bin/radar}/lib

quote() { printf "'%s'" "$(printf '%s' "$1" | sed "s/'/'\\\\''/g")"; }
is_set() { [ -n "$(tmux show-option -gq "$1")" ]; }
option() { if is_set "$1"; then tmux show-option -gqv "$1"; else printf '%s' "$2"; fi; }
default() { [ -n "$(tmux show-option -gqv "$1")" ] || tmux set-option -gq "$1" "$2"; }
bind_root() {  # tmux reads a trailing ';' as a command separator, so escape it
  key=$1
  shift
  case $key in *\\\;) ;; *\;) key="${key%;}\\;" ;; esac
  tmux bind-key -n "$key" "$@"
}

default @radar-status on
default @radar-done-ttl 3
while read -r name color; do
  case $name in '' | '#'*) continue ;; esac
  default "@radar-color-$name" "$color"
done < "$LIB/theme.conf"

run=$(quote "$RADAR")
# A done agent becomes idle when you look at its pane. The check is a format, so most focus changes start no process.
ack="if-shell -F '#{==:#{@radar_state},done}' $(quote "run-shell -b $(quote "$run ack #{pane_id}")")"
for hook in after-select-pane after-select-window client-session-changed pane-focus-in; do
  tmux set-hook -g "$hook[90]" "$ack"
done
for hook in session-created session-closed session-renamed; do
  tmux set-hook -g "$hook[90]" "run-shell -b $(quote "$run refresh --notify")"
done

fragment='#{@radar-status-text}'
right=$(tmux show-option -gqv status-right)
right=${right%"$(tmux show-option -gqv @radar-fragment)"}
right=${right%"$fragment"}
tmux set-option -gq @radar-fragment "$fragment"
[ "$(option @radar-status on)" = on ] && right=$right$fragment
tmux set-option -g status-right "$right"

if [ "$(option @radar-keys on)" != off ]; then
  key=$(option @radar-panel-key M-Space)
  width=$(option @radar-panel-width 60)
  rule=$(tmux show-option -gqv @radar-color-rule)
  title=$(tmux show-option -gqv @radar-color-title)
  [ -n "$key" ] && tmux bind-key -n "$key" display-popup -E -b rounded -x 0 -y 0 -w "$width" -h 100% \
    -S "fg=$rule" -T "#[fg=$title,bold] 󰚩 radar " -e "FZF_COLUMNS=$((width - 2))" "$run panel"

  # The Alt ladder: M-; M-' (agents), M-a (the next agent that needs you), M-< M-> (sessions), M-1..9.
  for spec in cycle-attention-key=M-a=cycle.attention "cycle-next-key=M-'=cycle.next" \
    "cycle-prev-key=M-;=cycle.prev" session-next-key=M-\>=session.next session-prev-key=M-\<=session.prev; do
    name=${spec%%=*}
    rest=${spec#*=}
    action=${rest#*=}
    key=$(option "@radar-$name" "${rest%%=*}")
    [ -n "$key" ] && bind_root "$key" run-shell -b "$run ${action%.*} ${action#*.} '#{pane_id}'"
  done
  prefix=$(option @radar-session-jump-prefix M-)
  [ -n "$prefix" ] && for n in 1 2 3 4 5 6 7 8 9; do
    tmux bind-key -n "$prefix$n" run-shell -b "$run session $n '#{pane_id}'"
  done
fi

tmux run-shell -b "$run refresh"

#!/bin/sh
# radar.tmux: options, hooks, keys, and the status fragment. Load it with `run-shell PATH/radar.tmux`.
RADAR=$(cd -- "$(dirname -- "$0")" && pwd)/bin/radar

sq() { printf "'%s'" "$(printf '%s' "$1" | sed "s/'/'\\\\''/g")"; }
is_set() { [ -n "$(tmux show-option -gq "$1")" ]; }
option() { if is_set "$1"; then tmux show-option -gqv "$1"; else printf '%s' "$2"; fi; }
bind_root() {  # tmux reads a trailing ';' as a command separator, so escape it
  key=$1; shift
  case $key in *\\\;) ;; *\;) key="${key%;}\\;" ;; esac
  tmux bind-key -n "$key" "$@"
}

for pair in status=on done-ttl=3 color-awaiting=#f7768e color-working=#e0af68 color-done=#3fb950 color-idle=#9ece6a \
  color-accent=#7dcfff color-muted=#565f89 color-dim=#414868 color-pill-bg=#292e42 color-status-bg=#050505; do
  [ -n "$(tmux show-option -gqv "@radar-${pair%%=*}")" ] || tmux set-option -gq "@radar-${pair%%=*}" "${pair#*=}"
done

run=$(sq "$RADAR")
# A done agent becomes idle when you look at its pane. The check is a format, so most focus changes start no process.
ack="if-shell -F '#{==:#{@radar_state},done}' $(sq "run-shell -b $(sq "$run ack #{pane_id}")")"
for hook in after-select-pane after-select-window client-session-changed pane-focus-in; do
  tmux set-hook -g "$hook[90]" "$ack"
done
for hook in session-created session-closed session-renamed; do
  tmux set-hook -g "$hook[90]" "run-shell -b $(sq "$run refresh --notify")"
done

key=$(option @radar-panel-key M-Space)
width=$(option @radar-panel-width 60)
[ -n "$key" ] && tmux bind-key -n "$key" display-popup -E -b rounded -x 0 -y 0 -w "$width" -h 100% -S 'fg=#3b4261' \
  -T '#[fg=#7aa2f7,bold] 󰚩 radar ' -e "FZF_COLUMNS=$((width - 2))" "$run panel"

# The Alt ladder: M-, M-. (windows), M-< M-> (sessions), M-; M-' (agents), M-a (the next agent that needs you).
for spec in cycle-attention-key=M-a=cycle.attention "cycle-next-key=M-'=cycle.next" "cycle-prev-key=M-;=cycle.prev" \
  session-next-key=M-\>=session.next session-prev-key=M-\<=session.prev; do
  name=${spec%%=*}; rest=${spec#*=}; action=${rest#*=}
  key=$(option "@radar-$name" "${rest%%=*}")
  [ -n "$key" ] && bind_root "$key" run-shell -b "$run ${action%.*} ${action#*.} '#{pane_id}'"
done
prefix=$(option @radar-session-jump-prefix M-)
[ -n "$prefix" ] && for n in 1 2 3 4 5 6 7 8 9; do
  tmux bind-key -n "$prefix$n" run-shell -b "$run session $n '#{pane_id}'"
done

fragment='#{@radar-status-text}'
right=$(tmux show-option -gqv status-right)
right=${right%"$(tmux show-option -gqv @radar-fragment)"}; right=${right%"$fragment"}
tmux set-option -gq @radar-fragment "$fragment"
[ "$(option @radar-status on)" = on ] && right=$right$fragment
tmux set-option -g status-right "$right"

tmux run-shell -b "$run refresh"

#!/usr/bin/env bash

set -euo pipefail

plugin_dir=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
engine=${RADAR_BIN:-$plugin_dir/bin/radar}
temp_dir=$(mktemp -d)
server=radar-navigation-$$
trap 'tmux -L "$server" kill-server 2>/dev/null || true; rm -rf "$temp_dir"' EXIT

mkdir -p "$temp_dir/bin" "$temp_dir/state"
cat >"$temp_dir/bin/tmux" <<'EOF'
#!/usr/bin/env bash
exec "$REAL_TMUX" -L "$TEST_SERVER" "$@"
EOF
chmod +x "$temp_dir/bin/tmux"

real_tmux=$(command -v tmux)
tmux -L "$server" -f /dev/null new-session -d -s source
tmux -L "$server" new-session -d -s destination
tmux -L "$server" set-option -t destination base-index 1
tmux -L "$server" set-option -g pane-base-index 1
tmux -L "$server" move-window -s destination:0 -t destination:1
tmux -L "$server" new-window -d -t destination:3
target=$(tmux -L "$server" split-window -d -t destination:3 -P -F '#{pane_id}')
target_pid=$(tmux -L "$server" display-message -p -t "$target" '#{pane_pid}')
printf '%s 1 bash\n%s %s copilot\n' "$target_pid" "$((target_pid + 1000000))" "$target_pid" \
  >"$temp_dir/processes"

mkfifo "$temp_dir/client-input"
exec 3<>"$temp_dir/client-input"
tmux -L "$server" -C attach-session -t source \
  <"$temp_dir/client-input" >"$temp_dir/client-output" &
client_pid=$!

attempt=0
until [ "$(tmux -L "$server" list-clients -F '#{session_name}')" = source ]; do
  [ "$attempt" -lt 40 ] || {
    printf 'not ok - control client did not attach\n' >&2
    exit 1
  }
  sleep 0.05
  attempt=$((attempt + 1))
done


wait_until() {
  local message=$1 attempt=0
  shift
  until "$@"; do
    [ "$attempt" -lt 60 ] || {
      printf 'not ok - %s\n' "$message" >&2
      exit 1
    }
    sleep 0.05
    attempt=$((attempt + 1))
  done
}

shows() { tmux -L "$server" capture-pane -p -t "$1" | grep -Fq "$2"; }
panel_open() { tmux -L "$server" list-windows -t "$1" -F '#{window_index}' | grep -qx 9; }

# The agents panel runs in a popup in real use; a window in the session stands in for the popup here.
# It finds the session with /, shows the agents with Tab, moves to its agent below it, and jumps to it with Enter.
jump_with_search() {
  local session=$1 pane
  tmux -L "$server" new-window -d -t "$session:9" \
    "env REAL_TMUX=$real_tmux TEST_SERVER=$server PATH=$temp_dir/bin:$PATH \
RADAR_STATE_DIR=$temp_dir/state RADAR_PS_FILE=$temp_dir/processes $engine panel"
  pane=$(tmux -L "$server" display-message -p -t "$session:9" '#{pane_id}')
  wait_until 'the agents panel did not draw' shows "$pane" 'session'
  tmux -L "$server" send-keys -t "$pane" /
  tmux -L "$server" send-keys -t "$pane" -l destination
  wait_until 'find mode did not list the session' shows "$pane" 'destination'
  tmux -L "$server" send-keys -t "$pane" Tab
  tmux -L "$server" send-keys -t "$pane" C-j
  wait_until 'find mode did not list the agent below its session' shows "$pane" ' 3.2'
  tmux -L "$server" send-keys -t "$pane" Enter
  wait_until 'Enter did not close the agents panel' eval '! panel_open "$session"'
}

assert_target() {
  local actual
  actual=$(tmux -L "$server" list-clients -F '#{session_name}:#{window_index}.#{pane_index}')
  [ "$actual" = destination:3.2 ] || {
    printf 'not ok - expected destination:3.2, got %s\n' "$actual" >&2
    exit 1
  }
}

jump_with_search source
assert_target

tmux -L "$server" select-window -t destination:1
jump_with_search destination
assert_target

printf 'detach-client\n' >&3
wait "$client_pid"
exec 3>&-
printf 'ok - find mode selects the exact window and pane across and within sessions\n'

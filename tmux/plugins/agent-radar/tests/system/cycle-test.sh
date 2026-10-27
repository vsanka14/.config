#!/usr/bin/env bash

set -euo pipefail

plugin_dir=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
engine=${AGENT_RADAR_BIN:-$plugin_dir/bin/agent-radar}
temp_dir=$(mktemp -d)
server=agent-radar-cycle-$$
trap 'tmux -L "$server" kill-server 2>/dev/null || true; rm -rf "$temp_dir"' EXIT

mkdir -p "$temp_dir/bin" "$temp_dir/state"
cat >"$temp_dir/bin/tmux" <<'EOF'
#!/usr/bin/env bash
exec "$REAL_TMUX" -L "$TEST_SERVER" "$@"
EOF
chmod +x "$temp_dir/bin/tmux"
real_tmux=$(command -v tmux)

t() { tmux -L "$server" "$@"; }
fail() {
  printf 'not ok - %s\n' "$1" >&2
  exit 1
}

t -f /dev/null new-session -d -s first
t new-session -d -s second
t new-session -d -s third
one=$(t split-window -d -t first -P -F '#{pane_id}')
two=$(t display-message -p -t third '#{pane_id}')
: >"$temp_dir/processes"
for pane in "$one" "$two"; do
  pid=$(t display-message -p -t "$pane" '#{pane_pid}')
  printf '%s 1 bash\n%s %s copilot\n' "$pid" "$((pid + 1000000))" "$pid" >>"$temp_dir/processes"
done

mkfifo "$temp_dir/client-input"
exec 3<>"$temp_dir/client-input"
t -C attach-session -t second <"$temp_dir/client-input" >"$temp_dir/client-output" &
client_pid=$!
attempt=0
until [ "$(t list-clients -F '#{session_name}')" = second ]; do
  [ "$attempt" -lt 40 ] || fail 'control client did not attach'
  sleep 0.05
  attempt=$((attempt + 1))
done

here() { t list-clients -F '#{pane_id}'; }
cycle() {
  env -u TMUX -u TMUX_PANE PATH="$temp_dir/bin:$PATH" REAL_TMUX="$real_tmux" TEST_SERVER="$server" \
    TMUX_AGENT_ENGINE_PS_FILE="$temp_dir/processes" AGENT_RADAR_STATE_DIR="$temp_dir/state" \
    "$engine" cycle "$1" "$(here)"
}

cycle next
[ "$(here)" = "$two" ] || fail "next from session 2 did not go to the agent in session 3"
cycle next
[ "$(here)" = "$one" ] || fail 'next did not wrap to the agent in session 1'
cycle prev
[ "$(here)" = "$two" ] || fail 'prev did not wrap back to the agent in session 3'
cycle attention
[ "$(here)" = "$two" ] || fail 'attention moved although no agent needs you'

printf 'detach-client\n' >&3
wait "$client_pid"
exec 3>&-
printf 'ok - cycle moves to the next and previous agent and wraps\n'

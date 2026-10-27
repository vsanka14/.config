#!/usr/bin/env bash

set -euo pipefail

plugin_dir=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
engine=${AGENT_RADAR_BIN:-$plugin_dir/bin/agent-radar}
temp_dir=$(mktemp -d)
server=agent-radar-session-$$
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

here() { t list-clients -F '#{session_name}'; }
pane() { t list-clients -F '#{pane_id}'; }
session() {
  env -u TMUX -u TMUX_PANE PATH="$temp_dir/bin:$PATH" REAL_TMUX="$real_tmux" TEST_SERVER="$server" \
    AGENT_RADAR_STATE_DIR="$temp_dir/state" "$engine" session "$1" "$(pane)"
}

session 3
[ "$(here)" = third ] || fail 'session 3 did not go to the third session'
session next
[ "$(here)" = first ] || fail 'next did not wrap to the first session'
session prev
[ "$(here)" = third ] || fail 'prev did not wrap back to the third session'
session 9
[ "$(here)" = third ] || fail 'a session number without a session moved the client'

printf 'detach-client\n' >&3
wait "$client_pid"
exec 3>&-
printf 'ok - session keys go to a session number and wrap\n'

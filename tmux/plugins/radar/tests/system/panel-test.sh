#!/usr/bin/env bash

set -euo pipefail

plugin_dir=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
engine=${RADAR_BIN:-$plugin_dir/bin/radar}
temp_dir=$(mktemp -d)
server=radar-panel-$$
trap 'tmux -L "$server" kill-server 2>/dev/null || true; rm -rf "$temp_dir"' EXIT

mkdir -p "$temp_dir/bin" "$temp_dir/state"
cat >"$temp_dir/bin/tmux" <<'SCRIPT'
#!/usr/bin/env bash
exec "$REAL_TMUX" -L "$TEST_SERVER" "$@"
SCRIPT
chmod +x "$temp_dir/bin/tmux"
real_tmux=$(command -v tmux)
: >"$temp_dir/processes"

t() { tmux -L "$server" "$@"; }
fail() {
  printf 'not ok - %s\n' "$1" >&2
  exit 1
}

t -f /dev/null new-session -d -s main -x 120 -y 30
t set-option -g base-index 1
t set-option -g pane-base-index 1
t move-window -s main:0 -t main:1
first=$(t display-message -p -t main:1 '#{pane_id}')
second=$(t split-window -d -t main:1 -P -F '#{pane_id}')
t set-option -g @radar-runtime-command \
  "env REAL_TMUX=$real_tmux TEST_SERVER=$server PATH=$temp_dir/bin:$PATH RADAR_STATE_DIR=$temp_dir/state RADAR_PS_FILE=$temp_dir/processes $engine"

# The view runs in a popup in real use; a window stands in for the popup here.
view() {
  t new-window -d -t main:9 -e "RADAR_PANE=$first" -e "RADAR_SEARCH=${1:-0}" \
    "env REAL_TMUX=$real_tmux TEST_SERVER=$server PATH=$temp_dir/bin:$PATH RADAR_STATE_DIR=$temp_dir/state RADAR_PS_FILE=$temp_dir/processes $engine panel"
  t display-message -p -t main:9 '#{pane_id}'
}

wait_for_text() {
  local pane=$1 text=$2 attempt=0
  until t capture-pane -p -t "$pane" | grep -Fq "$text"; do
    [ "$attempt" -lt 60 ] || fail "view never drew '$text'"
    sleep 0.05
    attempt=$((attempt + 1))
  done
}

wait_for_line() {
  local pane=$1 pattern=$2 attempt=0
  until t capture-pane -p -t "$pane" | grep -Eq "$pattern"; do
    [ "$attempt" -lt 60 ] || fail "view never drew a line like '$pattern'"
    sleep 0.05
    attempt=$((attempt + 1))
  done
}

wait_for_exit() {
  local attempt=0
  while t list-windows -t main -F '#{window_index}' | grep -qx 9; do
    [ "$attempt" -lt 60 ] || fail "$1"
    sleep 0.05
    attempt=$((attempt + 1))
  done
}

t new-session -d -s other
pane=$(view)
wait_for_text "$pane" 'main'
wait_for_text "$pane" '1 other session'
t capture-pane -p -t "$pane" | grep -Fq jump && fail 'zen view, the default, must hide the key hints'
t send-keys -t "$pane" z
wait_for_text "$pane" 'jump'
[ "$(t show-option -gqv @radar-panel-zen)" = off ] || fail 'z did not keep the zen choice'
t send-keys -t "$pane" '?'
wait_for_text "$pane" 'close this help'
t send-keys -t "$pane" '?'
wait_for_text "$pane" 'jump'
[ "$(t list-panes -a | wc -l | tr -d ' ')" = 4 ] || fail 'the view must not add panes to the user windows'
printf 'ok - the view shows the current session first, in zen view until z is pressed, ? shows the keys\n'

t send-keys -t "$pane" o
wait_for_text "$pane" 'other'
attempt=0
until [ "$(t show-option -gqv @radar-panel-expand)" = sessions ]; do
  [ "$attempt" -lt 60 ] || fail 'o did not keep the expand level'
  sleep 0.05
  attempt=$((attempt + 1))
done
t send-keys -t "$pane" q
wait_for_exit 'q did not close the view'
pane=$(view)
wait_for_text "$pane" 'jump'
t send-keys -t "$pane" Escape
wait_for_exit 'Escape did not close the view'
printf 'ok - o expands the other sessions, q and Escape close the view\n'

pane=$(view)
wait_for_text "$pane" '1 other session'
t send-keys -t "$pane" C-j
wait_for_line "$pane" '▌.*1 other session'
t send-keys -t "$pane" C-k
wait_for_line "$pane" '▌.*main'
t send-keys -t "$pane" q
wait_for_exit 'q did not close the view after C-j and C-k'
printf 'ok - C-j and C-k move in the agents view, as in search\n'

t send-keys -t "$(view)" /
wait_for_text "$(t display-message -p -t main:9 '#{pane_id}')" 'esc back'
pane=$(t display-message -p -t main:9 '#{pane_id}')
t send-keys -t "$pane" Escape
wait_for_text "$pane" '/ search'
t send-keys -t "$pane" q
wait_for_exit 'q did not close the view after search'
printf 'ok - / enters search and Escape goes back to the agents\n'

mkdir -p "$temp_dir/code/zeta.proj" "$temp_dir/code/alpha"
t set-option -g @radar-projects "$temp_dir/code/*"
pane=$(view 1)
wait_for_text "$pane" 'sessions, agents, projects'
t send-keys -t "$pane" -l zeta
wait_for_text "$pane" 'zeta.proj'
t capture-pane -p -t "$pane" | grep -Fq alpha && fail 'search showed a project that does not match'
t send-keys -t "$pane" Enter
wait_for_exit 'Enter did not close the search panel'
t has-session -t zeta_proj 2>/dev/null || fail 'Enter on a project did not make its session'
[ "$(t display-message -p -t zeta_proj '#{pane_current_path}')" -ef "$temp_dir/code/zeta.proj" ] ||
  fail 'the new session does not start in the project folder'
pane=$(view 1)
wait_for_text "$pane" 'sessions, agents, projects'
t send-keys -t "$pane" Escape
wait_for_exit 'Escape did not close the search panel'
printf 'ok - M-s search opens a project as a new session, Escape closes it\n'

pane=$(view)
t send-keys -t "$pane" /
wait_for_text "$pane" 'esc back'
t send-keys -t "$pane" -l zeta
wait_for_text "$pane" 'no agents'
t capture-pane -p -t "$pane" | grep -Fq 'zeta.proj' && fail '/ in the agents panel showed a project folder'
t send-keys -t "$pane" Escape
wait_for_text "$pane" '/ search'
t send-keys -t "$pane" q
wait_for_exit 'q did not close the view after the agent search'
printf 'ok - / in the agents panel searches agents only\n'

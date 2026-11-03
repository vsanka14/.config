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
wait_for_line "$pane" '1  main'
wait_for_line "$pane" '2  other'
t capture-pane -p -t "$pane" | grep -Fq jump && fail 'zen view, the default, must hide the key hints'
t send-keys -t "$pane" z
wait_for_text "$pane" 'jump'
[ "$(t show-option -gqv @radar-panel-zen)" = off ] || fail 'z did not keep the zen choice'
t send-keys -t "$pane" '?'
wait_for_text "$pane" 'close this help'
t send-keys -t "$pane" '?'
wait_for_text "$pane" 'jump'
[ "$(t list-panes -a | wc -l | tr -d ' ')" = 4 ] || fail 'the view must not add panes to the user windows'
printf 'ok - the view shows one line for each session, in zen view until z is pressed, ? shows the keys\n'

t send-keys -t "$pane" q
wait_for_exit 'q did not close the view'
pane=$(view)
wait_for_text "$pane" 'jump'
t send-keys -t "$pane" Escape
wait_for_exit 'Escape did not close the view'
printf 'ok - q and Escape close the view\n'

pane=$(view)
wait_for_line "$pane" '▌.*main'
t send-keys -t "$pane" C-j
wait_for_line "$pane" '▌.*other'
t send-keys -t "$pane" C-k
wait_for_line "$pane" '▌.*main'
t send-keys -t "$pane" q
wait_for_exit 'q did not close the view after C-j and C-k'
printf 'ok - C-j and C-k move in the agents view, as in search\n'

t send-keys -t "$(view)" /
wait_for_text "$(t display-message -p -t main:9 '#{pane_id}')" 'esc back'
pane=$(t display-message -p -t main:9 '#{pane_id}')
t send-keys -t "$pane" Escape
wait_for_text "$pane" '↵ jump'
t send-keys -t "$pane" q
wait_for_exit 'q did not close the view after search'
printf 'ok - / enters find mode and Escape goes back to the agents\n'

for agent_pane in "$first" "$(t display-message -p -t other '#{pane_id}')"; do
  t select-pane -t "$agent_pane" -T 'Test agent'
  pid=$(t display-message -p -t "$agent_pane" '#{pane_pid}')
  printf '%s 1 bash\n%s %s copilot\n' "$pid" "$((pid + 1000000))" "$pid" >>"$temp_dir/processes"
done
pane=$(view)
wait_for_line "$pane" '▌.*main'
t send-keys -t "$pane" v
wait_for_text "$pane" 'agent · session'
wait_for_line "$pane" '▌.*Test agent.*main'
wait_for_line "$pane" 'Test agent.*other'
[ "$(t show-option -gqv @radar-panel-view)" = agents ] || fail 'v did not keep the agents view'
t send-keys -t "$pane" Tab
wait_for_line "$pane" 'Test agent.*other'
t send-keys -t "$pane" /
t send-keys -t "$pane" -l other
wait_for_line "$pane" '▌.*Test agent.*other'
t capture-pane -p -t "$pane" | grep -Eq 'Test agent.*main' && fail 'flat search showed a non-match'
t send-keys -t "$pane" Escape
wait_for_text "$pane" '↵ jump'
t send-keys -t "$pane" q
wait_for_exit 'q did not close the flat view'
pane=$(view)
wait_for_text "$pane" 'agent · session'
t send-keys -t "$pane" v
wait_for_text "$pane" 'session · agent'
wait_for_line "$pane" '▌.*main'
t send-keys -t "$pane" q
wait_for_exit 'q did not close the sessions view'
printf 'ok - v switches to a flat agent list, searches sessions, remembers the view, and switches back\n'

mkdir -p "$temp_dir/code/zeta.proj" "$temp_dir/code/omega.proj" "$temp_dir/code/alpha"
t set-option -g @radar-projects "$temp_dir/code/*"
pane=$(view 1)
wait_for_text "$pane" 'esc close'
t send-keys -t "$pane" -l zeta
wait_for_text "$pane" 'zeta.proj'
t capture-pane -p -t "$pane" | grep -Fq alpha && fail 'search showed a project that does not match'
t send-keys -t "$pane" Enter
wait_for_exit 'Enter did not close the search panel'
t has-session -t zeta_proj 2>/dev/null || fail 'Enter on a project did not make its session'
[ "$(t display-message -p -t zeta_proj '#{pane_current_path}')" -ef "$temp_dir/code/zeta.proj" ] ||
  fail 'the new session does not start in the project folder'
pane=$(view 1)
wait_for_text "$pane" 'esc close'
t send-keys -t "$pane" Escape
wait_for_exit 'Escape did not close the search panel'
printf 'ok - find mode at start (radar outside tmux) opens a project as a new session, Escape closes it\n'

pane=$(view)
t send-keys -t "$pane" /
wait_for_text "$pane" 'esc back'
t send-keys -t "$pane" -l omega
wait_for_text "$pane" 'omega.proj'
t send-keys -t "$pane" Escape
wait_for_text "$pane" '↵ jump'
t capture-pane -p -t "$pane" | grep -Fq 'omega.proj' && fail 'Escape did not leave find mode'
t send-keys -t "$pane" q
wait_for_exit 'q did not close the view after find mode'
printf 'ok - / in the panel finds directories too\n'

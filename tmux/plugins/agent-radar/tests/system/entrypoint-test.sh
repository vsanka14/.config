#!/usr/bin/env bash

set -euo pipefail

plugin_dir=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
temp_dir=$(mktemp -d)
trap 'rm -rf "$temp_dir"' EXIT

cat >"$temp_dir/tmux" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail

state=$FAKE_TMUX_STATE
command=$1
shift

case "$command" in
  show-option)
    while [ $# -gt 1 ]; do shift; done
    name=$1
    key=$(printf '%s' "$name" | tr -c '[:alnum:]_-' '_')
    [ -f "$state/$key" ] && cat "$state/$key"
    exit 0
    ;;
  set-option)
    while [ $# -gt 0 ] && [ "${1#-}" != "$1" ]; do shift; done
    name=$1
    value=${2:-}
    key=$(printf '%s' "$name" | tr -c '[:alnum:]_-' '_')
    printf '%s' "$value" >"$state/$key"
    ;;
  bind-key)
    printf '%s\n' "$*" >>"$state/bindings"
    ;;
  list-keys)
    # Like tmux 3.8: a key argument prints nothing, so callers must filter the whole table.
    [ "$1" = -T ] && [ "$2" = root ] || exit 1
    [ $# -eq 2 ] || exit 0
    sed 's/^-n /bind-key    -T root /' "$state/bindings" 2>/dev/null || true
    ;;
  unbind-key)
    printf '%s\n' "$*" >>"$state/unbound"
    grep -vF -- "-n $2 " "$state/bindings" >"$state/bindings.new" || true
    mv "$state/bindings.new" "$state/bindings"
    ;;
  set-hook)
    printf '%s\n' "$*" >>"$state/hooks"
    ;;
  run-shell)
    printf '%s\n' "$*" >>"$state/run-shell"
    ;;
  *)
    exit 1
    ;;
esac
EOF
chmod +x "$temp_dir/tmux"
mkdir -p "$temp_dir/state" "$temp_dir/foreign"

run_entrypoint() {
  FAKE_TMUX_STATE="$temp_dir/${1:-state}" PATH="$temp_dir:$PATH" \
    bash "$plugin_dir/agent-radar.tmux"
}

# Bindings that an earlier version left behind: the fzf popup on M-c and on a custom key.
printf '%s\n' \
  "-n M-c display-popup -E /old/bin/agent-radar" \
  "-n M-y display-popup -E /old/bin/agent-radar" >"$temp_dir/state/bindings"
printf 'M-y' >"$temp_dir/state/_agent-radar-popup-key"
# Keys that the user bound to something else.
printf '%s\n' "-n M-c new-window" "-n M-y split-window" >"$temp_dir/foreign/bindings"
printf 'M-y' >"$temp_dir/foreign/_agent-radar-popup-key"

run_entrypoint
run_entrypoint
run_entrypoint foreign

status_file=$temp_dir/state/status-right
[ -f "$status_file" ] || {
  printf 'not ok - status-right was not configured\n' >&2
  exit 1
}

count=$(grep -oF '#{@agent-radar-status}' "$status_file" | wc -l | tr -d ' ')
[ "$count" = 1 ] || {
  printf 'not ok - direct status fragment was injected %s times\n' "$count" >&2
  exit 1
}
grep -Fq -- '--refresh' "$temp_dir/state/run-shell" || {
  printf 'not ok - initial status publication was not scheduled\n' >&2
  exit 1
}

if grep -Eq -- '-n (M-c|M-y) ' "$temp_dir/state/bindings"; then
  printf 'not ok - the retired popup binding remains\n' >&2
  exit 1
fi
[ ! -s "$temp_dir/state/_agent-radar-popup-key" ] || {
  printf 'not ok - @agent-radar-popup-key remains\n' >&2
  exit 1
}
grep -Fxq -- '-n M-c new-window' "$temp_dir/foreign/bindings" &&
  grep -Fxq -- '-n M-y split-window' "$temp_dir/foreign/bindings" &&
  [ ! -e "$temp_dir/foreign/unbound" ] || {
    printf 'not ok - a key bound to something else was unbound\n' >&2
    exit 1
  }
grep -Fq -- '-n M-Space run-shell -C display-popup #{E:@agent-radar-sidebar-open}' "$temp_dir/state/bindings" &&
  grep -Fq -- "-w '#{?#{==:#{@agent-radar-sidebar-preview},on},85%,60}'" "$temp_dir/state/_agent-radar-sidebar-open" || {
    printf 'not ok - the agents panel binding was not configured\n' >&2
    exit 1
  }

for hook in after-select-pane after-select-window client-session-changed pane-focus-in; do
  grep -Fq -- "$hook" "$temp_dir/state/hooks" &&
    grep -Fq -- '@agent-radar-runtime-command\}\ --ack-pane\ #\{pane_id\}' "$temp_dir/state/hooks" &&
    grep -Fq -- 'Agent\\\ Radar:\\\ pane\\\ acknowledgement\\\ failed' "$temp_dir/state/hooks" || {
      printf 'not ok - %s acknowledgement hook was not configured\n' "$hook" >&2
      exit 1
    }
done

for hook in session-created session-closed session-renamed; do
  grep -F -- "$hook" "$temp_dir/state/hooks" |
    grep -Fq -- '@agent-radar-runtime-command\}\ --refresh\ --notify' &&
    grep -F -- "$hook" "$temp_dir/state/hooks" |
    grep -Fq -- 'Agent\\\ Radar:\\\ status\\\ refresh\\\ failed' || {
      printf 'not ok - %s refresh hook was not configured\n' "$hook" >&2
      exit 1
    }
done

if grep -Eq 'RECONCILE|STALE_SECONDS|STATUS_TTL|AWAITING_IDLE_GRACE' \
  "$temp_dir/state/_agent-radar-runtime-command"; then
  printf 'not ok - removed reconciliation settings remain in the runtime\n' >&2
  exit 1
fi

printf 'ok - agent radar tmux entrypoint\n'

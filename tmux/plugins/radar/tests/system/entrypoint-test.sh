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
    flags=$1
    while [ $# -gt 1 ]; do shift; done
    name=$1
    key=$(printf '%s' "$name" | tr -c '[:alnum:]_-' '_')
    [ -f "$state/$key" ] || exit 0
    case "$flags" in
      *v*) cat "$state/$key" ;;
      *) printf '%s "%s"\n' "$name" "$(cat "$state/$key")" ;;
    esac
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
mkdir -p "$temp_dir/state"

run_entrypoint() {
  FAKE_TMUX_STATE="$temp_dir/state" PATH="$temp_dir:$PATH" bash "$plugin_dir/radar.tmux"
}

# A second run must not add the status fragment again.
run_entrypoint
run_entrypoint

status_file=$temp_dir/state/status-right
[ -f "$status_file" ] || {
  printf 'not ok - status-right was not configured\n' >&2
  exit 1
}

count=$(grep -oF '#{@radar-status-text}' "$status_file" | wc -l | tr -d ' ')
[ "$count" = 1 ] || {
  printf 'not ok - direct status fragment was injected %s times\n' "$count" >&2
  exit 1
}
grep -Fq -- ' refresh' "$temp_dir/state/run-shell" || {
  printf 'not ok - initial status publication was not scheduled\n' >&2
  exit 1
}

grep -Eq -- '^-n M-Space display-popup .* -w 60 .*RADAR_SEARCH=0 ' "$temp_dir/state/bindings" || {
    printf 'not ok - the agents panel binding was not configured\n' >&2
    exit 1
  }
grep -Eq -- '^-n M-s display-popup .*-x 0 -y 0 -w 60 -h 100% .*RADAR_SEARCH=1 ' "$temp_dir/state/bindings" || {
    printf 'not ok - the search key does not open the same panel in find mode\n' >&2
    exit 1
  }

for key in M-1 M-9; do
  grep -Fq -- "-n $key run-shell -b " "$temp_dir/state/bindings" || {
    printf 'not ok - the %s session key was not configured\n' "$key" >&2
    exit 1
  }
done
grep -Fq -- "session next '#{pane_id}'" "$temp_dir/state/bindings" &&
  grep -Fq -- "session prev '#{pane_id}'" "$temp_dir/state/bindings" || {
  printf 'not ok - the session next and previous keys were not configured\n' >&2
  exit 1
}

# tmux reads a trailing ';' as a command separator, so the M-; key must reach tmux escaped.
grep -Fq -- "-n M-\\; run-shell -b " "$temp_dir/state/bindings" &&
  grep -Fq -- "-n M-' run-shell -b " "$temp_dir/state/bindings" &&
  grep -Fq -- "-n M-a run-shell -b " "$temp_dir/state/bindings" || {
  printf 'not ok - the agent keys were not configured\n' >&2
  exit 1
}

# An empty key option must not bind the key.
rm "$temp_dir/state/bindings"
printf '' >"$temp_dir/state/_radar-session-jump-prefix"
run_entrypoint
! grep -Fq -- '-n M-1 ' "$temp_dir/state/bindings" || {
  printf 'not ok - an empty session jump prefix still bound keys\n' >&2
  exit 1
}

for hook in after-select-pane after-select-window client-session-changed pane-focus-in; do
  grep -Fq -- "$hook" "$temp_dir/state/hooks" &&
    grep -Fq -- '@radar-runtime-command\}\ ack\ #\{pane_id\}' "$temp_dir/state/hooks" &&
    grep -Fq -- 'Radar:\\\ pane\\\ acknowledgement\\\ failed' "$temp_dir/state/hooks" || {
      printf 'not ok - %s acknowledgement hook was not configured\n' "$hook" >&2
      exit 1
    }
done

for hook in session-created session-closed session-renamed; do
  grep -F -- "$hook" "$temp_dir/state/hooks" |
    grep -Fq -- '@radar-runtime-command\}\ refresh\ --notify' &&
    grep -F -- "$hook" "$temp_dir/state/hooks" |
    grep -Fq -- 'Radar:\\\ status\\\ refresh\\\ failed' || {
      printf 'not ok - %s refresh hook was not configured\n' "$hook" >&2
      exit 1
    }
done

printf 'ok - radar tmux entrypoint\n'

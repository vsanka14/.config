# setup.sh: radar setup install|doctor. bin/radar sources this file. The adapter gives the hook file.
#   install   write the hook file of the agent: it runs `radar hook EVENT` for each agent event
#   doctor    check tmux, fzf, the hook file, and the state folder
[ -n "$RADAR_STATE_DIR" ] || STATE=$(tmux show-option -gqv @radar-state-dir 2>/dev/null | grep . || echo "$STATE")

check() {  # check NAME TEST
  if eval "$2"; then echo "ok - $1"; else echo "not ok - $1"; bad=1; fi
}

case $1 in
  install)
    mkdir -p "$STATE" "${agent_hook_file%/*}" && chmod 700 "$STATE" &&
      agent_descriptor > "$agent_hook_file.tmp" && mv "$agent_hook_file.tmp" "$agent_hook_file" &&
      echo "installed $agent_hook_file" ;;
  doctor)
    bad=
    check tmux 'command -v tmux >/dev/null'
    check fzf 'command -v fzf >/dev/null'
    check "$agent_name hook descriptor" '[ "$(agent_descriptor)" = "$(cat "$agent_hook_file" 2>/dev/null)" ]'
    check 'state directory permissions' '[ "$(ls -ld "$STATE" 2>/dev/null | cut -c 1-10)" = drwx------ ]'
    [ -z "$bad" ] || { echo 'radar: doctor found problems; run `radar setup install`' >&2; exit 1; } ;;
  *) echo 'usage: radar setup install|doctor' >&2; exit 2 ;;
esac

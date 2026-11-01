# setup.sh: radar setup install|doctor. bin/radar sources this file.
#   install   write the Copilot hook descriptor, which runs `radar hook EVENT` for each agent event
#   doctor    check tmux, fzf, the descriptor, and the state folder
file=${RADAR_COPILOT_DESCRIPTOR:-${RADAR_COPILOT_HOOK_DIR:-${COPILOT_HOME:-$HOME/.copilot}/hooks}/tmux-agent-status.json}
[ -n "$RADAR_STATE_DIR" ] || STATE=$(tmux show-option -gqv @radar-state-dir 2>/dev/null | grep . || echo "$STATE")

descriptor() {
  command="env RADAR_STATE_DIR=$STATE ${RADAR_BIN:-$SELF} hook" sep=
  printf '{\n  "version": 1,\n  "disableAllHooks": false,\n  "hooks": {'
  for event in sessionStart userPromptSubmitted permissionRequest notification preToolUse postToolUse \
    postToolUseFailure errorOccurred agentStop sessionEnd subagentStart subagentStop; do
    matcher=; [ $event = notification ] && matcher='"matcher": "permission_prompt|elicitation_dialog", '
    printf '%s\n    "%s": [{ "type": "command", %s"command": "%s %s", "timeoutSec": 5 }]' \
      "$sep" "$event" "$matcher" "$command" "$event"
    sep=,
  done
  printf '\n  }\n}\n'
}

check() { if eval "$2"; then echo "ok - $1"; else echo "not ok - $1"; bad=1; fi; }

case $1 in
  install)
    mkdir -p "$STATE" "${file%/*}" && chmod 700 "$STATE" &&
      descriptor > "$file.tmp" && mv "$file.tmp" "$file" && echo "installed $file" ;;
  doctor)
    bad=
    check tmux 'command -v tmux >/dev/null'
    check fzf 'command -v fzf >/dev/null'
    check 'Copilot hook descriptor' '[ "$(descriptor)" = "$(cat "$file" 2>/dev/null)" ]'
    check 'state directory permissions' '[ "$(ls -ld "$STATE" 2>/dev/null | cut -c 1-10)" = drwx------ ]'
    [ -z "$bad" ] || { echo 'radar: doctor found problems; run `radar setup install`' >&2; exit 1; } ;;
  *) echo 'usage: radar setup install|doctor' >&2; exit 2 ;;
esac

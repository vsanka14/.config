# copilot.sh: the GitHub Copilot CLI adapter. An adapter changes the events of one agent CLI into radar events.
# To add an agent, copy this file and set RADAR_AGENT to its name. The adapter interface:
#   agent_name         the name in messages
#   agent_commands     the process names of the agent (@radar-agent-commands replaces them)
#   agent_title        the text that the agent adds to its pane title; the views remove it
#   agent_hook_file    the file that `radar setup install` writes
#   agent_descriptor   prints that file: it runs `radar hook EVENT` for each agent event
#   agent_hook EVENT   reads the event JSON on stdin, then calls `event PANE start|work|ask|stop|error|end`
agent_name=Copilot
agent_commands=copilot
agent_title='GitHub Copilot'
agent_hook_file=${RADAR_COPILOT_DESCRIPTOR:-${RADAR_COPILOT_HOOK_DIR:-${COPILOT_HOME:-$HOME/.copilot}/hooks}/tmux-agent-status.json}

agent_descriptor() {
  command="env RADAR_STATE_DIR=$STATE ${RADAR_BIN:-$SELF} hook" separator=
  printf '{\n  "version": 1,\n  "disableAllHooks": false,\n  "hooks": {'
  for name in sessionStart userPromptSubmitted permissionRequest notification preToolUse postToolUse \
    postToolUseFailure errorOccurred agentStop sessionEnd subagentStart subagentStop; do
    matcher=
    [ $name = notification ] && matcher='"matcher": "permission_prompt|elicitation_dialog", '
    printf '%s\n    "%s": [{ "type": "command", %s"command": "%s %s", "timeoutSec": 5 }]' \
      "$separator" "$name" "$matcher" "$command" "$name"
    separator=,
  done
  printf '\n  }\n}\n'
}

agent_hook() {  # agent_hook [EVENT] < JSON. The event name can also come from the JSON.
  body=$(cat)
  case ${body#"${body%%[!$blank]*}"} in '' | '{'*) ;; *) return ;; esac
  json_string hookEventName hookName eventName event
  case ${1:-$value} in
    sessionStart) radar_event=start ;;
    userPromptSubmitted | permissionRequest | postToolUse | postToolUseFailure | subagentStart | subagentStop)
      radar_event=work ;;
    preToolUse)
      json_string toolName tool_name
      tool=$value
      [ -n "$tool" ] || json_tool_call
      case $tool in ask_user | AskUserQuestion | exit_plan_mode) radar_event=ask ;; *) radar_event=work ;; esac ;;
    notification)
      json_string notification_type
      case $value in permission_prompt | elicitation_dialog) radar_event=ask ;; *) return ;; esac ;;
    errorOccurred)
      radar_event=error
      rest=${body#*'"recoverable"'}
      case $body in *'"recoverable"'*) case ${rest#"${rest%%[!$blank:]*}"} in true*) radar_event=work ;; esac ;; esac ;;
    abort) radar_event=error ;;
    agentStop) radar_event=stop ;;
    sessionEnd) radar_event=end ;;
    *) return ;;
  esac
  case $TMUX_PANE in %[0-9]*) event "$TMUX_PANE" "$radar_event" ;; esac
}

# A small JSON reader in shell builtins: a hook must start as few processes as it can.
blank=' 	
'
json_string() {  # json_string KEY...: set value to the string value of the first KEY in the body
  value=
  for key; do
    case $body in *\"$key\"*) ;; *) continue ;; esac
    rest=${body#*\"$key\"}
    rest=${rest#"${rest%%[!$blank:]*}"}
    case $rest in \"*) rest=${rest#?}; value=${rest%%\"*}; return ;; esac
  done
}

json_tool_call() {  # set tool to the first "name" in the body, or to ask_user when one of the names is ask_user
  rest=$body tool=
  while :; do
    case $rest in *'"name"'*) ;; *) return ;; esac
    rest=${rest#*'"name"'}
    name=${rest#"${rest%%[!$blank:]*}"}
    case $name in
      \"*) name=${name#?}; name=${name%%\"*}
        [ "$name" = ask_user ] && { tool=$name; return; }
        tool=${tool:-$name} ;;
    esac
  done
}

# status.awk: the status view. It prints tmux commands, and bin/radar runs them with `tmux source-file -`.
# The data, for your own formats:
#   @radar_top         (session) the most urgent agent state in the session, or empty
#   @radar_num         (session) the number of the session, as the session keys and the panel show it
#   @radar_awaiting, @radar_working, @radar_done   (global) the number of agents in each state
# The default fragment:
#   @radar-status-text (session) one pill for each session, in the color of its most urgent agent.
#                      The current session is a filled pill. One session shows nothing.

function render(   i, set, total) {
  for (i = 1; i <= session_count; i++) {
    set = SESSIONS[i]
    gsub(/'/, "'\\''", set)
    set = "set-option -q -t '=" set ":' "
    printf "%s@radar_top '%s'\n%s@radar_num '%d'\n", set, TOP[SESSIONS[i]], set, i
    print set "@radar-status-text '" pills(i) "'"
  }
  for (i = 1; i <= agent_count; i++) total[STATE[AGENTS[i]]]++
  for (i = 1; i <= 3; i++) print "set-option -gq @radar_" STATE_NAME[i] " " total[STATE_NAME[i]] + 0
}

function pills(current,   i, top, text) {
  if (session_count < 2) return ""
  for (i = 1; i <= session_count; i++) {
    top = TOP[SESSIONS[i]]
    if (i == current)
      text = text "#[fg=" COLOR[top != "" ? top : "idle"] ",bg=" COLOR["pill-bg"] ",bold] " session_key(i) \
        " #[default] "
    else text = text "#[fg=" COLOR[top != "" ? top : "muted"] "," (top != "" ? "" : "no") "bold]" session_key(i) " "
  }
  return text "#[default]"
}

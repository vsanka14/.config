# status.awk: the status view. It prints tmux commands, and bin/radar runs them with `tmux source-file -`.
# The data, for your own formats:
#   @radar_top         (session) the most urgent agent state in the session, or empty
#   @radar_num         (session) the number of the session, as the session keys and the panel show it
#   @radar_awaiting, @radar_working, @radar_done   (global) the number of agents in each state
# The default fragment:
#   @radar-status-text (session) one pill for each session, in the color of its most urgent agent.
#                      The current session is a filled pill. One session shows nothing.

function render(   i, target, state, total, j) {
  for (i = 1; i <= session_count; i++) {
    target = SESSIONS[i]
    gsub(/'/, "'\\''", target)
    target = "set-option -q -t '=" target ":' "
    print target "@radar_top '" TOP[SESSIONS[i]] "'"
    print target "@radar_num '" i "'"
    print target "@radar-status-text '" pills(i) "'"
  }
  for (j = 1; j <= 3; j++) {
    state = STATE_NAME[j]
    total = 0
    for (i = 1; i <= session_count; i++) total += COUNT[SESSIONS[i], state]
    print "set-option -gq @radar_" state " " total
  }
}

function pills(current,   i, top, text) {
  if (session_count < 2) return ""
  for (i = 1; i <= session_count; i++) {
    top = TOP[SESSIONS[i]]
    if (i == current) {
      text = text "#[fg=" (top != "" ? COLOR[top] : COLOR["idle"]) ",bg=" COLOR["pill-bg"] ",bold] "
      text = text session_key(i) " #[default] "
    } else if (top != "") {
      text = text "#[fg=" COLOR[top] ",bold]" session_key(i) " "
    } else {
      text = text "#[fg=" COLOR["muted"] ",nobold]" session_key(i) " "
    }
  }
  return text "#[default]"
}

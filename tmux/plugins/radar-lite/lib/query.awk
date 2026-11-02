# query.awk: the views that answer a question. bin/radar sets mode:
#   list      one agent on each line: rank, pane, session, target, label, title, row (tab separated)
#   notify    COLOR and LINE records for bars such as SketchyBar (run with expire_done=1)
#   cycle     the pane to go to: dir=next|prev|attention, here=PANE
#   session   the session to go to: to=next|prev|N, here=PANE

function render() {
  if (mode == "list") list()
  else if (mode == "notify") notify()
  else if (mode == "cycle") cycle()
  else if (mode == "session") session()
}

function list(   label, per_session, i, p, state, target, on, off) {
  split("⏸ awaiting|⚙ working|✓ done|✓ idle|? unknown", label, "|")
  for (i = 1; i <= agent_count; i++) per_session[SESSION[AGENTS[i]]]++
  for (i = 1; i <= agent_count; i++) {
    p = AGENTS[i]
    state = STATE[p]
    target = substr(per_session[SESSION[p]] > 1 ? TARGET[p] : SESSION[p], 1, 26)
    on = nocolor ? "" : color(COLOR[state])
    off = nocolor ? "" : RESET
    printf "%d\t%s\t%s\t%s\t%s\t%s\t%s\n", RANK[state], p, SESSION[p], TARGET[p], on label[RANK[state]] off,
      clean_title(TITLE[p]), on GLYPH[state] "  " sprintf("%3s", age(SINCE[p])) "  " target \
      spaces(26 - length(target)) "  " off clean_title(TITLE[p])
  }
}

function notify(   i, top) {
  if (agent_count == 0) return
  for (i = 1; i <= session_count; i++)
    if (TOP[SESSIONS[i]] == "awaiting" || TOP[SESSIONS[i]] == "done" && top == "") top = TOP[SESSIONS[i]]
  print "COLOR\t" (top != "" ? COLOR[top] : COLOR["accent"])
  for (i = 1; i <= session_count; i++)
    if (TOP[SESSIONS[i]] ~ /^(awaiting|done)$/) print "LINE\t" SESSIONS[i] "\t" TOP[SESSIONS[i]]
}

# attention: the next awaiting or done agent, in the order of attention.
# next and prev: the next or previous agent in session order. All of them wrap.
function cycle(   i, count, list, key, best) {
  for (i = 1; i <= agent_count; i++)
    if (dir != "attention" || STATE[AGENTS[i]] ~ /^(awaiting|done)$/) list[++count] = AGENTS[i]
  if (dir == "attention") {
    for (i = 1; i <= count; i++) if (list[i] == here) best = list[i % count + 1]
    if (best == "") best = list[1]
  } else {
    for (i = 1; i <= count; i++) key[list[i]] = position(list[i])
    sort_by(list, count, key)
    for (i = 1; i <= count; i++) if (dir == "next" && best == "" && key[list[i]] > position(here)) best = list[i]
    for (i = count; i >= 1; i--) if (dir == "prev" && best == "" && key[list[i]] < position(here)) best = list[i]
    if (best == "") best = dir == "next" ? list[1] : list[count]
  }
  if (best != "" && best != here) print best
}

function session(   current, i) {
  current = NUMBER[SESSION[here]]
  i = to == "next" ? current % session_count + 1 : to + 0
  if (to == "prev") i = (current + session_count - 2) % session_count + 1
  if (i >= 1 && i <= session_count && SESSIONS[i] != SESSION[here]) print SESSIONS[i]
}

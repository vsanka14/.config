# query.awk: the views that answer a question. bin/radar sets mode:
#   list      one agent on each line: rank, pane, session, target, label, title, row (tab separated)
#   notify    COLOR and LINE records for bars such as SketchyBar (run with expire_done=1)
#   cycle     the pane to go to: dir=next|prev|attention, here=PANE
#   session   the session to go to: to=next|prev|N, here=PANE
#   owner     the pane of the agent that started pid=PID (run with processes=all)

function render() {
  if (mode == "list") list()
  else if (mode == "notify") notify()
  else if (mode == "cycle") cycle()
  else if (mode == "session") session()
  else if (mode == "owner") owner()
}

function list(   label, per_session, i, p, state, title, target, on, off) {
  label["awaiting"] = "⏸ awaiting"
  label["working"] = "⚙ working"
  label["done"] = "✓ done"
  label["idle"] = "✓ idle"
  label["unknown"] = "? unknown"
  for (i = 1; i <= agent_count; i++) per_session[SESSION[AGENTS[i]]]++
  for (i = 1; i <= agent_count; i++) {
    p = AGENTS[i]
    state = STATE[p]
    title = clean_title(TITLE[p])
    target = per_session[SESSION[p]] > 1 ? TARGET[p] : SESSION[p]
    target = substr(target, 1, 26)
    target = target spaces(26 - length(target))
    on = nocolor ? "" : color(COLOR[state])
    off = nocolor ? "" : RESET
    printf "%d\t%s\t%s\t%s\t%s\t%s\t%s\n", RANK[state], p, SESSION[p], TARGET[p], on label[state] off, title,
      on GLYPH[state] "  " sprintf("%3s", age(SINCE[p])) "  " target "  " off title
  }
}

function notify(   i, top) {
  if (agent_count == 0) return
  for (i = 1; i <= session_count; i++) {
    if (TOP[SESSIONS[i]] == "awaiting") top = "awaiting"
    else if (TOP[SESSIONS[i]] == "done" && top == "") top = "done"
  }
  print "COLOR\t" (top != "" ? COLOR[top] : COLOR["accent"])
  for (i = 1; i <= session_count; i++)
    if (TOP[SESSIONS[i]] == "awaiting" || TOP[SESSIONS[i]] == "done") print "LINE\t" SESSIONS[i] "\t" TOP[SESSIONS[i]]
}

# attention: the next awaiting or done agent, in the order of attention.
# next and prev: the next or previous agent in session order. All of them wrap.
function cycle(   i, j, swap, best, count, list) {
  if (dir == "attention") {
    for (i = 1; i <= agent_count; i++)
      if (STATE[AGENTS[i]] == "awaiting" || STATE[AGENTS[i]] == "done") list[++count] = AGENTS[i]
    for (i = 1; i <= count; i++)
      if (list[i] == here) {
        best = list[i % count + 1]
        break
      }
    if (best == "") best = list[1]
  } else {
    for (i = 1; i <= agent_count; i++) list[++count] = AGENTS[i]
    for (i = 2; i <= count; i++)
      for (j = i; j > 1 && position(list[j]) < position(list[j - 1]); j--) {
        swap = list[j]; list[j] = list[j - 1]; list[j - 1] = swap
      }
    if (dir == "next")
      for (i = 1; i <= count && best == ""; i++)
        if (position(list[i]) > position(here)) best = list[i]
    if (dir == "prev")
      for (i = count; i >= 1 && best == ""; i--)
        if (position(list[i]) < position(here)) best = list[i]
    if (best == "") best = dir == "next" ? list[1] : list[count]
  }
  if (best != "" && best != here) print best
}

function session(   current, i) {
  current = NUMBER[SESSION[here]]
  if (to == "next") i = current % session_count + 1
  else if (to == "prev") i = (current + session_count - 2) % session_count + 1
  else i = to + 0
  if (i >= 1 && i <= session_count && SESSIONS[i] != SESSION[here]) print SESSIONS[i]
}

function owner(   pid, agent) {
  for (pid = owner_pid; pid != "" && pid > 1; pid = PARENT[pid])
    if (pid in IS_AGENT_PID) {
      agent = pid
      break
    }
  for (pid = agent; pid != "" && pid > 1; pid = PARENT[pid])
    if (pid in PANE_OF_PID) {
      print PANE_OF_PID[pid]
      return
    }
}

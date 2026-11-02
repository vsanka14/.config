# model.awk: one scan of tmux and ps. A view file (status.awk, query.awk, or panel.awk) comes after this file and
# defines render(). They run in one awk process: awk -f model.awk -f VIEW.awk.
# Run with LC_ALL=C: then length() counts bytes, and width() counts characters.
# awk has no local variables. The names after the wide gap in a function header, as in fit(text, size,   n),
# are locals: callers do not give them, so awk makes them empty for each call.
#
# Input on stdin (from panes() in bin/radar):
#   line 1   the theme colors in theme.conf order, the agent commands, then fields for the caller
#   line 2+  one pane: id, pid, session, created, window, index, state, since, done_until,
#            window_active, pane_active, tty, current command, title
# Variables (-v):
#   theme            the path of theme.conf, for the default colors
#   agent_commands   the default agent process names, from the adapter (@radar-agent-commands replaces it)
#   title_noise      the text that the agent adds to the pane title, from the adapter
#   processes        empty: ps only when a pane needs it (see find_agents); all: ps for every process; none: no ps
#   psin, psout      read the ps lines from a file, or save them to a file, so a panel key starts no ps
#   expire_done      1: a done agent after its TTL (@radar_done_until) counts as idle
#   now              the time in epoch seconds (the tests set it)
#
# The model, for the views:
#   SESSIONS[1..session_count]  the session names, by creation time and then by name; NUMBER[session]
#   AGENTS[1..agent_count]      the panes that run an agent, by urgency and then by the longest wait
#   for each pane p             SESSION[p] WINDOW[p] INDEX[p] TARGET[p] TITLE[p] STATE[p] SINCE[p]
#   TOP[session]                the most urgent state in the session: awaiting, then done, then working
#   COUNT[session, state]       the number of agents in each state
#   COLOR[name], GLYPH[state]   the theme colors and the state icons
#   PANE_OF_PID, PARENT, IS_AGENT_PID   the process tree

BEGIN {
  FS = "\t"
  srand()
  if (now == "") now = srand()
  RESET = "\033[0m"
  BOLD = "\033[1m"
  define_states()
  read_theme()
  read_panes()
  read_processes()
  find_agents()
  sort_sessions()
  sort_agents()
  summarize_sessions()
  render()
  exit
}

function define_states(   i) {
  split("awaiting working done idle unknown", STATE_NAME, " ")
  for (i = 1; i <= 5; i++) RANK[STATE_NAME[i]] = i
  GLYPH["awaiting"] = "󰏦"
  GLYPH["working"] = "󰝥"
  GLYPH["done"] = "󰗠"
  GLYPH["idle"] = "󰖔"
  GLYPH["unknown"] = "󰋗"
}

function read_theme(   line, field) {
  while ((getline line < theme) > 0) {
    if (line ~ /^#/ || line !~ /[^ ]/) continue
    split(line, field, " ")
    THEME_NAME[++theme_count] = field[1]
    COLOR[field[1]] = field[2]
  }
  close(theme)
}

function read_panes(   line, head, field, names, count, i, p, tty, title, check) {
  if ((getline line) <= 0) return
  split(line, head, "\t")
  for (i = 1; i <= theme_count; i++)
    if (head[i] != "") COLOR[THEME_NAME[i]] = head[i]
  if (head[theme_count + 1] != "") agent_commands = head[theme_count + 1]
  count = split(agent_commands, names, " ")
  for (i = 1; i <= count; i++) AGENT_COMMAND[names[i]] = 1

  while ((getline line) > 0) {
    split(line, field, "\t")
    p = field[1]
    PANE_OF_PID[field[2]] = p
    SESSION[p] = field[3]
    WINDOW[p] = field[5]
    INDEX[p] = field[6]
    TARGET[p] = field[3] ":" field[5] "." field[6]
    title = line  # the title is the last field, and it can hold tabs
    for (i = 1; i < 14; i++) sub(/^[^\t]*\t/, "", title)
    TITLE[p] = title
    STATE[p] = pane_state(field[7], field[9])
    SINCE[p] = field[8] + 0
    # The fast test: tmux knows the foreground command of each pane, and that costs no process.
    if (field[13] in AGENT_COMMAND) IS_AGENT[p] = 1
    # A pane with an agent state but no agent in the foreground: a wrapper, or an agent that stopped. ps decides.
    check = processes == "all" || (field[7] != "" && !(p in IS_AGENT))
    tty = field[12]
    sub(/^\/dev\//, "", tty)
    if (check && tty != "" && !(tty in TTY)) {
      TTY[tty] = 1
      ttys = ttys (ttys == "" ? "" : ",") tty
    }
    if (!(field[3] in CREATED)) {
      CREATED[field[3]] = field[4]
      SESSIONS[++session_count] = field[3]
    }
  }
}

function pane_state(state, done_until) {
  if (state == "") return "idle"
  if (!(state in RANK)) return "unknown"
  if (expire_done && state == "done" && done_until + 0 <= now) return "idle"
  return state
}

# An agent is a pane whose foreground command is an agent command (read_panes), or a pane with an agent process
# somewhere under its shell. ps runs only on the terminals of the panes that read_panes could not decide.
function read_processes(   lines, count, i, field, name, command) {
  if (processes == "none" || (processes != "all" && ttys == "")) return
  if (psin != "") {
    while ((getline lines[count + 1] < psin) > 0) count++
    close(psin)
  } else {
    command = "ps -o pid=,ppid=,comm= " (processes == "all" ? "-ax" : "-t " ttys)
    while ((command | getline lines[count + 1]) > 0) count++
    close(command)
    if (psout != "") {
      for (i = 1; i <= count; i++) print lines[i] > psout
      close(psout)
    }
  }
  for (i = 1; i <= count; i++) {
    split(lines[i], field, " ")
    PARENT[field[1]] = field[2]
    name = lines[i]
    sub(/^ *[0-9]+ +[0-9]+ /, "", name)
    sub(/.*\//, "", name)
    if (name in AGENT_COMMAND) IS_AGENT_PID[field[1]] = 1
  }
}

function find_agents(   pid, ancestor, p) {
  for (pid in IS_AGENT_PID)
    for (ancestor = pid; ancestor != "" && ancestor > 1; ancestor = PARENT[ancestor])
      if (ancestor in PANE_OF_PID) {
        IS_AGENT[PANE_OF_PID[ancestor]] = 1
        break
      }
  for (p in IS_AGENT) AGENTS[++agent_count] = p
}

function sort_sessions(   i, j, swap) {
  for (i = 2; i <= session_count; i++)
    for (j = i; j > 1 && session_before(SESSIONS[j], SESSIONS[j - 1]); j--) {
      swap = SESSIONS[j]; SESSIONS[j] = SESSIONS[j - 1]; SESSIONS[j - 1] = swap
    }
  for (i = 1; i <= session_count; i++) NUMBER[SESSIONS[i]] = i
}

function session_before(a, b) {
  if (CREATED[a] != CREATED[b]) return CREATED[a] < CREATED[b]
  return a < b
}

function sort_agents(   i, j, swap) {
  for (i = 2; i <= agent_count; i++)
    for (j = i; j > 1 && more_urgent(AGENTS[j], AGENTS[j - 1]); j--) {
      swap = AGENTS[j]; AGENTS[j] = AGENTS[j - 1]; AGENTS[j - 1] = swap
    }
}

# The order of attention: the state rank, then the longest wait, then the session, then the target.
function more_urgent(a, b) {
  if (RANK[STATE[a]] != RANK[STATE[b]]) return RANK[STATE[a]] < RANK[STATE[b]]
  if (SINCE[a] != SINCE[b]) return SINCE[a] < SINCE[b]
  if (SESSION[a] != SESSION[b]) return SESSION[a] < SESSION[b]
  return TARGET[a] < TARGET[b]
}

function summarize_sessions(   i, session, state) {
  for (i = 1; i <= agent_count; i++) {
    session = SESSION[AGENTS[i]]
    state = STATE[AGENTS[i]]
    COUNT[session, state]++
    if (state == "awaiting") TOP[session] = state
    else if (state == "done" && TOP[session] != "awaiting") TOP[session] = state
    else if (state == "working" && TOP[session] == "") TOP[session] = state
  }
}

# Helpers for the views.

# The place of a pane in session order: the session number, then the window, then the pane.
function position(p) { return sprintf("%06d%06d%06d", NUMBER[SESSION[p]], WINDOW[p], INDEX[p]) }

function clean_title(title) {
  if (title_noise != "") sub(" - " title_noise ".*", "", title)
  if (title == "" || title == title_noise) return "-"
  return title
}

function age(since,   seconds) {
  if (since == 0) return ""
  seconds = now - since
  if (seconds < 0) seconds = 0
  if (seconds < 60) return seconds "s"
  if (seconds < 3600) return int(seconds / 60) "m"
  if (seconds < 86400) return int(seconds / 3600) "h"
  return int(seconds / 86400) "d"
}

# Session 10 has the key 0.
function session_key(number) { return number == 10 ? "0" : number }

function color(hex) {
  hex = tolower(hex)
  return sprintf("\033[38;2;%d;%d;%dm", byte(substr(hex, 2, 2)), byte(substr(hex, 4, 2)), byte(substr(hex, 6, 2)))
}

function byte(digits,   hex) {
  hex = "0123456789abcdef"
  return (index(hex, substr(digits, 1, 1)) - 1) * 16 + index(hex, substr(digits, 2, 1)) - 1
}

# The number of characters: UTF-8 continuation bytes do not count.
function width(text) {
  gsub(/[\200-\277]/, "", text)
  return length(text)
}

# Cut the text to n characters, with an ellipsis when it is too long.
function fit(text, n,   out, i, char, used) {
  if (width(text) <= n) return text
  for (i = 1; i <= length(text); i++) {
    char = substr(text, i, 1)
    if (char !~ /[\200-\277]/ && ++used > n - 1) break
    out = out char
  }
  return out "…"
}

function spaces(n) { return n > 0 ? sprintf("%" n "s", "") : "" }

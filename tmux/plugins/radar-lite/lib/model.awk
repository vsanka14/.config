# model.awk: one scan of tmux and ps. A view file (status.awk, query.awk, or panel.awk) comes after this file and
# defines render(). They run in one awk process: awk -f model.awk -f VIEW.awk.
# Run with LC_ALL=C: then length() counts bytes, and width() counts characters.
# awk has no local variables. The names after the wide gap in a function header, as in fit(text, n,   out),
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
#   processes        none: no ps (the views that need no agents)
#   ps               the command that lists the processes (the tests give a fixed list)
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

BEGIN {
  FS = "\t"
  srand()
  if (now == "") now = srand()
  RESET = "\033[0m"
  BOLD = "\033[1m"
  split("awaiting working done idle unknown", STATE_NAME, " ")
  split("󰏦 󰝥 󰗠 󰖔 󰋗", icon, " ")
  for (i = 1; i <= 5; i++) {
    RANK[STATE_NAME[i]] = i
    GLYPH[STATE_NAME[i]] = icon[i]
  }
  read_theme()
  read_panes()
  find_agents()
  for (i = 1; i <= session_count; i++) key[SESSIONS[i]] = sprintf("%012d\t%s", CREATED[SESSIONS[i]], SESSIONS[i])
  sort_by(SESSIONS, session_count, key)
  for (i = 1; i <= session_count; i++) NUMBER[SESSIONS[i]] = i
  # The order of attention: the state rank, then the longest wait, then the session, then the target.
  for (p in IS_AGENT) {
    AGENTS[++agent_count] = p
    key[p] = sprintf("%d%012d\t%s\t%s", RANK[STATE[p]], SINCE[p], SESSION[p], TARGET[p])
  }
  sort_by(AGENTS, agent_count, key)
  for (i = 1; i <= agent_count; i++) count_agent(SESSION[AGENTS[i]], STATE[AGENTS[i]])
  render()
  exit
}

function read_theme(   line, field) {
  while ((getline line < theme) > 0)
    if (line ~ /^[^#]/ && split(line, field, " ") == 2) {
      THEME_NAME[++theme_count] = field[1]
      COLOR[field[1]] = field[2]
    }
  close(theme)
}

function read_panes(   line, head, field, names, i, p, tty) {
  if ((getline line) <= 0) return
  split(line, head, "\t")
  for (i = 1; i <= theme_count; i++) if (head[i] != "") COLOR[THEME_NAME[i]] = head[i]
  split(head[theme_count + 1] != "" ? head[theme_count + 1] : agent_commands, names, " ")
  for (i in names) AGENT_COMMAND[names[i]] = 1
  while ((getline line) > 0) {
    split(line, field, "\t")
    p = field[1]
    PANE_OF_PID[field[2]] = p
    SESSION[p] = field[3]
    WINDOW[p] = field[5]
    INDEX[p] = field[6]
    TARGET[p] = field[3] ":" field[5] "." field[6]
    TITLE[p] = line  # the title is the last field, and it can hold tabs
    for (i = 1; i < 14; i++) sub(/^[^\t]*\t/, "", TITLE[p])
    STATE[p] = field[7] == "" ? "idle" : !(field[7] in RANK) ? "unknown" : \
      expire_done && field[7] == "done" && field[9] + 0 <= now ? "idle" : field[7]
    SINCE[p] = field[8] + 0
    if (!(field[3] in CREATED)) {
      SESSIONS[++session_count] = field[3]
      CREATED[field[3]] = field[4]
    }
    # tmux knows the foreground command of each pane, and that costs no process. A pane with an agent state but
    # another foreground command (a wrapper, or an agent that stopped) goes to ps.
    tty = field[12]
    sub(/^\/dev\//, "", tty)
    if (field[13] in AGENT_COMMAND) IS_AGENT[p] = 1
    else if (field[7] != "" && tty != "" && !(tty in TTY)) {
      TTY[tty] = 1
      ttys = ttys (ttys == "" ? "" : ",") tty
    }
  }
}

# An agent is a pane whose foreground command is an agent command (read_panes), or a pane with an agent process
# somewhere under its shell. ps runs only on the terminals of the panes that read_panes could not decide.
function read_processes(   command, line, field, name, pid) {
  if (processes == "none" || ttys == "") return
  command = ps != "" ? ps : "ps -o pid=,ppid=,comm= -t " ttys
  while ((command | getline line) > 0) {
    split(line, field, " ")
    PARENT[field[1]] = field[2]
    name = line
    sub(/^ *[0-9]+ +[0-9]+ /, "", name)
    sub(/.*\//, "", name)
    if (name in AGENT_COMMAND) AGENT_PID[field[1]] = 1
  }
  close(command)
}

function find_agents(   pid, up) {
  read_processes()
  for (pid in AGENT_PID)
    for (up = pid; up > 1; up = PARENT[up])
      if (up in PANE_OF_PID) {
        IS_AGENT[PANE_OF_PID[up]] = 1
        break
      }
}

function count_agent(session, state) {
  COUNT[session, state]++
  if (state == "awaiting" || state == "done" && TOP[session] != "awaiting" || state == "working" && TOP[session] == "")
    TOP[session] = state
}

# Helpers for the views.

# A stable insertion sort of list[1..n] by key[item]. The keys compare as strings.
function sort_by(list, n, key,   i, j, swap) {
  for (i = 2; i <= n; i++)
    for (j = i; j > 1 && key[list[j]] < key[list[j - 1]]; j--) {
      swap = list[j]
      list[j] = list[j - 1]
      list[j - 1] = swap
    }
}

# The place of a pane in session order: the session number, then the window, then the pane.
function position(p) { return sprintf("%06d%06d%06d", NUMBER[SESSION[p]], WINDOW[p], INDEX[p]) }

function clean_title(title) {
  if (title_noise != "") sub(" - " title_noise ".*", "", title)
  return title == "" || title == title_noise ? "-" : title
}

function age(since,   s) {
  s = now - since
  if (since == 0) return ""
  return s < 60 ? (s < 0 ? 0 : s) "s" : s < 3600 ? int(s / 60) "m" : s < 86400 ? int(s / 3600) "h" : int(s / 86400) "d"
}

# Session 10 has the key 0.
function session_key(number) { return number == 10 ? "0" : number }

function color(hex) {
  hex = tolower(hex)
  return sprintf("\033[38;2;%d;%d;%dm", byte(substr(hex, 2)), byte(substr(hex, 4)), byte(substr(hex, 6)))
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

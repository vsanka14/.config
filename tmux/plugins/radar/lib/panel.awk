# panel.awk: draws the panel. It prints the fzf actions that show the panel for the state that panel.sh gives.
# Variables (-v): opening (1: the rows go to fzf on stdin), rescan (1: the rows only), cols, agents (0 or 1),
# flat (1: the agents of all sessions, without the sessions), filter, sort, find (0, 1, or 2), help, zen, here (the
# pane under the popup), sel (the row to keep selected), projects (the folder list for find), and the files:
#   rowsfile, modefile   the last rows, and the prompt and footer; when nothing changed, the action is `ignore`
#   orderfile            the frozen priority order of the agents while the panel is open
#   posfile              "ROWS pos(N)": the result event selects row N when fzf shows ROWS rows
#   fzfopts              at open only: sh assignments for the fzf options that come from this file
#
# The row layout. Each row is tab separated, and fzf shows a tab as one column (--tabstop=1):
#   1 kind (H header, s session, a agent, d folder, h heading, n note, k help)   2 id
#   3 prefix   4 name (find matches this field)   5 pad
#   6..19 status icons, one field per spinner frame   20 age
# fzf shows fields 3, 4, 5, one icon field, and 20.

# model.awk's BEGIN calls render() and exits, so a BEGIN in this file never runs: render() sets the constants.
function render() {
  FIRST_FRAME = 6
  FRAMES = split("󰪞 󰪟 󰪠 󰪡 󰪢 󰪣 󰪤 󰪥 󰪤 󰪣 󰪢 󰪡 󰪠 󰪟", SPIN, " ")
  if (fzfopts != "") write_fzf_options()
  if (!rescan) header()  # a rescan changes only the rows
  if (help == 1) help_rows()
  else rows()
}

function write_fzf_options(   frames, f, fields) {
  for (f = FIRST_FRAME; f < FIRST_FRAME + FRAMES; f++) {
    fields = "3,4,5," f "," FIRST_FRAME + FRAMES ".."
    frames = frames (frames == "" ? "" : "|") fields
    if (f == FIRST_FRAME) print "layout='" fields "'" > fzfopts
  }
  print "frames='" frames "'" > fzfopts
  printf "colors='fg:%s,bg:-1,bg+:%s,fg+:-1,hl:%s:bold,hl+:%s:bold,pointer:%s,gutter:-1,nomatch:dim,",
    COLOR["text"], COLOR["selection"], COLOR["match"], COLOR["match"], COLOR["accent"] > fzfopts
  printf "prompt:%s,ghost:%s,query:%s,header:-1,footer:-1,scrollbar:%s'\n",
    COLOR["accent"], COLOR["detail"], COLOR["text"], COLOR["rule"] > fzfopts
  close(fzfopts)
}

# The footer shows the key hints, or nothing in zen mode. It changes only with the mode, so moving the selection
# starts no process and never resizes the list.
function header(   key, word, hints) {
  key = BOLD color(COLOR["accent"])
  word = RESET color(COLOR["detail"])
  if (zen == "on") hints = ""
  else if (find == 0) hints = " " key "↵" word " jump  " key "/" word " find  " key "tab" word " agents  " \
    key "a/w/d/i" word " filter  " key "?" word " help" (sort == "grouped" ? "    grouped" : "") RESET
  else hints = " " key "↵" word " go  " key "^j ^k" word " move  " key "tab" word " agents  " key "esc" word \
    (find == 2 ? " close" : " back") RESET
  printf "change-footer~%s~+", hints
}

function help_rows(   keys, i, n) {
  n = split("j k g G|move, first, last|↵ l|go to the selection|1-9 0|go to session|" \
    "tab|show or hide the agents|v|sessions or agents view|a w d i|filter: awaiting, working, done, idle|" \
    "s|sort by priority or by session|/|find sessions, agents, directories|^x|kill the selected session|" \
    "z|zen view|r|rescan|esc|back: find, filter, view; or close|q|close|?|close this help", keys, "|")
  printf "%sH\t-\t%s%skeys%s\t\t\n", rule_row(), BOLD, color(COLOR["subtext"]), RESET > rowsfile
  for (i = 1; i < n; i += 2)
    printf "k\t-\t%s%s%-9s%s\t%s%s%s\t\n", BOLD, color(COLOR["accent"]), keys[i], RESET,
      color(COLOR["detail"]), keys[i + 1], RESET > rowsfile
  close(rowsfile)
  printf "" > modefile
  close(modefile)
  printf "reload-sync(cat '%s')", rowsfile
}

# The columns: the name at 3, the status icons at ICONS, and the age ends at EDGE.
function rows(   current, i, number, name, list, count, folder, key, previous, prompt, line) {
  EDGE = cols - 2
  ICONS = EDGE - 12
  current = SESSION[here]
  OUT = rule_row()
  if (find) add_row("H\t-\t \t \t")
  else add_row("H\t-\t" color(COLOR["detail"]) (flat ? " \tagent\t" spaces(ICONS - 8) : \
    "# \tsession · agent\t" spaces(ICONS - 19)) "status" \
    spaces(EDGE - ICONS - 9) "age" RESET)

  order_agents()
  if (flat) for (i = 1; i <= agent_count; i++)
    if (filter == "" || STATE[AGENTS[i]] == filter) { shown++; agent_row(AGENTS[i]) }
  for (number = 1; !flat && number <= session_count; number++) {
    name = SESSIONS[number]
    if (filter != "" && !find && !MATCHES[name]) continue
    shown++
    session_row(number, name, current)
    if (!(agents || filter != "" || find)) continue
    count = 0
    for (i = 1; i <= agent_count; i++)
      if (SESSION[AGENTS[i]] == name && (find || filter == "" || STATE[AGENTS[i]] == filter)) list[++count] = AGENTS[i]
    for (i = 1; i <= count; i++) agent_row(list[i], i == count)
  }
  if (!shown) add_row("n\t-\t" color(COLOR["detail"]) (filter == "" ? (flat ? " no agents" : " no sessions") : \
    " no agents are " filter (filter == "awaiting" ? " you" : "")) RESET "\t\t")

  while (find && !flat && projects != "" && (getline folder < projects) > 0) {
    name = folder
    sub(/\/$/, "", name)
    sub(/.*\//, "", name)
    key = name
    gsub(/\./, "_", key)  # tmux changes a dot in a session name to _
    if (key in CREATED) continue
    if (!folder_heading++) add_row("h\t-\t" BOLD color(COLOR["folder"]) " directories" RESET "\t\t")
    add_row("d\t" folder "\t " color(COLOR["folder"]) "󰉖" RESET "\t" color(COLOR["text"]) fit(name, EDGE - 4) \
      RESET "\t")
  }

  prompt = find_line()
  OUT = OUT "\n"
  while ((getline line < rowsfile) > 0) previous = previous line "\n"
  close(rowsfile)
  getline line < modefile
  close(modefile)
  if (OUT == previous && prompt == line) { print "ignore"; return }
  printf "%s", OUT > rowsfile
  close(rowsfile)
  print prompt > modefile
  close(modefile)
  if (opening) { print prompt; return }  # fzf reads the rows on stdin
  keep_selection()
  printf "reload-sync(cat '%s')+%s", rowsfile, prompt
}

# The priority order does not change while the panel is open: an agent keeps its row, and new agents go at the end.
function order_agents(   rank, i, p, key) {
  while ((getline p < orderfile) > 0) rank[p] = ++i
  close(orderfile)
  for (i = 1; i <= agent_count; i++) {
    p = AGENTS[i]
    key[p] = sort == "grouped" ? position(p) : p in rank ? sprintf("%09d", rank[p]) : sprintf("1%08d", i)
    if (filter == "" || STATE[p] == filter) MATCHES[SESSION[p]]++
  }
  sort_by(AGENTS, agent_count, key)
  for (i = 1; i <= agent_count && sort != "grouped" && orderfile != ""; i++) print AGENTS[i] > orderfile
  close(orderfile)
}

function session_row(number, name, current,   tag, top, accent, shown, f) {
  top = TOP[name]
  accent = name == current
  tag = accent ? " current" : ""
  shown = fit(name, ICONS - 5 - width(tag))
  add_row(sprintf("s\t%s\t%s\t%s\t%s", name,
    BOLD color(accent ? COLOR["accent"] : top != "" ? COLOR[top] : COLOR["detail"]) sprintf("%-2s", number) RESET,
    BOLD color(accent ? COLOR["accent"] : COLOR["text"]) shown RESET,
    color(COLOR["tag"]) tag spaces(ICONS - 5 - width(shown) - width(tag))))
  for (f = 1; f <= FRAMES; f++) OUT = OUT "\t" counts(name, f)
}

function status_icon(state, frame) { return state == "working" ? SPIN[frame] : GLYPH[state] }

# The awaiting, working, and done agents of a session as icons, each with its number when it is more than 1.
# Kitty draws an icon two cells wide only when a space in the same bold style comes after it.
function counts(name, frame,   i, state, out) {
  for (i = 1; i <= 3; i++) {
    if (!COUNT[name, state = STATE_NAME[i]]) continue
    out = out BOLD color(COLOR[state]) status_icon(state, frame) " "
    if (COUNT[name, state] > 1) out = out COUNT[name, state] " "
  }
  if (out == "" && (COUNT[name, "idle"] || COUNT[name, "unknown"])) out = BOLD color(COLOR["idle"]) GLYPH["idle"] " "
  # A word joiner after the padding stops fzf from stripping Kitty's styled second icon cell.
  return out " \342\201\240" RESET
}

function agent_row(p, last,   state, title, shown, since, f, room) {
  state = STATE[p]
  since = state ~ /awaiting|working|done/ ? age(SINCE[p]) : ""
  title = clean_title(TITLE[p])
  room = flat ? ICONS - 4 : ICONS - 8
  title = title == "-" ? "new agent" : fit(title, room)
  if (TITLE[p] == "" || TITLE[p] == title_noise) shown = "\033[3m" color(COLOR["detail"]) title
  else shown = color(COLOR["subtext"]) title
  add_row(sprintf("a\t%s\t%s\t%s\t%s", p,
    flat ? " " : color(COLOR["rule"]) "   " (last ? "╰─" : "├─") RESET,
    shown RESET,
    spaces(room - width(title))))
  for (f = 1; f <= FRAMES; f++)
    OUT = OUT "\t" BOLD color(COLOR[state]) status_icon(state, f) "  \342\201\240" RESET
  OUT = OUT "\t" color(COLOR["detail"]) spaces(EDGE - ICONS - 7) sprintf("%3s", since) RESET
}

# The first header row: a rule, or a space in zen mode.
function rule_row(   n, rule) {
  for (n = cols - 2; n > 0 && zen != "on"; n--) rule = rule "─"
  return "H\t-\t" color(COLOR["rule"]) (rule == "" ? " " : rule) RESET "\t\t\n"
}

# The top line has one height in all modes, so the rows never move. Find shows the input. Browse hides it and shows
# pills: the view (and the agents after tab), or the filter.
function find_line(   i, count, top) {
  if (find) return sprintf("show-input+change-header()+change-prompt( %s󰍉  %s)+change-ghost(%s)",
    BOLD color(COLOR["accent"]), RESET, "sessions, agents, directories")
  if (filter != "") {
    for (i = 1; i <= agent_count; i++) count += STATE[AGENTS[i]] == filter
    top = pill(color(COLOR[filter]), status_icon(filter, 4), count, filter)
  } else if (flat) top = pill(color(COLOR["accent"]), "󰚩", agent_count, "agents")
  else top = pill(color(COLOR["accent"]), "󰆍", session_count, "sessions") (agents ? color(COLOR["rule"]) "  │  " \
    pill(color(COLOR["accent"]), "󰚩", agent_count, "agents") : "")
  return "hide-input+change-header(" top ")"
}

function pill(tint, icon, count, word) {
  return tint icon " " BOLD count + 0 RESET color(COLOR["detail"]) " " word RESET
}

function add_row(row,   field) {
  OUT = OUT (ROW_COUNT ? "\n" : "") row
  split(row, field, "\t")
  ROW_ID[++ROW_COUNT] = field[2]
}

# fzf's own --track blocks the keys while it reloads, so the panel keeps the selection itself.
function keep_selection(   i, row) {
  for (i = ROW_COUNT; i >= 2; i--) if (ROW_ID[i] == sel) row = i - 1
  if (!row) return
  print ROW_COUNT - 1, "pos(" row ")+unbind(result)" > posfile
  close(posfile)
  printf "rebind(result)+"
}

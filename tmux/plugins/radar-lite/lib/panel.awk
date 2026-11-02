# panel.awk: draws the panel. It prints the fzf actions that show the panel for the state that panel.sh gives.
# Variables (-v): opening (1: the rows go to fzf on stdin), rescan (1: the rows only), cols, agents (0 or 1), filter, sort, find (0, 1, or 2), help, zen, here (the pane under the
# popup), sel (the row to keep selected), projects (the folder list for find), and the files:
#   rowsfile, modefile   the last rows and prompt; when nothing changed, the action is `ignore`
#   orderfile            the frozen priority order of the agents while the panel is open
#   posfile              "ROWS pos(N)": the result event selects row N when fzf shows ROWS rows
#   footfile             the key hints that the footer shows under the detail of the focused row
#   fzfopts              at open only: sh assignments for the fzf options that come from this file
#
# The row layout. Each row is tab separated, and fzf shows a tab as one column (--tabstop=1):
#   1 kind (H header, s session, a agent, d folder, h heading, n note, k help)   2 id   3 detail (the footer)
#   4 prefix   5 name (find matches this field)   6 pad
#   7..20 the status icons, one field for each spinner frame   21 the age
# fzf shows fields 4, 5, 6, one icon field, and 21; every 100 ms it shows the next icon field.

# model.awk's BEGIN calls render() and exits, so a BEGIN in this file never runs: render() sets the constants.
function render() {
  FIRST_FRAME = 7
  FRAMES = split("󰪞 󰪟 󰪠 󰪡 󰪢 󰪣 󰪤 󰪥 󰪤 󰪣 󰪢 󰪡 󰪠 󰪟", SPIN, " ")  # Material circle slices that fill and empty
  if (fzfopts != "") write_fzf_options()
  if (!rescan) header()  # a rescan changes only the rows
  if (help == 1) help_rows()
  else rows()
}

function write_fzf_options(   frames, f, fields) {
  for (f = FIRST_FRAME; f < FIRST_FRAME + FRAMES; f++) {
    fields = "4,5,6," f "," FIRST_FRAME + FRAMES ".."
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

# The header line is a rule, or a space in zen mode, so the rows never move. The footer shows the detail of the
# focused row, then the key hints.
function header(   rule, n, key, word, hints) {
  rule = " "
  if (zen != "on") {
    rule = ""
    for (n = cols - 2; n > 0; n--) rule = rule "─"
  }
  printf "change-header(%s%s%s)", color(COLOR["rule"]), rule, RESET
  key = BOLD color(COLOR["accent"])
  word = RESET color(COLOR["detail"])
  if (zen == "on") hints = ""
  else if (find == 0) {
    hints = " " key "↵" word " jump  " key "/" word " find  " key "tab" word " agents  "
    hints = hints key "a/w/d/i" word " filter  " key "?" word " help"
    if (sort == "grouped") hints = hints "    grouped"
  } else {
    hints = " " key "↵" word " go  " key "^j ^k" word " move  " key "tab" word " agents  "
    hints = hints key "esc" word (find == 2 ? " close" : " back")
  }
  print hints > footfile
  close(footfile)
  if (opening) printf "+"  # fzf's first focus event shows the footer
  else printf "+transform-footer[echo {3}; read -r l < '%s'; echo \"$l\"]+", footfile
}

function help_rows(   keys, i, n) {
  n = split("j k g G|move, first, last|↵ l|go to the selection|1-9 0|go to session|" \
    "tab|show or hide the agents|a w d i|filter: awaiting, working, done, idle|" \
    "s|sort by priority or by session|/|find sessions, agents, directories|^x|kill the selected session|" \
    "z|zen view|r|rescan|q esc|close|?|close this help", keys, "|")
  printf "H\t-\t\t%s%skeys%s\t\t\n", BOLD, color(COLOR["subtext"]), RESET > rowsfile
  for (i = 1; i < n; i += 2)
    printf "k\t-\t\t%s%s%-9s%s\t%s%s%s\t\n", BOLD, color(COLOR["accent"]), keys[i], RESET,
      color(COLOR["detail"]), keys[i + 1], RESET > rowsfile
  close(rowsfile)
  printf "" > modefile
  close(modefile)
  printf "reload-sync(cat '%s')", rowsfile
}

# The columns: the name at 3, the status icons at ICONS, and the age ends at EDGE.
function rows(   current, i, p, number, name, tag, top, shown, list, count, folder, key, previous, prompt) {
  EDGE = cols - 2
  ICONS = EDGE - 12
  current = SESSION[here]
  if (find) add_row("H\t-\t\t \t \t")
  else add_row("H\t-\t\t" color(COLOR["detail"]) "# \tsession · agent\t" spaces(ICONS - 19) "status" \
    spaces(EDGE - ICONS - 9) "age" RESET)

  order_agents()
  for (number = 1; number <= session_count; number++) {
    name = SESSIONS[number]
    if (filter != "" && !find && !MATCHES[name]) continue
    shown++
    session_row(number, name, current)
    if (!(agents || filter != "" || find)) continue
    count = 0
    for (i = 1; i <= agent_count; i++) {
      p = AGENTS[i]
      if (SESSION[p] == name && (find || filter == "" || STATE[p] == filter)) list[++count] = p
    }
    for (i = 1; i <= count; i++) agent_row(list[i], i == count)
  }
  if (!shown) add_row("n\t-\t\t" color(COLOR["detail"]) (filter == "" ? " no sessions" : " no agents are " \
    filter (filter == "awaiting" ? " you" : "")) RESET "\t\t")

  while (find && projects != "" && (getline folder < projects) > 0) {
    name = folder
    sub(/\/$/, "", name)
    sub(/.*\//, "", name)
    key = name
    gsub(/\./, "_", key)  # tmux changes a dot in a session name to _
    if (key in CREATED) continue
    if (!folder_heading++) add_row("h\t-\t\t" BOLD color(COLOR["folder"]) " directories" RESET "\t\t")
    add_row("d\t" folder "\t\t " color(COLOR["folder"]) "󰉖" RESET "\t" color(COLOR["text"]) fit(name, EDGE - 4) \
      RESET "\t")
  }

  prompt = find_line()
  OUT = OUT "\n"
  while ((getline line < rowsfile) > 0) previous = previous line "\n"
  close(rowsfile)
  getline line < modefile
  close(modefile)
  if (OUT == previous && prompt == line) {
    print "ignore"
    return
  }
  printf "%s", OUT > rowsfile
  close(rowsfile)
  print prompt > modefile
  close(modefile)
  if (opening) {  # fzf reads the rows on stdin
    print prompt
    return
  }
  keep_selection()
  printf "reload-sync(cat '%s')+%s", rowsfile, prompt
}

# The priority order does not change while the panel is open: an agent keeps its row, and new agents go at the end.
function order_agents(   rank, i, j, p, swap, key) {
  while ((getline p < orderfile) > 0) rank[p] = ++i
  close(orderfile)
  for (i = 1; i <= agent_count; i++) {
    p = AGENTS[i]
    if (sort == "grouped") key[p] = position(p)
    else if (p in rank) key[p] = sprintf("%09d", rank[p])
    else key[p] = sprintf("1%08d", i)
    if (filter == "" || STATE[p] == filter) MATCHES[SESSION[p]]++
  }
  for (i = 2; i <= agent_count; i++)
    for (j = i; j > 1 && key[AGENTS[j]] < key[AGENTS[j - 1]]; j--) {
      swap = AGENTS[j]; AGENTS[j] = AGENTS[j - 1]; AGENTS[j - 1] = swap
    }
  if (sort != "grouped" && orderfile != "") {
    for (i = 1; i <= agent_count; i++) print AGENTS[i] > orderfile
    close(orderfile)
  }
}

function session_row(number, name, current,   tag, top, accent, shown, f) {
  top = TOP[name]
  accent = name == current
  tag = accent ? " current" : ""
  shown = fit(name, ICONS - 5 - width(tag))
  add_row(sprintf("s\t%s\t\t%s\t%s\t%s", name,
    BOLD color(accent ? COLOR["accent"] : top != "" ? COLOR[top] : COLOR["detail"]) sprintf("%-2s", number) RESET,
    BOLD color(accent ? COLOR["accent"] : COLOR["text"]) shown RESET,
    color(COLOR["tag"]) tag spaces(ICONS - 5 - width(shown) - width(tag))))
  for (f = 1; f <= FRAMES; f++) OUT = OUT "\t" counts(name, f)
}

# The awaiting, working, and done agents of a session as icons, each with its number when it is more than 1.
# Kitty draws an icon two cells wide only when a space in the same bold style comes after it.
function counts(name, frame,   states, i, state, out) {
  split("awaiting working done", states, " ")
  for (i = 1; i <= 3; i++) {
    state = states[i]
    if (!COUNT[name, state]) continue
    out = out BOLD color(COLOR[state]) (state == "working" ? SPIN[frame] : GLYPH[state]) " "
    if (COUNT[name, state] > 1) out = out COUNT[name, state] " "
  }
  if (out == "" && (COUNT[name, "idle"] || COUNT[name, "unknown"])) out = BOLD color(COLOR["idle"]) GLYPH["idle"] " "
  return out RESET
}

function agent_row(p, last,   state, title, shown, since, f) {
  state = STATE[p]
  since = state ~ /awaiting|working|done/ ? age(SINCE[p]) : ""
  title = clean_title(TITLE[p])
  title = title == "-" ? "new agent" : fit(title, ICONS - 8)
  if (TITLE[p] == "" || TITLE[p] == title_noise) shown = "\033[3m" color(COLOR["detail"]) title
  else shown = color(COLOR["subtext"]) title
  add_row(sprintf("a\t%s\t%s\t%s\t%s\t%s", p,
    color(COLOR["detail"]) " 󰒉 " TARGET[p] " · " state (since != "" ? " " since : "") RESET,
    color(COLOR["rule"]) "   " (last ? "╰─" : "├─") RESET,
    shown RESET,
    spaces(ICONS - 8 - width(title))))
  for (f = 1; f <= FRAMES; f++)
    OUT = OUT "\t" BOLD color(COLOR[state]) (state == "working" ? SPIN[f] : GLYPH[state]) " " RESET
  OUT = OUT "\t" color(COLOR["detail"]) spaces(EDGE - ICONS - 6) sprintf("%3s", since) RESET
}

# The find line: the filter (icon, name, and count) when one is on, else the find hint.
function find_line(   i, count) {
  for (i = 1; i <= agent_count; i++) count += STATE[AGENTS[i]] == filter
  if (filter != "" && !find)
    return sprintf("change-prompt(%s  %s)+change-ghost(%s  %d)", BOLD color(COLOR[filter]) GLYPH[filter], RESET,
      filter, count)
  return sprintf("change-prompt(%s󰍉  %s)+change-ghost(%s)", BOLD color(COLOR["accent"]), RESET,
    (find ? "" : "find ") "sessions, agents, directories")
}

function add_row(row,   field) {
  OUT = OUT (ROW_COUNT ? "\n" : "") row
  split(row, field, "\t")
  ROW_ID[++ROW_COUNT] = field[2]
}

# fzf's own --track blocks the keys while it reloads, so the panel keeps the selection itself.
function keep_selection(   i, position) {
  for (i = 2; i <= ROW_COUNT; i++)
    if (ROW_ID[i] == sel) {
      position = i - 1
      break
    }
  if (!position) return
  print ROW_COUNT - 1, "pos(" position ")+unbind(result)" > posfile
  close(posfile)
  printf "rebind(result)+"
}

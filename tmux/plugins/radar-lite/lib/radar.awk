# radar.awk: one scan of tmux (on stdin, from bin/radar) and ps, printed as the view that `mode` asks for.
# Run with LC_ALL=C, so lengths count bytes on every awk; w() counts characters.
# psout=FILE saves the ps lines and psin=FILE reads them again, so a panel key starts no ps.
#   status    tmux commands that set @radar-status-text for each session
#   list      rank, pane, session, target, label, title, row (tab separated)
#   notify    COLOR and LINE records for bars such as SketchyBar
#   cycle     the pane to go to (dir=next|prev|attention, here=PANE)
#   session   the session to go to (to=next|prev|N, here=PANE)
#   owner     the pane whose process tree holds the copilot that ran pid=PID
#   panel     the fzf rows of the panel (cols, agents, filter, sort, find, order, projects) in rowsfile, and the
#             fzf actions that show them and select the row of cur; nothing when the rows did not change
function c(hex) { hex = tolower(hex); return sprintf("\033[38;2;%d;%d;%dm", h(substr(hex, 2, 2)), h(substr(hex, 4, 2)), h(substr(hex, 6, 2))) }
function bg(hex) { return "\033[48;2" substr(c(hex), 8) }
function h(x) { return (index("0123456789abcdef", substr(x, 1, 1)) - 1) * 16 + index("0123456789abcdef", substr(x, 2, 1)) - 1 }
function w(s) { gsub(/[\200-\277]/, "", s); return length(s) }
function fit(s, n,   out, i, ch, used) {
  if (w(s) <= n) return s
  for (i = 1; i <= length(s); i++) {
    ch = substr(s, i, 1)
    if (ch !~ /[\200-\277]/ && ++used > n - 1) break
    out = out ch
  }
  return out "…"
}
function age(since,   s) {
  if (since == 0) return ""
  s = now - since; if (s < 0) s = 0
  return s < 60 ? s "s" : s < 3600 ? int(s / 60) "m" : s < 86400 ? int(s / 3600) "h" : int(s / 86400) "d"
}
function label(i) { return i == 10 ? "0" : i }
function run(cmd, into,   n, line) { n = 0; while ((cmd | getline line) > 0) into[++n] = line; close(cmd); return n }
function before(a, b) {  # engine order: rank, then longest wait, then session, then target
  if (RANK[ST[a]] != RANK[ST[b]]) return RANK[ST[a]] < RANK[ST[b]]
  if (SINCE[a] != SINCE[b]) return SINCE[a] < SINCE[b]
  if (SES[a] != SES[b]) return SES[a] < SES[b]
  return TARGET[a] < TARGET[b]
}
function title(t) { sub(/ - GitHub Copilot.*/, "", t); return t == "" || t == "GitHub Copilot" ? "-" : t }

BEGIN {
  FS = "\t"; srand(); if (now == "") now = srand()
  split("awaiting working done idle unknown", NAME, " ")
  for (i = 1; i <= 5; i++) RANK[NAME[i]] = i
  LABEL["awaiting"] = "⏸ awaiting"; LABEL["working"] = "⚙ working"; LABEL["done"] = "✓ done"
  LABEL["idle"] = "✓ idle"; LABEL["unknown"] = "? unknown"
  split("󰪞 󰪟 󰪠 󰪡 󰪢 󰪣 󰪤 󰪥 󰪤 󰪣 󰪢 󰪡 󰪠 󰪟", SPIN, " ")  # Material circle slices that fill and empty
  GLYPH["awaiting"] = "󰏦"; GLYPH["working"] = "󰝥"; GLYPH["done"] = "󰗠"; GLYPH["idle"] = "󰖔"; GLYPH["unknown"] = "󰋗"

  split("#f7768e #e0af68 #3fb950 #9ece6a #7dcfff #565f89 #292e42", d, " ")
  split("awaiting working done idle accent muted pill", key, " ")

  n = 0; while ((getline t) > 0) line[++n] = t
  split(line[1], o, "\t")
  for (i = 1; i <= 7; i++) COLOR[key[i]] = o[i] != "" ? o[i] : d[i]
  for (i = 2; i <= n; i++) {
    split(line[i], f, "\t"); p = f[1]
    ROOT[f[2]] = p; SES[p] = f[3]; TARGET[p] = f[3] ":" f[5] "." f[6]; WIN[p] = f[5]; IDX[p] = f[6]
    t = line[i]; for (j = 1; j < 13; j++) sub(/^[^\t]*\t/, "", t); TITLE[p] = t
    sub(/^\/dev\//, "", f[12]); if (f[12] != "" && !(f[12] in TTY)) { TTY[f[12]]; ttys = ttys (ttys == "" ? "" : ",") f[12] }
    st = f[7] == "" ? "idle" : (f[7] in RANK) ? f[7] : "unknown"
    if (mode == "notify" && st == "done" && f[9] + 0 <= now) st = "idle"
    ST[p] = st; SINCE[p] = f[8] + 0
    if (f[10] && f[11]) FOCUS[f[3]] = p
    if (!(f[3] in CREATED)) { CREATED[f[3]] = f[4]; S[++ns] = f[3] }
  }
  # Agents: panes with a process named copilot in their process tree. Only the hook owner search reads all
  # processes; the other modes read the processes on the pane terminals, which is faster.
  if (psin != "") { n = 0; while ((getline t < psin) > 0) ps[++n] = t; close(psin) }
  else if (mode != "session") {
    n = run("ps -o pid=,ppid=,comm= " (mode == "owner" || ttys == "" ? "-ax" : "-t " ttys), ps)
    if (psout != "") { for (i = 1; i <= n; i++) print ps[i] > psout; close(psout) }
  }
  for (i = 1; i <= n; i++) {
    split(ps[i], f, " "); PARENT[f[1]] = f[2]
    comm = ps[i]; sub(/^ *[0-9]+ +[0-9]+ /, "", comm); sub(/.*\//, "", comm)
    if (comm == "copilot") COPILOT[f[1]] = 1
  }
  for (k in COPILOT)
    for (q = k; q != "" && q > 1; q = PARENT[q]) if (q in ROOT) { LIVE[ROOT[q]] = 1; break }

  for (i = 2; i <= ns; i++)  # sessions in creation order, then by name
    for (j = i; j > 1 && (CREATED[S[j]] < CREATED[S[j - 1]] || CREATED[S[j]] == CREATED[S[j - 1]] && S[j] < S[j - 1]); j--) {
      t = S[j]; S[j] = S[j - 1]; S[j - 1] = t
    }
  for (i = 1; i <= ns; i++) NUM[S[i]] = i
  for (p in LIVE) A[++na] = p
  for (i = 2; i <= na; i++)
    for (j = i; j > 1 && before(A[j], A[j - 1]); j--) { t = A[j]; A[j] = A[j - 1]; A[j - 1] = t }
  for (i = 1; i <= na; i++) {  # the most urgent status of each session: awaiting, then done, then working
    s = SES[A[i]]; st = ST[A[i]]
    if (st == "awaiting" || st == "done" && TOP[s] != "awaiting" || st == "working" && TOP[s] == "") TOP[s] = st
    COUNT[s, st]++
  }

  if (mode == "status") status()
  else if (mode == "list") list()
  else if (mode == "notify") notify()
  else if (mode == "cycle") cycle()
  else if (mode == "session") session()
  else if (mode == "owner") owner()
  else if (mode == "panel") panel()
  exit
}

function status(   i, j, s, text, top) {
  for (i = 1; i <= ns; i++) {
    text = ""
    if (ns > 1) {
      for (j = 1; j <= ns; j++) {
        top = TOP[S[j]]
        if (i == j) text = text "#[fg=" (top != "" ? COLOR[top] : COLOR["idle"]) ",bg=" COLOR["pill"] ",bold] " label(j) " #[default] "
        else if (top != "") text = text "#[fg=" COLOR[top] ",bold]" label(j) " "
        else text = text "#[fg=" COLOR["muted"] ",nobold]" label(j) " "
      }
      text = text "#[default]"
    }
    s = S[i]; gsub(/'/, "'\\''", s)
    print "set-option -q -t '=" s ":' @radar-status-text '" text "'"
  }
}

function list(   i, p, st, t, target, color) {
  for (i = 1; i <= na; i++) AGENTS[SES[A[i]]]++
  for (i = 1; i <= na; i++) {
    p = A[i]; st = ST[p]; t = title(TITLE[p])
    target = AGENTS[SES[p]] > 1 ? TARGET[p] : SES[p]
    target = substr(target, 1, 26); target = target sprintf("%" (26 - length(target)) "s", "")
    color = nocolor ? "" : c(COLOR[st])
    printf "%d\t%s\t%s\t%s\t%s\t%s\t%s\n", RANK[st], p, SES[p], TARGET[p], nocolor ? LABEL[st] : color LABEL[st] "\033[0m", t,
      color GLYPH[st] "  " sprintf("%3s", age(SINCE[p])) "  " target "  " (nocolor ? "" : "\033[0m") t
  }
}

function notify(   i, top) {
  if (na == 0) return
  for (i = 1; i <= ns; i++) if (TOP[S[i]] == "awaiting") top = "awaiting"; else if (TOP[S[i]] == "done" && top == "") top = "done"
  print "COLOR\t" (top != "" ? COLOR[top] : COLOR["accent"])
  for (i = 1; i <= ns; i++) if (TOP[S[i]] == "awaiting" || TOP[S[i]] == "done") print "LINE\t" S[i] "\t" TOP[S[i]]
}

function cycle(   i, j, t, best, n, list) {
  if (dir == "attention") {
    for (i = 1; i <= na; i++) if (ST[A[i]] == "awaiting" || ST[A[i]] == "done") list[++n] = A[i]
    for (i = 1; i <= n; i++) if (list[i] == here) { best = list[i % n + 1]; break }
    if (best == "") best = list[1]
  } else {
    for (i = 1; i <= na; i++) list[++n] = A[i]
    for (i = 2; i <= n; i++)  # session number, then window, then pane
      for (j = i; j > 1 && place(list[j]) < place(list[j - 1]); j--) { t = list[j]; list[j] = list[j - 1]; list[j - 1] = t }
    for (i = 1; i <= n && best == "" && dir == "next"; i++) if (place(list[i]) > place(here)) best = list[i]
    for (i = n; i >= 1 && best == "" && dir == "prev"; i--) if (place(list[i]) < place(here)) best = list[i]
    if (best == "") best = dir == "next" ? list[1] : list[n]
  }
  if (best != "" && best != here) print best
}
function place(p) { return sprintf("%06d%06d%06d", NUM[SES[p]], WIN[p], IDX[p]) }

function session(   i, n) {
  n = NUM[SES[here]]
  i = to == "next" ? n % ns + 1 : to == "prev" ? (n + ns - 2) % ns + 1 : to + 0
  if (i >= 1 && i <= ns && S[i] != SES[here]) print S[i]
}

function owner(   q, cop) {
  for (q = pid; q != "" && q > 1; q = PARENT[q]) if (q in COPILOT) { cop = q; break }
  for (q = cop; q != "" && q > 1; q = PARENT[q]) if (q in ROOT) { print ROOT[q]; return }
}

# The panel: one fzf line for each row, as KIND, ID, DETAIL, then the visible PREFIX, NAME (the text that find
# matches), and SUFFIX. fzf shows a tab as one column. Columns: name at 3, status icon at IC, age at T-3.
function panel(   i, j, k, p, s, n, cur, list, rows, dir, name, tag, top, old, pos, prompt, icons) {
  T = cols - 2; IC = T - 12; cur = SES[here]; R = "\033[0m"; B = "\033[1m"
  TEXT = "#c0caf5"; SUB = "#a9b1d6"; DETAIL = "#737aa2"; RULE = "#3b4261"; DIR = "#bb9af7"; TAG = "#545c7e"
  if (find) out("H\t-\t\t \t \t")
  else out("H\t-\t\t" c(DETAIL) "# \tsession · agent\t" pad(IC - 19) "status" pad(T - IC - 9) "age" R)
  while ((getline p < orderfile) > 0) KEEP[p] = ++k
  close(orderfile)
  for (i = 1; i <= na; i++) {  # priority order is frozen while the panel is open; new agents go at the end
    p = A[i]; KEY[p] = sort == "grouped" ? place(p) : (p in KEEP) ? sprintf("%09d", KEEP[p]) : sprintf("1%08d", i)
    if (filter == "" || ST[p] == filter) SHOW[SES[p]]++
  }
  for (i = 2; i <= na; i++)
    for (j = i; j > 1 && KEY[A[j]] < KEY[A[j - 1]]; j--) { p = A[j]; A[j] = A[j - 1]; A[j - 1] = p }
  if (sort != "grouped" && orderfile != "") { for (i = 1; i <= na; i++) print A[i] > orderfile; close(orderfile) }
  for (s = 1; s <= ns; s++) {
    name = S[s]; top = TOP[name]
    if (filter != "" && !find && !SHOW[name]) continue
    rows++; tag = name == cur ? " current" : ""; k = fit(name, IC - 5 - w(tag))
    out(sprintf("s\t%s\t\t%s\t%s\t%s", name, B c(name == cur ? COLOR["accent"] : top != "" ? COLOR[top] : DETAIL) sprintf("%-2s", s) R,
      B c(name == cur ? COLOR["accent"] : TEXT) k R, c(TAG) tag pad(IC - 5 - w(k) - w(tag))))
    for (i = 1; i <= 14; i++) OUT = OUT "\t" counts(name, i)  # the spinner frames, as in agent()
    if (!(agents || filter != "" || find)) continue
    n = 0; for (i = 1; i <= na; i++) if (SES[A[i]] == name && (find || filter == "" || ST[A[i]] == filter)) list[++n] = A[i]
    for (i = 1; i <= n; i++) agent(list[i], i == n)
  }
  if (!rows) out("n\t-\t\t" c(DETAIL) (filter == "" ? " no sessions" : " no agents are " filter \
    (filter == "awaiting" ? " you" : "")) R "\t\t")
  while (find && projects != "" && (getline dir < projects) > 0) {
    name = dir; sub(/\/$/, "", name); sub(/.*\//, "", name)
    k = name; gsub(/\./, "_", k)
    if (k in CREATED) continue
    if (!header++) out("h\t-\t\t" B c(DIR) " directories" R "\t\t")
    out("d\t" dir "\t\t " c(DIR) "󰉖" R "\t" c(TEXT) fit(name, T - 4) R "\t")
  }
  # The find line: the filter (icon, name, count) when one is on, else the find hint.
  n = 0; for (i = 1; i <= na; i++) n += ST[A[i]] == filter
  if (filter != "" && !find) prompt = sprintf("change-prompt(%s  %s)+change-ghost(%s  %d)", B c(COLOR[filter]) GLYPH[filter], R,
    filter, n)
  else prompt = sprintf("change-prompt(%s󰍉  %s)+change-ghost(%s)", B c(COLOR["accent"]), R,
    (find ? "" : "find ") "sessions, agents, directories")
  OUT = OUT "\n"; while ((getline t < rowsfile) > 0) old = old t "\n"
  close(rowsfile); getline t < modefile; close(modefile)
  if (OUT == old && prompt == t) { print "ignore"; return }
  printf "%s", OUT > rowsfile; close(rowsfile); print prompt > modefile; close(modefile)
  for (i = 2; i <= NROW; i++) if (ROWID[i] == sel) { pos = i - 1; break }
  if (pos) { print NROW - 1, "pos(" pos ")+unbind(result)" > posfile; close(posfile); printf "rebind(result)+" }
  printf "reload-sync(cat '%s')+%s", rowsfile, prompt
}
function out(row,   f) { OUT = OUT (NROW ? "\n" : "") row; split(row, f, "\t"); ROWID[++NROW] = f[2] }
function pad(n) { return n > 0 ? sprintf("%" n "s", "") : "" }
function counts(s, f,   out, k, i) {  # awaiting, working, and done agents as icons (spinner frame f), with a number
  split("awaiting working done", k, " ")
  for (i = 1; i <= 3; i++) if (COUNT[s, k[i]]) out = out B c(COLOR[k[i]]) (k[i] == "working" ? SPIN[f] : GLYPH[k[i]]) \
    " " (COUNT[s, k[i]] > 1 ? COUNT[s, k[i]] " " : "")
  if (out == "" && (COUNT[s, "idle"] || COUNT[s, "unknown"])) out = B c(COLOR["idle"]) GLYPH["idle"] " "
  return out R
}
function agent(p, last,   t, st, a, shown, i, icons) {
  st = ST[p]; t = title(TITLE[p]); a = st ~ /awaiting|working|done/ ? age(SINCE[p]) : ""
  t = t == "-" ? "new agent" : fit(t, IC - 8)
  shown = TITLE[p] ~ /^(GitHub Copilot)?$/ ? "\033[3m" c(DETAIL) t : c(SUB) t
  out(sprintf("a\t%s\t%s\t%s\t%s\t%s", p, c(DETAIL) " 󰒉 " TARGET[p] " · " st (a != "" ? " " a : "") R, c(RULE) "   " (last ? "╰─" : "├─") R,
    shown R, pad(IC - 8 - w(t))))
  # The icon is in 14 fields, one for each spinner frame, and the panel's fzf shows a different one every 100 ms.
  # Kitty draws an icon two cells wide only when a space in the same bold style follows it, as in the Rust panel.
  for (i = 1; i <= 14; i++) icons = icons "\t" B c(COLOR[st]) (st == "working" ? SPIN[i] : GLYPH[st]) " " R
  OUT = OUT icons "\t" c(DETAIL) pad(T - IC - 6) sprintf("%3s", a) R
}

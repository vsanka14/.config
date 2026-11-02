# panel.sh: the panel driver. The panel is fzf in a tmux popup. This file keeps the state of the panel and does
# its keys; panel.awk draws it. bin/radar sources this file for these commands:
#   panel                     open the panel. RADAR_PANE: the pane under the popup. RADAR_SEARCH=1: find only.
#   _reload ID CUR            scan tmux and ps again, then print the fzf actions that show the new rows
#   _key ID KEY KIND TARGET   do a key, then print the fzf actions
#   _go KIND TARGET           go to a session (s), an agent (a), or a project folder (d)
# fzf runs these with `. bin/radar` (RADAR_SELF), so a key starts only awk. A key draws from the last scan.
# The state of a panel is a small sh file, $STATE/panels/ID: agents, filter, sort, find, help, zen, and here.
P=$STATE/panels
# The panel adds these fields to the first line of the scan: the pane under the popup, the sort, and zen.
PANEL_FIELDS='#{pane_id}	#{@radar-panel-sort}	#{@radar-panel-zen}'
# In browse mode these letters are keys. Find mode unbinds them, so you can type them.
LETTERS='j,k,g,G,l,a,w,d,i,s,z,q,r,/'

save() {
  printf 'agents=%s filter=%s sort=%s find=%s help=%s zen=%s here=%s\n' \
    "$agents" "$filter" "$sort" "$find" "$help" "$zen" "$here" > "$P/$id"
}

draw() {  # draw [awk -v assignments]: live=1 scans tmux and ps again, 2 scans ps only, 0 uses the last scan
  ps=psin
  [ "$live" = 1 ] && panes "$PANEL_FIELDS" > "$P/$id.tmux"
  [ "$live" = 0 ] || ps=psout
  selected=
  [ -n "$FZF_QUERY" ] || selected=$cur
  folders=
  if [ "$find" != 0 ]; then
    folders=$P/$id.dirs
    # The folders are found the first time find needs them: at open, other processes only slow the panel down.
    [ -f "$folders" ] || { . "$LIB/projects.sh" && projects "$folders"; }
  fi
  view panel -v cols="${FZF_COLUMNS:-60}" -v agents="$agents" -v filter="$filter" -v sort="$sort" \
    -v find="$find" -v help="$help" -v zen="$zen" -v here="$here" -v sel="$selected" -v projects="$folders" \
    -v $ps="$P/$id.ps" -v orderfile="$P/$id.order" -v modefile="$P/$id.mode" -v rowsfile="$P/$id.rows" \
    -v posfile="$P/$id.pos" -v footfile="$P/$id.foot" "$@" < "$P/$id.tmux"
}

key() {  # key KEY KIND TARGET
  if [ "$1" = typed ]; then  # text typed in browse mode: remove it
    [ "$find" = 0 ] && [ -n "$FZF_QUERY" ] || return
    printf clear-query
    [ "$help" = 1 ] || return
    printf +
  fi
  if [ "$help" = 1 ] && [ "$1" != q ]; then
    help=0
    save
    draw
    return
  fi
  case $1 in
    enter) case $2 in s | a | d) printf 'become(%s _go %s %s)' "$SELF" "$2" "$(quote "$3")" ;; esac; return ;;
    esc)
      if [ "$find" = 1 ]; then
        find=0
        save
        printf 'clear-query+rebind(%s)+' "$LETTERS"
        draw
      else
        echo abort
      fi
      return ;;
    q) echo abort; return ;;
    bspace)
      if [ -n "$FZF_QUERY" ] || [ "$find" = 2 ]; then echo backward-delete-char; else key esc; fi
      return ;;
    /) find=1 ;;
    tab) agents=$((1 - agents)) ;;
    a | w | d | i)
      for state in awaiting working done idle; do case $state in $1*) break ;; esac; done
      if [ "$filter" = "$state" ]; then filter=; else filter=$state; fi ;;
    s)
      if [ "$sort" = grouped ]; then sort=priority; else sort=grouped; fi
      rm -f "$P/$id.order"
      tmux set-option -g @radar-panel-sort "$sort" ;;
    z)
      if [ "$zen" = on ]; then zen=off; else zen=on; fi
      tmux set-option -g @radar-panel-zen "$zen" ;;
    \?)
      if [ "$find" != 0 ] && [ -n "$FZF_QUERY" ]; then echo 'put(?)'; return; fi
      help=1 ;;
    ctrl-x)
      [ "$2" = s ] && tmux kill-session -t "=$3"
      live=1 ;;
    [0-9])
      if [ "$find" != 0 ] && [ -n "$FZF_QUERY" ]; then printf 'put(%s)' "$1"; return; fi
      to=$1
      [ "$1" = 0 ] && to=10
      name=$(view session -v to="$to" -v here= < "$P/$id.tmux")
      [ -n "$name" ] && printf 'become(%s _go s %s)' "$SELF" "$(quote "$name")"
      return ;;
  esac
  save
  [ "$1" = / ] && printf 'unbind(%s)+' "$LETTERS"
  draw
}

open() {
  command -v fzf >/dev/null || { echo 'radar: the panel needs fzf' >&2; sleep 2; exit 1; }
  { [ -d "$P" ] || mkdir -p "$P"; } && id=$$ && trap 'rm -f "$P/$id" "$P/$id".*' EXIT INT TERM
  agents=0 filter= find=0 help=0
  [ "$RADAR_SEARCH" = 1 ] && find=2
  # One tmux read for the whole open. In a popup, display-message sees the pane under the popup.
  panes "$PANEL_FIELDS" > "$P/$id.tmux"
  IFS= read -r head < "$P/$id.tmux"
  zen=${head##*	} head=${head%	*}
  sort=${head##*	} head=${head%	*}
  here=${RADAR_PANE:-${head##*	}}
  [ "$sort" = grouped ] || sort=priority
  [ "$zen" = off ] || zen=on
  save
  if [ -z "$FZF_COLUMNS" ]; then
    size=$(stty size < /dev/tty 2>/dev/null)
    FZF_COLUMNS=${size#* }
    export FZF_COLUMNS
  fi
  # The first rows are ready before fzf starts, and fzf reads them on stdin. Its start binding gets the rest.
  live=2
  draw -v fzfopts="$P/$id.fzf" -v opening=1 > "$P/$id.start"
  live=0
  . "$P/$id.fzf"
  IFS= read -r start < "$P/$id.start"
  [ "$find" = 2 ] && start="unbind($LETTERS)+$start"
  export RADAR_SELF=$SELF
  run="; . '$SELF')"
  set --
  for k in a w d i s z q / tab ctrl-x esc bspace 0 1 2 3 4 5 6 7 8 9 '?'; do
    set -- "$@" "--bind=$k:transform(set -- _key $id $k {1} {2}$run"
  done
  # The footer runs in the background (bg-), so the first draw and fast moves do not wait for its sh.
  # The result guard: the spinner also starts result events, so pos() waits for a list with the new row count.
  FZF_DEFAULT_OPTS= FZF_DEFAULT_OPTS_FILE= SHELL=/bin/sh fzf --ansi --layout=reverse --info=hidden \
    --no-separator --footer-border=none --delimiter='\t' --with-nth="$layout" --nth=2 --tabstop=1 \
    --header-lines=1 --pointer='▌' --marker='' --gutter=' ' --gutter-raw=' ' --highlight-line --prompt='󰍉  ' \
    --listen="$P/$id.sock" --no-mouse --color="$colors" < "$P/$id.rows" \
    --bind="start:unbind(result)+$start" \
    --bind="result:transform(read -r n l < '$P/$id.pos'; [ \"\$n\" = \"\$FZF_TOTAL_COUNT\" ] && echo \"\$l\")" \
    --bind="every(2):transform(set -- _reload $id {2}$run" --bind="every(0.1):change-with-nth($frames)" \
    --bind='j:down,k:up,ctrl-j:down,ctrl-n:down,ctrl-k:up,ctrl-p:up,g:first,G:last,home:first,end:last' \
    --bind="r:transform(set -- _reload $id {2}$run" \
    --bind="change:best+transform(set -- _key $id typed$run" \
    --bind='alt-space:abort,alt-a:abort,alt-s:abort,ctrl-c:abort' \
    --bind="enter:transform(set -- _key $id enter {1} {2}$run,l:transform(set -- _key $id enter {1} {2}$run" \
    --bind="focus:bg-transform-footer[echo {3}; read -r l < '$P/$id.foot'; echo \"\$l\"]" "$@"
}

go() {  # go KIND TARGET
  case $1 in
    a) go_pane "$2" ;;
    s) go_session "$2" ;;
    d) . "$LIB/projects.sh"; open_project "$2" && go_session "$project_session" ;;
  esac
}

case $command in
  panel) open ;;
  _reload) id=$1 cur=$2 live=1; . "$P/$id" 2>/dev/null && draw -v rescan=1 ;;
  _key) id=$1 cur=$4 live=0; shift; . "$P/$id" && key "$@" ;;
  _go) go "$@" ;;
esac

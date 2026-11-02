# panel.sh: the radar panel, an fzf list in a tmux popup. bin/radar sources this file for these commands:
#   panel             open the panel (RADAR_PANE: the pane under the popup; RADAR_SEARCH=1: find mode only)
#   _reload ID CUR    rescan tmux and ps for panel ID, then print the fzf actions that show new rows and keep CUR
#   _key ID KEY KIND TARGET   a key press: change the state, then print the fzf actions to do
# fzf sources bin/radar for these (RADAR_SELF), and a key renders from the last scan ($id.tmux, $id.ps), so a key
# starts only awk. When the rows did not change, the panel does not reload.
#   _go KIND TARGET   go to a session, an agent, or a project folder
# The state of a panel is a small sh file in $STATE/panels: agents, filter, sort, find, help, and zen.
P=$STATE/panels

save() { printf 'agents=%s filter=%s sort=%s find=%s help=%s zen=%s here=%s\n' \
  "$agents" "$filter" "$sort" "$find" "$help" "$zen" "$here" > "$P/$id"; }

rows() {
  if [ "$help" = 1 ]; then {
    printf 'H\t-\t\t\033[38;2;169;177;214;1mkeys\033[0m\t\t\n'
    printf 'k\t-\t\t\033[38;2;125;207;255;1m%-9s\033[0m\t\033[38;2;115;122;162m%s\033[0m\t\n' \
      "j k g G" "move, first, last" "↵ l      " "go to the selection" \
      "1-9 0" "go to session" tab "show or hide the agents" "a w d i" "filter: awaiting, working, done, idle" \
      s "sort by priority or by session" / "find sessions, agents, directories" ^x "kill the selected session" \
      z "zen view" r rescan "q esc" close "?" "close this help"
    } > "$P/$id.rows"; : > "$P/$id.mode"; printf "reload-sync(cat '%s')" "$P/$id.rows"; return
  fi
  ps=psin; [ "$live" = 1 ] && panes > "$P/$id.tmux"; [ "$live" = 0 ] || ps=psout
  sel=; [ -n "$FZF_QUERY" ] || sel=$cur
  dirs=; [ "$find" = 0 ] || dirs=$P/$id.dirs
  view panel -v cols="${FZF_COLUMNS:-60}" -v agents="$agents" -v filter="$filter" -v sort="$sort" -v find="$find" \
    -v here="$here" -v sel="$sel" -v $ps="$P/$id.ps" -v orderfile="$P/$id.order" -v modefile="$P/$id.mode" \
    -v rowsfile="$P/$id.rows" -v posfile="$P/$id.pos" -v projects="$dirs" < "$P/$id.tmux"
}

# The parts of the screen that change with the mode. Each mode has three lines above the list, so rows never move.
header() {
  rule=' '; [ "$zen" = on ] || { n=$((${FZF_COLUMNS:-60} - 2)) rule=; while [ $n -gt 0 ]; do rule="${rule}─" n=$((n - 1)); done; }
  printf 'change-header(\033[38;2;59;66;97m%s\033[0m)' "$rule"
  k='\033[38;2;125;207;255;1m' t='\033[0;38;2;115;122;162m'
  if [ "$zen" = on ]; then hints=
  elif [ "$find" = 0 ]; then
    hints=" ${k}↵$t jump  $k/$t find  ${k}tab$t agents  ${k}a/w/d/i$t filter  $k?$t help"
    [ "$sort" = grouped ] && hints="$hints    grouped"
  else
    hints=" ${k}↵$t go  $k^j ^k$t move  ${k}tab$t agents  ${k}esc$t back"
    [ "$find" = 2 ] && hints="${hints%back}close"
  fi
  printf "$hints\n" > "$P/$id.foot"
  printf "+transform-footer[echo {3}; read -r l < '%s'; echo \"\$l\"]+" "$P/$id.foot"; rows
}

# fzf's own --track blocks the keys while it reloads, so the panel keeps the selection itself: radar.awk writes
# pos(N) for the row of the same session or agent, and the result event does it when the new list is ready. The
# spinner also starts result events, so the action waits for a list with the new number of rows.
letters='j,k,g,G,l,a,w,d,i,s,z,q,r,/'

key() {  # key KEY KIND TARGET
  if [ "$1" = typed ]; then
    [ "$find" = 0 ] && [ -n "$FZF_QUERY" ] || return; printf clear-query; [ "$help" = 1 ] || return; printf +
  fi
  if [ "$help" = 1 ] && [ "$1" != q ]; then help=0; save; header; return; fi
  case $1 in
    enter) case $2 in s | a | d) printf 'become(%s _go %s %s)' "$SELF" "$2" "$(sq "$3")" ;; esac; return ;;
    esc) if [ "$find" = 1 ]; then find=0; save; printf 'clear-query+rebind(%s)+' "$letters"; header; else echo abort; fi; return ;;
    q) echo abort; return ;;
    bspace) if [ -n "$FZF_QUERY" ] || [ "$find" = 2 ]; then echo backward-delete-char; else key esc; fi; return ;;
    /) find=1 ;;
    tab) agents=$((1 - agents)) ;;
    a | w | d | i) for f in awaiting working done idle; do case $f in $1*) break ;; esac; done
      [ "$filter" = "$f" ] && filter= || filter=$f ;;
    s) [ "$sort" = grouped ] && sort=priority || sort=grouped; rm -f "$P/$id.order"; tmux set-option -g @radar-panel-sort "$sort" ;;
    z) [ "$zen" = on ] && zen=off || zen=on; tmux set-option -g @radar-panel-zen "$zen" ;;
    \?) if [ "$find" != 0 ]; then [ -n "$FZF_QUERY" ] && { echo 'put(?)'; return; }; fi; help=1 ;;
    ctrl-x) [ "$2" = s ] && tmux kill-session -t "=$3"; live=1 ;;
    [0-9])
      if [ "$find" != 0 ] && [ -n "$FZF_QUERY" ]; then printf 'put(%s)' "$1"; return; fi
      to=$1; [ "$1" = 0 ] && to=10; name=$(view session -v to="$to" -v here= < "$P/$id.tmux")
      [ -n "$name" ] && printf 'become(%s _go s %s)' "$SELF" "$(sq "$name")"; return ;;
  esac
  save
  [ "$1" = / ] && printf 'unbind(%s)+' "$letters"
  header
}

sq() { printf "'%s'" "$(printf '%s' "$1" | sed "s/'/'\\\\''/g")"; }

go() {  # go KIND TARGET
  case $1 in
    a) if [ -n "$TMUX" ]; then tmux switch-client -t "$2" \; select-window -t "$2" \; select-pane -t "$2"
       else exec tmux attach-session -t "$2" \; select-window -t "$2" \; select-pane -t "$2"; fi ;;
    s) if [ -n "$TMUX" ]; then tmux switch-client -t "=$2"; else exec tmux attach-session -t "=$2"; fi ;;
    d) name=$(basename -- "$2" | tr . _)
       tmux has-session -t "=$name" 2>/dev/null ||
         sh -c "$(tmux show-option -gqv @radar-new-session | grep . || echo 'tmux new-session -ds "$1" -c "$2"')" sh "$name" "$2"
       go s "$name" ;;
  esac
}

projects() {  # the folders that @radar-projects names, those that zoxide knows first
  spec=$(tmux show-option -gqv @radar-projects); set -f
  for word in ${spec:-~/code/*}; do
    set +f; word=$(printf '%s' "$word" | sed "s#^~/#$HOME/#")
    case $word in */\*) for dir in "${word%/\*}"/*/; do [ -d "$dir" ] && printf '%s\n' "${dir%/}"; done ;;
      *) [ -d "$word" ] && printf '%s\n' "$word" ;; esac
  done > "$P/$id.dirs.all"
  if [ "$(tmux show-option -gqv @radar-projects-zoxide)" != off ] && command -v zoxide >/dev/null; then
    zoxide query -l 2>/dev/null | grep -Fxf "$P/$id.dirs.all"
  fi | cat - "$P/$id.dirs.all" | awk '!seen[$0]++' > "$P/$id.dirs"
}

case $command in
  panel)
    command -v fzf >/dev/null || { echo 'radar: the panel needs fzf' >&2; sleep 2; exit 1; }
    { [ -d "$P" ] || mkdir -p "$P"; } && id=$$ && trap 'rm -f "$P/$id" "$P/$id".*' EXIT INT TERM
    agents=0 filter= find=0 help=0 live=1
    # One tmux read for the whole open. In a popup, display-message sees the pane under the popup. The first line
    # has 7 colors, then the pane, the sort, and the zen option.
    panes > "$P/$id.tmux"; live=0 IFS= read -r opts < "$P/$id.tmux"
    for i in 1 2 3 4 5 6 7; do opts=${opts#*	}; done
    here=${RADAR_PANE:-${opts%%	*}} opts=${opts#*	}; sort=${opts%%	*} zen=${opts#*	}
    [ "$sort" = grouped ] || sort=priority; [ "$zen" = off ] || zen=on; [ "$RADAR_SEARCH" = 1 ] && find=2
    save
    # The first rows are ready before fzf starts, and the folder list for find is made in the background.
    [ -n "$FZF_COLUMNS" ] || { size=$(stty size < /dev/tty 2>/dev/null); FZF_COLUMNS=${size#* }; export FZF_COLUMNS; }
    [ "$find" = 2 ] && projects
    live=2; header > "$P/$id.start"; live=0
    [ "$find" = 2 ] || projects &
    # The input line is always on screen (its ghost is the find hint), so rows never move. In browse mode the
    # letters are actions, and any other typed text is removed at once.
    export RADAR_SELF=$SELF; run="; . '$SELF')"
    # The working spinner: agent rows have 14 icon fields (7 to 20), and fzf shows the next one every 100 ms.
    frame='4,5,6,7,21..' frames=$frame; for i in 8 9 10 11 12 13 14 15 16 17 18 19 20; do frames="$frames|4,5,6,$i,21.."; done
    input="transform(set -- _key $id typed$run"
    set --; for k in a w d i s z q / tab ctrl-x esc bspace 0 1 2 3 4 5 6 7 8 9 '?'; do
      set -- "$@" "--bind=$k:transform(set -- _key $id $k {1} {2}$run"
    done
    [ "$find" = 2 ] && start="unbind($letters)+" || start=
    FZF_DEFAULT_OPTS= FZF_DEFAULT_OPTS_FILE= SHELL=/bin/sh fzf --ansi --layout=reverse --info=hidden --no-separator --footer-border=none \
      --delimiter='\t' --with-nth="$frame" --nth=2 --tabstop=1 --header-lines=1 --pointer='▌' --marker='' \
      --gutter=' ' --gutter-raw=' ' --highlight-line --prompt='󰍉  ' \
      --listen="$P/$id.sock" --no-mouse < "$P/$id.rows" \
      --color='fg:#c0caf5,bg:-1,bg+:#283457,fg+:-1,hl:#ff9e64:bold,hl+:#ff9e64:bold,pointer:#7dcfff,gutter:-1,nomatch:dim' \
      --color='prompt:#7dcfff,ghost:#737aa2,query:#c0caf5,header:-1,footer:-1,scrollbar:#3b4261' \
      --bind="start:${start}unbind(result)+transform(cat '$P/$id.start')" --bind="result:transform(read -r n l < '$P/$id.pos'; [ \"\$n\" = \"\$FZF_TOTAL_COUNT\" ] && echo \"\$l\")" \
      --bind="every(2):transform(set -- _reload $id {2}$run" --bind="every(0.1):change-with-nth($frames)" \
      --bind='j:down,k:up,ctrl-j:down,ctrl-n:down,ctrl-k:up,ctrl-p:up,g:first,G:last,home:first,end:last' \
      --bind="r:transform(set -- _reload $id {2}$run,change:best+$input,alt-space:abort,alt-a:abort,alt-s:abort,ctrl-c:abort" \
      --bind="enter:transform(set -- _key $id enter {1} {2}$run,l:transform(set -- _key $id enter {1} {2}$run" \
      --bind="focus:transform-footer[echo {3}; read -r l < '$P/$id.foot'; echo \"\$l\"]" "$@"
    ;;
  _reload) id=$1 cur=$2 live=1; . "$P/$id" 2>/dev/null && rows ;;
  _key) id=$1 cur=$4 live=0; shift; . "$P/$id" && key "$@" ;;
  _go) go "$@" ;;
esac

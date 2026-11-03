# state.sh: the agent state machine. It is the only code that writes the agent state of a pane:
#   @radar_state       awaiting, working, done, or idle
#   @radar_since       the time of the last change, in epoch seconds
# An adapter calls `event`, and the focus hook calls `ack`.
#
#   event   new state
#   start   idle, but a working or awaiting agent keeps its state (a resumed session)
#   work    working
#   ask     awaiting
#   stop    done when it was working, else idle. Idle when you look at the pane: it is the current pane of a
#           client whose terminal has focus. In another app, you get done. This needs focus-events on: without
#           it, tmux cannot know that you are in another app, so stop always gives done.
#   error   idle
#   end     no state: the options go away
#
# A process start costs 5 to 10 ms, so one tmux command reads the old state and writes the new one: the tmux
# formats choose the state, and #{T:@radar-now} gives the time.

event() {  # event PANE EVENT
  pane=$1 is='#{==:#{@radar_state},' keep=0 now='#{T:@radar-now}'
  case $2 in
    start) keep="#{||:${is}working},${is}awaiting}}" next=idle ;;
    work) next=working ;;
    ask) next=awaiting ;;
    stop)
      next="#{?${is}working},done,idle}"
      # One line for each client: "1" when the client shows this pane and its terminal has focus.
      seen=$(tmux list-clients -F \
        "#{&&:#{focus-events},#{&&:#{==:#{pane_id},$pane},#{m:*focused*,#{client_flags}}}}" 2>/dev/null)
      case $seen in *1*) next=idle ;; esac ;;
    error) next=idle ;;
    end)
      tmux set-option -pu -t "$pane" @radar_state \; set-option -pu -t "$pane" @radar_since 2>/dev/null || return 1
      next= ;;
    *) echo "radar: unknown event: $2" >&2; return 2 ;;
  esac
  if [ -n "$next" ]; then
    # The last command gives @radar-on-change, so refresh does not start tmux again to read it.
    on_change=$(tmux set-option -g @radar-now %s \; \
      set-option -pF -t "$pane" @radar_since "#{?$keep,#{@radar_since},$now}" \; \
      set-option -pF -t "$pane" @radar_state "#{?$keep,#{@radar_state},$next}" \; \
      show-option -gqv @radar-on-change 2>/dev/null) || return 1
  fi
  [ "${RADAR_REFRESH:-1}" = 0 ] || refresh --notify
}

ack() {  # ack PANE: a done agent that you look at becomes idle
  old=$(tmux display-message -p -t "$1" '#{@radar_state}' \; \
    set-option -pF -t "$1" @radar_state "#{?#{==:#{@radar_state},done},idle,#{@radar_state}}" 2>/dev/null)
  [ "$old" = done ] && refresh --notify
}

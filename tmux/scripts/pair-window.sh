#!/bin/bash
set -euo pipefail

action=$1
session=$2
window=$3

message() {
    tmux display-message -t "$session:$window" "$1"
}

in_session() {
    tmux list-windows -t "$session" -F '#{window_id}' | grep -Fxq -- "$1"
}

partner() {
    tmux show-options -wqv -t "$1" @paired-window
}

clear_pair() {
    local old
    old=$(partner "$1")
    if [[ -n "$old" ]]; then
        if in_session "$old" && [[ $(partner "$old") == "$1" ]]; then
            tmux set-option -wu -t "$old" @paired-window
        fi
        tmux set-option -wu -t "$1" @paired-window
    fi
}

if ! in_session "$window"; then
    message "The source window is not in this session."
    exit 1
fi

case "$action" in
    choose)
        items=()
        while read -r candidate label; do
            [[ "$candidate" == "$window" ]] && continue
            items+=("$label" "" \
                "run-shell \"bash ~/.config/tmux/scripts/pair-window.sh pair '$session' '$window' '$candidate'\"")
        done <<< "$(tmux list-windows -t "$session" -F '#{window_id} #{window_index}: #{window_name}')"
        if [[ ${#items[@]} -eq 0 ]]; then
            message "Create another window in this session first."
            exit 1
        fi
        tmux display-menu -c "$4" -t "$session:$window" -T 'Select the partner window' -x C -y C "${items[@]}"
        ;;
    pair)
        target=$4
        if [[ "$target" == "$window" ]] || ! in_session "$target"; then
            message "Select another window in the same session."
            exit 1
        fi
        clear_pair "$window"
        clear_pair "$target"
        tmux set-option -w -t "$window" @paired-window "$target"
        tmux set-option -w -t "$target" @paired-window "$window"
        message "Windows paired. Use Alt+r to switch."
        ;;
    toggle)
        target=$(partner "$window")
        if [[ -z "$target" ]] || ! in_session "$target" || [[ "$target" == "$window" ]]; then
            message "No valid pair. Press prefix + Shift+r and select the partner window."
            exit 1
        fi
        if [[ $(partner "$target") != "$window" ]]; then
            message "The pair does not point back. Press prefix + Shift+r to pair the windows again."
            exit 1
        fi
        tmux select-window -t "$session:$target"
        ;;
    *)
        message "Unknown window-pair action: $action"
        exit 1
        ;;
esac

#!/bin/bash
set -euo pipefail

action=$1
session=$2
window=${3:-}

if [[ "$action" == choose ]]; then
    title='#[fg=#bb9af7,bold]   pair windows ' # @midnight popupTitle
    exec tmux display-popup -c "$4" -t "$session:$window" -E -b rounded -x 0 -y 0 -w 70 -h 100% \
        -T "$title" bash "$0" panel "$session" "$window"
fi

format='#{window_id}|#{window_index}|#{@paired-window}|#{window_name}'
if [[ $action == status && $# == 2 ]]; then
    # Neovim knows its pane ID, not the session and window IDs used by bindings.
    snapshot=$(tmux display-message -p -t "$2" '#{window_id}' ';' list-windows -t "$2" -F "$format")
    window=${snapshot%%$'\n'*}
    snapshot=${snapshot#*$'\n'}
else
    snapshot=$(tmux list-windows -t "$session" -F "$format")
fi
numbers=()
partners=()
names=()
windows=()
while IFS='|' read -r id number paired title; do
    slot=${id#@}
    windows+=("$id")
    numbers[slot]=$number
    partners[slot]=$paired
    names[slot]=$title
done <<< "$snapshot"

message() {
    tmux display-message -t "$session:$window" "$1"
}

in_session() {
    [[ "$1" =~ ^@[0-9]+$ ]] && [[ -n "${numbers[${1#@}]:-}" ]]
}

partner() {
    printf '%s' "${partners[${1#@}]:-}"
}

accent=$'\033[38;2;164;218;255m' # @midnight accent
muted=$'\033[38;2;105;119;149m' # @midnight detail
lavender=$'\033[38;2;182;154;245m' # @midnight lavender
reset=$'\033[0m'
colors='fg:#d6d5de,bg:-1,fg+:-1:regular,bg+:#1c253c,pointer:#a7b6eb,gutter:-1,header:-1' # @midnight text selection pointer

pick() {
    FZF_DEFAULT_OPTS= FZF_DEFAULT_OPTS_FILE= fzf --ansi --sync --no-input --no-sort \
        --layout=reverse --info=hidden --no-separator --header="$1" \
        --delimiter=$'\t' --with-nth=2.. --accept-nth=1 \
        --pointer=▌ --marker= --gutter=' ' --gutter-raw=' ' --highlight-line \
        --color="$colors" \
        --bind="j:down,k:up,g:first,G:last,q:abort,$2"
}

add_row() {
    local target=$1 key=$2 label=$3 tint=${4:-$accent} row
    printf -v row '%s\t%s%-2s%s %s' "$target" "$tint" "$key" "$reset" "$label"
    rows+=("$row")
    if [[ "$key" =~ ^[0-9nu]$ ]]; then
        shortcuts+="$key:pos(${#rows[@]})+accept,"
    fi
}

choose_window() {
    local current candidate slot assigned label group kind header
    local -a rows=()
    local shortcuts=""
    current=$(partner "$window")
    for group in current available occupied; do
        for candidate in "${windows[@]}"; do
            [[ "$candidate" != "$window" ]] || continue
            slot=${candidate#@}
            assigned=${partners[slot]}
            if [[ "$candidate" == "$current" && "$assigned" == "$window" ]]; then
                kind=current
            elif [[ -z "$assigned" ]]; then
                kind=available
            else
                kind=occupied
            fi
            [[ "$kind" == "$group" ]] || continue
            label=${names[slot]}
            if [[ "$kind" == current ]]; then
                label+="  ${lavender}paired here${reset}"
            elif [[ "$kind" == occupied ]]; then
                if in_session "$assigned"; then
                    label+="  ${muted}paired with ${numbers[${assigned#@}]}${reset}"
                else
                    label+="  ${muted}missing partner${reset}"
                fi
            fi
            add_row "$candidate" "${numbers[slot]}" "$label"
        done
    done
    add_row create n "New window" "$lavender"
    if [[ -n "$current" ]]; then
        add_row unpair u "Unpair" "$lavender"
    fi
    printf -v header '%s%-2s %s%s  %scurrent%s' "$accent" "${numbers[${window#@}]}" \
        "${names[${window#@}]}" "$reset" "$muted" "$reset"
    printf '%s\n' "${rows[@]}" | pick "$header" "${shortcuts%,}"
}

clear_pair() {
    local old
    old=$(partner "$1")
    if [[ -n "$old" ]]; then
        if in_session "$old" && [[ $(partner "$old") == "$1" ]]; then
            tmux set-option -wu -t "$old" @paired-window
            partners[${old#@}]=""
        fi
        tmux set-option -wu -t "$1" @paired-window
        partners[${1#@}]=""
    fi
}

pair_windows() {
    clear_pair "$window"
    clear_pair "$1"
    tmux set-option -w -t "$window" @paired-window "$1"
    tmux set-option -w -t "$1" @paired-window "$window"
    tmux refresh-client -S
    message "Windows paired. Use Alt+r to switch."
}

confirm_change() {
    local target=$1 approved=$2 old other="" state source paired choice
    old=$(partner "$window")
    [[ "$target" == create ]] || other=$(partner "$target")
    state="$old:$other"
    if [[ -z "$old$other" || "$approved" == "$state" ]]; then
        return 0
    fi

    local details="${lavender}Replace pair?${reset}"
    for source in "$window" "$target"; do
        [[ "$source" != create ]] || continue
        paired=$(partner "$source")
        [[ -n "$paired" ]] || continue
        if in_session "$paired"; then
            details+=$'\n'"${muted}Unlink ${numbers[${source#@}]} and ${numbers[${paired#@}]}${reset}"
        else
            details+=$'\n'"${muted}Remove missing partner for ${numbers[${source#@}]}${reset}"
        fi
    done
    choice=$(printf 'cancel\tEsc  Cancel\nreplace\ty    Replace\n' | pick "$details" 'y:pos(2)+accept') || exit 0
    [[ "$choice" == replace ]] || exit 0
    # Recheck both pairs so a change during confirmation requires fresh approval.
    exec bash "$0" pair "$session" "$window" "$target" "$state"
}

invalid_pair() {
    [[ $action == status ]] && exit 0
    message "$1"
    exit 1
}

in_session "$window" || invalid_pair "The source window is not in this session."

case "$action" in
    panel)
        target=$(choose_window) || exit 0
        # Read the windows again before acting on the selected ID.
        if [[ "$target" == unpair ]]; then
            exec bash "$0" unpair "$session" "$window"
        fi
        exec bash "$0" pair "$session" "$window" "$target"
        ;;
    pair)
        target=$4
        if [[ "$target" == create ]]; then
            confirm_change "$target" "${5:-}"
            directory=$(tmux display-message -p -t "$session:$window" '#{pane_current_path}')
            target=$(tmux new-window -d -t "$session:" -c "$directory" -P -F '#{window_id}')
        elif [[ "$target" == "$window" ]] || ! in_session "$target"; then
            message "Select another window in the same session."
            exit 1
        elif [[ $(partner "$window") == "$target" && $(partner "$target") == "$window" ]]; then
            message "These windows are already paired. Use Alt+r to switch."
            exit 0
        else
            confirm_change "$target" "${5:-}"
        fi
        pair_windows "$target"
        ;;
    unpair)
        clear_pair "$window"
        tmux refresh-client -S
        message "Windows unpaired."
        ;;
    toggle|status)
        target=$(partner "$window")
        if [[ -z "$target" ]] || ! in_session "$target" || [[ "$target" == "$window" ]]; then
            invalid_pair "No valid pair. Press prefix + Shift+r and select the partner window."
        fi
        if [[ $(partner "$target") != "$window" ]]; then
            invalid_pair "The pair does not point back. Press prefix + Shift+r to pair the windows again."
        fi
        if [[ $action == status ]]; then
            printf '%s\n' "${numbers[${target#@}]}"
        else
            tmux select-window -t "$session:$target"
        fi
        ;;
    *)
        message "Unknown window-pair action: $action"
        exit 1
        ;;
esac

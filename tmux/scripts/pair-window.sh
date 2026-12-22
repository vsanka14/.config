#!/bin/bash
set -euo pipefail

action=$1
session=$2
window=$3
script=$HOME/.config/tmux/scripts/pair-window.sh

snapshot=$(tmux list-windows -t "$session" -F '#{window_id}|#{window_index}|#{@paired-window}|#{window_name}')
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

build_command() {
    local value
    printf -v value '%q ' bash "$script" "$@"
    value=${value//\\/\\\\}
    value=${value//\"/\\\"}
    value=${value//\$/\\\$}
    menu_command="run-shell -b \"$value\""
}

menu() {
    local client=$1 title=$2
    shift 2
    tmux display-menu -c "$client" -t "$session:$window" -T "$title" -x C -y C -b rounded -- "$@"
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
    local next=$1 target=$2 client=$3 approved=$4
    local old other="" state
    old=$(partner "$window")
    [[ "$target" == create ]] || other=$(partner "$target")
    state="$old:$other"
    if [[ -z "$old$other" || "$approved" == "$state" ]]; then
        return 0
    fi

    local details=()
    if [[ -n "$old" ]] && in_session "$old"; then
        details+=("-    ${numbers[${window#@}]}  —  ${numbers[${old#@}]}  " "" "")
    elif [[ -n "$old" ]]; then
        details+=("-    ${numbers[${window#@}]}  —  ?  " "" "")
    fi
    if [[ -n "$other" ]] && in_session "$other"; then
        details+=("-    ${numbers[${target#@}]}  —  ${numbers[${other#@}]}  " "" "")
    elif [[ -n "$other" ]]; then
        details+=("-    ${numbers[${target#@}]}  —  ?  " "" "")
    fi
    build_command "$next" "$session" "$window" "$target" "$client" "$state"
    menu "$client" '#[fg=#7aa2f7,bold]    Replace pair?  ' \
        "- " "" "" "${details[@]}" "" \
        '    Replace  ' y "$menu_command" \
        "" '    Cancel   ' Escape "" "- " "" ""
    return 1
}

if ! in_session "$window"; then
    message "The source window is not in this session."
    exit 1
fi

case "$action" in
    choose)
        current=${partners[${window#@}]}
        available=()
        occupied=()
        items=()
        width=16
        for candidate in "${windows[@]}"; do
            title=${names[${candidate#@}]}
            [[ ${#title} -le "$width" ]] || width=${#title}
        done
        for candidate in "${windows[@]}"; do
            [[ "$candidate" == "$window" ]] && continue
            slot=${candidate#@}
            index=${numbers[slot]}
            key=""
            [[ "$index" =~ ^[0-9]$ ]] && key=$index
            printf -v text '    %2s   %-*s' "$index" "$width" "${names[slot]}"
            text=${text//#/##}
            build_command pair "$session" "$window" "$candidate" "$4"
            assigned=${partners[slot]}
            if [[ "$candidate" == "$current" && "$assigned" == "$window" ]]; then
                items+=("$text       ${numbers[${window#@}]}  " "$key" "$menu_command")
            elif [[ -z "$assigned" ]]; then
                available+=("$text           " "$key" "$menu_command")
            else
                if in_session "$assigned"; then
                    text+="        ${numbers[${assigned#@}]}  "
                else
                    text+="        ?  "
                fi
                occupied+=("$text" "$key" "$menu_command")
            fi
        done
        for group in available occupied; do
            if [[ "$group" == available ]]; then
                [[ ${#available[@]} -gt 0 ]] || continue
                entries=("${available[@]}")
            else
                [[ ${#occupied[@]} -gt 0 ]] || continue
                entries=("${occupied[@]}")
            fi
            [[ ${#items[@]} -eq 0 ]] || items+=("")
            items+=("${entries[@]}")
        done
        [[ ${#items[@]} -eq 0 ]] || items+=("")
        build_command create "$session" "$window" create "$4"
        items+=("    New window  " n "$menu_command")
        if [[ -n "$current" ]]; then
            build_command unpair "$session" "$window"
            items+=("" "    Unpair      " u "$menu_command")
        fi
        title=${names[${window#@}]}
        title=${title//#/##}
        menu "$4" "#[fg=#7aa2f7,bold]    ${numbers[${window#@}]}  $title  " \
            "- " "" "" "${items[@]}" "- " "" ""
        ;;
    pair)
        target=$4
        if [[ "$target" == "$window" ]] || ! in_session "$target"; then
            message "Select another window in the same session."
            exit 1
        fi
        if [[ $(partner "$window") == "$target" && $(partner "$target") == "$window" ]]; then
            message "These windows are already paired. Use Alt+r to switch."
            exit 0
        fi
        if confirm_change pair "$target" "$5" "${6:-}"; then
            pair_windows "$target"
        fi
        ;;
    create)
        if confirm_change create create "$5" "${6:-}"; then
            directory=$(tmux display-message -p -t "$session:$window" '#{pane_current_path}')
            target=$(tmux new-window -d -t "$session:" -c "$directory" -P -F '#{window_id}')
            pair_windows "$target"
        fi
        ;;
    unpair)
        clear_pair "$window"
        tmux refresh-client -S
        message "Windows unpaired."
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

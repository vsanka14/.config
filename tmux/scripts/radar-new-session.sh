#!/bin/bash
set -euo pipefail

session=$1
folder=$2

# Inside tmux, FZF_COLUMNS is the popup width, not the project window width.
if [[ -n ${TMUX:-} ]]; then
    width=$(tmux display-message -p '#{window_width}')
else
    width=${FZF_COLUMNS:-}
fi

split=43%
if [[ $width =~ ^[0-9]+$ && $width -ge 3 ]]; then
    available=$((width - 1))
    split=$((available * 43 / 100))
    # Keep 120 columns plus Zen's margins when Copilot can still get 64.
    if (( available - split < 124 && split > 64 )); then
        split=$((available - 124))
        (( split >= 64 )) || split=64
    fi
else
    width=-
fi

tmux new-session -ds "$session" -c "$folder" -x "$width" \; \
    split-window -h -t "=$session:" -c "$folder" -l "$split" \; \
    send-keys -t "=$session:.left" nvim Enter \; \
    send-keys -t "=$session:.right" copilot Enter

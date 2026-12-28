#!/bin/bash

source "${BASH_SOURCE[0]%/*}/profile.sh"

previous=$(display_current)
if ! profile=$(display_detect); then
    [[ ${1:-} == --startup ]] && echo "$previous"
    exit 0
fi

if [[ $profile != "$previous" || ! -f $PROFILE_FILE ]]; then
    printf '%s\n' "$profile" > "$PROFILE_FILE.$$" || exit 1
    mv -f "$PROFILE_FILE.$$" "$PROFILE_FILE" || exit 1
fi

if [[ $profile != "$previous" ]]; then
    # Kitty reads the cached profile on SIGUSR1. Signal each process once, not each window.
    while read -r pid; do
        [[ $pid =~ ^[1-9][0-9]*$ ]] && kill -USR1 "$pid" 2>/dev/null
    done < <(aerospace list-windows --all --format '%{app-bundle-id} %{app-pid}' |
        awk '$1 == "net.kovidgoyal.kitty" && !seen[$2]++ { print $2 }')

    if [[ ${1:-} != --startup ]]; then
        sketchybar --reload
    fi
fi

if [[ ${1:-} == --startup ]]; then
    echo "$profile"
fi

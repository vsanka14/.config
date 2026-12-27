#!/bin/bash
set -euo pipefail

base="$HOME/Documents/pics/wallpapers/night-city-sf-marin-v1.2"
current=$(/usr/bin/osascript -e 'tell application "System Events" to get picture of desktop 1')
scenes=()
next=0
for suffix in "" -fog -rain -moonlight -blue-hour -aurora; do
    file="$base$suffix.png"
    [[ -f $file ]] || continue
    scenes+=("$file")
    if [[ $file == "$current" ]]; then
        next=${#scenes[@]}
    fi
done

count=${#scenes[@]}
(( count > 0 )) || exit 1
/usr/bin/osascript - "${scenes[next % count]}" <<'APPLESCRIPT'
on run argv
    tell application "System Events" to set picture of desktop 1 to item 1 of argv
end run
APPLESCRIPT

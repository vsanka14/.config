#!/bin/bash

set -o pipefail
export PATH="$PATH:/opt/homebrew/bin:/usr/local/bin"

face="$CONFIG_DIR/icons/battery.svg"
cache="$HOME/Library/Caches/sketchybar/battery"

render_battery() {
    local tmp
    mkdir -p "$cache" || return 1
    tmp=$(mktemp "$cache/render.XXXXXX") || return 1
    if sed -e "s/#86e1fc/#$start/" -e "s/#82aaff/#$end/" \
           -e "/id=\"level\"/s/100%/$level%/" \
           -e "s/id=\"bolt\"/display=\"$bolt\"/" "$face" |
        rsvg-convert -o "$tmp" && mv "$tmp" "$icon"; then
        return 0
    fi
    rm -f "$tmp"
    return 1
}

update_battery() {
    local level start end fallback icon
    info=$(pmset -g batt) || return 1
    [[ $info =~ ([0-9]+)% ]] || return 0
    level=$((10#${BASH_REMATCH[1]}))

    # AC power can also mean fully charged or charging on hold.
    bolt=none
    if [[ $info == *"; charging;"* || $info == *"; finishing charge;"* ]]; then
        bolt=inline
        start=86e1fc end=82aaff fallback="󰂄"
    elif (( level >= 75 )); then
        start=4fd6be end=41a6b5 fallback="󰁹"
    elif (( level >= 50 )); then
        start=c3e88d end=4fd6be fallback="󰁾"
    elif (( level >= 25 )); then
        start=ffc777 end=ff966c fallback="󰁼"
    else
        start=ff757f end=f7768e fallback="󰂃"
    fi

    icon="$cache/$level-$bolt.png"
    [[ $icon != "$last_icon" ]] || return 0
    last_icon=$icon
    if [[ ! -s "$icon" || "$face" -nt "$icon" || "$0" -nt "$icon" ]]; then
        if ! render_battery; then
            sketchybar --set "$NAME" icon.background.drawing=off icon="$fallback" icon.color="0xff$start" label="$level%"
            return
        fi
    fi
    sketchybar --set "$NAME" icon="" icon.background.drawing=on icon.background.image="$icon" label="$level%"
}

last_icon=
update_battery
# A power-source event can precede the charging state by several seconds.
if [[ $SENDER == power_source_change && $INFO == AC ]]; then
    for delay in 0.25 0.5 0.75 1 1 1 1 2 4; do
        [[ $bolt == inline || $info == *"; charged;"* ]] && break
        sleep "$delay"
        update_battery
        if [[ $info == *"Battery Power"* && $delay != 0.25 ]]; then
            break
        fi
    done
fi

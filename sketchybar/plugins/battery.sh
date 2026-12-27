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
    local info level bolt start end fallback icon
    info=$(pmset -g batt) || return 1
    [[ $info =~ ([0-9]+)% ]] || return 0
    level=$((10#${BASH_REMATCH[1]}))

    # Prefer the power event if pmset still reports the previous source.
    case "$SENDER:$INFO" in
        power_source_change:AC) bolt=inline ;;
        power_source_change:BATTERY) bolt=none ;;
        *)
            bolt=none
            if [[ $info == *"'AC Power'"* ]]; then
                bolt=inline
            fi
            ;;
    esac

    if [[ $bolt == inline ]]; then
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
    if [[ ! -s "$icon" || "$face" -nt "$icon" || "$0" -nt "$icon" ]]; then
        if ! render_battery; then
            sketchybar --set "$NAME" icon.background.drawing=off icon="$fallback" icon.color="0xff$start" label="$level%"
            return
        fi
    fi
    sketchybar --set "$NAME" icon="" icon.background.drawing=on icon.background.image="$icon" label="$level%"
}

update_battery

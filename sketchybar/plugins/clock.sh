#!/bin/bash

set -o pipefail
export PATH="$PATH:/opt/homebrew/bin:/usr/local/bin"

IFS='|' read -r weekday calendar hour minute period < <(date '+%a|%b %d|%I|%M|%p') || exit 1
face="$CONFIG_DIR/icons/clock.svg"
cache="$HOME/Library/Caches/sketchybar/clock"
icon="$cache/$hour$minute.png"

render_clock() {
    local minutes=$((10#$minute)) hour_angle minute_angle tmp
    minute_angle=$((minutes * 6))
    # The hour hand advances half a degree per minute.
    hour_angle=$((10#$hour % 12 * 30 + minutes / 2)).$((minutes % 2 * 5))

    mkdir -p "$cache" || return 1
    tmp=$(mktemp "$cache/render.XXXXXX") || return 1
    if sed -e "/id=\"minute\"/s/rotate(0 /rotate($minute_angle /" \
           -e "/id=\"hour\"/s/rotate(90 /rotate($hour_angle /" "$face" |
        rsvg-convert -o "$tmp" && mv "$tmp" "$icon"; then
        return 0
    fi
    rm -f "$tmp"
    return 1
}

if [[ ! -s "$icon" || "$face" -nt "$icon" ]]; then
    render_clock || icon="$CONFIG_DIR/icons/clock.png"
fi

sketchybar \
    --set calendar label="$weekday" \
    --set calendar.date label="$calendar" \
    --set "$NAME" label="$hour:$minute" icon.background.image="$icon" \
    --set clock.period label="$period"

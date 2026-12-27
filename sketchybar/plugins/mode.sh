#!/bin/bash

mode=${MODE:-$(aerospace list-modes --current)}
args=()
if read -r horizontal vertical < <("$CONFIG_DIR/../aerospace/adjust-gaps.sh" show); then
    args+=(--bar padding_left="$horizontal" padding_right="$horizontal")
fi

args+=(--set mode_indicator label.drawing=off)
case "$mode" in
    resize)
        args+=(drawing=on icon="󰩨" icon.color=0xffff757f)
        ;;
    gaps)
        args+=(drawing=on icon="󰆾" icon.color=0xffc099ff)
        if [ -n "$horizontal" ]; then
            args+=(label.drawing=on "label=${horizontal} x ${vertical}")
        fi
        ;;
    open)
        args+=(drawing=on icon="󰀻" icon.color=0xff82aaff)
        ;;
    *)
        args+=(drawing=off)
        ;;
esac

sketchybar "${args[@]}"

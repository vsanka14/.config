#!/bin/bash

# Colors (Tokyo Night Moon) - different color per workspace
WORKSPACE_COLORS=(
    [1]=0xffc3e88d    # Browser/Chrome - green
    [2]=0xffc099ff    # Terminal - purple/violet
    [3]=0xffffc777    # Slack - yellow/orange (warm)
    [4]=0xff89ddff    # Outlook - light blue/cyan
    [5]=0xffff757f    # Misc - red/coral
)
FG_MUTED=0xff636da6               # Moon muted
WORKSPACE_TINTS=(
    [1]=192338
    [2]=272038
    [3]=301f2c
    [4]=20243a
    [5]=192d30
)

# Set the initial position immediately on startup and reload.
args=()
if [[ -n $FOCUSED_WORKSPACE ]]; then
    args+=(--animate tanh 12)
fi
FOCUSED_WORKSPACE=${FOCUSED_WORKSPACE:-$(aerospace list-workspaces --focused)}
[[ $FOCUSED_WORKSPACE == [1-5] ]] || exit 0

args+=(
    --set workspace_highlight
    "padding_left=$(((FOCUSED_WORKSPACE - 1) * ${SPACE_STEP:-66}))"
    "icon.background.color=0xcc${WORKSPACE_TINTS[$FOCUSED_WORKSPACE]}"
)

for i in 1 2 3 4 5; do
    color=$FG_MUTED
    if [[ $i == "$FOCUSED_WORKSPACE" ]]; then
        color=${WORKSPACE_COLORS[$i]}
    fi
    args+=(--set "space.$i" "icon.color=$color")
done

sketchybar "${args[@]}"

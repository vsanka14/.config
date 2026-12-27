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
    [5]=35212b
)

# Set the initial position immediately on startup and reload.
args=()
pan=false
if [[ -n $FOCUSED_WORKSPACE && $FOCUSED_WORKSPACE != "$PREV_WORKSPACE" ]]; then
    pan=true
    args+=(--animate tanh 12)
fi
FOCUSED_WORKSPACE=${FOCUSED_WORKSPACE:-$(aerospace list-workspaces --focused)}
[[ $FOCUSED_WORKSPACE == [1-5] ]] || exit 0

args+=(
    --set workspace_highlight
    "padding_left=$(((FOCUSED_WORKSPACE - 1) * ${SPACE_STEP:-66}))"
    "icon.background.color=0xcc${WORKSPACE_TINTS[$FOCUSED_WORKSPACE]}"
)

if [[ $pan == true ]]; then
    args+=(--animate tanh 4)
fi
for i in 1 2 3 4 5; do
    [[ $i == "$FOCUSED_WORKSPACE" ]] && continue
    args+=(--set "space.$i" "icon.color=$FG_MUTED")
done

# Hold the destination muted for 7 of the 12 frames, then light it on arrival.
if [[ $pan == true ]]; then
    args+=(--animate linear 7 --set "space.$FOCUSED_WORKSPACE" "icon.color=$FG_MUTED"
           --animate tanh 5)
fi
args+=(--set "space.$FOCUSED_WORKSPACE" "icon.color=${WORKSPACE_COLORS[$FOCUSED_WORKSPACE]}")

sketchybar "${args[@]}"

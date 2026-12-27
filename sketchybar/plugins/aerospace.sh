#!/bin/bash

# Colors (Tokyo Night Moon) - different color per workspace
WORKSPACE_COLORS=(
    [1]=0xfffa8996    # Chrome - coral
    [2]=0xffaa7967    # Kitty - cocoa
    [3]=0xff64c6ed    # Slack - cyan
    [4]=0xff6194f5    # Outlook - blue
    [5]=0xfffa8996    # Misc - coral
)
WORKSPACE_DETAILS=(
    [1]=0xfff5ce88
    [2]=0xffeee4d5
    [3]=0xff58c597
    [4]=0xffe6f1ff
    [5]=0xfff6d39e
)
source "${BASH_SOURCE[0]%/*}/../workspace-muted.sh"
ACCENT_COLORS=([1]=0xff7ed6ad [2]=0xffce9060 [3]=0xfff2bf60 [4]=0xff7db7f9)
ACCENT_DETAILS=([1]=0xff89baff [2]=0xffada5ae [3]=0xffed5984 [4]=0xff9cdffd)
# Match OKLab lightness near 0.28 at 80% opacity over the dark wallpaper.
WORKSPACE_TINTS=(
    [1]=16393e
    [2]=352c4d
    [3]=412a3c
    [4]=1b3255
    [5]=432a37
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
mute_space() {
    args+=(--set "space.$1" "icon.color=$SPACE_SLATE" "label.color=${MUTED_DETAILS[$1]}")
    if [[ -n ${ACCENT_COLORS[$1]} ]]; then
        args+=(--set "space_accent.$1" "icon.color=$SPACE_SLATE" "label.color=${MUTED_ACCENTS[$1]}")
    fi
}

for i in 1 2 3 4 5; do
    [[ $i == "$FOCUSED_WORKSPACE" ]] && continue
    mute_space "$i"
done

# Hold the destination muted for 7 of the 12 frames, then light it on arrival.
if [[ $pan == true ]]; then
    args+=(--animate linear 7)
    mute_space "$FOCUSED_WORKSPACE"
    args+=(--animate tanh 5)
fi
args+=(--set "space.$FOCUSED_WORKSPACE" "icon.color=${WORKSPACE_COLORS[$FOCUSED_WORKSPACE]}"
       "label.color=${WORKSPACE_DETAILS[$FOCUSED_WORKSPACE]}")
if [[ -n ${ACCENT_COLORS[$FOCUSED_WORKSPACE]} ]]; then
    args+=(--set "space_accent.$FOCUSED_WORKSPACE" "icon.color=${ACCENT_COLORS[$FOCUSED_WORKSPACE]}"
           "label.color=${ACCENT_DETAILS[$FOCUSED_WORKSPACE]}")
fi

sketchybar "${args[@]}"

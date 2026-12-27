#!/bin/bash

# Colors (Tokyo Night Moon) - different color per workspace
WORKSPACE_COLORS=(
    [1]=0xfffa8996    # Chrome - coral
    [2]=0xffaa7967    # Kitty - cocoa
    [3]=0xff64c6ed    # Slack - cyan
    [4]=0xff6194f5    # Outlook - blue
    [5]=0xff8078ee    # Teams - indigo
    [6]=0xfffa8996    # Misc - coral
)
WORKSPACE_DETAILS=(
    [1]=0xfff5ce88
    [2]=0xffeee4d5
    [3]=0xff58c597
    [4]=0xffe6f1ff
    [5]=0xfff6f6ff
    [6]=0xfff6d39e
)
source "${BASH_SOURCE[0]%/*}/../workspace-muted.sh"
ACCENT_COLORS=([1]=0xff7ed6ad [2]=0xffce9060 [3]=0xfff2bf60 [4]=0xff7db7f9 [5]=0xff9aaeff)
ACCENT_DETAILS=([1]=0xff89baff [2]=0xffada5ae [3]=0xffed5984 [4]=0xff9cdffd [5]=0xffae92fc)
# Match OKLab lightness near 0.28 at 80% opacity over the dark wallpaper.
WORKSPACE_TINTS=(
    [1]=16393e
    [2]=352c4d
    [3]=412a3c
    [4]=1b3255
    [5]=292f5d
    [6]=432a37
)
WORKSPACE_RIMS=([1]=70dad6 [2]=c099ff [3]=e799ce [4]=82b8ff [5]=a29bff [6]=ff92aa)

# Set the initial position immediately on startup and reload.
args=()
pan=false
if [[ -n $FOCUSED_WORKSPACE && $FOCUSED_WORKSPACE != "$PREV_WORKSPACE" ]]; then
    pan=true
    args+=(--animate tanh 12)
fi
FOCUSED_WORKSPACE=${FOCUSED_WORKSPACE:-$(aerospace list-workspaces --focused)}
[[ $FOCUSED_WORKSPACE == [1-6] ]] || exit 0

args+=(
    --set workspace_highlight
    "padding_left=$(((FOCUSED_WORKSPACE - 1) * ${SPACE_STEP:-58}))"
    "icon.background.color=0xcc${WORKSPACE_TINTS[$FOCUSED_WORKSPACE]}"
    "icon.background.border_color=0x26${WORKSPACE_RIMS[$FOCUSED_WORKSPACE]}"
)

if [[ $pan == true ]]; then
    args+=(--animate tanh 4)
fi
mute_space() {
    args+=(--set "space.$1" y_offset=0 "icon.color=$SPACE_SLATE" "label.color=${MUTED_DETAILS[$1]}")
    if [[ -n ${ACCENT_COLORS[$1]} ]]; then
        args+=(--set "space_accent.$1" y_offset=0 "icon.color=$SPACE_SLATE" "label.color=${MUTED_ACCENTS[$1]}")
    fi
}

for i in 1 2 3 4 5 6; do
    [[ $i == "$FOCUSED_WORKSPACE" ]] && continue
    mute_space "$i"
done

# Hold for 7 frames, then lift and color both layers as the highlight arrives.
lift=0
if [[ $pan == true ]]; then
    lift=2
    args+=(--animate linear 7)
    mute_space "$FOCUSED_WORKSPACE"
    args+=(--animate tanh 5)
fi
args+=(--set "space.$FOCUSED_WORKSPACE" "y_offset=$lift" "icon.color=${WORKSPACE_COLORS[$FOCUSED_WORKSPACE]}"
       "label.color=${WORKSPACE_DETAILS[$FOCUSED_WORKSPACE]}")
if [[ -n ${ACCENT_COLORS[$FOCUSED_WORKSPACE]} ]]; then
    args+=(--set "space_accent.$FOCUSED_WORKSPACE" "y_offset=$lift" "icon.color=${ACCENT_COLORS[$FOCUSED_WORKSPACE]}"
           "label.color=${ACCENT_DETAILS[$FOCUSED_WORKSPACE]}")
fi
if [[ $pan == true ]]; then
    args+=(--animate sin 6 --set "space.$FOCUSED_WORKSPACE" y_offset=0)
    if [[ -n ${ACCENT_COLORS[$FOCUSED_WORKSPACE]} ]]; then
        args+=(--set "space_accent.$FOCUSED_WORKSPACE" y_offset=0)
    fi
fi

sketchybar "${args[@]}"

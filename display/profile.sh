#!/bin/bash

EXTERNAL_MONITOR="DELL S2725QC"
PROFILE_FILE="$HOME/Library/Caches/dotfiles-display-profile"

display_detect() {
    local monitor
    monitor=$(aerospace list-monitors --focused --format '%{monitor-name}' 2>/dev/null) || return 1
    [[ -n $monitor ]] || return 1
    if [[ $monitor == "$EXTERNAL_MONITOR" ]]; then
        echo external
    else
        echo laptop
    fi
}

display_current() {
    local profile
    if [[ -f $PROFILE_FILE ]] && read -r profile < "$PROFILE_FILE" && [[ $profile == external ]]; then
        echo external
    else
        echo laptop
    fi
}

if [[ ${BASH_SOURCE[0]} == "$0" ]]; then
    case ${1:-} in
        detect) display_detect ;;
        current) display_current ;;
        *) echo "usage: profile.sh detect|current" >&2; exit 64 ;;
    esac
fi

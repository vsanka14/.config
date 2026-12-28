#!/bin/bash

# Do not wait for AeroSpace while Kitty loads its config.
state_file="/tmp/sketchybar-display-profile-${UID}"
if [[ -f "$state_file" ]] && read -r profile < "$state_file" && [[ $profile == external ]]; then
    printf 'font_size 12\n'
else
    printf 'font_size 11\n'
fi

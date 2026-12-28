#!/bin/bash

# Do not wait for AeroSpace while Kitty loads its config.
source "$HOME/.config/display/profile.sh"
if [[ $(display_current) == external ]]; then
    printf 'font_size 12\n'
else
    printf 'font_size 11\n'
fi

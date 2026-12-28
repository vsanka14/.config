#!/bin/bash

set -euo pipefail

if [[ $# -ne 1 || ! "$1" =~ ^(show|reset|reload|init|-?[1-9][0-9]*)$ ]]; then
    echo "usage: adjust-gaps <delta|reset|reload|init|show>" >&2
    exit 64
fi

action=$1
dir=$(cd "$(dirname "$0")" && pwd)
config_path="${AEROSPACE_CONFIG_PATH:-$dir/aerospace.toml}"
defaults="$dir/defaults.toml"
source "$dir/../display/profile.sh"
profile=""
if [[ $action != reload && $action != init ]]; then
    profile=$(display_detect)
fi

render() {
    /usr/bin/perl "$dir/gaps.pl" "$action" "$profile" "$defaults" "$config_path" "$EXTERNAL_MONITOR"
}

if [[ $action == show ]]; then
    render
    exit
fi

lock_dir="${TMPDIR:-/tmp}/aerospace-adjust-gaps-${UID}.lock"
lock_held=false
temp_path=""
backup_path=""

cleanup() {
    [[ -n "$temp_path" && -e "$temp_path" ]] && /bin/rm -f "$temp_path"
    [[ -n "$backup_path" && -e "$backup_path" ]] && /bin/rm -f "$backup_path"
    if [[ "$lock_held" == true ]]; then
        /bin/rm -f "$lock_dir/pid"
        /bin/rmdir "$lock_dir" 2>/dev/null || true
    fi
}
trap cleanup EXIT

for ((attempt = 0; attempt < 250; attempt++)); do
    if /bin/mkdir "$lock_dir" 2>/dev/null; then
        printf '%s\n' "$$" >"$lock_dir/pid"
        lock_held=true
        break
    fi

    if [[ -f "$lock_dir/pid" ]]; then
        lock_pid="$(<"$lock_dir/pid")"
        if [[ "$lock_pid" =~ ^[0-9]+$ ]] && ! /bin/kill -0 "$lock_pid" 2>/dev/null; then
            /bin/rm -f "$lock_dir/pid"
            /bin/rmdir "$lock_dir" 2>/dev/null || true
        fi
    fi
    /bin/sleep 0.02
done

if [[ "$lock_held" != true ]]; then
    echo "adjust-gaps: timed out waiting for another adjustment" >&2
    exit 75
fi

if [[ $action == init && -e $config_path ]]; then
    echo "adjust-gaps: $config_path already exists; use reload" >&2
    exit 64
elif [[ $action != init && ! -f $config_path ]]; then
    echo "adjust-gaps: config not found: $config_path" >&2
    exit 66
fi

temp_path="$(/usr/bin/mktemp "${config_path}.new.XXXXXX")"
render >"$temp_path"
if [[ $action == init ]]; then
    /bin/mv "$temp_path" "$config_path"
    exit
fi

backup_path="$(/usr/bin/mktemp "${config_path}.backup.XXXXXX")"
/bin/cp -p "$config_path" "$backup_path"
/bin/chmod "$(/usr/bin/stat -f '%Lp' "$config_path")" "$temp_path"
/bin/mv "$temp_path" "$config_path"
temp_path=""

if ! aerospace reload-config --no-gui; then
    /bin/mv "$backup_path" "$config_path"
    backup_path=""
    aerospace reload-config --no-gui >/dev/null 2>&1 || true
    echo "adjust-gaps: reload failed; restored the previous config" >&2
    exit 1
fi

/bin/rm -f "$backup_path"
backup_path=""
sketchybar --trigger aerospace_mode_change

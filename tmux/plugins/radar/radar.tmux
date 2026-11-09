#!/bin/sh
# radar.tmux: load it with `run-shell PATH/radar.tmux`. lib/init.ts sets the options, hooks, status, and keys.
exec "$(cd -- "$(dirname -- "$0")" && pwd)/bin/radar" init

#!/bin/sh
# prs.tmux: load it with `run-shell PATH/prs.tmux`. It binds M-p to the pull request panel.
exec "$(cd -- "$(dirname -- "$0")" && pwd)/bin/prs" init

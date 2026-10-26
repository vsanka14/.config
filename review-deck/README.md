# review-deck

A terminal UI to manage the pull requests (PRs) that ask for your review. It uses headless Copilot CLI turns. Each PR
has one persistent Copilot session, so you can open the same session in tmux at any time.

Start it with `review-deck` (the launcher is `~/.config/bin/review-deck`). The launcher builds the release binary when
the binary is missing or older than the source.

## Flow

1. The app polls GitHub every `poll_minutes` for open PRs that request your review.
2. `R` runs the local multi-agent review (the `code-review` plugin, skill `linkedin-code-review-copilot`). The review
   is local only. It posts nothing to GitHub.
3. `e` explains a finding with an example. You mark it `v` (real) or `x` (not real).
4. `d` drafts comments for the `v` findings in your style (`style.md`). Edit a draft with `enter`.
5. `P` posts the included drafts as one `COMMENT` review. The app asks for `y` first.
6. The poll finds new commits and replies. `R` then runs an incremental re-review.
7. `A` approves the PR. The app asks for `y` first, and only when the agent reviewed the current head.

## Keys

Press `?` in the app for the full list.

- Main list: `enter` open, `R` review, `r` poll now, `a` add a PR, `w` browser, `X` untrack, `q` quit.
- PR view: `j`/`k` move, `tab` findings or drafts, `J`/`K` scroll, `t` transcript, `esc` back.
- Drafts: `space` include or exclude, `p` priority, `enter`/`E` edit in `$EDITOR`.
- Chat: `i` chat in the PR session, `I` write the message in `$EDITOR`.
- tmux: `n` CodeDiff in nvim with the Copilot session in a split, `o` the session only, `c` check out the branch.

## Safety

- Agent turns cannot write files, post, approve, push, commit, or change branches. The app gives `--deny-tool` rules
  for these tools.
- Only the app posts and approves, and only after you press `y`.
- Post and approve stop when the PR head changed after the draft or the review.
- Check out refuses a dirty worktree.

## Files

- `config.toml`: `poll_minutes`, `model`, `approve_body`, `editor`, `base_branch`, and `[repos]`. The `[repos]` table
  maps a GitHub repository to a local clone.
- `style.md`: the comment style guide. The draft step sends it to the agent.
- State: `$XDG_STATE_HOME/review-deck/state.json` (default `~/.local/state/review-deck`).
- Set `REVIEW_DECK_HOME` to use a different config folder.

## Development

```sh
cargo build --release
cargo test
```

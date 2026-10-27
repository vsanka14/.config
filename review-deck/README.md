# review-deck

A terminal UI to manage the pull requests (PRs) that ask for your review. It uses headless Copilot CLI turns. Each PR
has one persistent Copilot session, so you can open the same session in tmux at any time.

Start it with `review-deck` (the launcher is `~/.config/bin/review-deck`). The launcher builds the release binary when
the binary is missing or older than the source.

The layout is a centered column with no frames, like Zen mode in nvim. Set `width` in `config.toml`.

## Worktrees

Each PR gets a detached git worktree at `~/code/.reviews/<repo>/pr-<number>`. The agent works there, so your own
clones stay as they are. review-deck finds the clone for a repo in `~/code`: the folder whose `origin` remote is the
PR repo. When two clones have the same origin, the folder with the repo name wins.

- `R` moves the worktree to the latest PR head before the review. Other agent turns keep the reviewed head.
- review-deck removes the worktree when the PR is merged or closed, or when you untrack it (`X`). Git keeps a
  worktree that has changes or untracked files.
- review-deck turns off git hooks for worktree commands.

## Flow

1. The app polls GitHub every `poll_minutes` for open PRs that request your review. By default it gets only direct
   requests (not team requests) and skips bot authors. See `team_requests`, `ignore_authors`, and `ignore_repos`.
2. `R` runs the local multi-agent review (the `code-review` plugin, skill `linkedin-code-review-copilot`). The review
   is local only. It posts nothing to GitHub. The review also writes an overview (purpose, changed files, and a text
   diagram of the flow), and gives each finding a category and a confidence.
3. `e` explains a finding: a one-line summary, a text diagram, an example, the code, a fix, and a verdict. You mark
   the finding `v` (real) or `x` (not real). A finding that you mark `x` goes to the lessons for that repo. Later
   reviews of the repo get the lessons, so they do not raise the same kind of finding again.
4. `d` drafts comments for the `v` findings in your style (`style.md`). Edit a draft with `enter`.
5. `P` posts the included drafts as one `COMMENT` review. The app asks for `y` first.
6. The poll finds new commits and replies. `R` then runs an incremental re-review. `3` shows the threads on the PR.
   A thread needs you when it is open, you are in it, and a person other than you wrote last. `d` drafts a reply
   in your style, `enter` edits it, `P` posts it, and `s` resolves the thread. Each post or resolve asks for `y`.
7. `A` approves the PR. The app asks for `y` first, and only when the agent reviewed the current head.

## Keys

Press `?` in the app for the keys of the current screen.

- Main list: `enter` open, `R` review, `r` poll now, `a` add a PR, `w` browser, `X` untrack, `q` quit. The list
  groups PRs by repo.
- Filter: `/` filters by title, repo, author, number, or status. `f` shows all, need you, started, or new PRs. `esc`
  shows all again.
- PR view: one finding at a time. The top line shows the steps (0 Overview, 1 Findings, 2 Drafts, 3 Threads), and
  the Next line tells you what to do. `0` overview (the agent writes one if there is none), `1` findings, `2` drafts,
  `3` threads, `j`/`k` next or previous item, `tab` Problem or Explanation,
  `J`/`K` next or previous section (In short, Picture, Example, and so on), mouse wheel or `ctrl-d`/`ctrl-u` scroll,
  `t` log, `esc` back. The app reads the mouse, so hold `option` (or `shift`) to select text.
- Drafts: `space` include or exclude, `p` priority, `enter`/`E` edit in `$EDITOR`.
- Threads: `d` agent reply, `enter`/`E` edit the reply in `$EDITOR`, `P` post the reply, `s` resolve or reopen,
  `r` get the threads again. Threads with only bot comments are hidden.
- Chat: `i` chat in the PR session, `I` write the message in `$EDITOR`.
- Worktree and tmux: `n` CodeDiff in nvim with the Copilot session in a split, `f` CodeDiff for only the file of
  the selected finding or draft, with the cursor on its line, `o` the session only, `c` move the worktree to the
  latest PR head.

A finding shows the PR diff near its line, from the worktree. A `▶` marks the line. When the PR does not change that
line, the finding shows the file around it. Opening a PR with findings makes its worktree.

## Safety

- Agent turns cannot write files, post, approve, push, commit, or change branches. The app gives `--deny-tool` rules
  for these tools.
- review-deck does not move a worktree that has changes to tracked files.
- Only the app posts and approves, and only after you press `y`.
- Post and approve stop when the PR head changed after the draft or the review.

## Files

- `config.toml`: `width`, `team_requests`, `ignore_authors`, `ignore_repos`, `poll_minutes`, `model`,
  `approve_body`, `editor`, `base_branch`, `code_dir`, `worktree_root`, and `[repos]`. The optional `[repos]`
  table maps a GitHub repository to a local clone.
- `style.md`: the comment style guide. The draft step sends it to the agent.
- State: `$XDG_STATE_HOME/review-deck/state.json` (default `~/.local/state/review-deck`). It also holds the
  lessons (findings you marked not real). Delete an entry in `lessons` to forget it.
- Set `REVIEW_DECK_HOME` to use a different config folder.

## Development

```sh
cargo build --release
cargo test
```

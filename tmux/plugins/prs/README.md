# prs

A tmux popup that shows your open pull requests for the current repository, with their check and ACL status.

## Install

[tmux.conf](../../tmux.conf) already loads the plugin. For another configuration, add this line:

```tmux
run-shell ~/.config/tmux/plugins/prs/prs.tmux
```

The plugin needs [Bun](https://bun.sh), `fzf`, and an authenticated GitHub CLI (`gh`). It does not start a background
service.

## Use

`M-p` opens a left-side panel with your open PRs, including drafts. It uses your existing `gh` login. Install and
authenticate GitHub CLI before use. No extra plugin or background service is needed.

The repository comes from the current pane's Git checkout. If that pane is outside a checkout, the panel checks the
session's starting directory, then its other panes. Worktrees use the same GitHub repository. The panel reads the
repository from the Git remote (the `gh` default remote, then `upstream`, then `origin`). If it cannot read the remote,
it asks `gh`. The panel keeps that repository until you close it.

Press `a` to switch to **all repositories**. This scope shows all your open PRs on the GitHub host, from one search.
The PRs are in groups, with a header row for each repository. The details show the repository of the selected PR.
Press `a` again to go back to the current repository. When the session has no Git checkout, the panel opens in the
all-repositories scope. The panel does not keep the scope after you close it.

The panel shows the last results for the scope at once, marked `cached · updating…`, then loads new results.
The plugin keeps these results in `${XDG_STATE_HOME:-~/.local/state}/tmux-prs/`.

Each row shows the PR number, title, and two status icons: **pre-merge** for the `Pre-merge` check, and **ACL** for
the `Owner Approval` check. These are check results, not GitHub's review decision. A missing, skipped, or unknown check
is not shown as a pass. If the aggregate `Pre-merge` check is absent, the panel combines the pre-merge job results.

- 󰗠 pass
- 󰅙 fail
- 󰔟 pending
- 󰒭 skipped, or a draft whose ACL check has not started
- 󰋗 unknown
- 󰄰 not run

Owner Approval stays pending until each changed path has an approval from one of its ACLs. The panel reads the ACL table
from the check. The details show `needs N`, where N is the number of different ACL approvals that are still necessary.

Use `j`/`k` to move, `Enter` to open the PR in your browser, and `Tab` to hide or show the details. The details
show the repository, the branch, GitHub's review decision, the check status, and two tables:

- The ACL table has one row for each approval group: its status, ACL, team, approvers, and number of paths. Waiting
  groups come first. A `󰘍 or` row is another ACL that can give the same approval. `acl-of-last-resort` is always last.
- The **Waiting on** table lists the paths of each waiting ACL.

Use `Ctrl+d`/`Ctrl+u` to scroll the details. Use `r` to refresh, or `q`, `Esc`, or `M-p` to close.

The panel refreshes every 60 seconds while open. A failed refresh keeps the last results and marks them **STALE**.
The panel loads up to 100 PRs; `100+` means that the list may be limited.

## Tests

From the dotfiles root, install the [test dependencies](../../../dotfiles/README.md#checks) once.
Run the checks in a separate tmux window:

```sh
dotfiles check shell prs
```

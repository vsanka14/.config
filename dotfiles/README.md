# Setup and checks

## Set up a Mac

Back up `~/.config` before you put the checkout there. Review the submodules, Neovim plugins and Radar hooks.
The [Zsh configuration](../zsh/.zshrc) starts Copilot with `--allow-all` by default.

Install the [desktop tools](../README.md#tools) and these dependencies:

- Xcode command line tools, Git, Bun 1.2+, tmux 3.3+, fzf 0.73+, Oh My Posh, `jq`, GitHub CLI and Copilot CLI.
- Neovim with `vim.pack`, Universal Ctags, the Tree-sitter CLI, ripgrep and Python 3.
- JetBrainsMono Nerd Font, JetBrainsMono Nerd Font Mono and Symbols Nerd Font Mono.

Initialize the tmux plugins and install the local fonts:

```sh
cd ~/.config
git submodule update --init --recursive
mkdir -p ~/Library/Fonts
cp kitty/fonts/{MidnightRadar,CopilotStatus}.ttf ~/Library/Fonts/
```

1. Set `EXTERNAL_MONITOR` in [display/profile.sh](../display/profile.sh).
   Run `./aerospace/adjust-gaps.sh init` before you start AeroSpace for the first time.
   For an existing configuration, use `Ctrl+Shift+R` to keep the gaps.
2. Start Neovim. Let `vim.pack` and Tree-sitter finish installation. The Trino plugin needs LinkedIn GitHub access.
   Kitty and Zsh use theme files from the Tokyo Night plugin.
3. Add `source "$HOME/.config/zsh/.zshrc"` to `~/.zshrc` once. Start AeroSpace and SketchyBar, then open Kitty.
   The new shell puts `~/.config/bin` on `PATH`.
4. Check [Pull Requests](../tmux/plugins/prs/README.md) access with `gh auth status`.
   Follow [Radar setup](../tmux/plugins/radar/README.md#setup) to enable agent status.

## Checks

Run `dotfiles doctor` to find missing tools, fonts, plugins and configuration. It does not change files.
Missing optional tools do not cause a failure.

Before the first plugin check, install the locked dependencies from the root of the checkout you want to check:

```sh
(cd tmux/plugins/prs/tests && bun install --frozen-lockfile)
(cd tmux/plugins/radar/tests && bun install --frozen-lockfile)
```

Run `dotfiles check` in a separate tmux window. It stops at the first failure and does not reload the desktop.
Select one or more targets to limit the checks, for example `dotfiles check shell theme`.

- `shell`: Check syntax in the configured shell and Perl scripts.
- `theme`: Compare generated colors with the [Midnight palette](../theme/README.md).
- `nvim`: Run the [headless Neovim checks](../nvim/README.md#checks).
- `prs` and `radar`: Run lint, type checks and tests. The tests use private tmux servers.

In another checkout, run `./bin/dotfiles` from its root instead of `dotfiles`. The command uses the checkout
that contains the executable, not the current directory.

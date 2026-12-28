# Dotfiles

Personalized macOS development environment built around a keyboard-driven, terminal-centric, single-screen workflow.

## Tools

- **Terminal:** Kitty
- **Multiplexer:** Tmux
- **Shell:** Zsh
- **Editor:** Neovim
- **Tiling Window Manager:** AeroSpace
- **Status Bar:** Sketchybar
- **Key remapper**: Karabiner Elements
- **File Manager:** Yazi

## First run on macOS

Use `~/.config` as the checkout. Back up any existing files before you put the checkout there.
Review the pinned submodules, Neovim plugins and Radar hooks before you enable them.

1. Install the Xcode command line tools, Git, Bun 1.2+, tmux 3.3+, fzf 0.73+, Neovim with `vim.pack`,
   Universal Ctags, the Tree-sitter CLI, ripgrep and Python 3.
2. Install the desktop tools above, Oh My Posh, `jq`, GitHub CLI and Copilot CLI. Install JetBrainsMono Nerd Font
   (including Mono) and Symbols Nerd Font Mono. Use `gh auth status` to check access for the PR panel.
3. In `~/.zshrc`, add `source "$HOME/.config/zsh/.zshrc"` once. Open a new shell to add `~/.config/bin` to `PATH`.
4. From the checkout, initialize the pinned tmux plugins and install the local fonts:

```sh
cd ~/.config
git submodule update --init --recursive
mkdir -p ~/Library/Fonts
cp kitty/fonts/{MidnightRadar,CopilotStatus}.ttf ~/Library/Fonts/
```

Set the external monitor name in `display/profile.sh`. Generate the AeroSpace configuration **before** you start
AeroSpace. For an existing configuration, use `Ctrl+Shift+R` instead of `init` to preserve your current gaps.

```sh
./aerospace/adjust-gaps.sh init
```

Start Neovim and let `vim.pack` and Tree-sitter finish installation. The Trino plugin needs LinkedIn GitHub access.
Kitty and Zsh use files from the Tokyo Night plugin. Start AeroSpace and SketchyBar, then open Kitty.
Follow the [Radar setup guide](tmux/plugins/radar/README.md#setup) to enable agent status.

## Maintenance

Run `dotfiles doctor` to find missing tools, fonts, submodules and configuration. It does not install anything.
Optional tools do not cause a failure. Before the first check, install the two test suites' locked dependencies:

```sh
cd ~/.config
(cd tmux/plugins/prs/tests && bun install --frozen-lockfile)
(cd tmux/plugins/radar/tests && bun install --frozen-lockfile)
```

Run `dotfiles check` in a separate tmux window for shell syntax, palette drift, Neovim and both tmux plugins.
Select one or more targets with `dotfiles check shell theme nvim prs radar`. Checks stop at the first failure.
The plugin tests use private tmux servers. They do not reload the desktop.

## Guides

[Midnight palette](theme/README.md) · [Neovim](nvim/README.md) ·
[Radar](tmux/plugins/radar/README.md) · [Pull Requests](tmux/plugins/prs/README.md)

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

## Midnight palette

Edit `theme/midnight.json` to change the shared colors. Run `python3 theme/generate.py` from this directory.
Run `python3 theme/generate.py --check` to list files that need an update without changing them.
The apps read their own configuration files. They do not run Python to load the palette.

Each `# @midnight` comment lists the color names in order. It applies to the same line or, if the comment
is on a separate line, to the next line. A `-` keeps the local color. Opacity stays in the app configuration.
Radar and PRs use the field names in `lib/style.ts`. Oh My Posh uses the names in its `palette` block.
Keep `promptPath` and `promptGit` distinct from other backgrounds. Kitty applies opacity by RGB value.
For changes to Radar, follow `tmux/plugins/radar/AGENTS.md` and run the generator in an isolated copy first.

Reopen PRs and Yazi to see changes. For changes to tmux, press `Ctrl+B`, then `r`.
Open a new shell for Oh My Posh changes. Reload Kitty and run `sketchybar --reload` if their colors changed.

## Radar icons

Copy `kitty/fonts/MidnightRadar.ttf` and `kitty/fonts/CopilotStatus.ttf` to `~/Library/Fonts/`.
Reload Kitty, then press `Ctrl+B`, `r` in tmux. Press `Alt+Space` to open Radar.
Radar uses Nerd Font icons outside Kitty or when `MidnightRadar.ttf` is absent.

After editing `kitty/fonts/radar-icons.svg`, run `python3 kitty/fonts/build-radar.py` with fontTools installed.
Copy the new font to `~/Library/Fonts/` and reload Kitty.

## AeroSpace gaps

On a fresh clone, run `~/.config/aerospace/adjust-gaps.sh init` before you start AeroSpace.
Edit `aerospace/defaults.toml` and press `Ctrl+Shift+R` to rebuild the ignored `aerospace/aerospace.toml`.
The rebuild keeps the current outer gaps for both displays.

Press `Ctrl+Cmd+G` to adjust the focused display. SketchyBar shows the horizontal and vertical gaps.
Use `h` or `-` to decrease them, `l` or `=` to increase them, and `0` to restore this display's defaults.
Press `Esc` or `Enter` to exit.

## Wallpapers

Press `Ctrl+Cmd+W` to cycle through Midnight, Fog, Rain, Moonlight, Blue Hour, and Aurora.
The shortcut skips missing images in `~/Documents/pics/wallpapers/`.

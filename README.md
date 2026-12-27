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

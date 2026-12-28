# Midnight palette

[midnight.json](midnight.json) defines the shared colors. [generate.ts](generate.ts) writes them into each
application's configuration. The applications do not run the generator at startup.

## Change a color

Edit a color in `theme/midnight.json`. Use lowercase `#rrggbb`. From the repository root, preview the affected files:

```sh
bun theme/generate.ts --check
```

`--check` does not write files. Exit code `0` means the files match, `1` means updates are needed, and `2` means
the generator found an error.

If the list includes Radar, follow the [Radar instructions](../tmux/plugins/radar/AGENTS.md) in an isolated copy
before updating the live files. For SketchyBar, follow the [bar instructions](../sketchybar/AGENTS.md).

```sh
bun theme/generate.ts
git diff
bun theme/generate.ts --check
```

Keep the palette and its generated changes in the same commit.

## Add a color or file

Reuse an existing color when it has the same purpose. Otherwise, add a name and value to `midnight.json`.
For a new file, add its path relative to the repository root to `files` in `generate.ts`.

For shell, tmux, Kitty, and Yazi files, list color names in order after `# @midnight`.
Put the comment on the same line or directly above it. Use `-` to keep a local color.

```tmux
set -g message-style "fg=#a4daff,bg=#1c253c" # @midnight accent selection
```

```conf
# @midnight editorFill popup keycap promptPath promptGit
transparent_background_colors #050505@0.78 #090a11@0.68 #101523@0.92 #1c253d@0.88 #211d35@0.88
```

For Radar and Pull Requests, the generator reads the keys in `COLORS`. Radar's `CURRENT_KEYCAP` uses the
state name plus `Tint`. Oh My Posh uses the keys in `palette`. Neovim uses the keys in
[midnight.lua](../nvim/lua/midnight.lua) for its interface. Tokyo Night still controls syntax highlighting.
Keep one field per line in these blocks.
See `aliases` in `generate.ts` for keys that differ from the palette names.

## Transparency

Kitty applies opacity to every background with the same RGB value. Keep `promptPath` and `promptGit` distinct
from selection and window backgrounds. The generator preserves Kitty's `@opacity` suffixes and SketchyBar's
alpha bytes. It also converts RGB values to decimal components for ANSI escape sequences.

## Reload

Reload only the applications that changed.

- **Kitty:** Press `Ctrl+Cmd+,` to reload colors and font settings.
- **tmux:** Press `Ctrl+b`, then `r`. Reopen Radar, Pull Requests, or the pairing panel.
- **Oh My Posh:** Open a new Zsh shell.
- **Neovim:** Open a new instance to load the updated Lua palette.
- **Yazi:** Close and reopen Yazi.
- **SketchyBar:** Run `sketchybar --reload`.

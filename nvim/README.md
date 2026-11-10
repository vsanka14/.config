# Neovim Config

Personal Neovim configuration.

## Structure

```
init.lua          -- Entry point: loads core modules and plugins
lua/
  options.lua     -- Editor options
  keymaps.lua     -- Key mappings
  autocmds.lua    -- Autocommands
  statusline.lua  -- Custom statusline
  tabline.lua     -- Custom tabline
  pack.lua        -- now/later helpers for plugins/*
  helpers/        -- Utility modules (git blame, floating terminal, etc.)
  plugins/        -- Plugin setup modules
```

## Plugins

Managed with the built-in `vim.pack`. Update with `:lua vim.pack.update()`. Key plugins:

- **blink-cmp** -- Completion (buffer + ctags sources)
- **conform** -- Formatting
- **gutentags** -- Background ctags indexer for no-LSP navigation
- **treesitter** -- Syntax highlighting / indent / folds / textobjects (`main` branch)
- **mini** -- Collection of small utilities (pick, diff, surround, ...)
- **codediff** -- Git diff viewer
- **tokyonight** -- Colorscheme

## Code navigation without LSP

| Key | Action |
| --- | --- |
| `gd` / `Ctrl-]` | Find definition candidates; jump directly when there is one |
| `Ctrl-t` | Return from a definition jump |
| `Space ff` / `Space fw` | Keep the existing file/text search scope (editor working directory) |
| `Space ft` | Rebuild the ctags index |

In a picker, `Tab` shows a preview and `Shift-Tab` shows the keys. Start a query with `'` for an exact
substring. Use `Ctrl-Space` to keep the current matches, then type another filter. In live text search, `Ctrl-o`
adds a file glob such as `*.ts`.

For JavaScript and TypeScript, `gd` uses the installed Tree-sitter parsers to find declarations in the current file
and its direct relative imports, including dynamic imports. It reads loaded buffers with unsaved edits. This avoids
missing definitions in the ctags TypeScript parser without starting a server or scanning the whole repository.
Several candidates open a picker with file previews and declaration text; the current file and nearby files come
first. This is name-based lookup, not type resolution: import aliases, package paths, re-exports, and inherited
members can still need manual navigation. If source lookup has no matches, ctags remains the fallback.

Ember component navigation still uses the existing path conventions. When no definition is found, `gd`
shows a labelled text search in the current file's directory. Use `Space fw` to search more broadly.

## Navigation checks

Run from the repository root in a separate tmux window:

```sh
nvim --headless -u NONE -l nvim/tests/navigation.lua
```

The checks use the installed MiniPick plugin and Tree-sitter parsers. They do not start a language server.

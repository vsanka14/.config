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
  pack.lua        -- Small vim.pack helper (deferred loading)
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

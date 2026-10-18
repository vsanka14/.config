-- Formatter binaries (stylua, sql_formatter, ...) live in Mason's bin dir, so
-- conform can find them without the mason.nvim plugin.
local mason_bin = vim.fn.stdpath("data") .. "/mason/bin"
if not vim.env.PATH:find(mason_bin, 1, true) then
	vim.env.PATH = mason_bin .. ":" .. vim.env.PATH
end

-- Only options that differ from Neovim's defaults.
local opt = vim.opt

opt.relativenumber = true
opt.number = true
opt.signcolumn = "yes"
opt.linebreak = true
opt.termguicolors = true
opt.showmode = false -- statusline handles this
opt.splitbelow = true
opt.splitright = true
opt.mouse = "a"
opt.ignorecase = true
opt.smartcase = true
opt.undofile = true
opt.updatetime = 250
opt.completeopt = "menuone,noselect,popup"
opt.clipboard = "unnamedplus"
opt.scrolloff = 8
opt.cmdheight = 0
opt.list = true
opt.listchars = { leadmultispace = "│ ", tab = "│ ", trail = "·" }
opt.shiftwidth = 2
opt.tabstop = 2
opt.expandtab = true
opt.foldmethod = "expr"
opt.foldexpr = "v:lua.vim.treesitter.foldexpr()"
opt.foldlevel = 99
opt.foldlevelstart = 99

-- No-LSP navigation: ripgrep for :grep (smart-case, respects .gitignore). Tag
-- jumps use the default &tags; gutentags appends its cached per-repo tagfile.
if vim.fn.executable("rg") == 1 then
	opt.grepprg = "rg --vimgrep --smart-case"
	opt.grepformat = "%f:%l:%c:%m"
end

vim.filetype.add({ extension = { mdx = "markdown.mdx" } })

-- Use bash treesitter parser for .conf files (comments, strings, numbers)
vim.treesitter.language.register("bash", "conf")

-- lazy.nvim turned this byte-code cache on by itself; vim.pack does not.
vim.loader.enable()

vim.g.mapleader = " "
vim.g.maplocalleader = ","

-- Core modules
require("options")
require("autocmds")

-- Plugins (vim.pack) ----------------------------------------------------------
-- The build hook must exist before vim.pack.add() so that it sees the events.
vim.api.nvim_create_autocmd("PackChanged", {
	callback = function(ev)
		if ev.data.spec.name == "nvim-treesitter" then
			require("plugins.treesitter").build(ev)
		end
	end,
})

local pack = require("pack")
local gh = function(repo)
	return "https://github.com/" .. repo
end

-- Startup: on 'runtimepath' now. Their plugin/ files are sourced after init.lua.
pack.add({
	gh("folke/tokyonight.nvim"),
	gh("nvim-mini/mini.nvim"),
	{ src = gh("nvim-treesitter/nvim-treesitter"), version = "main" },
	{ src = gh("nvim-treesitter/nvim-treesitter-textobjects"), version = "main" },
	gh("ludovicchabant/vim-gutentags"),
})

-- Deferred: installed, but loaded by pack.later() below.
pack.add({
	-- A release tag gets the prebuilt fuzzy-matcher binary.
	{ src = gh("saghen/blink.cmp"), version = vim.version.range("1") },
	gh("stevearc/conform.nvim"),
	gh("esmuellert/codediff.nvim"),
	gh("MeanderingProgrammer/render-markdown.nvim"),
	gh("windwp/nvim-ts-autotag"),
	"git@github.com:linkedin-managed/trino.nvim.git",
}, { load = pack.noop })

require("plugins.gutentags")
require("plugins.tokyonight")
require("plugins.mini").now()
require("plugins.treesitter").now()

-- After the first screen, in this order, one item per tick.
pack.later(require("plugins.mini").later)
pack.later(require("plugins.treesitter").later)
for _, p in ipairs({
	{ "blink.cmp", "plugins.blink-cmp" },
	{ "conform.nvim", "plugins.conform" },
	-- Attaches to the current buffer at setup.
	{ "render-markdown.nvim", "plugins.render-markdown" },
	-- setup() attaches the current buffer on the first InsertEnter.
	{
		"nvim-ts-autotag",
		function()
			require("nvim-ts-autotag").setup({})
		end,
	},
	{ "codediff.nvim", "plugins.codediff" },
	{ "trino.nvim", "plugins.trino" },
}) do
	pack.later(function()
		pack.load(p[1], p[2])
	end)
end

-- Modules that depend on plugins being available
require("keymaps")
require("statusline")
require("tabline")

-- Startup time: process CPU time at UIEnter, the same measure as lazy.nvim's
-- stats(). Show it only when launched directly, not as the shell editor.
vim.api.nvim_create_autocmd("UIEnter", {
	once = true,
	callback = function()
		local ru = vim.uv.getrusage()
		local ms = (ru.utime.sec + ru.stime.sec) * 1e3 + (ru.utime.usec + ru.stime.usec) / 1e3
		if vim.fn.argc() > 0 or vim.g.started_with_stdin then
			return
		end
		local count = 0
		for _, path in ipairs(vim.api.nvim_list_runtime_paths()) do
			if path:match("/pack/core/opt/[^/]+$") then
				count = count + 1
			end
		end
		-- Queued after mini.later(), so mini.notify shows it.
		pack.later(function()
			vim.notify(string.format("Loaded %d plugins in %.2fms", count, ms))
		end)
	end,
})

-- Identify when nvim started in std-in mode
vim.api.nvim_create_autocmd("StdinReadPre", {
	callback = function()
		vim.g.started_with_stdin = true
	end,
})

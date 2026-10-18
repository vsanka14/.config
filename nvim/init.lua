-- lazy.nvim turned this byte-code cache on by itself; vim.pack does not.
vim.loader.enable()

vim.g.mapleader = " "
vim.g.maplocalleader = ","

-- Core modules
require("options")
require("autocmds")

-- Plugins (vim.pack): each lua/plugins/*.lua file adds its own plugins with
-- pack.now() or pack.later(). Load all of them, like lazy.nvim's import.
local pack = require("pack")
local files = {}
for file in vim.fs.dir(vim.fn.stdpath("config") .. "/lua/plugins") do
	table.insert(files, file:match("^(.+)%.lua$"))
end
table.sort(files)
for _, name in ipairs(files) do
	require("plugins." .. name)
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
		-- Queued after the plugins, so mini.notify shows it.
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

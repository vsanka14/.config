-- Small lazy-load layer on top of vim.pack.
-- Plugins added with `vim.pack.add(specs, { load = pack.noop })` are installed
-- but stay off 'runtimepath' until pack.load() runs :packadd for them.
local M = {}

local loaded = {}

function M.noop() end

-- vim.pack.add() adds the good plugins, then raises one error for the plugins
-- that failed (for example, no network). Show it, but let init.lua continue.
function M.add(specs, opts)
	local ok, err = pcall(vim.pack.add, specs, opts)
	if not ok then
		vim.notify(err, vim.log.levels.ERROR)
	end
end

-- A second :packadd would source plugin/ again, so load each plugin only once.
-- `setup` is a module name to require, or a function.
function M.load(name, setup)
	if loaded[name] then
		return
	end
	loaded[name] = true
	vim.cmd.packadd(name)
	if type(setup) == "string" then
		require(setup)
	elseif setup then
		setup()
	end
end

-- later(): run after the first screen, one item per event-loop tick, so that
-- keys and redraws can be processed between items.
local queue, started, scheduled = {}, false, false
local kick

local function step()
	scheduled = false
	local f = table.remove(queue, 1)
	if f then
		local ok, err = pcall(f)
		if not ok then
			vim.notify("pack.later: " .. err, vim.log.levels.ERROR)
		end
	end
	kick()
end

function kick()
	if started and not scheduled and #queue > 0 then
		scheduled = true
		vim.schedule(step)
	end
end

function M.later(f)
	table.insert(queue, f)
	kick()
end

local function start()
	started = true
	kick()
end

vim.api.nvim_create_autocmd("UIEnter", { once = true, callback = start })
-- Headless sessions have no UI, so UIEnter does not occur.
vim.api.nvim_create_autocmd("VimEnter", {
	once = true,
	callback = function()
		if #vim.api.nvim_list_uis() == 0 then
			start()
		end
	end,
})

return M

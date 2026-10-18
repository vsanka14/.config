-- Each lua/plugins/*.lua file adds and sets up its own plugins in one of:
--   pack.now(f)   during startup, for what the first screen needs
--   pack.later(f) after the first screen
-- An error in f is shown, and the other plugins still load.
local M = {}

function M.now(f)
	local ok, err = xpcall(f, debug.traceback)
	if not ok then
		vim.notify(err, vim.log.levels.ERROR)
	end
end

-- A timer between items lets Neovim draw and read keys.
local queue, scheduled = {}, false

local function step()
	scheduled = false
	local f = table.remove(queue, 1)
	if f then
		M.now(f)
	end
	if #queue > 0 and not scheduled then
		scheduled = true
		vim.defer_fn(step, 1)
	end
end

function M.later(f)
	table.insert(queue, f)
	if not scheduled then
		scheduled = true
		vim.defer_fn(step, 1)
	end
end

return M

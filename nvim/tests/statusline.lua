vim.opt.runtimepath:prepend(vim.fn.getcwd() .. "/nvim")
vim.opt.runtimepath:append(vim.fn.stdpath("data") .. "/site/pack/core/opt/tokyonight.nvim")
vim.env.TMUX, vim.env.TMUX_PANE = "test", "%1"

local pending = {}
vim.system = function(argv, _, done)
	local job = { argv = argv, done = done, kill = function() end }
	table.insert(pending, job)
	return job
end

local line = require("statusline")
local function contains(text)
	return line.render():find(text, 1, true) ~= nil
end

vim.api.nvim_exec_autocmds("UIEnter", {})
assert(vim.wait(500, function() return #pending == 2 end))
assert(not contains("RdevPair"))
pending[1].done({ code = 0, stdout = "topic%1\n" })
pending[2].done({ code = 0, stdout = '{"category":"healthy","shortName":"web"}' })
assert(vim.wait(500, function() return #pending == 3 end))
pending[3].done({ code = 0, stdout = "7\n" })
assert(vim.wait(500, function()
	return contains("topic%%1") and contains("RdevPair#7 ") and contains("RdevSyncHealthy#web ")
end))
assert(#pending == 3, "render must not start jobs")

-- No tmux lookup when the rdev segment is hidden.
vim.api.nvim_exec_autocmds("FocusGained", {})
assert(#pending == 5)
pending[4].done({ code = 0, stdout = "main\n" })
pending[5].done({ code = 0, stdout = '{"category":"missing"}' })
assert(vim.wait(500, function() return not contains("RdevPair") end))
assert(#pending == 5)
pending = {}

-- Switching directories during a read must not publish the previous directory's status.
local rdev = require("integrations.rdev")
local updates = {}
local function receive(category, name)
	table.insert(updates, { category, name })
end
rdev.refresh("/first", receive)
rdev.refresh("/second", receive)
assert(#pending == 1)
pending[1].done({ code = 0, stdout = '{"category":"missing"}' })
assert(vim.wait(500, function() return #pending == 2 end))
assert(#updates == 0 and pending[2].argv[4] == "/second")
pending[2].done({ code = 0, stdout = vim.json.encode({
	category = "error", shortName = "api", localConnected = true, remoteConnected = true,
	paused = false, mode = "two-way-safe", status = "watching",
}) })
assert(vim.wait(500, function() return #updates == 1 end))
assert(vim.deep_equal(updates[1], { "healthy", "api" }))
print("Statusline checks passed")

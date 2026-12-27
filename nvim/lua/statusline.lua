local M = {}

-- ============================================================================
-- Modes: looked up by full mode, then 2-char prefix, then 1-char prefix
-- ============================================================================
local modes = {
	n = { "NORMAL", "Mode" },
	no = { "OP-PENDING", "Mode" },
	v = { "VISUAL", "ModeVisual" },
	V = { "VISUAL LINE", "ModeVisual" },
	["\22"] = { "VISUAL BLOCK", "ModeVisual" },
	s = { "SELECT", "ModeVisual" },
	S = { "SELECT LINE", "ModeVisual" },
	["\19"] = { "SELECT BLOCK", "ModeVisual" },
	i = { "INSERT", "ModeInsert" },
	R = { "REPLACE", "ModeReplace" },
	Rv = { "VISUAL REPLACE", "ModeReplace" },
	c = { "COMMAND", "ModeCommand" },
	cv = { "EX", "Mode" },
	ce = { "EX", "Mode" },
	r = { "ENTER", "Mode" },
	rm = { "MORE", "Mode" },
	["r?"] = { "CONFIRM", "Mode" },
	["!"] = { "SHELL", "Mode" },
	t = { "TERMINAL", "ModeTerm" },
}

-- ============================================================================
-- Highlights (all prefixed with StatusLine)
-- ============================================================================
local c = {
	bg = "#1a1b26",
	fill = "#050505", -- Match the tabline's 78% opacity in Kitty.
	fg = "#c0caf5",
	dim = "#565f89",
	blue = "#7aa2f7",
	cyan = "#7dcfff",
	green = "#9ece6a",
	purple = "#bb9af7",
	red = "#f7768e",
	yellow = "#e0af68",
	orange = "#ff9e64",
}

local function block(bg)
	return { fg = c.bg, bg = bg, bold = true }
end

local hl_defs = {
	Mode = block(c.blue),
	ModeInsert = block(c.green),
	ModeVisual = block(c.purple),
	ModeReplace = block(c.red),
	ModeCommand = block(c.yellow),
	ModeTerm = block(c.cyan),
	Macro = block(c.red),
	Search = block(c.orange),
	Git = { fg = c.blue, bg = c.fill },
	GitIcon = { fg = c.yellow, bg = c.fill },
	PosIcon = { fg = c.blue, bg = c.fill },
	PosLine = { fg = c.fg, bg = c.fill },
	PosSep = { fg = c.dim, bg = c.fill },
	PosCol = { fg = c.green, bg = c.fill },
	PosPct = { fg = c.purple, bg = c.fill },
	RdevSyncHealthy = { fg = c.green, bg = c.fill },
	RdevSyncWarn = { fg = c.yellow, bg = c.fill },
	RdevSyncError = { fg = c.red, bg = c.fill },
	RdevPair = { fg = c.dim, bg = c.fill },
}

local function setup_highlights()
	vim.api.nvim_set_hl(0, "StatusLine", { fg = c.fg, bg = c.fill })
	for name, val in pairs(hl_defs) do
		vim.api.nvim_set_hl(0, "StatusLine" .. name, val)
	end
end

local function hl(name, text)
	return "%#StatusLine" .. name .. "#" .. text .. "%*"
end

local function escape(s)
	return (s:gsub("%%", "%%%%"))
end

-- ============================================================================
-- Cached state (updated via autocmds, never computed in render)
-- ============================================================================
local cache = { git = "", rdev_hl = "", rdev = "", pair = "" }

--- Directory of the current file buffer, else the cwd (resolved).
local function current_dir()
	local name = vim.api.nvim_buf_get_name(0)
	local dir = (name ~= "" and vim.bo.buftype == "") and vim.fs.dirname(name) or nil
	if not (dir and vim.uv.fs_stat(dir)) then
		dir = vim.fn.getcwd()
	end
	return vim.uv.fs_realpath(dir) or dir
end

local function update_git_branch(dir)
	vim.fn.jobstart({ "git", "-C", dir, "rev-parse", "--abbrev-ref", "HEAD" }, {
		stdout_buffered = true,
		on_stdout = function(_, data)
			cache.git = escape(data and data[1] or "")
		end,
		on_exit = function(_, code)
			if code ~= 0 then
				cache.git = ""
			end
			vim.schedule(vim.cmd.redrawstatus)
		end,
	})
end

-- Categories not listed here use RdevSyncError.
local rdev_hl = {
	healthy = "RdevSyncHealthy",
	syncing = "RdevSyncWarn",
	connecting = "RdevSyncWarn",
}

-- rdev-info reports per-file problems (for example, a log the rdev appends to
-- during transfer) as "error". Show them as the sync state while two-way sync
-- stays connected, because the rest of the workspace keeps synchronizing.
local function display_category(result)
	local active = result.category == "error"
		and result.localConnected == true
		and result.remoteConnected == true
		and result.paused == false
		and type(result.mode) == "string"
		and vim.startswith(result.mode, "two-way-")
	if not active then
		return result.category or "error"
	end
	return result.status == "watching" and "healthy" or "syncing"
end

local function set_rdev_status(category, name)
	local group = rdev_hl[category] or "RdevSyncError"
	local text = category == "missing" and "" or (escape(name ~= "" and name or "sync error") .. " ")
	if cache.rdev_hl ~= group or cache.rdev ~= text then
		cache.rdev_hl, cache.rdev = group, text
		vim.cmd.redrawstatus()
	end
end

-- One job at a time; if the path changes while a job runs, rerun on exit.
local rdev_job, rdev_path
local stopping = false

local pair_job, pair_error

local function update_pair_status()
	if pair_job or not vim.env.TMUX or not vim.env.TMUX_PANE then
		return
	end
	local output, errors = {}, {}
	local function failed(message)
		if not pair_error then
			vim.notify(message, vim.log.levels.WARN)
		end
		pair_error = true
	end
	pair_job = vim.fn.jobstart({
		"tmux",
		"list-panes",
		"-s",
		"-t",
		vim.env.TMUX_PANE,
		"-F",
		"#{pane_id} #{window_id} #{window_index} #{pane_active} #{@paired-window}",
	}, {
		stdout_buffered = true,
		stderr_buffered = true,
		on_stdout = function(_, data)
			output = data or {}
		end,
		on_stderr = function(_, data)
			errors = data or {}
		end,
		on_exit = function(_, code)
			vim.schedule(function()
				pair_job = nil
				if stopping then
					return
				end
				local text = ""
				if code == 0 then
					pair_error = nil
					local source, windows = nil, {}
					for _, line in ipairs(output) do
						local pane, window, position, active, partner =
							line:match("^(%S+) (%S+) (%d+) ([01]) ?(%S*)$")
						if pane == vim.env.TMUX_PANE then
							source = window
						end
						if active == "1" then
							windows[window] = { position = position, partner = partner }
						end
					end
					local current = source and windows[source]
					local target = current and windows[current.partner]
					if target and current.partner ~= source and target.partner == source then
						text = target.position
					end
				else
					failed("Could not read the tmux window pair: " .. table.concat(errors, "\n"))
				end
				if cache.pair ~= text then
					cache.pair = text
					vim.cmd.redrawstatus()
				end
			end)
		end,
	})
	if pair_job <= 0 then
		pair_job = nil
		failed("Could not start tmux to read the window pair.")
	end
end

local function start_rdev_job(path)
	local output = {}
	rdev_job = vim.fn.jobstart({ "rdev-info", "--sync-status", "--path", path }, {
		stdout_buffered = true,
		on_stdout = function(_, data)
			output = data or {}
		end,
		on_exit = function(_, code)
			vim.schedule(function()
				rdev_job = nil
				if stopping then
					return
				end
				if rdev_path ~= path then
					return start_rdev_job(rdev_path)
				end
				local ok, result = pcall(vim.json.decode, table.concat(output, "\n"))
				if code == 0 and ok and type(result) == "table" then
					set_rdev_status(display_category(result), result.shortName or "")
				else
					set_rdev_status("error", "")
				end
			end)
		end,
	})
	if rdev_job <= 0 then
		rdev_job = nil
		set_rdev_status("error", "")
	end
end

local function update_rdev_status(dir)
	rdev_path = dir or current_dir()
	if not rdev_job then
		start_rdev_job(rdev_path)
	end
end

local function update()
	local dir = current_dir()
	update_git_branch(dir)
	update_rdev_status(dir)
	update_pair_status()
end

-- ============================================================================
-- Autocmds
-- ============================================================================
local group = vim.api.nvim_create_augroup("statusline_cache", { clear = true })
local function au(events, cb, opts)
	vim.api.nvim_create_autocmd(events, vim.tbl_extend("force", { group = group, callback = cb }, opts or {}))
end

-- Start the jobs after the first screen. Two jobs started during startup can
-- make the first screen wait 20-40 ms.
au({ "BufEnter", "FocusGained", "DirChanged" }, function()
	if vim.v.vim_did_enter == 1 then
		update()
	end
end)
au({ "RecordingEnter", "RecordingLeave" }, function()
	vim.cmd.redrawstatus()
end)
au("ColorScheme", setup_highlights)

local timer = vim.uv.new_timer()
au("UIEnter", function()
	vim.schedule(update)
	timer:start(5000, 5000, vim.schedule_wrap(function()
		update_rdev_status()
		update_pair_status()
	end))
end, { once = true })

au("VimLeavePre", function()
	stopping = true
	if rdev_job then
		vim.fn.jobstop(rdev_job)
	end
	if pair_job then
		vim.fn.jobstop(pair_job)
	end
	timer:close()
end)

-- ============================================================================
-- Render (pure string concat, minimal API calls)
-- ============================================================================
function M.render()
	local mode = vim.api.nvim_get_mode().mode
	local m = modes[mode] or modes[mode:sub(1, 2)] or modes[mode:sub(1, 1)] or { mode, "Mode" }

	local s = hl(m[2], " " .. m[1] .. " ")

	local reg = vim.fn.reg_recording()
	if reg ~= "" then
		s = s .. hl("Macro", " REC @" .. reg .. " ")
	end

	if vim.v.hlsearch == 1 then
		local ok, sc = pcall(vim.fn.searchcount, { maxcount = 999 })
		if ok and (sc.total or 0) > 0 then
			s = s .. hl("Search", " \u{f002} " .. sc.current .. "/" .. sc.total .. " ")
		end
	end

	if cache.git ~= "" then
		s = s .. hl("GitIcon", " \u{e725} ") .. hl("Git", cache.git .. " ")
	end

	s = s .. "%="

	if cache.rdev ~= "" then
		s = s .. hl(cache.rdev_hl, " 󰍹 ")
		if cache.pair ~= "" then
			s = s .. hl("RdevPair", cache.pair .. " ")
		end
		s = s .. hl(cache.rdev_hl, cache.rdev)
	end

	local cur, total = vim.fn.line("."), vim.fn.line("$")
	local pct = cur == 1 and "Top" or cur == total and "Bot" or (math.floor(cur / total * 100) .. "%%")

	return s
		.. hl("PosIcon", " \u{f0c9} ")
		.. hl("PosLine", "%l")
		.. hl("PosSep", ":")
		.. hl("PosCol", "%c")
		.. hl("PosSep", " \u{f01e8} ")
		.. hl("PosPct", pct .. " ")
end

-- ============================================================================
-- Init
-- ============================================================================
setup_highlights()
vim.o.laststatus = 3
vim.o.statusline = "%!v:lua.require('statusline').render()"

return M

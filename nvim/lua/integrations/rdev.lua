local M = {}
local job, latest

-- A per-file error does not stop an active two-way sync.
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

function M.refresh(dir, receive)
	latest = dir
	if job then
		return
	end
	local command = { "rdev-info", "--sync-status", "--path", dir }
	local ok, handle = pcall(vim.system, command, { text = true }, vim.schedule_wrap(function(result)
		if not job then
			return
		end
		job = nil
		if latest ~= dir then
			return M.refresh(latest, receive)
		end
		local decoded, sync = pcall(vim.json.decode, result.stdout)
		if result.code == 0 and decoded and type(sync) == "table" then
			receive(display_category(sync), sync.shortName or "")
		else
			receive("error", "")
		end
	end))
	if ok then
		job = handle
	else
		receive("error", "")
	end
end

function M.stop()
	if job then
		job:kill(15)
		job = nil
	end
end

return M

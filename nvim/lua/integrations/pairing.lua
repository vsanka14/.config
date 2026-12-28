local M = {}
local job, warned

function M.refresh(receive)
	if job or not vim.env.TMUX or not vim.env.TMUX_PANE then
		return
	end
	local command = { "/bin/bash", vim.fn.expand("~/.config/tmux/scripts/pair-window.sh"), "status", vim.env.TMUX_PANE }
	job = vim.system(command, { text = true }, vim.schedule_wrap(function(result)
		if not job then
			return
		end
		job = nil
		if result.code ~= 0 and not warned then
			vim.notify("Could not read the tmux window pair: " .. vim.trim(result.stderr), vim.log.levels.WARN)
		end
		warned = result.code ~= 0
		receive(result.code == 0 and vim.trim(result.stdout) or "")
	end))
end

function M.stop()
	if job then
		job:kill(15)
		job = nil
	end
end

return M

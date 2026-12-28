local M = {}
local job

function M.branch(dir, receive)
	local current
	current = vim.system({ "git", "-C", dir, "rev-parse", "--abbrev-ref", "HEAD" }, { text = true },
		vim.schedule_wrap(function(result)
			if job == current then
				job = nil
				receive(result.code == 0 and vim.trim(result.stdout) or "")
			end
		end))
	job = current
end

function M.stop()
	if job then
		job:kill(15)
		job = nil
	end
end

return M

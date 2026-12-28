local M = {}

local function run(command, stdin)
	local result = vim.system(command, { text = true, stdin = stdin }):wait()
	if result.code ~= 0 then
		local message = vim.trim(result.stderr or "")
		return nil, message ~= "" and message or ("Command failed with exit code " .. result.code)
	end
	return vim.trim(result.stdout or "")
end

local function list_copilot_panes()
	if not vim.env.TMUX or not vim.env.TMUX_PANE then
		return nil, "Neovim is not running inside tmux"
	end
	local radar = vim.fn.expand("~/.config/bin/radar")
	if vim.fn.executable(radar) == 0 then
		return nil, "Radar is not installed"
	end
	local output, err = run({ radar, "list", "--json", "--session-of", vim.env.TMUX_PANE })
	if not output then
		return nil, err
	end

	local ok, panes = pcall(vim.json.decode, output)
	if not ok or not vim.islist(panes) then
		return nil, "Invalid agent list from Radar"
	end
	return panes
end

local function send_to_pane(pane, prompt, complete)
	local buffer_name = "nvim-diff-review-" .. vim.fn.getpid()
	local steps = {
		{ { "tmux", "load-buffer", "-b", buffer_name, "-" }, "Could not load the review prompt: ", prompt },
		{ { "tmux", "paste-buffer", "-d", "-b", buffer_name, "-t", pane }, "Could not paste into Copilot: " },
		{ { "tmux", "send-keys", "-t", pane, "Enter" }, "Review prompt was pasted but not sent: " },
	}
	for _, step in ipairs(steps) do
		local _, err = run(step[1], step[3])
		if err then
			return complete(step[2] .. err, vim.log.levels.ERROR)
		end
	end
	complete()
end

function M.send(prompt, complete)
	local panes, err = list_copilot_panes()
	if not panes then
		complete("Could not find Copilot: " .. err, vim.log.levels.ERROR)
		return
	elseif #panes == 0 then
		complete("No Copilot CLI pane found in this tmux session", vim.log.levels.WARN)
		return
	end

	local function deliver(agent)
		if agent then
			send_to_pane(agent.pane, prompt, complete)
		end
	end
	if #panes == 1 then
		deliver(panes[1])
		return
	end
	vim.ui.select(panes, {
		prompt = "Send review comments to Copilot pane:",
		format_item = function(agent)
			return string.format("%s  %s  %s", agent.pane, agent.path, agent.title)
		end,
	}, deliver)
end

return M

local M = {}

local function notify(msg, level)
	vim.notify(msg, level or vim.log.levels.INFO, { title = "NeetCode" })
end

local function problem_slug()
	local slug = vim.fn.expand("%:t:r")
	return slug:match("^[%w-]+$") and slug or nil
end

local function picker_options()
	local c = require("midnight")
	-- NeetCode sets --border and --height=80%. Let fzf frame the full terminal.
	return table.concat({
		vim.env.FZF_DEFAULT_OPTS or "",
		"--border=rounded --border-label-pos=2 --min-height=" .. vim.o.lines,
		"--no-bold --no-scrollbar --gutter=' ' --pointer=❯ --ellipsis=''",
		("--color=bg:-1,gutter:-1,fg:%s,fg+:%s,bg+:%s"):format(c.text, c.text, c.selection),
		("--color=border:%s,label:%s:bold,separator:%s"):format(c.border, c.popupTitle, c.border),
		("--color=header:%s,info:%s,prompt:%s,pointer:%s"):format(c.subtext, c.detail, c.accent, c.pointer),
		("--color=query:%s,hl:%s:bold,hl+:%s:bold"):format(c.text, c.accent, c.accent),
		"--bind='start:change-prompt( 󰍉  )'",
	}, " ")
end

local function run(dir, args, on_exit, action, keep_open)
	local picker = action == "select"
	local cwd = vim.fn.shellescape(dir)
	local cmd = ("cd %s && export NEETCODE_DIR=%s && "):format(cwd, cwd)
	if picker then
		cmd = cmd .. "export FZF_DEFAULT_OPTS=" .. vim.fn.shellescape(picker_options()) .. " && "
	end
	require("helpers.float-term").open(cmd .. args, {
		border = picker and "none" or "rounded",
		title = not picker and " NeetCode " .. action or nil,
		width = picker and 0.94 or 0.85,
		height = 0.8,
		keep_open = keep_open,
		on_exit = on_exit,
	})
end

local function snapshot(dir)
	local files = {}
	for name, kind in vim.fs.dir(dir) do
		if kind == "file" then
			files[name] = vim.uv.fs_stat(dir .. "/" .. name).mtime.sec
		end
	end
	return files
end

function M.send(sub)
	local slug = problem_slug()
	if not slug then
		return notify("No problem for " .. vim.fn.expand("%:t"), vim.log.levels.WARN)
	end
	vim.cmd("silent update")
	local dir = vim.fn.expand("%:p:h")
	run(dir, ("neetcode %s %s"):format(sub, vim.fn.shellescape(slug)), nil, sub, function()
		return true
	end)
end

local LISTS = { "blind75", "neetcode150", "neetcode250", "all" }

function M.select(list)
	local dir = vim.fn.getcwd()
	local before = snapshot(dir)
	local cmd
	if list then
		cmd = "neetcode select --no-open --list " .. vim.fn.shellescape(list)
	else
		-- One shell command, so a single float covers both pickers.
		cmd = ("l=$(printf '%%s\\n' %s | fzf --border-label='  NeetCode lists ' --layout=reverse) && [ -n \"$l\" ] && neetcode select --no-open --list \"$l\""):format(
			table.concat(LISTS, " ")
		)
	end
	run(
		dir,
		cmd,
		function()
			local after = snapshot(dir)
			local best, best_t
			for name, t in pairs(after) do
				if before[name] == nil or t > before[name] then
					if not best_t or t > best_t then
						best, best_t = name, t
					end
				end
			end
			if not best then
				return notify("No new solution file found in " .. dir, vim.log.levels.WARN)
			end
			vim.cmd.edit(vim.fn.fnameescape(dir .. "/" .. best))
			if before[best] == nil then
				vim.cmd("silent write")
			end
		end,
		"select",
		function(code)
			return code ~= 0
		end
	)
end

function M.open_neetcode()
	local slug = problem_slug()
	if not slug then
		return notify("Invalid problem file name: " .. vim.fn.expand("%:t"), vim.log.levels.WARN)
	end
	vim.ui.open(("https://neetcode.io/problems/%s/question"):format(slug))
end

return M

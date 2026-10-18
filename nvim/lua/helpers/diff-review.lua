local M = {}
local namespace = vim.api.nvim_create_namespace("diff_review")
local comments = {}

local function trim(value)
	return (value:gsub("^%s+", ""):gsub("%s+$", ""))
end

local function notify(message, level)
	vim.notify(message, level or vim.log.levels.INFO, { title = "Diff review" })
end

-- Identify the pane by window and file name, because CodeDiff updates its
-- buffer numbers only after the diff renders.
local function get_context(win)
	local lifecycle = package.loaded["codediff.ui.lifecycle"]
	local session = lifecycle
		and vim.api.nvim_win_is_valid(win)
		and lifecycle.get_session(vim.api.nvim_win_get_tabpage(win))
	if not session then
		return nil, "Not in a CodeDiff buffer"
	end
	local side = win == session.modified_win and "new"
		or win == session.original_win and session.layout ~= "inline" and "old"
	if not side then
		return nil, "Comments are only supported in CodeDiff's old and new panes"
	end

	local ref = side == "new" and session.modified or session.original
	local bufnr = vim.api.nvim_win_get_buf(win)
	local name = vim.api.nvim_buf_get_name(bufnr)
	local _, _, path = require("codediff.core.virtual_file").parse_url(name)
	path = path or require("codediff.core.path").make_ref(name, session.git_root).relative
	if not session.git_root or ref.relative == "" or path ~= ref.relative then
		return nil, "Select a file in CodeDiff before adding a comment"
	end

	return {
		bufnr = bufnr,
		git_root = session.git_root,
		path = path,
		file_key = session.modified.relative ~= "" and session.modified.relative or path,
		side = side,
	}
end

local function matches(comment, context)
	return comment.git_root == context.git_root and comment.path == context.path and comment.side == context.side
end

local function refresh_sidebars()
	local lifecycle = require("codediff.ui.lifecycle")
	for _, tabpage in ipairs(vim.api.nvim_list_tabpages()) do
		local panel = lifecycle.get_panel_view(tabpage)
		if panel and panel.tree then
			panel.tree:render()
		end
	end
end

function M.review_count(path)
	return #vim.tbl_filter(function(comment)
		return comment.file_key == path
	end, comments)
end

local function wrap_text(text, width)
	local lines = {}
	for raw_line in (text .. "\n"):gmatch("(.-)\n") do
		local line = ""
		for word in raw_line:gmatch("%S+") do
			local candidate = line == "" and word or (line .. " " .. word)
			if line ~= "" and vim.fn.strdisplaywidth(candidate) > width then
				table.insert(lines, line)
				line = word
			else
				line = candidate
			end
		end
		table.insert(lines, line)
	end
	return lines
end

local function comment_box(text)
	local lines = wrap_text(text, 60)
	local width = 0
	for _, line in ipairs(lines) do
		width = math.max(width, vim.fn.strdisplaywidth(line))
	end
	local box = { { { "  ╭" .. string.rep("─", width + 2) .. "╮", "DiffReviewComment" } } }
	for _, line in ipairs(lines) do
		local padding = string.rep(" ", width - vim.fn.strdisplaywidth(line))
		table.insert(box, { { "  │ " .. line .. padding .. " │", "DiffReviewComment" } })
	end
	table.insert(box, { { "  ╰" .. string.rep("─", width + 2) .. "╯", "DiffReviewComment" } })
	return box
end

local function render(win)
	local context = get_context(win)
	if not context then
		return
	end
	local bufnr = context.bufnr
	vim.api.nvim_buf_clear_namespace(bufnr, namespace, 0, -1)
	local line_count = vim.api.nvim_buf_line_count(bufnr)
	for _, comment in ipairs(comments) do
		if matches(comment, context) and comment.line <= line_count then
			vim.api.nvim_buf_set_extmark(bufnr, namespace, math.min(comment.line_end, line_count) - 1, 0, {
				sign_text = "",
				sign_hl_group = "DiagnosticSignInfo",
				virt_lines = comment_box(comment.text),
			})
		end
	end
end

local function render_all()
	for _, win in ipairs(vim.api.nvim_list_wins()) do
		render(win)
	end
end

local function update()
	render_all()
	refresh_sidebars()
end

local function edit_comment(default, on_submit)
	local width = math.max(1, math.min(80, vim.o.columns - 8))
	local height = math.max(1, math.min(10, vim.o.lines - 8))
	local buf = vim.api.nvim_create_buf(false, true)
	local win = vim.api.nvim_open_win(buf, true, {
		relative = "editor",
		width = width,
		height = height,
		col = math.floor((vim.o.columns - width) / 2),
		row = math.floor((vim.o.lines - height) / 2),
		style = "minimal",
		border = "rounded",
		title = " Review comment ",
		title_pos = "center",
	})
	vim.bo[buf].bufhidden = "wipe"
	vim.bo[buf].filetype = "markdown"
	vim.wo[win].wrap = true
	vim.wo[win].linebreak = true
	if default then
		vim.api.nvim_buf_set_lines(buf, 0, -1, false, vim.split(default, "\n", { plain = true }))
	end

	local function close()
		pcall(vim.api.nvim_win_close, win, true)
	end
	local function submit()
		local text = trim(table.concat(vim.api.nvim_buf_get_lines(buf, 0, -1, false), "\n"))
		if text ~= "" then
			close()
			on_submit(text)
		end
	end

	vim.keymap.set({ "n", "i" }, "<C-s>", submit, { buffer = buf, desc = "Save review comment" })
	vim.keymap.set("n", "q", close, { buffer = buf, desc = "Cancel review comment" })
	vim.keymap.set("n", "<Esc>", close, { buffer = buf, desc = "Cancel review comment" })
	if default then
		vim.cmd("normal! G$")
		vim.cmd.startinsert({ bang = true })
	else
		vim.cmd.startinsert()
	end
end

local function current_context()
	local context, err = get_context(vim.api.nvim_get_current_win())
	if not context then
		notify(err, vim.log.levels.WARN)
	end
	return context
end

function M.add(use_visual_range)
	local context = current_context()
	if not context then
		return
	end
	local cursor = vim.api.nvim_win_get_cursor(0)[1]
	local first = use_visual_range and vim.fn.line("v") or cursor
	local line, line_end = math.min(first, cursor), math.max(first, cursor)
	local source = vim.api.nvim_buf_get_lines(context.bufnr, line - 1, line_end, false)
	edit_comment(nil, function(text)
		table.insert(comments, {
			git_root = context.git_root,
			path = context.path,
			file_key = context.file_key,
			side = context.side,
			line = line,
			line_end = line_end,
			source = source,
			text = text,
		})
		update()
	end)
end

local function comment_at_cursor()
	local context = current_context()
	if not context then
		return
	end
	local line = vim.api.nvim_win_get_cursor(0)[1]
	for index = #comments, 1, -1 do
		local comment = comments[index]
		if matches(comment, context) and line >= comment.line and line <= comment.line_end then
			return comment, index
		end
	end
	notify("No review comment at the cursor", vim.log.levels.WARN)
end

local function jump_to_comment(direction)
	local context = current_context()
	if not context then
		return
	end
	local lines = {}
	for _, comment in ipairs(comments) do
		if matches(comment, context) then
			table.insert(lines, comment.line)
		end
	end
	if #lines == 0 then
		notify("No review comments in this diff pane", vim.log.levels.WARN)
		return
	end
	table.sort(lines)

	local current = vim.api.nvim_win_get_cursor(0)[1]
	local target = direction > 0 and lines[1] or lines[#lines]
	for index = direction > 0 and 1 or #lines, direction > 0 and #lines or 1, direction do
		if direction * (lines[index] - current) > 0 then
			target = lines[index]
			break
		end
	end
	vim.api.nvim_win_set_cursor(0, { target, 0 })
	vim.cmd("normal! zz")
end

function M.delete_at_cursor()
	local _, index = comment_at_cursor()
	if index then
		table.remove(comments, index)
		update()
		notify("Comment deleted")
	end
end

function M.edit_at_cursor()
	local comment = comment_at_cursor()
	if comment then
		edit_comment(comment.text, function(text)
			comment.text = text
			render_all()
		end)
	end
end

local function clear_root(git_root)
	comments = vim.tbl_filter(function(comment)
		return comment.git_root ~= git_root
	end, comments)
	update()
end

function M.clear()
	local context = current_context()
	if context then
		clear_root(context.git_root)
		notify("Review comments cleared")
	end
end

local function run(command, stdin)
	local result = vim.system(command, { text = true, stdin = stdin }):wait()
	if result.code ~= 0 then
		local message = trim(result.stderr or "")
		return nil, message ~= "" and message or ("Command failed with exit code " .. result.code)
	end
	return trim(result.stdout or "")
end

local function list_copilot_panes()
	if not vim.env.TMUX or not vim.env.TMUX_PANE then
		return nil, "Neovim is not running inside tmux"
	end
	local output, err = run({
		"tmux",
		"list-panes",
		"-s",
		"-t",
		vim.env.TMUX_PANE,
		"-F",
		"#{pane_id}\t#{pane_current_command}\t#{pane_title}\t#{pane_current_path}",
	})
	if not output then
		return nil, err
	end

	local panes = {}
	for _, row in ipairs(vim.split(output, "\n", { trimempty = true })) do
		local id, command, title, path = unpack(vim.split(row, "\t", { plain = true }))
		local identity = ((command or "") .. " " .. (title or "")):lower()
		if id ~= vim.env.TMUX_PANE and identity:find("copilot", 1, true) then
			table.insert(panes, { id = id, command = command, title = title, path = path })
		end
	end
	return panes
end

local function build_prompt(root_comments, introduction)
	table.sort(root_comments, function(left, right)
		if left.path ~= right.path then
			return left.path < right.path
		elseif left.side ~= right.side then
			return left.side < right.side
		end
		return left.line < right.line
	end)

	local lines = vim.list_extend({}, introduction)
	table.insert(lines, "")
	for index, comment in ipairs(root_comments) do
		local line_range = comment.line == comment.line_end and tostring(comment.line)
			or (comment.line .. "-" .. comment.line_end)
		if comment.side == "old" then
			line_range = "~" .. line_range
		end
		table.insert(lines, string.format("%d. %s:%s [%s side]", index, comment.path, line_range, comment.side))
		table.insert(lines, "   Comment: " .. comment.text)
		table.insert(lines, "   Code:")
		for _, source_line in ipairs(comment.source) do
			table.insert(lines, "     " .. source_line)
		end
		table.insert(lines, "")
	end
	return table.concat(lines, "\n")
end

local prompts = {
	fix = {
		"Please address the following review comments in the current working tree.",
		"Inspect the diff, implement the requested changes, and preserve unrelated work.",
	},
	pr_review = {
		"Help me review a teammate's pull request that is checked out in the current working tree.",
		"Treat the comments below as draft review feedback: inspect the diff and relevant context, then help me discuss, validate, and refine each comment.",
		"Do not modify the working tree or post comments to GitHub unless I explicitly ask you to.",
		"When useful, retrieve the pull request's existing review discussion, including author replies. If I ask you to post comments, preserve each comment's file and line context.",
	},
}

local function send_to_pane(pane, prompt, git_root, count)
	local buffer_name = "nvim-diff-review-" .. vim.fn.getpid()
	local steps = {
		{ { "tmux", "load-buffer", "-b", buffer_name, "-" }, "Could not load the review prompt: ", prompt },
		{ { "tmux", "paste-buffer", "-d", "-b", buffer_name, "-t", pane.id }, "Could not paste into Copilot: " },
		{ { "tmux", "send-keys", "-t", pane.id, "Enter" }, "Review prompt was pasted but not sent: " },
	}
	for _, step in ipairs(steps) do
		local _, err = run(step[1], step[3])
		if err then
			notify(step[2] .. err, vim.log.levels.ERROR)
			return
		end
	end
	clear_root(git_root)
	notify(string.format("%d review comment%s sent to Copilot", count, count == 1 and "" or "s"))
end

local function send(introduction)
	local context = current_context()
	if not context then
		return
	end
	local root_comments = vim.tbl_filter(function(comment)
		return comment.git_root == context.git_root
	end, comments)
	if #root_comments == 0 then
		notify("No review comments to send", vim.log.levels.WARN)
		return
	end

	local panes, err = list_copilot_panes()
	if not panes then
		notify("Could not find Copilot: " .. err, vim.log.levels.ERROR)
		return
	elseif #panes == 0 then
		notify("No Copilot CLI pane found in this tmux session", vim.log.levels.WARN)
		return
	end

	local prompt = build_prompt(root_comments, introduction)
	local function deliver(pane)
		if pane then
			send_to_pane(pane, prompt, context.git_root, #root_comments)
		end
	end
	if #panes == 1 then
		deliver(panes[1])
		return
	end
	vim.ui.select(panes, {
		prompt = "Send review comments to Copilot pane:",
		format_item = function(pane)
			return string.format("%s  %s  %s", pane.id, pane.path or "", pane.title or pane.command or "")
		end,
	}, deliver)
end

function M.send()
	send(prompts.fix)
end

function M.send_pr_review()
	send(prompts.pr_review)
end

local mappings = {
	{ "n", "<leader>gc", function() M.add(false) end, "Add diff review comment" },
	{ "x", "<leader>gc", function() M.add(true) end, "Add diff review comment" },
	{ "n", "<leader>ge", M.edit_at_cursor, "Edit diff review comment" },
	{ "n", "<leader>gD", M.delete_at_cursor, "Delete diff review comment" },
	{ "n", "<leader>gs", M.send, "Send review comments to Copilot" },
	{ "n", "<leader>gr", M.send_pr_review, "Review teammate PR with Copilot" },
	{ "n", "<leader>gC", M.clear, "Clear diff review comments" },
	{ "n", "]r", function() jump_to_comment(1) end, "Next diff review comment" },
	{ "n", "[r", function() jump_to_comment(-1) end, "Previous diff review comment" },
}

local function attach(win)
	local context = get_context(win)
	if not context then
		return
	end
	if not vim.b[context.bufnr].diff_review_attached then
		vim.b[context.bufnr].diff_review_attached = true
		for _, map in ipairs(mappings) do
			vim.keymap.set(map[1], map[2], map[3], { buffer = context.bufnr, desc = map[4] })
		end
	end
	render(win)
end

local function setup_highlights()
	vim.api.nvim_set_hl(0, "DiffReviewComment", { default = true, link = "DiagnosticInfo" })
	vim.api.nvim_set_hl(0, "DiffReviewSidebarBadge", { default = true, link = "DiagnosticInfo" })
end

function M.setup()
	setup_highlights()
	local group = vim.api.nvim_create_augroup("diff_review", { clear = true })
	vim.api.nvim_create_autocmd("ColorScheme", { group = group, callback = setup_highlights })
	-- CodeDiff shows real files directly and fills virtual (git revision) buffers later.
	vim.api.nvim_create_autocmd("BufWinEnter", {
		group = group,
		callback = function()
			local win = vim.api.nvim_get_current_win()
			vim.schedule(function()
				attach(win)
			end)
		end,
	})
	vim.api.nvim_create_autocmd("User", {
		group = group,
		pattern = "CodeDiffVirtualFileLoaded",
		callback = function(args)
			for _, win in ipairs(vim.fn.win_findbuf(args.data.buf)) do
				attach(win)
			end
		end,
	})
end

return M

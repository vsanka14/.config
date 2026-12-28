local M = {}

local view = require("helpers.diff-review.view")
local comments = {}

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

function M.review_count(path)
	return #vim.tbl_filter(function(comment)
		return comment.file_key == path
	end, comments)
end

local function render(context)
	view.render(context, vim.tbl_filter(function(comment)
		return matches(comment, context)
	end, comments))
end

local function render_all()
	for _, win in ipairs(vim.api.nvim_list_wins()) do
		local context = get_context(win)
		if context then
			render(context)
		end
	end
end

local function update()
	render_all()
	view.refresh_sidebars()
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
	view.edit(nil, function(text)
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
		view.edit(comment.text, function(text)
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

local function send(mode)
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
	local prompt = require("helpers.diff-review.prompt").build(root_comments, mode)
	require("helpers.diff-review.delivery").send(prompt, function(err, level)
		if err then
			notify(err, level)
			return
		end
		clear_root(context.git_root)
		local count = #root_comments
		notify(string.format("%d review comment%s sent to Copilot", count, count == 1 and "" or "s"))
	end)
end

function M.send()
	send("fix")
end

function M.send_pr_review()
	send("pr_review")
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
	render(context)
end

function M.setup()
	view.setup_highlights()
	local group = vim.api.nvim_create_augroup("diff_review", { clear = true })
	vim.api.nvim_create_autocmd("ColorScheme", { group = group, callback = view.setup_highlights })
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

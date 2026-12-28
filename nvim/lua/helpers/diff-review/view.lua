local M = {}

local namespace = vim.api.nvim_create_namespace("diff_review")

function M.refresh_sidebars()
	local lifecycle = require("codediff.ui.lifecycle")
	for _, tabpage in ipairs(vim.api.nvim_list_tabpages()) do
		local panel = lifecycle.get_panel_view(tabpage)
		if panel and panel.tree then
			panel.tree:render()
		end
	end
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

function M.render(context, comments)
	local bufnr = context.bufnr
	vim.api.nvim_buf_clear_namespace(bufnr, namespace, 0, -1)
	local line_count = vim.api.nvim_buf_line_count(bufnr)
	for _, comment in ipairs(comments) do
		if comment.line <= line_count then
			vim.api.nvim_buf_set_extmark(bufnr, namespace, math.min(comment.line_end, line_count) - 1, 0, {
				sign_text = "",
				sign_hl_group = "DiagnosticSignInfo",
				virt_lines = comment_box(comment.text),
			})
		end
	end
end

function M.edit(default, on_submit)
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
		local text = vim.trim(table.concat(vim.api.nvim_buf_get_lines(buf, 0, -1, false), "\n"))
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

function M.setup_highlights()
	vim.api.nvim_set_hl(0, "DiffReviewComment", { default = true, link = "DiagnosticInfo" })
	vim.api.nvim_set_hl(0, "DiffReviewSidebarBadge", { default = true, link = "DiagnosticInfo" })
end

return M

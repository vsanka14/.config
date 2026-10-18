local M = {}

--- Toggle the checkbox on the current line between [ ] and [x], or insert a
--- new checkbox (on a blank line, or below the current line) and start insert.
function M.toggle_or_insert_checkbox()
	local line = vim.api.nvim_get_current_line()
	if line:match("%[ %]") then
		return vim.api.nvim_set_current_line((line:gsub("%[ %]", "[x]", 1)))
	elseif line:match("%[[xX]%]") then
		return vim.api.nvim_set_current_line((line:gsub("%[[xX]%]", "[ ]", 1)))
	end

	local indent = line:match("^%s*")
	if indent == line then
		vim.api.nvim_set_current_line(indent .. "- [ ] ")
	else
		local row = vim.api.nvim_win_get_cursor(0)[1]
		vim.api.nvim_buf_set_lines(0, row, row, false, { indent .. "- [ ] " })
		vim.api.nvim_win_set_cursor(0, { row + 1, 6 + #indent })
	end
	vim.cmd("startinsert!")
end

return M

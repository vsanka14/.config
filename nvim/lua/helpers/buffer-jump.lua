local M = {}

function M.jump()
	local function buf_name(buf)
		local name = vim.fs.basename(vim.api.nvim_buf_get_name(buf))
		return name ~= "" and name or "[No Name]"
	end

	local bufs = vim.tbl_filter(function(buf)
		return vim.bo[buf].buflisted
	end, vim.api.nvim_list_bufs())
	if #bufs == 0 then
		return
	end

	-- Hint = first unused letter of the filename, else the first unused letter.
	local used, hints = {}, {}
	local alphabet = "abcdefghijklmnopqrstuvwxyz"
	for _, buf in ipairs(bufs) do
		for c in (buf_name(buf):lower() .. alphabet):gmatch("%l") do
			if not used[c] then
				used[c], hints[buf] = true, c
				break
			end
		end
	end

	-- Create bold highlight groups for hints
	local buf_hl = vim.api.nvim_get_hl(0, { name = "TabLineBuf", link = false })
	local buf_sel_hl = vim.api.nvim_get_hl(0, { name = "TabLineBufSel", link = false })
	vim.api.nvim_set_hl(0, "BufferJumpHint", { fg = buf_hl.fg, bg = buf_hl.bg, bold = true })
	vim.api.nvim_set_hl(0, "BufferJumpHintSel", { fg = buf_sel_hl.fg, bg = buf_sel_hl.bg, bold = true })

	-- Build tabline string
	local parts = {}
	local current = vim.api.nvim_get_current_buf()
	for _, buf in ipairs(bufs) do
		local name = buf_name(buf)
		local h = hints[buf] or "?"
		local is_current = buf == current
		local hint_hl = is_current and "%#BufferJumpHintSel#" or "%#BufferJumpHint#"
		local text_hl = is_current and "%#TabLineBufSel#" or "%#TabLineBuf#"
		table.insert(parts, hint_hl .. " [" .. h .. "] " .. text_hl .. name .. " ")
	end
	local saved_tabline = vim.o.tabline
	vim.o.tabline = require("helpers.zen").tabline(table.concat(parts))
	vim.cmd("redrawtabline")

	-- Wait for keypress
	local ok, char = pcall(vim.fn.getcharstr)
	vim.o.tabline = saved_tabline
	vim.cmd("redrawtabline")

	if not ok then
		return
	end

	-- Find matching buffer
	for _, buf in ipairs(bufs) do
		if hints[buf] == char:lower() then
			vim.api.nvim_set_current_buf(buf)
			return
		end
	end
end

return M

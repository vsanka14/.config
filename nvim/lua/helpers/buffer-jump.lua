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

	-- Build tabline string
	local parts = {}
	local current = vim.api.nvim_get_current_buf()
	for _, buf in ipairs(bufs) do
		local name = buf_name(buf):gsub("%%", "%%%%")
		local h = hints[buf] or "?"
		local group = buf == current and "BufferJumpHintSel" or "BufferJumpHint"
		local edge = "%#" .. group .. "Edge#"
		-- Half blocks center a one-cell letter on a two-cell keycap.
		local keycap = edge .. "▐%#" .. group .. "#" .. h .. edge .. "▌"
		table.insert(parts, keycap .. "%#TabLineBuf# " .. name .. "  ")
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

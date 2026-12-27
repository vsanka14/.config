local M = {}
local zen = require("helpers.zen")

local sel_bg = "#1c253c"
local fill_bg = "#050505"
local hint_fg = "#1a1b26"
local hint_bg = "#7aa2f7"
local hint_sel_bg = "#bb9af7"

-- Keep the MAX_BUFFERS most-recently-used saved files, plus every unsaved file;
-- unlist the rest so the tabline stays short. Unlisted buffers stay in memory
-- and reopen with :e / :b. Recency uses Neovim's own `lastused` timestamp, with
-- the current buffer pinned newest (it isn't stamped until you leave it).
local MAX_BUFFERS = 4

local function prune()
	local current = vim.api.nvim_get_current_buf()
	local files = vim.tbl_filter(function(info)
		return vim.bo[info.bufnr].buftype == ""
	end, vim.fn.getbufinfo({ buflisted = 1 }))

	table.sort(files, function(a, b)
		if a.bufnr == current or b.bufnr == current then
			return a.bufnr == current
		end
		if a.lastused ~= b.lastused then
			return a.lastused > b.lastused
		end
		return a.bufnr > b.bufnr
	end)

	local kept = 0
	for _, info in ipairs(files) do
		if info.changed ~= 1 then
			kept = kept + 1
			if kept > MAX_BUFFERS then
				vim.bo[info.bufnr].buflisted = false
			end
		end
	end
end

local hl_defs = {
	TabLineBuf = { fg = "#737aa2", bg = fill_bg },
	TabLineBufSel = { fg = "#a4daff", bg = sel_bg },
	TabLineMod = { fg = "#e0af68", bg = fill_bg },
	TabLineModSel = { fg = "#e0af68", bg = sel_bg },
	TabLineFill = { bg = fill_bg },
	BufferJumpHint = { fg = hint_fg, bg = hint_bg, bold = true },
	BufferJumpHintEdge = { fg = hint_bg, bg = fill_bg },
	BufferJumpHintSel = { fg = hint_fg, bg = hint_sel_bg, bold = true },
	BufferJumpHintSelEdge = { fg = hint_sel_bg, bg = fill_bg },
}

-- Selected-buffer icon groups (icon color on sel_bg), created on demand.
-- Inactive icons use TabLineBuf so they are dimmed like the inactive text.
local sel_icon_hl = {}

local function setup_highlights()
	sel_icon_hl = {}
	for name, val in pairs(hl_defs) do
		vim.api.nvim_set_hl(0, name, val)
	end
end

local function icon_hl(base)
	local name = sel_icon_hl[base]
	if not name then
		name = base .. "_TabSel"
		local fg = vim.api.nvim_get_hl(0, { name = base, link = false }).fg
		vim.api.nvim_set_hl(0, name, { fg = fg, bg = sel_bg })
		sel_icon_hl[base] = name
	end
	return name
end

function M.render()
	local bufs = vim.tbl_filter(function(b)
		return vim.bo[b].buflisted and vim.api.nvim_buf_is_loaded(b)
	end, vim.api.nvim_list_bufs())

	if #bufs == 0 then
		return ""
	end

	local has_mini, MiniIcons = pcall(require, "mini.icons")
	local current = vim.api.nvim_get_current_buf()
	local parts = {}

	for _, buf in ipairs(bufs) do
		local sel = buf == current
		local name = vim.fs.basename(vim.api.nvim_buf_get_name(buf))
		local icon, icon_group = "", "TabLineBuf"
		if name == "" then
			name = "[No Name]"
		elseif has_mini then
			icon, icon_group = MiniIcons.get("file", name)
		end

		parts[#parts + 1] = ("%%%dT%%#%s# %s %%#%s#%s%s %%T"):format(
			buf,
			sel and icon_hl(icon_group) or "TabLineBuf",
			icon,
			sel and "TabLineBufSel" or "TabLineBuf",
			name,
			vim.bo[buf].modified and (sel and "%#TabLineModSel# ⏺" or "%#TabLineMod# ⏺") or ""
		)
	end

	return zen.tabline(table.concat(parts))
end

local group = vim.api.nvim_create_augroup("tabline", { clear = true })
vim.api.nvim_create_autocmd("ColorScheme", { group = group, callback = setup_highlights })
vim.api.nvim_create_autocmd("BufEnter", {
	group = group,
	callback = prune,
	desc = "Unlist stale buffers so the tabline stays short",
})

setup_highlights()
vim.o.showtabline = 2
vim.o.tabline = "%!v:lua.require('tabline').render()"

return M

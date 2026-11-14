-- Ember paths and JS/TS source lookup supplement ctags without a server.
-- The origin goes on the tag stack so <C-t> returns.

local M = {}

local function directory()
	local path = vim.api.nvim_buf_get_name(0)
	return vim.bo.buftype == "" and path ~= "" and vim.fs.dirname(path) or vim.fn.getcwd()
end

-- Definition-like kinds, surfaced first in the picker.
local kind_priority = {
	f = 1,
	c = 2,
	m = 3,
	C = 4,
	v = 5,
	t = 6,
	i = 7,
	g = 8,
	s = 9,
}

local function push_tagstack(tagname)
	local winid = vim.api.nvim_get_current_win()
	local pos = vim.api.nvim_win_get_cursor(0)
	local item = {
		tagname = tagname,
		from = { vim.api.nvim_get_current_buf(), pos[1], pos[2] + 1, 0 },
	}
	vim.fn.settagstack(winid, { items = { item } }, "a")
end

local function jump_to(tag, tagname)
	push_tagstack(tagname)
	-- Cursor API moves skip the jumplist, so same-file jumps need an explicit entry for <C-o>.
	vim.cmd("normal! m'")
	if tag.filename ~= vim.api.nvim_buf_get_name(0) then
		vim.cmd("edit " .. vim.fn.fnameescape(tag.filename))
	end
	local lnum = tonumber(tag.line)
	-- Prefer the source pattern: line numbers can move before tags refresh.
	if type(tag.cmd) == "string" and tag.cmd:sub(1, 1) == "/" then
		local pat = tag.cmd:gsub("^/", ""):gsub("/$", "")
		vim.api.nvim_win_set_cursor(0, { 1, 0 })
		if vim.fn.search(pat, "cw") == 0 then
			vim.notify("Tag location changed; refresh with <Leader>ft", vim.log.levels.WARN)
		end
	elseif lnum then
		vim.api.nvim_win_set_cursor(0, { math.min(lnum, vim.api.nvim_buf_line_count(0)), (tag.col or 1) - 1 })
	end
	vim.cmd("normal! zz")
end

local function pick(name, items, on_choose)
	require("mini.pick").start({
		source = {
			name = name,
			items = items,
			choose = function(item)
				if item then
					vim.schedule(function()
						on_choose(item)
					end)
				end
			end,
		},
	})
end

local function tag_item(tag)
	local code = tag.code
	if not code and type(tag.cmd) == "string" then
		code = tag.cmd:gsub("^/%^?", ""):gsub("%$?/$", ""):gsub("\\/", "/"):gsub("^%s+", "")
	end
	local path = vim.fn.fnamemodify(tag.filename, ":~:.")
	local line = tonumber(tag.line)
	return {
		text = string.format(
			"[%s] %s%s  %s",
			tag.kind or "?",
			path,
			line and (":" .. line) or "",
			code or tag.name or ""
		),
		path = tag.filename,
		lnum = line,
		col = tag.col or 1,
		tag = tag,
	}
end

function M.goto_definition()
	if vim.fn.expand("%:e") == "hbs" then
		local files, token = require("helpers.ember").resolve_component()
		if #files == 1 then
			jump_to({ filename = files[1] }, token)
			return
		elseif #files > 1 then
			local items = {}
			for _, f in ipairs(files) do
				table.insert(items, { text = vim.fn.fnamemodify(f, ":~:."), path = f })
			end
			pick("Component: " .. token, items, function(item)
				jump_to({ filename = item.path }, token)
			end)
			return
		end
	end

	local word = vim.fn.expand("<cword>")
	if word == "" then
		return
	end

	local tags = require("helpers.symbols").definitions(word)
	if #tags == 0 then
		tags = vim.fn.taglist("^" .. vim.fn.escape(word, "\\/.*$^~[]") .. "$")
	end
	if #tags == 0 then
		require("mini.pick").builtin.grep(
			{ pattern = "\\b" .. vim.fn.escape(word, "\\.*+?()[]{}|^$") .. "\\b" },
			{ source = { cwd = directory(), name = "Text matches (no definition): " .. word } }
		)
		return
	end
	if #tags == 1 then
		jump_to(tags[1], word)
		return
	end

	local current, dir = vim.api.nvim_buf_get_name(0), directory()
	local function rank(tag)
		local path = vim.fn.fnamemodify(tag.filename, ":p")
		return path == current and 0 or vim.fs.dirname(path) == dir and 1 or 2
	end
	table.sort(tags, function(a, b)
		if rank(a) ~= rank(b) then
			return rank(a) < rank(b)
		end
		if (kind_priority[a.kind] or 99) ~= (kind_priority[b.kind] or 99) then
			return (kind_priority[a.kind] or 99) < (kind_priority[b.kind] or 99)
		end
		if a.filename ~= b.filename then
			return a.filename < b.filename
		end
		return (tonumber(a.line) or 0) < (tonumber(b.line) or 0)
	end)

	local items = {}
	for _, t in ipairs(tags) do
		table.insert(items, tag_item(t))
	end

	pick("Definitions: " .. word, items, function(item)
		jump_to(item.tag, word)
	end)
end

return M

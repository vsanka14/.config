-- Run from the repository root: nvim --headless -u NONE -l nvim/tests/navigation.lua
vim.opt.runtimepath:prepend(vim.fn.getcwd() .. "/nvim")
vim.opt.runtimepath:append(vim.fn.stdpath("data") .. "/site/pack/core/opt/mini.nvim")
vim.o.hidden = true
vim.g.mapleader = " "

local dir = vim.fn.tempname()
vim.fn.mkdir(dir)
dir = assert(vim.uv.fs_realpath(dir))
local files = {}
local function write(name, lines)
	local path = dir .. "/" .. name
	files[#files + 1] = path
	vim.fn.writefile(lines, path)
	return path
end
local function edit(path, ft)
	vim.cmd.edit(vim.fn.fnameescape(path))
	vim.bo.filetype = ft or "typescript"
end
local function equal(expected, actual)
	assert(vim.deep_equal(expected, actual), vim.inspect({ expected = expected, actual = actual }))
end
local pick = require("mini.pick")
pick.setup()
local actual_start = pick.start
local captured
pick.start = function(opts)
	captured = opts.source
end

local ok, err = xpcall(function()
	local symbols = require("helpers.symbols")
	local tags = require("helpers.tags")
	local dependency = write("dependency.ts", {
		"export const template = `${process.env.HOME || `${process.env.ROOT}/test`}/hooks`",
		"// export function commentOnly() {}",
		"const example = `export function stringOnly() {}`",
		"export interface Snapshot { value: string }",
		"export function parse(text: string): Snapshot { return { value: text } }",
		"export function read() { return 'text' }",
		"export function event() {}",
	})
	local other = write("other.ts", { "export function event() {}" })
	local main = write("main file.ts", {
		'import { parse, read, type Snapshot } from "./dependency.js"',
		"async function main() {",
		'  const { event } = await import("./other")',
		"  return parse(read())",
		"}",
	})
	edit(main)
	local matches = symbols.definitions("parse")
	equal(1, #matches)
	equal(dependency, matches[1].filename)
	equal(5, matches[1].line)
	equal(0, #symbols.definitions("commentOnly"))
	equal(0, #symbols.definitions("stringOnly"))
	equal("i", symbols.definitions("Snapshot")[1].kind)

	-- Unsaved dependency edits must be visible without writing or reindexing.
	edit(dependency)
	vim.api.nvim_buf_set_lines(0, 0, 0, false, { "// added in the editor" })
	edit(main)
	equal(6, symbols.definitions("parse")[1].line)
	vim.api.nvim_win_set_cursor(0, { 4, 9 })
	tags.goto_definition()
	equal(dependency, vim.api.nvim_buf_get_name(0))
	equal(6, vim.api.nvim_win_get_cursor(0)[1])
	vim.cmd("pop")
	equal(main, vim.api.nvim_buf_get_name(0))
	equal({ 4, 9 }, vim.api.nvim_win_get_cursor(0))

	-- Keep ambiguous definitions visible, with usable source previews.
	vim.api.nvim_win_set_cursor(0, { 3, 10 })
	tags.goto_definition()
	equal("Definitions: event", captured.name)
	equal(2, #captured.items)
	for _, item in ipairs(captured.items) do
		assert(item.path == dependency or item.path == other)
		assert(item.lnum > 0 and item.text:find("export function event", 1, true))
	end
	local preview = vim.api.nvim_create_buf(false, true)
	pick.default_preview(preview, captured.items[1])
	assert(table.concat(vim.api.nvim_buf_get_lines(preview, 0, -1, false), "\n"):find("function event", 1, true))
	vim.api.nvim_buf_delete(preview, { force = true })

	-- Definitions in the current buffer also include unsaved edits.
	vim.api.nvim_buf_set_lines(0, -1, -1, false, { "export function unsaved() {}", "unsaved()" })
	vim.api.nvim_win_set_cursor(0, { 7, 0 })
	tags.goto_definition()
	equal(6, vim.api.nvim_win_get_cursor(0)[1])
	assert(vim.bo.modified)
	-- Same-file jumps go on the jumplist, so <C-o> returns to the origin.
	vim.cmd('execute "normal! \\<C-o>"')
	equal(7, vim.api.nvim_win_get_cursor(0)[1])

	-- Ctags remains available for other languages and stale line numbers.
	local lua = write("example.lua", { "-- inserted", "local function target() end", "target()" })
	local index = write("tags", { "target\t" .. lua .. '\t/^local function target() end$/;"\tf\tline:1' })
	edit(lua, "lua")
	vim.opt_local.tags = { index }
	vim.api.nvim_win_set_cursor(0, { 3, 0 })
	tags.goto_definition()
	equal(2, vim.api.nvim_win_get_cursor(0)[1])
	vim.cmd("pop")
	equal(3, vim.api.nvim_win_get_cursor(0)[1])

	-- Missing symbols are clearly labelled text matches, scoped to this directory.
	local old_search = pick.builtin.grep
	pick.builtin.grep = function(opts, config)
		equal("\\bmissing\\b", opts.pattern)
		equal(dir, config.source.cwd)
		assert(config.source.name:find("no definition", 1, true))
	end
	vim.api.nvim_buf_set_lines(0, -1, -1, false, { "missing()" })
	vim.api.nvim_win_set_cursor(0, { 4, 0 })
	tags.goto_definition()
	pick.builtin.grep = old_search

	require("keymaps")
	for _, lhs in ipairs({ "gd", "<C-]>", "<Space>ff", "<Space>fw" }) do
		assert(vim.fn.maparg(lhs, "n") ~= "", "Missing mapping: " .. lhs)
	end
	print("Navigation checks passed")
end, debug.traceback)

pick.start = actual_start
for _, path in ipairs(files) do
	local buf = vim.fn.bufnr(path)
	if buf ~= -1 then
		vim.api.nvim_buf_delete(buf, { force = true })
	end
	vim.fn.delete(path)
end
vim.fn.delete(dir, "d")
if not ok then
	error(err)
end

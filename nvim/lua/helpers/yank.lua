local M = {}

local function relative_path()
	local path = vim.fn.expand("%:p")
	if path == "" then
		return ""
	end
	local root = vim.fs.root(path, { ".git" }) or vim.fn.getcwd()
	return vim.fs.relpath(root, path) or vim.fn.fnamemodify(path, ":.")
end

local function copy(text)
	vim.fn.setreg("+", text)
	vim.notify("Copied: " .. text, vim.log.levels.INFO)
end

function M.copy_path()
	copy(relative_path())
end

function M.copy_abs_path()
	copy(vim.fn.expand("%:p"))
end

function M.copy_path_line()
	copy(relative_path() .. ":" .. vim.fn.line("."))
end

--- Visual mode: path with the selected line range.
function M.copy_path_lines()
	local a, b = vim.fn.line("v"), vim.fn.line(".")
	copy(relative_path() .. ":" .. math.min(a, b) .. "-" .. math.max(a, b))
end

return M

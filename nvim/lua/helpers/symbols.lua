local M = {}

local kinds = {
	function_declaration = "f",
	function_definition = "f",
	generator_function_declaration = "f",
	method_definition = "m",
	method_declaration = "m",
	class_declaration = "c",
	class_definition = "c",
	interface_declaration = "i",
	type_alias_declaration = "t",
	enum_declaration = "g",
	variable_declarator = "v",
}

local languages = {
	js = "javascript",
	jsx = "javascript",
	mjs = "javascript",
	cjs = "javascript",
	ts = "typescript",
	tsx = "tsx",
}

local function field(node, name)
	return node:field(name)[1]
end

local function walk(node, visit)
	visit(node)
	for child in node:iter_children() do
		if child:named() then
			walk(child, visit)
		end
	end
end

local function declarations(root, source, path)
	local result = {}
	local lines = type(source) == "number" and vim.api.nvim_buf_get_lines(source, 0, -1, false)
		or vim.split(source, "\n", { plain = true })
	walk(root, function(node)
		local kind = kinds[node:type()]
		local name = kind and field(node, "name")
		if not name then
			return
		end
		-- Keep the outline useful: omit variables inside functions and methods.
		if node:type() == "variable_declarator" then
			local parent = node:parent()
			while parent do
				if parent:type():find("function") or parent:type():find("method") then
					return
				end
				parent = parent:parent()
			end
		end
		local row, col = name:range()
		result[#result + 1] = {
			name = vim.treesitter.get_node_text(name, source),
			filename = path,
			line = row + 1,
			col = col + 1,
			kind = kind,
			-- Use parsed source, not a possibly older version on disk.
			code = lines[node:start() + 1]:gsub("^%s+", ""),
		}
	end)
	return result
end

function M.current()
	local buf = vim.api.nvim_get_current_buf()
	local parser = vim.treesitter.get_parser(buf, nil, { error = false })
	if not parser then
		return nil
	end
	local tree = parser:parse()[1]
	return declarations(tree:root(), buf, vim.api.nvim_buf_get_name(buf)), tree:root()
end

local function resolve(from, module)
	if not module:match("^%.%./") and not module:match("^%./") then
		return
	end
	local base = vim.fs.normalize(vim.fs.dirname(from) .. "/" .. module)
	local candidates = { base }
	for _, ext in ipairs({ ".ts", ".tsx", ".js", ".jsx", ".mjs", ".cjs" }) do
		candidates[#candidates + 1] = base .. ext
		candidates[#candidates + 1] = base .. "/index" .. ext
	end
	-- TypeScript projects can use the emitted .js extension in source imports.
	if base:match("%.js$") then
		table.insert(candidates, 1, (base:gsub("%.js$", ".ts")))
		table.insert(candidates, 2, (base:gsub("%.js$", ".tsx")))
	end
	for _, path in ipairs(candidates) do
		if languages[path:match("%.([^./]+)$")] and vim.fn.filereadable(path) == 1 then
			return path
		end
	end
end

local function file_symbols(path)
	local buf = vim.fn.bufnr(path)
	if buf ~= -1 and vim.api.nvim_buf_is_loaded(buf) then
		local parser = vim.treesitter.get_parser(buf, nil, { error = false })
		if parser then
			return declarations(parser:parse()[1]:root(), buf, path)
		end
	end
	local source = table.concat(vim.fn.readfile(path), "\n")
	local parser = vim.treesitter.get_string_parser(source, languages[path:match("%.([^./]+)$")])
	local result = declarations(parser:parse()[1]:root(), source, path)
	parser:destroy()
	return result
end

-- This is a candidate search, not type resolution. Follow only direct relative
-- imports; leave package aliases, re-exports and inherited members to ctags.
function M.definitions(word)
	if not languages[vim.fn.expand("%:e")] then
		return {}
	end
	local items, root = M.current()
	if not items then
		vim.notify("No Tree-sitter parser; using ctags for definitions", vim.log.levels.WARN)
		return {}
	end
	local buf, path = vim.api.nvim_get_current_buf(), vim.api.nvim_buf_get_name(0)
	local modules = {}
	walk(root, function(node)
		local source
		if node:type() == "import_statement" then
			source = field(node, "source")
		elseif node:type() == "call_expression" then
			local fn, args = field(node, "function"), field(node, "arguments")
			if fn and fn:type() == "import" and args then
				source = args:named_child(0)
			end
		end
		if source and source:type() == "string" then
			local module = vim.treesitter.get_node_text(source, buf):sub(2, -2)
			local target = resolve(path, module)
			if target then
				modules[target] = true
			end
		end
	end)
	for target in pairs(modules) do
		vim.list_extend(items, file_symbols(target))
	end
	return vim.tbl_filter(function(item)
		return item.name == word
	end, items)
end

return M

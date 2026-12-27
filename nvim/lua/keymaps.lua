local map = vim.keymap.set

-- Save with Ctrl-s
map({ "n", "i", "v" }, "<C-s>", "<cmd>write<cr>", { desc = "Save file" })

-- Redo with U
map("n", "U", "<C-r>", { desc = "Redo" })

-- Change without overwriting clipboard
map({ "n", "v" }, "c", '"_c', { desc = "Change (no register)" })
map("n", "C", '"_C', { desc = "Change to EOL (no register)" })

-- Paste over selection without overwriting clipboard
map("v", "p", '"_dP', { desc = "Paste over selection (no register)" })

-- Centered scrolling
map("n", "<C-d>", "<C-d>zz", { desc = "Scroll down (centered)" })
map("n", "<C-u>", "<C-u>zz", { desc = "Scroll up (centered)" })
map("n", "<C-f>", "<C-f>zz", { desc = "Page down (centered)" })
map("n", "<C-b>", "<C-b>zz", { desc = "Page up (centered)" })

map("n", "<Leader>z", "<cmd>Zen<cr>", { desc = "Toggle zen mode" })

-- NeetCode: run/submit current file's problem in a floating terminal
for lhs, spec in pairs({
	ns = { "send", "exec", "NeetCode submit" },
	nt = { "send", "test", "NeetCode run tests" },
	nf = { "select", nil, "NeetCode select problem (choose list)" },
	n7 = { "select", "blind75", "NeetCode select (Blind 75)" },
	n1 = { "select", "neetcode150", "NeetCode select (NeetCode 150)" },
	n2 = { "select", "neetcode250", "NeetCode select (NeetCode 250)" },
	no = { "open_neetcode", nil, "Open problem on NeetCode" },
}) do
	map("n", "<Leader>" .. lhs, function()
		require("helpers.neetcode")[spec[1]](spec[2])
	end, { desc = spec[3] })
end

-- Buffer navigation
map("n", "<Leader>bj", function()
	require("helpers.buffer-jump").jump()
end, { desc = "Jump to buffer" })
map("n", "<Leader>b.", "<cmd>bnext<cr>", { desc = "Next buffer" })
map("n", "<Leader>b,", "<cmd>bprevious<cr>", { desc = "Previous buffer" })
map("n", "<Leader>ba", "<cmd>silent %bdelete<cr>", { desc = "Close all buffers" })
map("n", "<Leader>bc", function()
	local current = vim.api.nvim_get_current_buf()
	for _, buf in ipairs(vim.api.nvim_list_bufs()) do
		if buf ~= current and vim.bo[buf].buflisted then
			vim.api.nvim_buf_delete(buf, {})
		end
	end
end, { desc = "Close other buffers" })
map("n", "<Leader>c", function()
	local buf = vim.api.nvim_get_current_buf()
	vim.cmd("bprevious")
	vim.api.nvim_buf_delete(buf, {})
end, { desc = "Close buffer" })

-- Git keymaps (using mini.diff where applicable)
map("n", "<Leader>g", "<nop>", { desc = "Git" })
map("n", "<Leader>gr", function()
	MiniDiff.do_hunks(0, "reset")
end, { desc = "Reset hunk" })
map("n", "<Leader>gR", function()
	MiniDiff.do_hunks(0, "reset", { line_start = 1, line_end = vim.fn.line("$") })
end, { desc = "Reset buffer" })

-- Open git blame commit diff
map("n", "<Leader>gc", function()
	require("helpers.blame").open_commit()
end, { desc = "Blame commit diff" })

-- Open blame PR in browser
map("n", "<Leader>gp", function()
	require("helpers.blame").open_pr()
end, { desc = "Open blame PR in browser" })

-- CodeDiff
map("n", "<Leader>gd", "<cmd>CodeDiff<cr>", { desc = "Git diff view" })
map("n", "<Leader>gh", "<cmd>CodeDiff history %<cr>", { desc = "File git history" })
map("n", "<Leader>gH", "<cmd>CodeDiff history<cr>", { desc = "Branch git history" })
map("n", "<Leader>gx", function()
	local ok, lifecycle = pcall(require, "codediff.ui.lifecycle")
	local tabpage = vim.api.nvim_get_current_tabpage()
	if not ok or not lifecycle.get_session(tabpage) then
		vim.notify("Current tab is not a CodeDiff view", vim.log.levels.WARN)
		return
	end
	lifecycle.close(tabpage)
end, { desc = "Close diff view" })

-- Lazygit
map("n", "<Leader>gl", function()
	local config_file = vim.fn.tempname()
	vim.fn.writefile({
		"os:",
		"  editPreset: nvim-remote",
	}, config_file)

	local user_config = vim.fn.expand("~/Library/Application Support/lazygit/config.yml")
	local config_files = table.concat({ user_config, config_file }, ",")
	local cmd = string.format("lazygit --use-config-file=%s", vim.fn.shellescape(config_files))
	require("helpers.float-term").open(cmd, {
		title = " lazygit",
		on_exit = function()
			vim.fn.delete(config_file)
		end,
	})
end, { desc = "Open Lazygit" })

-- Yazi file explorer
map("n", "<Leader>e", function()
	local chooser_file = vim.fn.tempname()
	local cmd = string.format("yazi --chooser-file=%s %s", chooser_file, vim.fn.expand("%:p:h"))
	require("helpers.float-term").open(cmd, {
		title = "󰇥 yazi",
		width = 0.85,
		height = 0.85,
		on_exit = function()
			local f = io.open(chooser_file, "r")
			if f then
				local path = f:read("*l")
				f:close()
				vim.fn.delete(chooser_file)
				if path and path ~= "" then
					vim.cmd("edit " .. vim.fn.fnameescape(path))
				end
			end
		end,
	})
end, { desc = "File Explorer (yazi)" })

-- Yank helpers: yank file path, file path w/ code line(s), etc
for _, spec in ipairs({
	{ "n", "yp", "copy_path", "Copy file path" },
	{ "n", "yP", "copy_abs_path", "Copy absolute file path" },
	{ "n", "yc", "copy_path_line", "Copy file path:line" },
	{ "v", "yc", "copy_path_lines", "Copy file path:lines" },
}) do
	map(spec[1], "<Leader>" .. spec[2], function()
		require("helpers.yank")[spec[3]]()
	end, { desc = spec[4] })
end

-- Ember file helpers
map("n", "<Leader>oa", function()
	require("helpers.ember").go_to_alternate()
end, { desc = "Alternate Ember file" })

-- Mini.pick keymaps
for lhs, spec in pairs({
	ff = { "files", "Find files" },
	fw = { "grep_live", "Live grep" },
	fb = { "buffers", "Find buffers" },
	fh = { "help", "Find help" },
}) do
	map("n", "<Leader>" .. lhs, function()
		MiniPick.builtin[spec[1]]()
	end, { desc = spec[2] })
end

-- Trino (SQL)
map("n", "<Leader>qr", "<cmd>TrinoRun<cr>", { desc = "Trino: Run query" })
map("v", "<Leader>qr", ":TrinoRun<cr>", { desc = "Trino: Run selection" })
map("n", "<Leader>qc", "<cmd>TrinoCluster<cr>", { desc = "Trino: Change cluster" })
map("n", "<Leader>qu", "<cmd>TrinoHeadlessUser<cr>", { desc = "Trino: Change auth user" })
map("n", "<Leader>qx", "<cmd>TrinoCancel<cr>", { desc = "Trino: Cancel query" })
map("n", "<Leader>q.", "<cmd>TrinoNext<cr>", { desc = "Trino: Next result" })
map("n", "<Leader>q,", "<cmd>TrinoPrev<cr>", { desc = "Trino: Previous result" })

-- Clear search highlights
map("n", "<Esc>", "<cmd>nohlsearch | redrawstatus<cr>", { desc = "Clear highlights" })

-- Navigation without language servers.

-- Drop Neovim's built-in gr-prefix defaults (grr/gra/... call vim.lsp.buf.*) so a
-- bare `gr` fires the ripgrep references map below without a timeoutlen delay.
for _, lhs in ipairs({ "grr", "gra", "grn", "gri", "grt", "grx" }) do
	for _, mode in ipairs({ "n", "x" }) do
		pcall(vim.keymap.del, mode, lhs)
	end
end

local function goto_definition()
	require("helpers.tags").goto_definition()
end
map("n", "gd", goto_definition, { desc = "Go to definition (source/tags)" })
map("n", "<C-]>", goto_definition, { desc = "Go to definition (source/tags)" })

map("n", "gr", function()
	local word = vim.fn.expand("<cword>")
	if word ~= "" then
		MiniPick.builtin.grep({ pattern = "\\b" .. word .. "\\b" })
	end
end, { desc = "Find references (ripgrep)" })

map("n", "<Leader>ft", "<cmd>GutentagsUpdate!<cr>", { desc = "Regenerate tags" })

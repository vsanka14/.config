local pack = require("pack")

-- Startup: the tabline shows file icons on the first screen.
pack.now(function()
	vim.pack.add({ "https://github.com/nvim-mini/mini.nvim" })

	-- Icons
	require("mini.icons").setup({
		extension = {
			astro = { glyph = "\u{e6b3}", hl = "MiniIconsOrange" },
			mdx = { glyph = "\u{f0354}", hl = "MiniIconsAzure" },
			hbs = { glyph = "\u{e60f}", hl = "MiniIconsOrange" },
			conf = { glyph = "\u{f013}", hl = "MiniIconsGreen" },
			rs = { glyph = "\u{e68b}", hl = "MiniIconsOrange" },
		},
	})
end)

pack.later(function()
	-- Fuzzy picker
	require("mini.pick").setup({
		mappings = {
			move_down = "<C-j>",
			move_up = "<C-k>",
			mark = "<C-s>", -- toggle mark on current item
			mark_all = "<C-a>", -- toggle mark on all matches
			choose_marked = "<C-x>", -- send marked to quickfix
		},
		window = {
			config = function()
				local height = math.floor(0.6 * vim.o.lines)
				local width = math.floor(0.6 * vim.o.columns)
				return {
					anchor = "NW",
					border = "rounded",
					height = height,
					width = width,
					row = math.floor((vim.o.lines - height) / 2 - 1),
					col = math.floor((vim.o.columns - width) / 2),
				}
			end,
		},
	})

	-- Notifications
	require("mini.notify").setup({
		lsp_progress = { enable = false },
		window = {
			config = { border = "rounded" },
			max_width_share = 0.4,
			winblend = 0,
		},
	})
	vim.notify = require("mini.notify").make_notify()

	-- Highlight word under cursor
	require("mini.cursorword").setup()

	-- Auto pairs
	require("mini.pairs").setup()

	-- Surround (sa=add, sd=delete, sr=replace)
	require("mini.surround").setup()

	-- Git diff (gutter signs + overlay)
	require("mini.diff").setup({
		view = {
			style = "sign",
			signs = { add = "+", change = "~", delete = "_" },
		},
	})
end)

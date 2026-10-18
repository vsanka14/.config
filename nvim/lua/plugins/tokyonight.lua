local pack = require("pack")

pack.now(function()
	vim.pack.add({ "https://github.com/folke/tokyonight.nvim" })

	require("tokyonight").setup({
		style = "night",
		transparent = true,
		terminal_colors = true,
		styles = {
			comments = { italic = true },
			keywords = { italic = true },
			functions = {},
			variables = {},
			sidebars = "transparent",
			floats = "dark",
		},
		sidebars = { "qf", "help", "terminal" },
		on_highlights = function(hl, c)
			hl.Whitespace = { fg = "#292e42" }
			hl.NonText = { fg = "#292e42" }
		end,
	})
	vim.cmd.colorscheme("tokyonight")
end)

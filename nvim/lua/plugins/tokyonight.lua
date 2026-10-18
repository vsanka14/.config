local pack = require("pack")

pack.now(function()
	vim.pack.add({ "https://github.com/folke/tokyonight.nvim" })

	-- Comments and keywords are italic by default.
	require("tokyonight").setup({
		style = "night",
		transparent = true,
		styles = { sidebars = "transparent" },
		on_highlights = function(hl)
			hl.Whitespace = { fg = "#292e42" }
			hl.NonText = { fg = "#292e42" }
		end,
	})
	vim.cmd.colorscheme("tokyonight")
end)

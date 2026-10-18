local pack = require("pack")

-- setup() also attaches to the current buffer.
pack.later(function()
	vim.pack.add({ "https://github.com/MeanderingProgrammer/render-markdown.nvim" })

	require("render-markdown").setup({
		anti_conceal = {
			enabled = false,
		},
		win_options = {
			wrap = {
				rendered = true,
			},
			concealcursor = {
				rendered = "nc",
			},
		},
	})
end)

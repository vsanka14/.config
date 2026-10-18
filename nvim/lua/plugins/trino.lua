local pack = require("pack")

pack.later(function()
	vim.pack.add({ "git@github.com:linkedin-managed/trino.nvim.git" })

	require("trino").setup({
		cluster = "holdem",
		headless_user = "convtrack",
		split_height_pct = 50,
	})
end)

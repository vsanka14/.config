local pack = require("pack")

-- setup() attaches the current buffer on the first InsertEnter.
pack.later(function()
	vim.pack.add({ "https://github.com/windwp/nvim-ts-autotag" })
	require("nvim-ts-autotag").setup({})
end)

local pack = require("pack")

pack.later(function()
	vim.pack.add({ "https://github.com/stevearc/conform.nvim" })

	local formatters_by_ft = {
		sql = { "sql_formatter" },
		lua = { "stylua" },
		java = { "google-java-format" },
		gitignore = { "trim_whitespace" },
	}
	for _, ft in ipairs({
		"astro",
		"javascript",
		"typescript",
		"javascriptreact",
		"typescriptreact",
		"css",
		"scss",
		"html",
		"json",
		"yaml",
		"markdown",
		"mdx",
		"handlebars",
	}) do
		formatters_by_ft[ft] = { "prettier" }
	end

	require("conform").setup({
		formatters_by_ft = formatters_by_ft,
		formatters = {
			prettier = {
				command = require("conform.util").from_node_modules("prettier"),
				prepend_args = function(_, ctx)
					local args = {}
					local config_path = vim.fn.findfile(".prettierrc", ctx.dirname .. ";")
					if config_path ~= "" then
						vim.list_extend(args, { "--config", config_path })
					end
					local ext = ctx.filename:match("%.(%w+)$")
					if ext == "md" or ext == "mdx" then
						vim.list_extend(args, { "--prose-wrap", "always", "--print-width", "120" })
					elseif ext == "hbs" then
						vim.list_extend(args, { "--parser", "glimmer" })
					end
					return args
				end,
			},
			sql_formatter = {
				prepend_args = { "-c", '{"keywordCase":"lower"}' },
			},
		},
		format_on_save = { timeout_ms = 5000 },
	})
end)

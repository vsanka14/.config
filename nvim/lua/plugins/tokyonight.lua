local pack = require("pack")

pack.now(function()
	vim.pack.add({ "https://github.com/folke/tokyonight.nvim" })

	-- Comments and keywords are italic by default.
	require("tokyonight").setup({
		style = "night",
		transparent = true,
		styles = { sidebars = "transparent" },
		on_highlights = function(hl, c)
			hl.Whitespace = { fg = "#292e42" }
			hl.NonText = { fg = "#292e42" }

			-- Kitty applies popup opacity to this exact background color.
			local glass = "#090a11"
			hl.MiniPickNormal = { fg = c.fg, bg = glass }
			hl.MiniPickBorder = { fg = "#414868", bg = glass }
			hl.MiniPickBorderBusy = { fg = c.yellow, bg = glass }
			hl.MiniPickBorderText = { fg = c.magenta, bg = glass, bold = true }
			hl.MiniPickPrompt = { fg = c.blue, bg = glass }
			hl.MiniPickMatchCurrent = { bg = "#283457" }
			hl.MiniPickMatchRanges = { fg = c.cyan, bold = true }

			hl.MiniNotifyNormal = "MiniPickNormal"
			hl.MiniNotifyBorder = "MiniPickBorder"
			hl.MiniNotifyTitle = "MiniPickBorderText"
			hl.BlinkCmpMenu = "MiniPickNormal"
			hl.BlinkCmpMenuBorder = "MiniPickBorder"
			hl.BlinkCmpMenuSelection = "MiniPickMatchCurrent"
			hl.BlinkCmpDoc = "MiniPickNormal"
			hl.BlinkCmpDocBorder = "MiniPickBorder"
		end,
	})
	vim.cmd.colorscheme("tokyonight")
end)

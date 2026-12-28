local pack = require("pack")
local c = require("midnight")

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

			-- Kitty applies popup opacity to this exact background color.
			hl.MiniPickNormal = { fg = c.text, bg = c.popup }
			hl.MiniPickBorder = { fg = c.border, bg = c.popup }
			hl.MiniPickBorderBusy = { fg = c.working, bg = c.popup }
			hl.MiniPickBorderText = { fg = c.popupTitle, bg = c.popup, bold = true }
			hl.MiniPickPrompt = { fg = c.accent, bg = c.popup }
			hl.MiniPickMatchCurrent = { bg = c.selection }
			hl.MiniPickMatchRanges = { fg = c.accent, bold = true }

			hl.MiniNotifyNormal = "MiniPickNormal"
			hl.MiniNotifyBorder = "MiniPickBorder"
			hl.MiniNotifyTitle = "MiniPickBorderText"
			hl.BlinkCmpMenu = "MiniPickNormal"
			hl.BlinkCmpMenuBorder = "MiniPickBorder"
			hl.BlinkCmpMenuSelection = "MiniPickMatchCurrent"
			hl.BlinkCmpLabel = { fg = c.text }
			hl.BlinkCmpLabelMatch = "MiniPickMatchRanges"
			hl.BlinkCmpDoc = "MiniPickNormal"
			hl.BlinkCmpDocBorder = "MiniPickBorder"
		end,
	})
	vim.cmd.colorscheme("tokyonight")
end)

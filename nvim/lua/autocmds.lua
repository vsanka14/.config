local autocmd = vim.api.nvim_create_autocmd
local augroup = vim.api.nvim_create_augroup

-- Auto refresh buffer when file changes on disk
autocmd({ "FocusGained", "BufEnter", "CursorHold", "CursorHoldI" }, {
	group = augroup("auto_refresh_buffer", { clear = true }),
	pattern = "*",
	callback = function()
		if vim.fn.getcmdwintype() == "" then
			vim.cmd.checktime()
		end
	end,
	desc = "Auto refresh buffer if file changed on disk",
})

-- Refresh ctags on focus, at most once every 30 seconds in gutentags-managed buffers.
local tags_refresh_group = augroup("tags_auto_refresh", { clear = true })
local last_tags_refresh = 0

autocmd("FocusGained", {
	group = tags_refresh_group,
	callback = function()
		if vim.fn.exists(":GutentagsUpdate") == 0 then
			return
		end
		local now = os.time()
		if now - last_tags_refresh < 30 then
			return
		end
		last_tags_refresh = now
		vim.cmd("silent! GutentagsUpdate!")
	end,
	desc = "Background ctags refresh on focus (debounced)",
})

-- Glimmer unicode fix: show real characters in .hbs t-def strings, but write
-- the unicode escapes to disk.
local glimmer_group = augroup("glimmer_unicode_fix", { clear = true })

autocmd({ "BufReadPost", "BufNewFile" }, {
	group = glimmer_group,
	pattern = "*.hbs",
	callback = function(args)
		require("helpers.ember").convert_unicode_to_char(args.buf, true)
	end,
	desc = "Convert unicode escapes to chars on load",
})

autocmd("BufWritePre", {
	group = glimmer_group,
	pattern = "*.hbs",
	callback = function(args)
		require("helpers.ember").convert_char_to_unicode(args.buf)
	end,
	desc = "Convert chars back to unicode escapes on save",
})

autocmd("BufWritePost", {
	group = glimmer_group,
	pattern = "*.hbs",
	callback = function(args)
		require("helpers.ember").convert_unicode_to_char(args.buf)
	end,
	desc = "Restore buffer to treesitter-friendly state after save",
})

-- Inline git blame
local blame_group = augroup("inline_blame", { clear = true })
local blame = require("helpers.blame")

autocmd("CursorHold", {
	group = blame_group,
	callback = blame.show,
	desc = "Show inline git blame",
})

autocmd({ "CursorMoved", "InsertEnter" }, {
	group = blame_group,
	callback = function()
		blame.clear(vim.api.nvim_get_current_buf())
	end,
	desc = "Clear inline blame",
})

autocmd("BufDelete", {
	group = blame_group,
	callback = function(args)
		blame.clean_cache(args.buf)
	end,
	desc = "Clean blame cache",
})

-- Highlight on yank
autocmd("TextYankPost", {
	group = augroup("highlight_yank", { clear = true }),
	callback = function()
		vim.hl.on_yank({ timeout = 200 })
	end,
	desc = "Highlight on yank",
})

-- Markdown checkbox keymap (buffer-local)
autocmd("FileType", {
	group = augroup("markdown_checkbox", { clear = true }),
	pattern = "markdown",
	callback = function(args)
		vim.keymap.set("n", "<C-t>", require("helpers.markdown").toggle_or_insert_checkbox, {
			buffer = args.buf,
			desc = "Toggle or insert markdown checkbox",
		})
	end,
	desc = "Markdown checkbox keymap",
})

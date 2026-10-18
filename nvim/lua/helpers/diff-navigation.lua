local M = {}

local function diff_entry(session, name)
	local path = require("codediff.core.path")
	local panel = require("codediff.ui.refresh.panel")
	local data = session.panel.data
	local group = data.current_selection and data.current_selection.group or "unstaged"
	-- Keep the selected group when a file has both staged and unstaged changes.
	for _, candidate in ipairs({ group, "unstaged" }) do
		for _, file in ipairs(data.status_result[candidate] or {}) do
			if path.make_ref(file.path, session.git_root).absolute == name then
				local entry = vim.tbl_extend("force", file, { group = candidate })
				local comparison = panel.comparison(session.panel, entry)
				if
					comparison
					and not comparison.modified_revision
					and not comparison.conflict
					and comparison.single_side ~= "original"
				then
					return entry
				end
			end
		end
	end
end

-- Show a file that is not in the diff as a plain buffer in the modified pane.
-- Window options are per buffer, so the diff buffer gets its own back on <C-o>.
local function detach_window(session, win)
	local folds = session.compact_saved_fold_state and session.compact_saved_fold_state[win] or {}
	for option, value in pairs(vim.tbl_extend("force", folds, { scrollbind = false })) do
		vim.api.nvim_set_option_value(option, value, { scope = "local", win = win })
	end
end

local function follow(tab, win, buf)
	local session = require("codediff.ui.lifecycle").get_session(tab)
	if
		not session
		or session.suspended
		or session.merge
		or not session.panel
		or session.panel.name ~= "explorer"
		or not session.git_root
		or session.modified_revision and session.modified_revision ~= "WORKING"
		or session.modified_win ~= win
		or not vim.api.nvim_win_is_valid(win)
		or vim.api.nvim_win_get_buf(win) ~= buf
	then
		return
	end
	local name = require("codediff.core.path").make_ref(vim.api.nvim_buf_get_name(buf), session.git_root).absolute
	if name == "" or name == session.modified.absolute then
		return
	end
	local file = diff_entry(session, name)
	if not file then
		detach_window(session, win)
	elseif not require("codediff.ui.refresh").select(tab, file, { no_jump = true, force = true }) then
		vim.notify("Could not open the target file in CodeDiff", vim.log.levels.ERROR, { title = "CodeDiff navigation" })
	end
end

function M.setup()
	vim.api.nvim_create_autocmd("BufWinEnter", {
		group = vim.api.nvim_create_augroup("codediff_navigation", { clear = true }),
		callback = function(args)
			if not package.loaded["codediff.ui.lifecycle"] or vim.bo[args.buf].buftype ~= "" then
				return
			end
			local tab, win = vim.api.nvim_get_current_tabpage(), vim.api.nvim_get_current_win()
			-- CodeDiff updates its session paths after it shows a buffer.
			vim.schedule(function()
				follow(tab, win, args.buf)
			end)
		end,
	})
end

return M

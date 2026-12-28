vim.opt.runtimepath:prepend(vim.fn.getcwd() .. "/nvim")

local session = {
	git_root = "/project",
	original_win = vim.api.nvim_get_current_win(),
	original = { relative = "old.lua" },
	modified = { relative = "new.lua" },
}
package.loaded["codediff.ui.lifecycle"] = {
	get_session = function() return session end,
	get_panel_view = function() end,
}
package.loaded["codediff.core.virtual_file"] = {
	parse_url = function() return nil, nil, "old.lua" end,
}
local review = require("helpers.diff-review")
review.setup()
vim.api.nvim_buf_set_lines(0, 0, -1, false, { "before", "after" })
require("helpers.diff-review.view").edit = function(_, submit) submit("Check this change") end
review.add(false)
assert(review.review_count("new.lua") == 1)

-- Simulate a failed paste, then a successful retry. Never contact tmux or an agent.
local pasted, fail = nil, true
vim.env.TMUX, vim.env.TMUX_PANE = "test", "%1"
vim.notify = function() end
vim.system = function(argv, opts)
	local result = { code = 0 }
	if argv[2] == "list" then
		result.stdout = '[{"pane":"%2"}]'
	elseif argv[2] == "load-buffer" then
		pasted = opts.stdin
	elseif argv[2] == "paste-buffer" then
		assert(argv[#argv] == "%2")
		result.code = fail and 1 or 0
	else
		assert(not fail and argv[2] == "send-keys")
	end
	return { wait = function() return result end }
end
review.send_pr_review()
assert(pasted:find("Do not modify", 1, true) and pasted:find("old.lua:~1 [old side]", 1, true))
assert(review.review_count("new.lua") == 1)
fail = false
review.send()
assert(pasted:find("Please address", 1, true) and pasted:find("Check this change", 1, true))
assert(review.review_count("new.lua") == 0)
print("Review checks passed")

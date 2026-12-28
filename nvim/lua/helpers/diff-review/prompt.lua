local M = {}

local prompts = {
	fix = {
		"Please address the following review comments in the current working tree.",
		"Inspect the diff, implement the requested changes, and preserve unrelated work.",
	},
	pr_review = {
		"Help me review a teammate's pull request that is checked out in the current working tree.",
		"Treat the comments below as draft review feedback: inspect the diff and relevant context, then help me discuss, validate, and refine each comment.",
		"Do not modify the working tree or post comments to GitHub unless I explicitly ask you to.",
		"When useful, retrieve the pull request's existing review discussion, including author replies. If I ask you to post comments, preserve each comment's file and line context.",
	},
}

function M.build(root_comments, mode)
	table.sort(root_comments, function(left, right)
		if left.path ~= right.path then
			return left.path < right.path
		elseif left.side ~= right.side then
			return left.side < right.side
		end
		return left.line < right.line
	end)

	local lines = vim.list_extend({}, prompts[mode])
	table.insert(lines, "")
	for index, comment in ipairs(root_comments) do
		local line_range = comment.line == comment.line_end and tostring(comment.line)
			or (comment.line .. "-" .. comment.line_end)
		if comment.side == "old" then
			line_range = "~" .. line_range
		end
		table.insert(lines, string.format("%d. %s:%s [%s side]", index, comment.path, line_range, comment.side))
		table.insert(lines, "   Comment: " .. comment.text)
		table.insert(lines, "   Code:")
		for _, source_line in ipairs(comment.source) do
			table.insert(lines, "     " .. source_line)
		end
		table.insert(lines, "")
	end
	return table.concat(lines, "\n")
end

return M

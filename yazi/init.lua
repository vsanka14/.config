-- Yazi init.lua

if os.getenv("YAZI_TMUX_POPUP") == "1" then
  km.mgr.rules:insert(1, { on = "<Esc>", run = "quit", desc = "Close the tmux popup" })
end

-- Git plugin setup - shows git status as linemode in file list
-- Signs: M=modified, A=added, ?=untracked, !=ignored, D=deleted
require("git"):setup {
  order = 1500,
}

-- Keep the icon bold without changing the weight of the label or file count.
function Status:mode()
  local mode = self._tab.mode
  local icon = mode.is_select and "" or mode.is_unset and "" or ""
  local style = self:style().main
  return ui.Line {
    ui.Span(" " .. icon .. " "):style(style):bold(),
    ui.Span(tostring(mode):sub(1, 3):upper() .. " "):style(style),
  }
end

import { existsSync, readFileSync } from "node:fs"
import { homedir } from "node:os"

export function doctor(): void {
  const home = homedir()
  const site = `${process.env.XDG_DATA_HOME || `${home}/.local/share`}/nvim/site`
  const missing: string[] = []
  const optional: string[] = []
  const commands = [
    "git", "tmux", "fzf", "gh", "nvim", "rg", "tree-sitter", "python3", "yazi",
    "oh-my-posh", "aerospace", "sketchybar", "jq", "copilot",
  ]
  for (const name of commands) if (!Bun.which(name)) missing.push(`${name} is not on PATH`)
  for (const name of ["eza", "zoxide", "rsvg-convert", "ffmpeg", "ffprobe", "mutagen", "rdev", "shellcheck"])
    if (!Bun.which(name)) optional.push(name)
  if (!existsSync("/opt/homebrew/bin/ctags") && (!Bun.which("ctags") || Bun.which("ctags") === "/usr/bin/ctags"))
    missing.push("Install Universal Ctags, not the macOS stub")

  for (const app of ["kitty", "Karabiner-Elements"]) {
    if (!existsSync(`/Applications/${app}.app`) && !existsSync(`${home}/Applications/${app}.app`))
      missing.push(`Install ${app} in Applications`)
  }
  for (const font of ["MidnightRadar.ttf", "CopilotStatus.ttf"]) {
    const path = `${home}/Library/Fonts/${font}`
    if (!existsSync(path) || !readFileSync(path).equals(readFileSync(`kitty/fonts/${font}`)))
      missing.push(`Copy kitty/fonts/${font} to ~/Library/Fonts/`)
  }
  if (Bun.which("fc-list")) {
    const fonts = Bun.spawnSync(["fc-list", ":", "family"]).stdout.toString().split(/[,\n]/)
    for (const name of ["JetBrainsMono Nerd Font", "JetBrainsMono Nerd Font Mono", "Symbols Nerd Font Mono"])
      if (!fonts.includes(name)) missing.push(`Install ${name}`)
  } else optional.push("fc-list (to check Nerd Fonts)")

  for (const name of ["tmux-continuum", "tmux-resurrect"])
    if (!existsSync(`tmux/plugins/${name}/${name.slice(5)}.tmux`)) missing.push(`Initialize the ${name} submodule`)
  for (const name of ["prs", "radar"]) {
    const tests = `tmux/plugins/${name}/tests`
    if (!["eslint", "tsc"].every((tool) => existsSync(`${tests}/node_modules/.bin/${tool}`)))
      missing.push(`Install test dependencies: (cd ${tests} && bun install --frozen-lockfile)`)
  }
  if (!existsSync("aerospace/aerospace.toml")) missing.push("Generate AeroSpace config: ./aerospace/adjust-gaps.sh init")
  if (!existsSync(`${process.env.COPILOT_HOME || `${home}/.copilot`}/hooks/tmux-agent-status.json`))
    missing.push("Review the Radar hook setup in tmux/plugins/radar/README.md")
  const lock = JSON.parse(readFileSync("nvim/nvim-pack-lock.json", "utf8"))
  const plugins = Object.keys(lock.plugins).filter((name) => !existsSync(`${site}/pack/core/opt/${name}`))
  if (plugins.length) missing.push(`Missing Neovim plugins: ${plugins.join(", ")}`)
  if (!existsSync(`${site}/parser/typescript.so`)) missing.push("Install the Neovim TypeScript parser for navigation")

  for (const issue of missing) console.error(`- ${issue}`)
  if (optional.length) console.log(`Optional tools not found: ${optional.join(", ")}`)
  if (missing.length) process.exitCode = 1
  else console.log("Required tools and files found.")
}

// style.ts: colors and small tmux helpers. The palette matches the rest of the tmux theme (Tokyo Night).
import { realpathSync } from "node:fs"

export const COLORS = {
  awaiting: "#f7768e",
  working: "#e0af68",
  done: "#3fb950",
  accent: "#7dcfff",
  text: "#c0caf5",
  subtext: "#a9b1d6",
  detail: "#737aa2",
  rule: "#3b4261",
  folder: "#bb9af7",
  selection: "#283457",
  match: "#ff9e64",
  title: "#7aa2f7",
  popupTitle: "#bb9af7",
}

export const RESET = "\x1b[0m"
export const BOLD = "\x1b[1m"

export function color(hex: string): string {
  const [r, g, b] = [1, 3, 5].map((i): number => parseInt(hex.slice(i, i + 2), 16))
  return `\x1b[38;2;${r};${g};${b}m`
}

export const FZF_COLORS = [
  `fg:${COLORS.text},bg:-1,bg+:${COLORS.selection},fg+:-1,hl:${COLORS.match}:bold,hl+:${COLORS.match}:bold`,
  `pointer:${COLORS.accent},gutter:-1,nomatch:dim,prompt:${COLORS.accent},ghost:${COLORS.detail}`,
  `query:${COLORS.text},header:-1,footer:-1,scrollbar:${COLORS.rule}`,
].join(",")

export function quote(word: string): string {
  return `'${word.replaceAll("'", `'\\''`)}'`
}

/** The prs command, quoted for sh. tmux and fzf run it. */
export const PRS = quote(realpathSync(process.argv[1]))

/** Runs tmux. An argument that ends in ";" gets "\;", because tmux reads it as a command separator. */
export function tmux(...args: string[]): { ok: boolean; out: string } {
  const escaped = args.map((arg): string => (arg !== ";" && arg.endsWith(";") ? arg.slice(0, -1) + "\\;" : arg))
  const result = Bun.spawnSync(["tmux", ...escaped], { stdin: "ignore", stderr: "ignore" })
  return { ok: result.exitCode === 0, out: result.stdout.toString() }
}

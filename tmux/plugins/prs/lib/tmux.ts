import { realpathSync } from "node:fs"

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

export function paths(): string[] {
  // display-popup -e does not expand formats. In a popup, display-message sees the pane under the popup.
  const given = [process.env.PRS_PANE, process.env.TMUX_PANE].find((p): boolean => /^%\d+$/.test(p ?? ""))
  const pane = given || tmux("display-message", "-p", "#{pane_id}").out.trim()
  if (!pane) return [process.cwd()]
  const result = tmux("display-message", "-p", "-t", pane, "#{pane_current_path}\n#{session_path}",
    ";", "list-panes", "-s", "-t", pane, "-F", "#{pane_current_path}")
  return [...new Set(result.out.trim().split("\n").filter(Boolean))]
}

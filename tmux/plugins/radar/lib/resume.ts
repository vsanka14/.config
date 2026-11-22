// resume.ts: save the agents to a file, and start them again after tmux restarts. A tool that restores the tmux
// layout (for example tmux-resurrect) runs `radar save` and `radar restore` from its hooks.
//
// The file has one line for each agent: the pane address (session:window.pane), a tab, and the session ID. The
// address is the key, because a restored layout has the same addresses but new pane IDs.
import { existsSync, mkdirSync, readFileSync, renameSync, writeFileSync } from "node:fs"
import { dirname } from "node:path"
import { resume } from "./copilot"
import { type Pane, parse, read, STATE, tmuxAll } from "./tmux"

export const AGENTS = `${STATE}/agents.tsv`

// Restore types only into a shell prompt, never into a program such as nvim.
const SHELLS = ["sh", "bash", "zsh", "fish", "dash", "ksh"]

const address = (pane: Pane): string => `${pane.session}:${pane.window}.${pane.index}`

/** Writes the agents that run now. With no agents, the file is empty. */
export function save(file = AGENTS): void {
  const lines = parse(read())
    .panes.filter((pane): boolean => pane.command === "copilot" && pane.agentSession !== "")
    .map((pane): string => `${address(pane)}\t${pane.agentSession}\n`)
  mkdirSync(dirname(file), { recursive: true })
  writeFileSync(`${file}.tmp`, lines.join(""))
  renameSync(`${file}.tmp`, file) // a restore never reads half a file
}

/** Resumes each saved agent in the shell at its address. */
export function restore(file = AGENTS): void {
  const panes = new Map(parse(read()).panes.map((pane): [string, Pane] => [address(pane), pane]))
  const text = existsSync(file) ? readFileSync(file, "utf8") : ""
  const commands = text.split("\n").flatMap((line): string[][] => {
    const [target, id = ""] = line.split("\t")
    const pane = panes.get(target)
    const command = resume(id)
    if (!pane || !command || !SHELLS.includes(pane.command.replace(/^-/, ""))) return []
    return [
      ["send-keys", "-t", pane.id, "-l", command],
      ["send-keys", "-t", pane.id, "Enter"],
    ]
  })
  tmuxAll(commands)
}

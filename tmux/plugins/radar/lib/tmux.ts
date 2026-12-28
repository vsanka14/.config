// tmux.ts: run tmux, and read all that radar needs from it in one call.
import { realpathSync, writeFileSync } from "node:fs"

/** The folder for the files of radar: the panels, and the agents that `radar save` writes. */
export const STATE = process.env.RADAR_STATE_DIR || `${process.env.XDG_STATE_HOME || `${process.env.HOME}/.local/state`}/radar`

/** The radar command, quoted for sh. tmux and fzf run it. */
export const RADAR = quote(realpathSync(process.argv[1]))

export interface Pane {
  id: string
  session: string
  created: number // the creation time of the session
  window: number
  index: number
  state: string // @radar_state: empty when no agent event came
  since: number // @radar_since, in epoch seconds
  agentSession: string // @radar_session: the session ID of the agent, to resume it. Empty when there is none.
  command: string // the foreground command
  title: string
  path?: string // only requested by list --json
}

export interface Snapshot {
  here: string // the current pane of the caller
  view: string // @radar-panel-view
  onChange: string // @radar-on-change
  panes: Pane[]
  clients: { pane: string; sees: boolean }[] // sees: focus-events is on, and the terminal has focus
}

/** Runs tmux. An argument that ends in ";" gets "\;", because tmux reads it as a command separator. */
export function tmux(...args: string[]): { ok: boolean; out: string } {
  const escaped = args.map((arg): string => (arg !== ";" && arg.endsWith(";") ? arg.slice(0, -1) + "\\;" : arg))
  // A hook makes at most two tmux calls. Leave time for startup within Copilot's five seconds.
  const timeout = process.argv[2] === "hook" ? 1500 : undefined
  const result = Bun.spawnSync(["tmux", ...escaped], { stdin: "ignore", stderr: "ignore", timeout })
  if (result.signalCode) return { ok: false, out: "" }
  return { ok: result.exitCode === 0, out: result.stdout.toString() }
}

/** Runs commands in one tmux call. tmux stops at the first command that fails. */
export function tmuxAll(commands: string[][]): void {
  if (commands.length) tmux(...commands.flatMap((command, i): string[] => (i ? [";", ...command] : command)))
}

export const option = (name: string): string => tmux("show-option", "-gqv", name).out.replace(/\n$/, "")

export function quote(word: string): string {
  return `'${word.replaceAll("'", `'\\''`)}'`
}

const HEAD = "#{pane_id}\t#{@radar-panel-view}\t#{@radar-on-change}"
const PANE = [
  "#{pane_id}",
  "#{session_name}",
  "#{session_created}",
  "#{window_index}",
  "#{pane_index}",
  "#{@radar_state}",
  "#{@radar_since}",
  "#{@radar_session}",
  "#{pane_current_command}",
  "#{pane_title}",
].join("\t")
const CLIENT = "client\t#{&&:#{focus-events},#{m:*focused*,#{client_flags}}}\t#{pane_id}"

/** One tmux call reads the options, the panes, and the clients. The panel keeps the text, so a key needs no tmux. */
export function read(): string {
  return tmux(
    "-u",
    "display-message",
    "-p",
    HEAD,
    ";",
    "list-panes",
    "-a",
    "-F",
    PANE,
    ";",
    "list-clients",
    "-F",
    CLIENT,
  ).out
}

function parsePane(f: string[]): Pane {
  return {
    id: f[0],
    session: f[1],
    created: Number(f[2]),
    window: Number(f[3]),
    index: Number(f[4]),
    state: f[5],
    since: Number(f[6]) || 0,
    agentSession: f[7],
    command: f[8],
    title: f.slice(9).join("\t"), // the title is last, and it can hold tabs
  }
}

// Only the JSON picker needs working directories. Keep that lookup out of hooks and panel refreshes.
export function readList(pane?: string): Pane[] {
  const scope = pane ? ["-s", "-t", pane] : ["-a"]
  const result = tmux("list-panes", ...scope, "-F", `#{pane_current_path}\t${PANE}`)
  if (!result.ok) throw new Error("Could not list tmux panes")
  return result.out.split("\n").filter(Boolean).map((line): Pane => {
    const [path, ...fields] = line.split("\t")
    return { ...parsePane(fields), path }
  })
}

export function parse(text: string): Snapshot {
  const lines = text.split("\n").map((line): string[] => line.split("\t"))
  return {
    here: lines[0][0],
    view: lines[0][1] ?? "",
    onChange: lines[0].slice(2).join("\t"),
    panes: lines
      .slice(1)
      .filter((f): boolean => f[0].startsWith("%"))
      .map(parsePane),
    clients: lines.filter((f): boolean => f[0] === "client").map((f): Snapshot["clients"][number] => ({ sees: f[1] === "1", pane: f[2] })),
  }
}

// Outside tmux there is no client to switch. Bare `radar` attaches after fzf exits, so these give it the target.
export function goPane(pane: string): void {
  if (tmux("switch-client", "-t", pane, ";", "select-window", "-t", pane, ";", "select-pane", "-t", pane).ok) return
  if (tmux("select-window", "-t", pane, ";", "select-pane", "-t", pane).ok) attachLater(pane)
}

export function goSession(name: string): void {
  if (!tmux("switch-client", "-t", `=${name}`).ok) attachLater(`=${name}`)
}

function attachLater(target: string): void {
  if (!process.env.TMUX && process.env.RADAR_ATTACH) writeFileSync(process.env.RADAR_ATTACH, `${target}\n`)
}

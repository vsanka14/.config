// model.ts: the model that all views read. One tmux read gives the sessions, the agents, and their states.
import { existsSync } from "node:fs"
import type { Pane, Snapshot } from "./tmux"

/** The states, from the most urgent. The order is the attention order. */
export const STATES = ["awaiting", "working", "done", "idle"] as const
export type State = (typeof STATES)[number]

const midnight = process.env.KITTY_WINDOW_ID && existsSync(`${process.env.HOME}/Library/Fonts/MidnightRadar.ttf`)
export const GLYPH: Record<State, string> = midnight
  ? { awaiting: "\u{f5001}", working: "\u{f500b}", done: "\u{f5002}", idle: "\u{f5003}" }
  : { awaiting: "󰏦", working: "󰝥", done: "󰗠", idle: "󰖔" }

export const ICON = midnight
  ? { radar: "\u{f5000}", sessions: "\u{f5004}", search: "\u{f5005}", folder: "\u{f5006}", agents: "" }
  : { radar: "󰚩", sessions: "󰆍", search: "󰍉", folder: "󰉖", agents: "󰚩" }

const firstSlice = midnight ? 0xf5008 : 0xf0a9e
export const SPIN = [0, 1, 2, 3, 4, 5, 6, 7, 6, 5, 4, 3, 2, 1].map((i): string => String.fromCodePoint(firstSlice + i))

/** Tokyo Night. */
export const COLORS = {
  awaiting: "#fa8996",
  working: "#edc386",
  done: "#7ed6ad",
  idle: "#697795",
  accent: "#a4daff",
  muted: "#565f89",
  keycap: "#101523",
  keyText: "#7e8cb2",
  currentKeyText: "#a4daff",
  text: "#d6d5de",
  subtext: "#a1aac6",
  detail: "#697795",
  rule: "#3b4261",
  folder: "#b69af5",
  tag: "#545c7e",
  selection: "#283457",
  match: "#ff9e64",
  title: "#b69af5",
}

export const CURRENT_KEYCAP: Record<State, string> = {
  idle: "#243654",
  working: "#443626",
  awaiting: "#432a37",
  done: "#1c3931",
}

export interface Agent {
  pane: string
  session: string
  target: string // session:window.pane
  title: string // without " - GitHub Copilot"; "-" when the agent has no title
  state: State
  since: number
}

export interface Model {
  sessions: string[] // by creation time, then by name. The session number is the place in this list, from 1.
  agents: Agent[] // in attention order: the state, then the longest wait
  top: Map<string, State> // the most urgent state of each session: awaiting, then done, then working
  count: Map<string, Record<State, number>> // the number of agents of each session in each state
  panes: Map<string, Pane>
}

export function model(snapshot: Snapshot): Model {
  const created = new Map<string, number>()
  for (const pane of snapshot.panes) if (!created.has(pane.session)) created.set(pane.session, pane.created)
  const sessions = sortBy([...created.keys()], (name): (string | number)[] => [created.get(name)!, name])

  const agents = sortBy(
    snapshot.panes
      .filter((pane): boolean => pane.command === "copilot")
      .map((pane): Agent => ({
        pane: pane.id,
        session: pane.session,
        target: `${pane.session}:${pane.window}.${pane.index}`,
        title: pane.title.replace(/ - GitHub Copilot.*$/, "").replace(/^(GitHub Copilot)?$/, "-"),
        state: STATES.find((state): boolean => state === pane.state) ?? "idle",
        since: pane.since,
      })),
    (agent): (string | number)[] => [STATES.indexOf(agent.state), agent.since, agent.session, agent.target],
  )

  const top = new Map<string, State>()
  const count = new Map(sessions.map((name): [string, Record<State, number>] => [name, { awaiting: 0, working: 0, done: 0, idle: 0 }]))
  for (const agent of agents) {
    count.get(agent.session)![agent.state]++
    const now = top.get(agent.session)
    if (
      agent.state === "awaiting" ||
      (agent.state === "done" && now !== "awaiting") ||
      (agent.state === "working" && !now)
    )
      top.set(agent.session, agent.state)
  }
  return { sessions, agents, top, count, panes: new Map(snapshot.panes.map((pane): [string, Pane] => [pane.id, pane])) }
}

/** A stable sort by a key of numbers and strings, compared in order. */
export function sortBy<T>(list: T[], key: (item: T) => (number | string)[]): T[] {
  const keys = new Map(list.map((item): [T, (number | string)[]] => [item, key(item)]))
  return list.toSorted((a, b): number => compare(keys.get(a)!, keys.get(b)!))
}

export function compare(x: (number | string)[], y: (number | string)[]): number {
  const i = x.findIndex((value, i): boolean => value !== y[i])
  if (i < 0) return 0
  return x[i] < y[i] ? -1 : 1
}

/** The place of a pane in session order: the session number, the window, the pane. */
export function position(model: Model, pane: string): number[] {
  const p = model.panes.get(pane)
  if (!p) return [-1, -1, -1]
  return [model.sessions.indexOf(p.session), p.window, p.index]
}

export function sessionOf(model: Model, pane: string): string {
  return model.panes.get(pane)?.session ?? ""
}

export function age(since: number): string {
  if (!since) return ""
  const s = Math.max(Math.floor(Date.now() / 1000) - since, 0)
  if (s < 60) return `${s}s`
  if (s < 3600) return `${Math.floor(s / 60)}m`
  if (s < 86400) return `${Math.floor(s / 3600)}h`
  return `${Math.floor(s / 86400)}d`
}

// Text for the terminal.

export const RESET = "\x1b[0m"
export const BOLD = "\x1b[1m"

export function color(hex: string): string {
  const [r, g, b] = [1, 3, 5].map((i): number => parseInt(hex.slice(i, i + 2), 16))
  return `\x1b[38;2;${r};${g};${b}m`
}

/** The number of characters (code points). */
export function width(text: string): number {
  return [...text].length
}

/** Cuts the text to n characters, with an ellipsis when it is too long. */
export function fit(text: string, n: number): string {
  const chars = [...text]
  if (chars.length <= n) return text
  return chars.slice(0, Math.max(n - 1, 0)).join("") + "…"
}

export function spaces(n: number): string {
  return " ".repeat(Math.max(n, 0))
}

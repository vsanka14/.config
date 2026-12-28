// model.ts: the model that all views read. One tmux read gives the sessions, the agents, and their states.
import type { Pane, Snapshot } from "./tmux"

/** The states, from the most urgent. The order is the attention order. */
export const STATES = ["awaiting", "working", "done", "idle"] as const
export type State = (typeof STATES)[number]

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

export function model(snapshot: Pick<Snapshot, "panes">): Model {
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
  for (const agent of agents) count.get(agent.session)![agent.state]++
  // The bar gives finished work priority over work in progress.
  for (const [name, n] of count) {
    if (n.awaiting) top.set(name, "awaiting")
    else if (n.done) top.set(name, "done")
    else if (n.working) top.set(name, "working")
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

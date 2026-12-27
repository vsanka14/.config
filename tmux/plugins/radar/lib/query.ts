// query.ts: the views that answer a question.
//   list      one agent on each line: rank, pane, session, target, label, title, row (tab separated)
//   notify    COLOR and LINE records for bars such as SketchyBar
//   cycle     the pane to go to: next, prev, or attention
//   session   the session to go to: next, prev, or N
import { age, compare, type Model, position, sessionOf, sortBy, STATES } from "./model"
import { color, COLORS, icons, RESET } from "./style"

const LABEL = { awaiting: "⏸ awaiting", working: "⚙ working", done: "✓ done", idle: "✓ idle" }

export function list(model: Model, plain: boolean): string {
  const glyph = icons()
  const off = plain ? "" : RESET
  return model.agents
    .map((agent): string => {
      const count = model.count.get(agent.session)!
      const shared = count.awaiting + count.working + count.done + count.idle > 1
      const target = [...(shared ? agent.target : agent.session)].slice(0, 26).join("")
      const on = plain ? "" : color(agent.state)
      const row = `${on}${glyph[agent.state]}  ${age(agent.since).padStart(3)}  ${target.padEnd(26)}  ${off}${agent.title}`
      const rank = STATES.indexOf(agent.state) + 1
      return [rank, agent.pane, agent.session, agent.target, on + LABEL[agent.state] + off, agent.title, row].join("\t") + "\n"
    })
    .join("")
}

export function notify(model: Model): string {
  if (!model.agents.length) return ""
  let tint = COLORS.accent
  let lines = ""
  for (const name of model.sessions) {
    const state = model.top.get(name)
    if (state !== "awaiting" && state !== "done") continue
    if (!lines || state === "awaiting") tint = COLORS[state]
    lines += `LINE\t${name}\t${state}\n`
  }
  return `COLOR\t${tint}\n${lines}`
}

/**
 * attention: the next awaiting or done agent, in attention order.
 * next and prev: the next or previous agent in session order. All of them wrap. Returns "" to stay.
 */
export function cycle(model: Model, direction: "attention" | "next" | "prev", here: string): string {
  const pane = ((): string | undefined => {
    if (direction === "attention") {
      const list = model.agents.filter((a): boolean => a.state === "awaiting" || a.state === "done").map((a): string => a.pane)
      return list[(list.indexOf(here) + 1) % list.length]
    }
    const list = sortBy(model.agents, (a): number[] => position(model, a.pane)).map((a): string => a.pane)
    const after = (pane: string): number => compare(position(model, pane), position(model, here))
    if (direction === "next") return list.find((pane): boolean => after(pane) > 0) ?? list[0]
    return list.findLast((pane): boolean => after(pane) < 0) ?? list.at(-1)
  })()
  return pane && pane !== here ? pane : ""
}

/** The session to go to, or "" to stay. `here` is the pane you are in. */
export function session(model: Model, to: string, here: string): string {
  const current = sessionOf(model, here)
  const count = model.sessions.length
  const now = model.sessions.indexOf(current) + 1
  const i = to === "next" ? (now % count) + 1 : to === "prev" ? ((now + count - 2) % count) + 1 : Number(to)
  const name = model.sessions[i - 1]
  return name && name !== current ? name : ""
}

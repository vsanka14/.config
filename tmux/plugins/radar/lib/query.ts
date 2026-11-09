// query.ts: the views that answer a question.
//   list      one agent on each line: rank, pane, session, target, label, title, row (tab separated)
//   notify    COLOR and LINE records for bars such as SketchyBar
//   cycle     the pane to go to: next, prev, or attention
//   session   the session to go to: next, prev, or N
import { age, color, compare, COLORS, GLYPH, type Model, position, RESET, sessionOf, sortBy, STATES } from "./model"

const LABEL = { awaiting: "⏸ awaiting", working: "⚙ working", done: "✓ done", idle: "✓ idle" }

export function list(model: Model, plain: boolean) {
  return model.agents
    .map((agent) => {
      const shared = model.agents.filter((other) => other.session === agent.session).length > 1
      const target = [...(shared ? agent.target : agent.session)].slice(0, 26).join("")
      const on = plain ? "" : color(COLORS[agent.state])
      const off = plain ? "" : RESET
      const row = `${on}${GLYPH[agent.state]}  ${age(agent.since).padStart(3)}  ${target.padEnd(26)}  ${off}${agent.title}`
      const rank = STATES.indexOf(agent.state) + 1
      return [rank, agent.pane, agent.session, agent.target, on + LABEL[agent.state] + off, agent.title, row].join("\t")
    })
    .map((line) => line + "\n")
    .join("")
}

export function notify(model: Model) {
  if (!model.agents.length) return ""
  const tops = model.sessions.map((name) => ({ name, top: model.top.get(name) }))
  const urgent = tops.filter((session) => session.top === "awaiting" || session.top === "done")
  const top = urgent.find((session) => session.top === "awaiting")?.top ?? urgent[0]?.top ?? "accent"
  return `COLOR\t${COLORS[top]}\n` + urgent.map((session) => `LINE\t${session.name}\t${session.top}\n`).join("")
}

/**
 * attention: the next awaiting or done agent, in attention order.
 * next and prev: the next or previous agent in session order. All of them wrap. Returns "" to stay.
 */
export function cycle(model: Model, direction: "attention" | "next" | "prev", here: string) {
  const pane = (() => {
    if (direction === "attention") {
      const list = model.agents.filter((a) => a.state === "awaiting" || a.state === "done").map((a) => a.pane)
      return list[(list.indexOf(here) + 1) % list.length]
    }
    const list = sortBy(model.agents, (a) => position(model, a.pane)).map((a) => a.pane)
    const after = (pane: string) => compare(position(model, pane), position(model, here))
    if (direction === "next") return list.find((pane) => after(pane) > 0) ?? list[0]
    return list.findLast((pane) => after(pane) < 0) ?? list.at(-1)
  })()
  return pane && pane !== here ? pane : ""
}

/** The session to go to, or "" to stay. `here` is the pane you are in. */
export function session(model: Model, to: string, here: string) {
  const current = sessionOf(model, here)
  const count = model.sessions.length
  const now = model.sessions.indexOf(current) + 1
  const i = to === "next" ? (now % count) + 1 : to === "prev" ? ((now + count - 2) % count) + 1 : Number(to)
  const name = model.sessions[i - 1]
  return name && name !== current ? name : ""
}

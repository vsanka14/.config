// view.ts: draws the panel. It gives the rows for fzf and the fzf actions for the top line.
//
// The row layout. Each row is tab separated, and fzf shows a tab as one column (--tabstop=1):
//   1 kind (H header, s session, a agent, d folder, h heading, n note)   2 id
//   3 prefix   4 name (find matches this field)   5 pad
//   6..13 status icons, one field per fill level   14 age
// fzf reads the same fields in reverse to empty the working icon.
import { age, type Agent, type Model, sessionOf, type State } from "./model"
import { BOLD, color as c, COLORS, icons, RESET } from "./style"

export interface Panel {
  agents: boolean // show the agents under their sessions (Tab)
  flat: boolean // the agents of all sessions, without the sessions (v)
  filter: State | ""
  find: 0 | 1 | 2 // 1: find mode; 2: the panel opened in find mode, and Esc closes it
  here: string // the pane under the popup
  order: string[] // the agents in the order that they first showed. A row does not move while the panel is open.
  folders?: string[] // the project folders, found the first time find needs them
}

const ICON = icons()
const SPIN = Array.from({ length: 8 }, (_, i): string => String.fromCodePoint(ICON.firstSlice + i))
const fields = SPIN.map((_, i): string => `3,4,5,${6 + i},${6 + SPIN.length}..`)
const END = ` \u2060${RESET}` // Keep fzf from stripping Kitty's styled second icon cell.
const spaces = (n: number): string => " ".repeat(Math.max(n, 0))
const width = (text: string): number => [...text].length

function fit(text: string, n: number): string {
  const chars = [...text]
  return chars.length <= n ? text : chars.slice(0, Math.max(n - 1, 0)).join("") + "…"
}

/** The fzf options: the fields to show for each spinner frame, and the colors. */
export const FZF = {
  frames: [...fields, ...fields.slice(1, -1).reverse()],
  colors: [
    `fg:${COLORS.text},bg:-1,bg+:${COLORS.selection},fg+:-1:regular,hl:${COLORS.match}:bold,hl+:${COLORS.match}:bold`,
    `pointer:${COLORS.pointer},gutter:-1,nomatch:dim,prompt:${COLORS.accent},ghost:${COLORS.detail}`,
    `query:${COLORS.text},header:-1,footer:-1,scrollbar:${COLORS.rule}`,
  ].join(","),
}

/** Returns the rows, the id of each row, and the fzf actions for the top line. */
export function view(model: Model, panel: Panel, cols: number): {
  rows: string
  ids: string[]
  prompt: string
  order: string[]
} {
  const EDGE = cols - 2 // the age ends here
  const STATUS = EDGE - 12 // start of the six-cell status heading
  const CENTER = STATUS + 3
  const rows: string[] = []
  const here = sessionOf(model, panel.here)

  // The icons of the awaiting, working, and done agents of a session, each with its number when it is more than 1.
  // Kitty draws an icon two cells wide only when a space in the same bold style comes after it.
  function counts(name: string): { start: number; frames: string[] } {
    const count = model.count.get(name)!
    const suffix = (n: number): string => (n > 1 ? `${n} ` : "")
    const cells = (n: number): number => (n ? 2 + suffix(n).length : 0)
    const span = cells(count.awaiting) + cells(count.working) + cells(count.done)
    const badge = (state: State, glyph = ICON[state]): string => {
      if (!count[state]) return ""
      return `${BOLD}${c(state)}${glyph} ${state === "idle" ? "" : suffix(count[state])}`
    }
    const awaiting = badge("awaiting")
    const done = badge("done")
    const frames = count.working
      ? SPIN.map((slice): string => awaiting + badge("working", slice) + done + END)
      : Array(SPIN.length).fill((awaiting + done || badge("idle")) + END)
    return { start: CENTER - Math.floor((span || 2) / 2), frames }
  }

  function sessionRow(number: number, name: string): void {
    const current = name === here
    const top = model.top.get(name)
    const tag = current ? " current" : ""
    const { start, frames } = counts(name)
    const room = start - 5 - width(tag)
    const shown = fit(name, room)
    const tint = current ? c("accent") : top ? c(top) : c("detail")
    const weight = current ? BOLD : ""
    rows.push(
      [
        "s",
        name,
        `${weight}${tint}${String(number).padEnd(2)}${RESET}`,
        `${weight}${current ? c("accent") : c("text")}${shown}${RESET}`,
        `${c("tag")}${tag}${spaces(room - width(shown))}`,
        ...frames,
      ].join("\t"),
    )
  }

  function agentRow(agent: Agent, last: boolean): void {
    const room = CENTER - 1 - (panel.flat ? 4 : 8)
    const title = agent.title === "-" ? "new agent" : fit(agent.title, room)
    const since = agent.state === "idle" ? "" : age(agent.since)
    const tint = BOLD + c(agent.state)
    rows.push(
      [
        "a",
        agent.pane,
        panel.flat ? " " : `${c("tree")}   ${last ? "╰─" : "├─"}${RESET}`,
        `${agent.title === "-" ? `\x1b[3m${c("detail")}` : c("subtext")}${title}${RESET}`,
        spaces(room - width(title)),
        ...SPIN.map((slice): string => `${tint}${agent.state === "working" ? slice : ICON[agent.state]} ${END}`),
        `${c("detail")}${spaces(EDGE - CENTER - 6)}${since.padStart(3)}${RESET}`,
      ].join("\t"),
    )
  }

  // An agent keeps its row while the panel is open, and new agents go last.
  const rank = new Map(panel.order.map((pane, i): [string, number] => [pane, i]))
  const agents = rank.size
    ? model.agents.toSorted((a, b): number => (rank.get(a.pane) ?? rank.size) - (rank.get(b.pane) ?? rank.size))
    : model.agents
  const matching = panel.filter ? agents.filter((a): boolean => a.state === panel.filter) : agents

  if (panel.find) rows.push("H\t-\t \t \t")
  else if (panel.flat)
    rows.push(`H\t-\t${c("detail")} \tagent\t${spaces(STATUS - 8)}status${spaces(EDGE - STATUS - 9)}age${RESET}`)
  else
    rows.push(
      `H\t-\t${c("detail")}# \tsession · agent\t${spaces(STATUS - 19)}status${spaces(EDGE - STATUS - 9)}age${RESET}`,
    )

  const before = rows.length
  if (panel.flat) matching.forEach((agent): void => agentRow(agent, false))
  else {
    const expanded = panel.agents || panel.filter || panel.find
    const groups = expanded ? Map.groupBy(panel.find ? agents : matching, (a): string => a.session) : null
    model.sessions.forEach((name, i): void => {
      const list = groups?.get(name)
      if (panel.filter && !panel.find && !list) return
      sessionRow(i + 1, name)
      list?.forEach((agent, j): void => agentRow(agent, j === list.length - 1))
    })
  }
  if (rows.length === before) {
    const note = !panel.filter
      ? ` no ${panel.flat ? "agents" : "sessions"}`
      : ` no agents are ${panel.filter}${panel.filter === "awaiting" ? " you" : ""}`
    rows.push(`n\t-\t${c("detail")}${note}${RESET}\t\t`)
  }

  if (panel.find && !panel.flat) {
    // tmux changes "." in a session name to "_"
    const folders = (panel.folders ?? []).filter(
      (folder): boolean => !model.sessions.includes(folder.replace(/\/$/, "").replace(/.*\//, "").replaceAll(".", "_")),
    )
    if (folders.length) rows.push(`h\t-\t${BOLD}${c("lavender")} directories${RESET}\t\t`)
    for (const folder of folders)
      rows.push(
        `d\t${folder}\t ${c("lavender")}${ICON.folder} ${RESET}\t${c("text")}${fit(folder.replace(/\/$/, "").replace(/.*\//, ""), EDGE - 5)}${RESET}\t`,
      )
  }

  return {
    rows: rows.join("\n") + "\n",
    ids: rows.map((row): string => row.split("\t", 2)[1]),
    prompt: prompt(),
    order: agents.map((a): string => a.pane),
  }

  // The top line has one height in all modes, so the rows never move. Find shows the input. Browse hides it and
  // shows pills: the view (and the agents after Tab), or the filter.
  function prompt(): string {
    if (panel.find)
      return `show-input+change-header()+change-prompt( ${BOLD}${c("accent")}${ICON.search}  ${RESET})+change-ghost(sessions, agents, directories)`
    // kitty draws every pill glyph across two cells (see narrow_symbols in kitty.conf), so two spaces follow it.
    const pill = (tint: string, glyph: string, count: number, word: string): string =>
      `${tint}${glyph}  ${BOLD}${count}${RESET}${c("detail")} ${word}${RESET}`
    if (panel.filter) {
      const glyph = panel.filter === "working" ? SPIN[3] : ICON[panel.filter]
      return `hide-input+change-header(${pill(c(panel.filter), glyph, matching.length, panel.filter)})`
    }
    const agentCount = pill(c("lavender"), ICON.agents, agents.length, "agents")
    if (panel.flat) return `hide-input+change-header(${agentCount})`
    const sessions = pill(c("accent"), ICON.sessions, model.sessions.length, "sessions")
    return `hide-input+change-header(${sessions}${panel.agents ? `      ${agentCount}` : ""})`
  }
}

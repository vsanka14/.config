// view.ts: draws the panel. It gives the rows for fzf and the fzf actions for the top line.
//
// The row layout. Each row is tab separated, and fzf shows a tab as one column (--tabstop=1):
//   1 kind (H header, s session, a agent, d folder, h heading, n note)   2 id
//   3 prefix   4 name (find matches this field)   5 pad
//   6..19 status icons, one field per spinner frame   20 age
// fzf shows fields 3, 4, 5, one icon field, and 20. Each 250 ms, fzf moves to the next icon field with no process.
import {
  age,
  type Agent,
  BOLD,
  color,
  COLORS,
  fit,
  GLYPH,
  type Model,
  RESET,
  sessionOf,
  sortBy,
  spaces,
  type State,
  width,
} from "./model"

export interface Panel {
  agents: boolean // show the agents under their sessions (Tab)
  flat: boolean // the agents of all sessions, without the sessions (v)
  filter: State | ""
  find: 0 | 1 | 2 // 1: find mode; 2: the panel opened in find mode, and Esc closes it
  here: string // the pane under the popup
  order: string[] // the agents in the order that they first showed. A row does not move while the panel is open.
  folders?: string[] // the project folders, found the first time find needs them
}

const SPIN = ["󰪞", "󰪟", "󰪠", "󰪡", "󰪢", "󰪣", "󰪤", "󰪥", "󰪤", "󰪣", "󰪢", "󰪡", "󰪠", "󰪟"]
const WORD_JOINER = "\u2060" // after the padding, it stops fzf from stripping Kitty's styled second icon cell
const icon = (state: State, frame: number): string => (state === "working" ? SPIN[frame] : GLYPH[state])
const c = (name: keyof typeof COLORS): string => color(COLORS[name])

/** The fzf options: the fields to show for each spinner frame, and the colors. */
export const FZF = {
  frames: SPIN.map((_, f): string => `3,4,5,${6 + f},${6 + SPIN.length}..`),
  colors: [
    `fg:${COLORS.text},bg:-1,bg+:${COLORS.selection},fg+:-1,hl:${COLORS.match}:bold,hl+:${COLORS.match}:bold`,
    `pointer:${COLORS.accent},gutter:-1,nomatch:dim,prompt:${COLORS.accent},ghost:${COLORS.detail}`,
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
  const ICONS = EDGE - 12 // the status icons start here
  const rows: string[] = []

  // The icons of the awaiting, working, and done agents of a session, each with its number when it is more than 1.
  // Kitty draws an icon two cells wide only when a space in the same bold style comes after it.
  function counts(name: string, frame: number): string {
    const count = model.count.get(name)!
    const busy = (["awaiting", "working", "done"] as const)
      .filter((state): number => count[state])
      .map((state): string => `${BOLD}${c(state)}${icon(state, frame)} ${count[state] > 1 ? `${count[state]} ` : ""}`)
      .join("")
    const idle = !busy && count.idle ? `${BOLD}${c("idle")}${GLYPH.idle} ` : ""
    return `${busy}${idle} ${WORD_JOINER}${RESET}`
  }

  function sessionRow(number: number, name: string): void {
    const current = name === sessionOf(model, panel.here)
    const top = model.top.get(name)
    const tag = current ? " current" : ""
    const shown = fit(name, ICONS - 5 - width(tag))
    const tint = current ? c("accent") : top ? c(top) : c("detail")
    rows.push(
      [
        "s",
        name,
        `${BOLD}${tint}${String(number).padEnd(2)}${RESET}`,
        `${BOLD}${current ? c("accent") : c("text")}${shown}${RESET}`,
        `${c("tag")}${tag}${spaces(ICONS - 5 - width(shown) - width(tag))}`,
        ...SPIN.map((_, f): string => counts(name, f)),
      ].join("\t"),
    )
  }

  function agentRow(agent: Agent, last: boolean): void {
    const room = panel.flat ? ICONS - 4 : ICONS - 8
    const title = agent.title === "-" ? "new agent" : fit(agent.title, room)
    const since = agent.state === "idle" ? "" : age(agent.since)
    rows.push(
      [
        "a",
        agent.pane,
        panel.flat ? " " : `${c("rule")}   ${last ? "╰─" : "├─"}${RESET}`,
        `${agent.title === "-" ? `\x1b[3m${c("detail")}` : c("subtext")}${title}${RESET}`,
        spaces(room - width(title)),
        ...SPIN.map((_, f): string => `${BOLD}${c(agent.state)}${icon(agent.state, f)}  ${WORD_JOINER}${RESET}`),
        `${c("detail")}${spaces(EDGE - ICONS - 7)}${since.padStart(3)}${RESET}`,
      ].join("\t"),
    )
  }

  // An agent keeps its row while the panel is open, and new agents go last.
  const rank = new Map(panel.order.map((pane, i): [string, number] => [pane, i]))
  const agents = sortBy(model.agents, (a): number[] => (rank.has(a.pane) ? [0, rank.get(a.pane)!] : [1, model.agents.indexOf(a)]))
  const matches = (a: Agent): boolean => !panel.filter || a.state === panel.filter

  if (panel.find) rows.push("H\t-\t \t \t")
  else if (panel.flat)
    rows.push(`H\t-\t${c("detail")} \tagent\t${spaces(ICONS - 8)}status${spaces(EDGE - ICONS - 9)}age${RESET}`)
  else
    rows.push(
      `H\t-\t${c("detail")}# \tsession · agent\t${spaces(ICONS - 19)}status${spaces(EDGE - ICONS - 9)}age${RESET}`,
    )

  const before = rows.length
  if (panel.flat) agents.filter(matches).forEach((agent): void => agentRow(agent, false))
  else
    model.sessions.forEach((name, i): void => {
      const own = agents.filter((a): boolean => a.session === name)
      if (panel.filter && !panel.find && !own.some(matches)) return
      sessionRow(i + 1, name)
      if (!(panel.agents || panel.filter || panel.find)) return
      const list = own.filter((a): boolean | 1 | 2 => panel.find || matches(a))
      list.forEach((agent, j): void => agentRow(agent, j === list.length - 1))
    })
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
    if (folders.length) rows.push(`h\t-\t${BOLD}${c("folder")} directories${RESET}\t\t`)
    for (const folder of folders)
      rows.push(
        `d\t${folder}\t ${c("folder")}󰉖${RESET}\t${c("text")}${fit(folder.replace(/\/$/, "").replace(/.*\//, ""), EDGE - 4)}${RESET}\t`,
      )
  }

  return {
    // The first row is blank: fzf shows it and the column header as the two header lines.
    rows: ["H\t-\t \t\t", ...rows].join("\n") + "\n",
    ids: rows.map((row): string => row.split("\t")[1]),
    prompt: prompt(),
    order: agents.map((a): string => a.pane),
  }

  // The top line has one height in all modes, so the rows never move. Find shows the input. Browse hides it and
  // shows pills: the view (and the agents after Tab), or the filter.
  function prompt(): string {
    if (panel.find)
      return `show-input+change-header()+change-prompt( ${BOLD}${c("accent")}󰍉  ${RESET})+change-ghost(sessions, agents, directories)`
    const pill = (tint: string, glyph: string, count: number, word: string): string =>
      `${tint}${glyph} ${BOLD}${count}${RESET}${c("detail")} ${word}${RESET}`
    // kitty draws these glyphs across two cells (see narrow_symbols in kitty.conf), so each gets one more space.
    const agents = pill(c("accent"), "󰚩 ", model.agents.length, "agents")
    if (panel.filter)
      return `hide-input+change-header(${pill(c(panel.filter), icon(panel.filter, 3), model.agents.filter(matches).length, panel.filter)})`
    if (panel.flat) return `hide-input+change-header(${agents})`
    const sessions = pill(c("accent"), "󰆍 ", model.sessions.length, "sessions")
    return `hide-input+change-header(${sessions}${panel.agents ? `${c("rule")}  │  ${agents}` : ""})`
  }
}

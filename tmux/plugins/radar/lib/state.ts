// state.ts: the agent state machine. It is the only code that writes the agent state of a pane:
//   @radar_state   awaiting, working, done, or idle
//   @radar_since   the time of the last change, in epoch seconds
//   @radar_session the session ID of the agent, from its hooks. `radar save` writes it to a file to resume it later.
//
//   event   new state
//   start   idle, but a working or awaiting agent keeps its state (a resumed session)
//   work    working
//   ask     awaiting
//   stop    done when it was working, else idle. Idle when you look at the pane: it is the current pane of a
//           client whose terminal has focus. This needs focus-events on; without it, stop always gives done.
//   error   idle
//   end     no state: the options go away
//
// A change is two tmux calls: one reads, and one writes the state and the status bar.
import { model } from "./model"
import { COLORS, CURRENT_KEYCAP } from "./style"
import { parse, read, type Snapshot, tmuxAll } from "./tmux"

export const EVENTS = ["start", "work", "ask", "stop", "error", "end"] as const
export type Event = (typeof EVENTS)[number]

/** Moves the agent in a pane to its next state. Returns false when the pane is not there. */
export function event(id: string, event: Event, session = ""): boolean {
  const snapshot = parse(read())
  const pane = snapshot.panes.find((pane): boolean => pane.id === id)
  if (!pane) return false
  // A new ID comes when you resume or start another session in the same agent.
  const ids = session && session !== pane.agentSession ? [["set-option", "-p", "-t", id, "@radar_session", session]] : []
  if (event === "start" && (pane.state === "working" || pane.state === "awaiting")) {
    tmuxAll(ids)
    return true
  }

  if (event === "end") {
    pane.state = ""
    pane.since = 0
    refresh(snapshot, [
      ["set-option", "-pu", "-t", id, "@radar_state"],
      ["set-option", "-pu", "-t", id, "@radar_since"],
      ["set-option", "-pu", "-t", id, "@radar_session"],
    ])
    return true
  }

  const seen = snapshot.clients.some((client): boolean => client.sees && client.pane === id)
  const next = {
    start: "idle",
    work: "working",
    ask: "awaiting",
    stop: pane.state === "working" && !seen ? "done" : "idle",
    error: "idle",
  }
  pane.state = next[event]
  pane.since = Math.floor(Date.now() / 1000)
  refresh(snapshot, [
    ["set-option", "-p", "-t", id, "@radar_state", pane.state],
    ["set-option", "-p", "-t", id, "@radar_since", String(pane.since)],
    ...ids,
  ])
  return true
}

/** A done agent that you look at becomes idle. */
export function ack(id: string): void {
  const snapshot = parse(read())
  const pane = snapshot.panes.find((pane): boolean => pane.id === id)
  if (pane?.state !== "done") return
  pane.state = "idle"
  refresh(snapshot, [["set-option", "-p", "-t", id, "@radar_state", "idle"]])
}

/**
 * Writes `writes` and the status bar in one tmux call, then runs @radar-on-change. `snapshot` already has the
 * changes of `writes`. The keycap background marks the current session. The number shows the color of
 * the most urgent agent. One session shows nothing.
 */
export function refresh(snapshot: Snapshot, writes: string[][] = [], notify = true): void {
  const m = model(snapshot)
  const digits = m.sessions.length <= 10 ? 1 : String(m.sessions.length).length
  function keycap(i: number, selected: boolean): string {
    const top = m.top.get(m.sessions[i])
    const key = (i === 9 ? "0" : String(i + 1)).padStart(digits)
    const bg = selected ? CURRENT_KEYCAP[top ?? "idle"] : COLORS.keycap
    const fg = COLORS[top ?? (selected ? "accent" : "keyText")]
    // Two three-quarter blocks leave a half-cell gap between adjacent keycaps.
    const edge = `#[fg=${bg},bg=default,nobold]`
    return `${edge}🮊#[fg=${fg},bg=${bg}]${key}${edge}▊`
  }
  const inactive = m.sessions.map((_, i): string => keycap(i, false))
  tmuxAll([
    ...writes,
    ...m.sessions.map((name, i): string[] => [
      "set-option",
      "-q",
      "-t",
      `=${name}:`,
      "@radar-status-text",
      m.sessions.length < 2 ? "" : inactive.with(i, keycap(i, true)).join("") + "#[default]",
    ]),
    ["refresh-client", "-S"],
  ])
  if (notify && snapshot.onChange)
    Bun.spawn(["/bin/sh", "-c", snapshot.onChange], { stdio: ["ignore", "ignore", "ignore"] }).unref()
}

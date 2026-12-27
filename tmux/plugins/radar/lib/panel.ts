// panel.ts: the panel driver. The panel is fzf in a tmux popup. This file keeps the state of the panel and does its
// keys; view.ts draws it. fzf runs radar for these commands, and each prints fzf actions:
//   panel                     open the panel. RADAR_PANE: the pane under the popup. RADAR_SEARCH=1: find only.
//   _reload ID CUR            read tmux again and draw. An open panel does this each 2 s, and on r.
//   _key ID KEY KIND TARGET   do a key, then draw from the last read
//   _go KIND TARGET           go to a session (s), an agent (a), or a project folder (d)
// The files of a panel, in $STATE/panels: ID.json (the state), ID.rows (the rows that fzf loads), and ID.pos (the
// row to select after a reload).
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs"
import { ICON, model } from "./model"
import { open, projects } from "./projects"
import { session } from "./query"
import { goPane, goSession, parse, quote, RADAR, read, STATE, tmux } from "./tmux"
import { FZF, type Panel, view } from "./view"

const env = process.env
const DIR = `${STATE}/panels`
// In browse mode these letters are keys. Find mode unbinds them, so you can type them.
const LETTERS = "j,k,g,G,l,a,w,d,i,v,q,r,/"
const KEYS = ["a", "w", "d", "i", "v", "/", "tab", "ctrl-x", "esc", "bspace", ..."0123456789"]

interface Saved extends Panel {
  tmux: string // the last tmux read: a key draws from it, so it starts no tmux
  prompt: string // the last top line: when it and ID.rows did not change, the action is `ignore`
}

const file = (id: string, ext: string): string => `${DIR}/${id}.${ext}`

/** Draws the panel, and returns the fzf actions. `cur` is the id of the selected row, to keep it selected. */
function draw(id: string, state: Saved, cur = "", options: { live?: boolean; opening?: boolean } = {}): string {
  if (options.live) state.tmux = read()
  if (state.find && !state.folders) state.folders = projects() // the first time find needs them: not at open
  const next = view(model(parse(state.tmux)), state, Number(env.FZF_COLUMNS) || 60)
  state.order = next.order
  const rows = file(id, "rows")
  const changed =
    options.opening || next.prompt !== state.prompt || !existsSync(rows) || readFileSync(rows, "utf8") !== next.rows
  state.prompt = next.prompt
  writeFileSync(file(id, "json"), JSON.stringify(state))
  if (!changed) return "ignore"
  writeFileSync(rows, next.rows)
  if (options.opening) return next.prompt // fzf reads the first rows on stdin

  // The panel keeps the selection itself. fzf's --track --id-nth drops (does not queue) each key that comes while fzf
  // reloads. The result event selects the row when fzf shows the new row count.
  const row = env.FZF_QUERY ? -1 : next.ids.indexOf(cur, 1)
  if (row > 0) writeFileSync(file(id, "pos"), `${next.ids.length - 1} pos(${row})+unbind(result)\n`)
  return `${row > 0 ? "rebind(result)+" : ""}reload-sync(cat ${quote(file(id, "rows"))})+${next.prompt}`
}

/** Does a key, and returns the fzf actions. */
function key(id: string, state: Saved, name: string, kind: string, target: string): string {
  const query = env.FZF_QUERY ?? ""
  if (name === "enter") return ["s", "a", "d"].includes(kind) ? `become(${RADAR} _go ${kind} ${quote(target)})` : ""
  if (name === "bspace") return query || state.find === 2 ? "backward-delete-char" : key(id, state, "esc", kind, target)
  if (name === "/") {
    state.find = 1
    return `unbind(${LETTERS})+` + draw(id, state, target)
  }
  if (name === "esc" && state.find === 1) {
    state.find = 0
    // fzf does not search again after clear-query when hide-input is in the same chain, so search() comes last.
    return `clear-query+rebind(${LETTERS})+` + draw(id, state, target) + "+search()"
  }
  if (name === "esc" && !state.filter && !state.flat) return "abort"
  if (name === "esc" && state.filter) state.filter = ""
  else if (name === "esc" || name === "v") {
    state.flat = !state.flat
    tmux("set-option", "-g", "@radar-panel-view", state.flat ? "agents" : "sessions")
  }
  if (name === "tab") state.agents = !state.agents
  if (name in FILTERS) {
    const filter = FILTERS[name as keyof typeof FILTERS]
    state.filter = state.filter === filter ? "" : filter
  }
  if (name === "ctrl-x" && kind === "s") tmux("kill-session", "-t", `=${target}`)
  if (/^\d$/.test(name)) {
    if (state.find && query) return `put(${name})`
    const to = session(model(parse(state.tmux)), name === "0" ? "10" : name, "")
    return to ? `become(${RADAR} _go s ${quote(to)})` : ""
  }
  return draw(id, state, target, { live: name === "ctrl-x" })
}

const FILTERS = { a: "awaiting", w: "working", d: "done", i: "idle" } as const

/** Opens the panel in this terminal, and returns the exit code of fzf. */
export async function show(): Promise<number> {
  if (!Bun.which("fzf")) {
    console.error("radar: the panel needs fzf")
    await Bun.sleep(2000)
    return 1
  }
  mkdirSync(DIR, { recursive: true })
  const id = String(process.pid)
  const cleanup = (): void => ["json", "rows", "pos"].forEach((ext): void => rmSync(file(id, ext), { force: true }))
  for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"] as const)
    process.on(signal, (): never => {
      cleanup()
      process.exit(130)
    })

  // In a popup, display-message sees the pane under the popup.
  const text = read()
  const snapshot = parse(text)
  const state: Saved = {
    agents: false,
    flat: snapshot.view === "agents",
    filter: "",
    find: env.RADAR_SEARCH === "1" ? 2 : 0,
    here: env.RADAR_PANE || snapshot.here,
    order: [],
    tmux: text,
    prompt: "",
  }
  env.FZF_COLUMNS ||= String(process.stdout.columns || 60)
  const start = (state.find ? `unbind(${LETTERS})+` : "") + draw(id, state, "", { opening: true })
  const run = (command: string): string => `transform(${RADAR} ${command})`
  const reload = run(`_reload ${id} {2}`)
  const enter = run(`_key ${id} enter {1} {2}`)

  // prettier-ignore
  const fzf = Bun.spawn([
    "fzf", "--ansi", "--layout=reverse", "--info=hidden", "--no-separator", "--footer-border=none", "--delimiter=\t",
    `--with-nth=${FZF.frames[0]}`, "--nth=2", "--tabstop=1", "--header-lines=2", "--no-input", "--pointer=▌",
    "--marker=", "--gutter= ", "--gutter-raw= ", "--highlight-line", `--prompt= ${ICON.search}  `, "--no-mouse",
    `--color=${FZF.colors}`,
    `--bind=start:unbind(result)+${start}`,
    // Apply pos() only after fzf loads the new row count.
    `--bind=result:transform(read -r n l < ${quote(file(id, "pos"))}; [ "$n" = "$FZF_TOTAL_COUNT" ] && echo "$l")`,
    // transform, not bg-transform: fzf runs one transform at a time, so two commands never write ID.json together.
    `--bind=every(2):${reload}`, `--bind=r:${reload}`,
    `--bind=every(0.25):change-with-nth(${FZF.frames.join("|")})`,
    "--bind=j:down,k:up,ctrl-j:down,ctrl-n:down,ctrl-k:up,ctrl-p:up,g:first,G:last,home:first,end:last",
    "--bind=change:best", "--bind=q:abort,alt-space:abort,alt-a:abort,alt-s:abort,ctrl-c:abort",
    `--bind=enter:${enter},l:${enter}`,
    ...KEYS.map((k): string => `--bind=${k}:${run(`_key ${id} ${k} {1} {2}`)}`),
  ], {
    stdin: Bun.file(file(id, "rows")),
    stdout: "inherit",
    stderr: "inherit",
    env: { ...env, FZF_DEFAULT_OPTS: "", FZF_DEFAULT_OPTS_FILE: "", SHELL: "/bin/sh" },
  })
  const code = await fzf.exited
  cleanup()
  if (code === 2) await old()
  return code
}

/** fzf exits with 2 when it does not know an option. If this fzf is too old for the panel, say so. */
async function old(): Promise<void> {
  const version = Bun.spawnSync(["fzf", "--version"]).stdout.toString().trim()
  const [major = 0, minor = 0] = version.split(".").map(Number)
  if (major > 0 || minor >= 73) return
  console.error(`radar: the panel needs fzf 0.73 or later (for every), not ${version}`)
  await Bun.sleep(2000)
}

/** The fzf commands: _reload, _key, and _go. They print fzf actions. */
export async function command(name: string, args: string[]): Promise<string> {
  if (name === "_go") {
    if (args[0] === "a") goPane(args[1])
    if (args[0] === "s") goSession(args[1])
    if (args[0] === "d") goSession(open(args[1]))
    return ""
  }
  const id = args[0]
  if (!existsSync(file(id, "json"))) return "" // the panel is closed
  const state: Saved = await Bun.file(file(id, "json")).json()
  if (name === "_reload") return draw(id, state, args[1], { live: true })
  return key(id, state, args[1], args[2] ?? "", args[3] ?? "")
}

// main.ts: radar: agent status and sessions for tmux. No daemon: each command reads tmux, acts, and exits.
//
// The modules, in reading order:
//   tmux.ts      runs tmux, and reads the options, panes, and clients in one call (Pane, Snapshot)
//   model.ts     the sessions, the agents, and their states (Agent, Model)
//   style.ts     terminal colors and icons
//   copilot.ts   the Copilot CLI hook file, and its hooks as state events
//   state.ts     the agent state machine and the status bar: the only writer of @radar_state
//   query.ts     the list, notify, cycle, and session views
//   view.ts      draws the fzf panel (Panel)
//   panel.ts     runs the fzf panel and its keys
//   projects.ts  the project folders, and a session for each
//   resume.ts    saves the agents to a file, and resumes them after tmux restarts
import { mkdirSync, mkdtempSync, renameSync, rmSync, writeFileSync } from "node:fs"
import { dirname } from "node:path"
import { tmpdir } from "node:os"
import { type Agent, model } from "./model"
import { cycle, list, notify, session } from "./query"
import { COLORS, icons } from "./style"
import { goPane, goSession, option, parse, quote, RADAR, read, readList, tmux, tmuxAll } from "./tmux"

const env = process.env
const [name = "", ...args] = process.argv.slice(2)
const usage = (text: string): number => {
  console.error(`usage: radar ${text}`)
  return 2
}

async function main(): Promise<number> {
  // No command: find sessions, agents, and folders, then go to the selection. Outside tmux, this starts the server
  // (with no session, so exit-empty keeps it up while you choose) and attaches.
  if (name === "") {
    const { show } = await import("./panel")
    env.RADAR_SEARCH = "1"
    if (env.TMUX) return show()
    tmux("start-server", ";", "set", "-s", "exit-empty", "off")
    const dir = mkdtempSync(`${tmpdir()}/radar.`)
    env.RADAR_ATTACH = `${dir}/target`
    await show()
    const target = (
      await Bun.file(env.RADAR_ATTACH)
        .text()
        .catch((): string => "")
    ).trim()
    rmSync(dir, { recursive: true, force: true })
    tmux("set", "-s", "exit-empty", "on")
    if (!target) return 0
    return Bun.spawn(["tmux", "attach-session", "-t", target], { stdio: ["inherit", "inherit", "inherit"] }).exited
  }

  if (name === "event") {
    const { EVENTS, event } = await import("./state")
    const next = EVENTS.find((e): boolean => e === args[1])
    if (!next) return usage(`event PANE ${EVENTS.join("|")}`)
    return event(args[0], next) ? 0 : 1
  }

  if (name === "ack") {
    const { ack } = await import("./state")
    ack(args[0])
    return 0
  }

  if (name === "refresh") {
    const { refresh } = await import("./state")
    refresh(parse(read()), [], args[0] === "--notify")
    return 0
  }

  // Silent, because a tmux-resurrect hook runs them in run-shell, and output opens a view over the pane.
  if (name === "save" || name === "restore") {
    const resume = await import("./resume")
    resume[name](args[0])
    return 0
  }

  if (name === "list") {
    if (args[0] === "--json") {
      if (args.length !== 1 && !(args.length === 3 && args[1] === "--session-of" && /^%\d+$/.test(args[2])))
        return usage("list --json [--session-of PANE]")
      const m = model({ panes: readList(args[2]) })
      const agents = m.agents.map((agent): Agent & { path?: string } => {
        const pane = m.panes.get(agent.pane)!
        return { ...agent, title: pane.title, path: pane.path }
      })
      console.log(JSON.stringify(agents))
      return 0
    }
    if (args.length) return usage("list [--json [--session-of PANE]]")
    process.stdout.write(list(model(parse(read())), Boolean(env.NO_COLOR)))
    return 0
  }

  if (name === "notifications") {
    process.stdout.write(notify(model(parse(read()))))
    return 0
  }

  if (name === "cycle") {
    const direction = args[0]
    if (direction !== "attention" && direction !== "next" && direction !== "prev")
      return usage("cycle attention|next|prev PANE")
    const pane = cycle(model(parse(read())), direction, args[1] || env.TMUX_PANE || "")
    if (pane) goPane(pane)
    else tmux("display-message", `${icons().agents}  ${direction === "attention" ? "no agent needs you" : "no other agent"}`)
    return 0
  }

  if (name === "session") {
    if (!/^(next|prev|\d\d?)$/.test(args[0] ?? "")) return usage("session next|prev|N PANE")
    const to = session(model(parse(read())), args[0], args[1] || env.TMUX_PANE || "")
    if (to) goSession(to)
    return 0
  }

  if (name === "panel") return (await import("./panel")).show()

  if (name === "_reload" || name === "_key" || name === "_go") {
    process.stdout.write(await (await import("./panel")).command(name, args))
    return 0
  }

  if (name === "setup" && args[0] === "install") {
    const { descriptor, HOOK_FILE } = await import("./copilot")
    mkdirSync(dirname(HOOK_FILE), { recursive: true })
    writeFileSync(`${HOOK_FILE}.tmp`, descriptor(`${RADAR} hook`))
    renameSync(`${HOOK_FILE}.tmp`, HOOK_FILE) // a running agent never reads half a file
    console.log(`installed ${HOOK_FILE}`)
    return 0
  }

  // radar.tmux runs init: the hooks, the status fragment, and the keys.
  if (name === "init") {
    // A done agent becomes idle when you look at its pane. The check is a format, so most focus changes start no process.
    const ack = `if-shell -F '#{==:#{@radar_state},done}' ${quote(`run-shell -b ${quote(`${RADAR} ack #{pane_id}`)}`)}`
    const refresh = `run-shell -b ${quote(`${RADAR} refresh --notify`)}`
    tmuxAll([
      ...["after-select-pane", "after-select-window", "client-session-changed", "pane-focus-in"].map((hook): string[] => [
        "set-hook",
        "-g",
        `${hook}[90]`,
        ack,
      ]),
      ...["session-created", "session-closed", "session-renamed"].map((hook): string[] => [
        "set-hook",
        "-g",
        `${hook}[90]`,
        refresh,
      ]),
    ])

    const right = option("status-right")
    if (!right.endsWith("#{@radar-status-text}"))
      tmux("set-option", "-g", "status-right", right + "#{@radar-status-text}")

    const width = Number(option("@radar-panel-width")) || 60
    tmux("bind-key", "-n", "M-Space", "display-popup", "-E", "-b", "rounded", "-x", "0", "-y", "0", "-w", String(width),
      "-h", "100%", "-T", `#[fg=${COLORS.popupTitle},bold] ${icons().radar}  radar `,
      "-e", `FZF_COLUMNS=${width - 2}`, `${RADAR} panel`) // prettier-ignore
    const keys = [
      ["M-a", "cycle attention"],
      ["M-'", "cycle next"],
      ["M-;", "cycle prev"],
      ["M->", "session next"],
      ["M-<", "session prev"],
      ...[..."123456789"].map((n): string[] => [`M-${n}`, `session ${n}`]),
    ]
    tmuxAll(keys.map(([key, action]): string[] => ["bind-key", "-n", key, "run-shell", "-b", `${RADAR} ${action} '#{pane_id}'`]))
    tmux("run-shell", "-b", `${RADAR} refresh`)
    return 0
  }

  return usage("[hook|event|ack|refresh|save|restore|list|notifications|cycle|session|panel|setup install|init]")
}

process.exitCode = await main()

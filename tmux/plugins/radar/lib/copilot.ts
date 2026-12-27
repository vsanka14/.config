// copilot.ts: the GitHub Copilot CLI hooks. `radar setup` writes the hook file, and each hook runs `radar hook NAME`
// with the event JSON on stdin. This file changes a hook into a radar event, and gives its session ID.
import type { Event } from "./state"

export const HOOK_FILE = `${process.env.COPILOT_HOME || `${process.env.HOME}/.copilot`}/hooks/tmux-agent-status.json`

const WORK = [
  "userPromptSubmitted",
  "permissionRequest",
  "postToolUse",
  "postToolUseFailure",
  "subagentStart",
  "subagentStop",
]
const ASK_TOOLS = ["ask_user", "AskUserQuestion", "exit_plan_mode"]
const ASK_NOTIFICATIONS = ["permission_prompt", "elicitation_dialog"]
const HOOKS = [...WORK, "sessionStart", "notification", "preToolUse", "errorOccurred", "agentStop", "sessionEnd"]

/** The parts of the hook JSON that radar reads. */
interface Body {
  sessionId?: string
  toolName?: string
  tool_name?: string
  toolCalls?: { name: string }[]
  notification_type?: string
}

export async function hook(name: string): Promise<void> {
  const pane = process.env.TMUX_PANE
  if (!pane || !/^%\d+$/.test(pane)) return
  const body: Body = JSON.parse((await Bun.stdin.text()) || "{}")
  const next = event(name, body)
  if (!next) return
  const state = await import("./state")
  state.event(pane, next, typeof body.sessionId === "string" ? body.sessionId : "")
}

function event(hook: string, body: Body): Event | undefined {
  if (hook === "sessionStart") return "start"
  if (WORK.includes(hook)) return "work"
  if (hook === "preToolUse") return ASK_TOOLS.includes(tool(body)) ? "ask" : "work"
  if (hook === "notification") return ASK_NOTIFICATIONS.includes(body.notification_type ?? "") ? "ask" : undefined
  // The last failed retry also says recoverable, and no agentStop comes after it. A retry that works sends a
  // work hook later.
  if (hook === "errorOccurred") return "error"
  if (hook === "agentStop") return "stop"
  if (hook === "sessionEnd") return "end"
}

/** The command that resumes a session in a shell. Only a safe ID gets a command, because the shell runs it. */
export function resume(id: string): string | undefined {
  if (/^[\w-]+$/.test(id)) return `copilot --resume=${id}`
}

/** The tool of a preToolUse call: toolName, or the first name in toolCalls, but ask_user when one of them is. */
function tool(body: Body): string {
  const names = body.toolCalls?.map((call): string => call.name) ?? []
  return body.toolName ?? body.tool_name ?? (names.includes("ask_user") ? "ask_user" : (names[0] ?? ""))
}

/** The hook file. `command` runs `radar hook`. */
export function descriptor(command: string): string {
  const hooks = HOOKS.map((hook): string => {
    const matcher = hook === "notification" ? `"matcher": "${ASK_NOTIFICATIONS.join("|")}", ` : ""
    return `    "${hook}": [{ "type": "command", ${matcher}"command": ${JSON.stringify(`${command} ${hook}`)}, "timeoutSec": 5 }]`
  })
  return `{\n  "version": 1,\n  "disableAllHooks": false,\n  "hooks": {\n${hooks.join(",\n")}\n  }\n}\n`
}

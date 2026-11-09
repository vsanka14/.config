// copilot.ts: the GitHub Copilot CLI adapter.
import type { Adapter, RadarEvent } from "./adapter";

const env = process.env;
const HOOKS = ["sessionStart", "userPromptSubmitted", "permissionRequest", "notification", "preToolUse", "postToolUse",
  "postToolUseFailure", "errorOccurred", "agentStop", "sessionEnd", "subagentStart", "subagentStop"];
const WORK = ["userPromptSubmitted", "permissionRequest", "postToolUse", "postToolUseFailure", "subagentStart",
  "subagentStop"];
const ASK_TOOLS = ["ask_user", "AskUserQuestion", "exit_plan_mode"];
const ASK_NOTIFICATIONS = ["permission_prompt", "elicitation_dialog"];

/** The tool of a preToolUse call: toolName, or the first name in toolCalls (ask_user when one of them is). */
function toolOf(json: any): string {
  const tool = json.toolName ?? json.tool_name;
  if (typeof tool === "string" && tool) return tool;
  const names: unknown[] = Array.isArray(json.toolCalls) ? json.toolCalls.map((call: any) => call?.name) : [];
  return names.includes("ask_user") ? "ask_user" : String(names.find((name) => typeof name === "string") ?? "");
}

const copilot: Adapter = {
  name: "Copilot",
  commands: "copilot",
  title: "GitHub Copilot",
  hookFile: env.RADAR_COPILOT_DESCRIPTOR ||
    `${env.RADAR_COPILOT_HOOK_DIR || `${env.COPILOT_HOME || `${env.HOME}/.copilot`}/hooks`}/tmux-agent-status.json`,

  descriptor(command) {
    const hooks = HOOKS.map((hook) => {
      const matcher = hook === "notification" ? `"matcher": "${ASK_NOTIFICATIONS.join("|")}", ` : "";
      return `    "${hook}": [{ "type": "command", ${matcher}"command": "${command} ${hook}", "timeoutSec": 5 }]`;
    });
    return `{\n  "version": 1,\n  "disableAllHooks": false,\n  "hooks": {\n${hooks.join(",\n")}\n  }\n}\n`;
  },

  event(hook, body): RadarEvent | undefined {
    let json: any;
    try {
      json = body.trim() ? JSON.parse(body) : {};
    } catch {
      return;
    }
    if (typeof json !== "object" || json === null) return;
    const name = hook ?? [json.hookEventName, json.hookName, json.eventName, json.event].find((v) => typeof v === "string");
    if (name === "sessionStart") return "start";
    if (WORK.includes(name ?? "")) return "work";
    if (name === "preToolUse") return ASK_TOOLS.includes(toolOf(json)) ? "ask" : "work";
    if (name === "notification") return ASK_NOTIFICATIONS.includes(json.notification_type) ? "ask" : undefined;
    if (name === "errorOccurred") return json.recoverable === true ? "work" : "error";
    if (name === "abort") return "error";
    if (name === "agentStop") return "stop";
    if (name === "sessionEnd") return "end";
  },
};

export default copilot;

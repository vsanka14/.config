// init.ts: radar.tmux runs `radar init`. It sets three parts, and you can turn off the optional ones:
//   required   the option defaults, and the hooks that keep the state and the status bar correct
//   @radar-status on|off   the default status fragment at the end of status-right
//   @radar-keys on|off     the default keys; an empty key option binds nothing
// Each part is a separate tmux call: in one call, a command that fails stops the commands after it.
import { THEME } from "./model";
import { SELF } from "./paths";
import { quote, tmux, tmuxAll } from "./tmux";

const FRAGMENT = "#{@radar-status-text}";

export function init() {
  // The global options that are set, also when they are empty.
  const set = new Map<string, string>();
  for (const line of tmux("show-options", "-g").out.split("\n")) {
    const match = line.match(/^(@\S+)(?: (.*))?$/);
    if (match) set.set(match[1], unquote(match[2] ?? ""));
  }
  const option = (name: string, fallback: string) => (set.has(name) ? set.get(name)! : fallback);
  const value = (name: string) => set.get(name) ?? "";

  const defaults = [["@radar-status", "on"], ...THEME.map(([name, hex]) => [`@radar-color-${name}`, hex])]
    .filter(([name]) => !value(name));
  tmuxAll(defaults.map(([name, fallback]) => ["set-option", "-gq", name, fallback]));
  for (const [name, fallback] of defaults) set.set(name, fallback);

  const run = quote(SELF);
  // A done agent becomes idle when you look at its pane. The check is a format, so most focus changes start no process.
  const ack = `if-shell -F '#{==:#{@radar_state},done}' ${quote(`run-shell -b ${quote(`${run} ack #{pane_id}`)}`)}`;
  tmuxAll([
    ...["after-select-pane", "after-select-window", "client-session-changed", "pane-focus-in"]
      .map((hook) => ["set-hook", "-g", `${hook}[90]`, ack]),
    ...["session-created", "session-closed", "session-renamed"]
      .map((hook) => ["set-hook", "-g", `${hook}[90]`, `run-shell -b ${quote(`${run} refresh --notify`)}`]),
  ]);

  let right = tmux("show-option", "-gqv", "status-right").out.replace(/\n$/, "");
  const old = value("@radar-fragment");
  if (old && right.endsWith(old)) right = right.slice(0, -old.length);
  if (right.endsWith(FRAGMENT)) right = right.slice(0, -FRAGMENT.length);
  if (option("@radar-status", "on") === "on") right += FRAGMENT;
  tmuxAll([["set-option", "-gq", "@radar-fragment", FRAGMENT], ["set-option", "-g", "status-right", right]]);

  if (option("@radar-keys", "on") !== "off") {
    const key = option("@radar-panel-key", "M-Space");
    const width = Number(option("@radar-panel-width", "60"));
    if (key)
      tmux("bind-key", "-n", key, "display-popup", "-E", "-b", "rounded", "-x", "0", "-y", "0", "-w", String(width),
        "-h", "100%", "-S", `fg=${value("@radar-color-rule")}`, "-T", `#[fg=${value("@radar-color-title")},bold] 󰚩 radar `,
        "-e", `FZF_COLUMNS=${width - 2}`, `${run} panel`);

    // The Alt ladder: M-; M-' (agents), M-a (the next agent that needs you), M-< M-> (sessions), M-1..9.
    const ladder = [["cycle-attention-key", "M-a", "cycle attention"], ["cycle-next-key", "M-'", "cycle next"],
      ["cycle-prev-key", "M-;", "cycle prev"], ["session-next-key", "M->", "session next"],
      ["session-prev-key", "M-<", "session prev"]];
    for (const [name, fallback, action] of ladder) {
      const key = option(`@radar-${name}`, fallback);
      if (key) tmux("bind-key", "-n", key, "run-shell", "-b", `${run} ${action} '#{pane_id}'`);
    }
    const prefix = option("@radar-session-jump-prefix", "M-");
    if (prefix)
      tmuxAll([..."123456789"].map((n) => ["bind-key", "-n", `${prefix}${n}`, "run-shell", "-b",
        `${run} session ${n} '#{pane_id}'`]));
  }

  tmux("run-shell", "-b", `${run} refresh`);
}

/** show-options quotes a value with spaces or special characters; this reads it back. */
function unquote(text: string): string {
  if (text.startsWith('"') && text.endsWith('"') && text.length > 1)
    return text.slice(1, -1).replace(/\\(.)/g, "$1");
  if (text.startsWith("'") && text.endsWith("'") && text.length > 1) return text.slice(1, -1);
  return text.replace(/\\(.)/g, "$1");
}

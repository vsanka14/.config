// tmux.ts: run tmux, and read the options, panes, and clients in one call.

/** tmux reads an argument that ends in ";" as a command separator. "\;" keeps the ";". A lone ";" separates. */
const escape = (arg: string) => (arg !== ";" && arg.endsWith(";") ? `${arg.slice(0, -1)}\\;` : arg);

function run(argv: string[]) {
  const result = Bun.spawnSync(["tmux", ...argv], { stdin: "ignore", stdout: "pipe", stderr: "ignore" });
  return { ok: result.exitCode === 0, out: result.stdout.toString() };
}

/** Runs one tmux command. stderr is discarded: radar must be silent in hooks and keys. */
export const tmux = (...args: string[]) => run(args.map(escape));

/** Runs commands in one tmux call. tmux runs them in order and stops at the first that fails. */
export function tmuxAll(commands: string[][]) {
  return commands.length ? run(commands.flatMap((command, i) => [...(i ? [";"] : []), ...command.map(escape)])) : null;
}

/** Expands tmux formats, for example "#{@radar-panel-sort}". Returns one value for each format. */
export function formats(...list: string[]): string[] {
  const values = tmux("display-message", "-p", list.join("\t")).out.replace(/\n$/, "").split("\t");
  return list.map((_, i) => values[i] ?? "");
}

/** Quotes a word for sh. */
export const quote = (word: string) => `'${word.replaceAll("'", `'\\''`)}'`;

export interface Pane {
  id: string;
  pid: string;
  session: string;
  created: number;
  window: number;
  index: number;
  state: string; // @radar_state: empty when no agent event came
  since: number; // @radar_since, in epoch seconds
  tty: string;
  command: string; // the foreground command
  title: string;
}

export interface Client {
  pane: string;
  sees: boolean; // focus-events is on, and the terminal of the client has focus
}

export interface Snapshot {
  fields: Record<string, string>; // the values of the formats that the caller asked for
  panes: Pane[];
  clients: Client[];
}

const PANE = "#{pane_id}\t#{pane_pid}\t#{session_name}\t#{session_created}\t#{window_index}\t#{pane_index}\t" +
  "#{@radar_state}\t#{@radar_since}\t#{pane_tty}\t#{pane_current_command}\t#{pane_title}";
const CLIENT = "client\t#{&&:#{focus-events},#{m:*focused*,#{client_flags}}}\t#{pane_id}";

/**
 * One tmux call: the fields (name to format) on the first line, then one line for each pane and each client.
 * The panel keeps this text, so a key draws again with no tmux call.
 */
export function readTmux(fields: Record<string, string>): string {
  const head = Object.values(fields).join("\t");
  return tmux("-u", "display-message", "-p", head, ";", "list-panes", "-a", "-F", PANE, ";", "list-clients", "-F", CLIENT)
    .out;
}

export function parseSnapshot(text: string, fields: Record<string, string>): Snapshot {
  const [head = "", ...lines] = text.split("\n");
  const values = head.split("\t");
  const snapshot: Snapshot = { fields: {}, panes: [], clients: [] };
  Object.keys(fields).forEach((name, i) => (snapshot.fields[name] = values[i] ?? ""));
  for (const line of lines) {
    const f = line.split("\t");
    if (f[0] === "client") snapshot.clients.push({ sees: f[1] === "1", pane: f[2] });
    else if (f[0].startsWith("%"))
      snapshot.panes.push({
        id: f[0], pid: f[1], session: f[2], created: Number(f[3]), window: Number(f[4]), index: Number(f[5]),
        state: f[6], since: Number(f[7]) || 0, tty: f[8].replace(/^\/dev\//, ""), command: f[9],
        title: f.slice(10).join("\t"), // the title is the last field, and it can hold tabs
      });
  }
  return snapshot;
}

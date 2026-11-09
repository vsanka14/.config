// model.ts: one scan of tmux (and ps, when it must) gives the sessions, the agents, their states, and the colors.
import { readFileSync } from "node:fs";
import { adapter, LIB } from "./paths";
import type { Pane, Snapshot } from "./tmux";

export const STATES = ["awaiting", "working", "done", "idle", "unknown"] as const;
export type State = (typeof STATES)[number];
export const GLYPH: Record<State, string> = { awaiting: "󰏦", working: "󰝥", done: "󰗠", idle: "󰖔", unknown: "󰋗" };
const RANK = (state: State) => STATES.indexOf(state) + 1;

/** The theme: [name, default color] in theme.conf order. radar.tmux sets @radar-color-NAME from it. */
export const THEME: [string, string][] = readFileSync(`${LIB}/theme.conf`, "utf8").split("\n")
  .filter((line) => /^[^#\s]/.test(line)).map((line) => line.split(/\s+/) as [string, string]);

/** The formats that each scan reads: the colors, the agent commands, and the on-change command. */
export const FIELDS: Record<string, string> = {
  ...Object.fromEntries(THEME.map(([name]) => [name, `#{@radar-color-${name}}`])),
  agentCommands: "#{@radar-agent-commands}",
  onChange: "#{@radar-on-change}",
};

export interface Agent {
  pane: string;
  session: string;
  window: number;
  index: number;
  target: string; // session:window.pane
  title: string;
  state: State;
  since: number;
}

export interface Model {
  colors: Record<string, string>;
  sessions: string[]; // by creation time, then by name; the session number is the place in this list, from 1
  agents: Agent[]; // by the order of attention: the state, then the longest wait, then the session and target
  top: Map<string, State>; // the most urgent state of a session: awaiting, then done, then working
  count: Map<string, Record<State, number>>; // the number of agents of a session in each state
  panes: Map<string, Pane>; // all panes, by id
}

export function stateOf(raw: string): State {
  if (raw === "") return "idle";
  return (STATES as readonly string[]).includes(raw) ? (raw as State) : "unknown";
}

/**
 * The agents. tmux knows the foreground command of each pane, so most scans start no process. A pane with an
 * agent state but another foreground command (a wrapper, or an agent that stopped) goes to ps, which looks for an
 * agent process under the pane's shell. `processes: false` skips ps, for the views that need no agents.
 */
function findAgents(panes: Pane[], commands: Set<string>, processes: boolean): Set<Pane> {
  const agents = new Set(panes.filter((pane) => commands.has(pane.command)));
  const ttys = [...new Set(panes.filter((p) => !agents.has(p) && p.state && p.tty).map((p) => p.tty))];
  if (!processes || ttys.length === 0) return agents;
  const paneOfPid = new Map(panes.map((pane) => [pane.pid, pane]));
  const parent = new Map<string, string>();
  const agentPids: string[] = [];
  const ps = Bun.spawnSync(["ps", "-o", "pid=,ppid=,comm=", "-t", ttys.join(",")], { stderr: "ignore" });
  for (const line of ps.stdout.toString().split("\n")) {
    const match = line.match(/^\s*(\d+)\s+(\d+)\s+(.*)$/);
    if (!match) continue;
    parent.set(match[1], match[2]);
    if (commands.has(match[3].replace(/.*\//, ""))) agentPids.push(match[1]);
  }
  for (const pid of agentPids)
    for (let up: string | undefined = pid; up && Number(up) > 1; up = parent.get(up)) {
      const pane = paneOfPid.get(up);
      if (pane) {
        agents.add(pane);
        break;
      }
    }
  return agents;
}

export function buildModel(snapshot: Snapshot, options: { processes?: boolean } = {}): Model {
  const { fields, panes } = snapshot;
  const colors = Object.fromEntries(THEME.map(([name, color]) => [name, fields[name] || color]));
  const created = new Map<string, number>();
  for (const pane of panes) if (!created.has(pane.session)) created.set(pane.session, pane.created);
  const sessions = sortBy([...created.keys()], (name) => [created.get(name)!, name]);

  const commands = new Set((fields.agentCommands || adapter.commands).split(" ").filter(Boolean));
  const agents = sortBy(
    [...findAgents(panes, commands, options.processes ?? true)].map((pane): Agent => ({
      pane: pane.id, session: pane.session, window: pane.window, index: pane.index,
      target: `${pane.session}:${pane.window}.${pane.index}`, title: pane.title, state: stateOf(pane.state),
      since: pane.since,
    })),
    (agent) => [RANK(agent.state), agent.since, agent.session, agent.target],
  );

  const top = new Map<string, State>();
  const count = new Map<string, Record<State, number>>();
  for (const name of sessions) count.set(name, { awaiting: 0, working: 0, done: 0, idle: 0, unknown: 0 });
  for (const { session, state } of agents) {
    count.get(session)![state]++;
    const now = top.get(session);
    if (state === "awaiting" || (state === "done" && now !== "awaiting") || (state === "working" && !now))
      top.set(session, state);
  }
  return { colors, sessions, agents, top, count, panes: new Map(panes.map((pane) => [pane.id, pane])) };
}

// Helpers for the views.

/** A stable sort by a key of numbers and strings, compared in order. */
export function sortBy<T>(list: T[], key: (item: T) => (number | string)[]): T[] {
  const keys = new Map(list.map((item) => [item, key(item)]));
  return [...list].sort((a, b) => {
    const [x, y] = [keys.get(a)!, keys.get(b)!];
    for (let i = 0; i < x.length; i++) if (x[i] !== y[i]) return x[i] < y[i] ? -1 : 1;
    return 0;
  });
}

/** The place of a pane in session order: the session number, then the window, then the pane. */
export function position(model: Model, pane: string): number[] {
  const p = model.panes.get(pane);
  return p ? [model.sessions.indexOf(p.session), p.window, p.index] : [-1, -1, -1];
}

/** The session of a pane, or "" when the pane is not there. */
export const sessionOf = (model: Model, pane: string) => model.panes.get(pane)?.session ?? "";

export function cleanTitle(title: string): string {
  const noise = adapter.title;
  const i = noise ? title.indexOf(` - ${noise}`) : -1;
  if (i >= 0) title = title.slice(0, i);
  return title === "" || title === noise ? "-" : title;
}

export function age(since: number, now = Math.floor(Date.now() / 1000)): string {
  if (since === 0) return "";
  const s = Math.max(now - since, 0);
  if (s < 60) return `${s}s`;
  if (s < 3600) return `${Math.floor(s / 60)}m`;
  return s < 86400 ? `${Math.floor(s / 3600)}h` : `${Math.floor(s / 86400)}d`;
}

/** Session 10 has the key 0. */
export const sessionKey = (number: number) => (number === 10 ? "0" : String(number));

export const RESET = "\x1b[0m";
export const BOLD = "\x1b[1m";
export function color(hex = "#ffffff"): string {
  const [r, g, b] = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) || 0);
  return `\x1b[38;2;${r};${g};${b}m`;
}

/** The number of characters (code points). */
export const width = (text: string) => [...text].length;

/** Cuts the text to n characters, with an ellipsis when it is too long. */
export function fit(text: string, n: number): string {
  const chars = [...text];
  return chars.length <= n ? text : `${chars.slice(0, Math.max(n - 1, 0)).join("")}…`;
}

export const spaces = (n: number) => " ".repeat(Math.max(n, 0));

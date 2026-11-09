// query.ts: the views that answer a question.
//   list      one agent on each line: rank, pane, session, target, label, title, row (tab separated)
//   notify    COLOR and LINE records for bars such as SketchyBar
//   cycle     the pane to go to: next, prev, or attention
//   session   the session to go to: next, prev, or N
import { type Agent, age, cleanTitle, color, GLYPH, type Model, position, RESET, sessionOf, sortBy, STATES } from "./model";

const LABEL = { awaiting: "⏸ awaiting", working: "⚙ working", done: "✓ done", idle: "✓ idle", unknown: "? unknown" };

export function list(model: Model, noColor: boolean): string {
  const perSession = new Map<string, number>();
  for (const { session } of model.agents) perSession.set(session, (perSession.get(session) ?? 0) + 1);
  return model.agents.map((agent) => {
    const { state } = agent;
    const target = [...(perSession.get(agent.session)! > 1 ? agent.target : agent.session)].slice(0, 26).join("");
    const [on, off] = noColor ? ["", ""] : [color(model.colors[state]), RESET];
    const title = cleanTitle(agent.title);
    const row = `${on}${GLYPH[state]}  ${age(agent.since).padStart(3)}  ${target.padEnd(26)}  ${off}${title}`;
    return [STATES.indexOf(state) + 1, agent.pane, agent.session, agent.target, on + LABEL[state] + off, title, row]
      .join("\t") + "\n";
  }).join("");
}

export function notify(model: Model): string {
  if (model.agents.length === 0) return "";
  const tops = model.sessions.map((name) => [name, model.top.get(name)] as const);
  const top = tops.some(([, t]) => t === "awaiting") ? "awaiting" : tops.some(([, t]) => t === "done") ? "done" : "";
  const lines = tops.filter(([, t]) => t === "awaiting" || t === "done").map(([name, t]) => `LINE\t${name}\t${t}\n`);
  return `COLOR\t${model.colors[top || "accent"]}\n${lines.join("")}`;
}

/**
 * attention: the next awaiting or done agent, in the order of attention.
 * next and prev: the next or previous agent in session order. All of them wrap. Returns "" to stay.
 */
export function cycle(model: Model, direction: "attention" | "next" | "prev", here: string): string {
  let best: string | undefined;
  if (direction === "attention") {
    const list = model.agents.filter((a) => a.state === "awaiting" || a.state === "done").map((a) => a.pane);
    const i = list.indexOf(here);
    best = i >= 0 ? list[(i + 1) % list.length] : list[0];
  } else {
    const list = sortBy(model.agents, (a) => position(model, a.pane));
    const after = (a: Agent) => compare(position(model, a.pane), position(model, here));
    best = direction === "next"
      ? (list.find((a) => after(a) > 0) ?? list[0])?.pane
      : (list.findLast((a) => after(a) < 0) ?? list.at(-1))?.pane;
  }
  return best && best !== here ? best : "";
}

function compare(x: number[], y: number[]): number {
  for (let i = 0; i < x.length; i++) if (x[i] !== y[i]) return x[i] - y[i];
  return 0;
}

/** The session to go to, or "" to stay. `here` is the pane you are in. */
export function session(model: Model, to: string, here: string): string {
  const current = sessionOf(model, here);
  const count = model.sessions.length;
  const now = model.sessions.indexOf(current) + 1;
  let i = Number(to);
  if (to === "next") i = (now % count) + 1;
  if (to === "prev") i = ((now + count - 2) % count) + 1;
  const name = model.sessions[i - 1];
  return i >= 1 && i <= count && name !== current ? name : "";
}

// status.ts: the status view. It gives the tmux commands that set the data options for the status bar.
//   @radar_top         (session) the most urgent agent state in the session, or empty
//   @radar_num         (session) the number of the session, as the session keys and the panel show it
//   @radar_awaiting, @radar_working, @radar_done   (global) the number of agents in each state
//   @radar-status-text (session) the default fragment: one pill for each session, in the color of its most urgent
//                      agent. The current session is a filled pill. One session shows nothing.
import { type Model, sessionKey } from "./model";

export function statusCommands(model: Model): string[][] {
  const commands = model.sessions.flatMap((name, i) => {
    const set = ["set-option", "-q", "-t", `=${name}:`];
    return [[...set, "@radar_top", model.top.get(name) ?? ""], [...set, "@radar_num", String(i + 1)],
      [...set, "@radar-status-text", pills(model, i + 1)]];
  });
  for (const state of ["awaiting", "working", "done"])
    commands.push(["set-option", "-gq", `@radar_${state}`, String(model.agents.filter((a) => a.state === state).length)]);
  return commands;
}

function pills(model: Model, current: number): string {
  if (model.sessions.length < 2) return "";
  const { colors } = model;
  const text = model.sessions.map((name, i) => {
    const top = model.top.get(name);
    const key = sessionKey(i + 1);
    if (i + 1 === current) return `#[fg=${colors[top ?? "idle"]},bg=${colors["pill-bg"]},bold] ${key} #[default] `;
    return `#[fg=${colors[top ?? "muted"]},${top ? "" : "no"}bold]${key} `;
  });
  return `${text.join("")}#[default]`;
}

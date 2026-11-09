// panel.ts: the panel driver. The panel is fzf in a tmux popup. This file keeps the state of the panel and does its
// keys; panel-view.ts draws it. fzf runs bin/radar for these commands, and each prints fzf actions:
//   panel                     open the panel. RADAR_PANE: the pane under the popup. RADAR_SEARCH=1: find only.
//   _reload ID CUR            scan tmux again and draw. An open panel does this each 2 s, and when a hook pokes it.
//   _key ID KEY KIND TARGET   do a key, then draw from the last scan
//   _go KIND TARGET           go to a session (s), an agent (a), or a project folder (d)
// The files of a panel, in $STATE/panels: ID.json (the state), ID.rows (the rows that fzf loads), ID.pos (the row to
// select after a reload), and ID.sock (fzf --listen).
import { mkdirSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { buildModel, FIELDS } from "./model";
import { fzfLayout, type PanelState, renderPanel } from "./panel-view";
import { PANELS, SELF } from "./paths";
import { openProject, projects } from "./projects";
import { session } from "./query";
import { parseSnapshot, quote, readTmux, tmux } from "./tmux";

const env = process.env;
// The panel adds these fields to the scan: the pane under the popup, and the saved sort, zen, and view.
const PANEL_FIELDS = { ...FIELDS, here: "#{pane_id}", sort: "#{@radar-panel-sort}", zen: "#{@radar-panel-zen}",
  view: "#{@radar-panel-view}" };
// In browse mode these letters are keys. Find mode unbinds them, so you can type them.
const LETTERS = "j,k,g,G,l,a,w,d,i,s,v,z,q,r,/";
const KEYS = ["a", "w", "d", "i", "s", "v", "z", "q", "/", "tab", "ctrl-x", "esc", "bspace", ..."0123456789", "?"];

interface Saved extends PanelState {
  scan: string; // the last tmux read: a key draws from it, so it starts no tmux
  rows: string; // the last rows and top line: when they did not change, the action is `ignore`
  prompt: string;
}

const path = (id: string, ext: string) => `${PANELS}/${id}.${ext}`;
const run = (command: string) => `${quote(SELF)} ${command}`;
const save = (id: string, state: Saved) => writeFileSync(path(id, "json"), JSON.stringify(state));
const load = async (id: string): Promise<Saved> => Bun.file(path(id, "json")).json();

/** Draws the panel, and returns the fzf actions. `cur` is the id of the selected row, to keep it selected. */
function draw(id: string, state: Saved, options: { live?: boolean; rescan?: boolean; opening?: boolean; cur?: string }) {
  if (options.live) state.scan = readTmux(PANEL_FIELDS);
  const model = buildModel(parseSnapshot(state.scan, PANEL_FIELDS));
  if (state.find && !state.folders) state.folders = projects(); // the first time find needs them: not at open
  const view = renderPanel(model, state, Number(env.FZF_COLUMNS) || 60);
  state.order = view.order;
  let actions = options.rescan ? "" : `change-footer~${view.footer}~+`; // a rescan changes only the rows

  if (view.rows === state.rows && view.prompt === state.prompt) actions += "ignore";
  else {
    writeFileSync(path(id, "rows"), view.rows);
    [state.rows, state.prompt] = [view.rows, view.prompt];
    if (options.opening) actions += view.prompt; // fzf reads the first rows on stdin
    else {
      // fzf's own --track blocks the keys while it reloads, so the panel keeps the selection itself. The result
      // event selects the row when fzf shows the new row count.
      const row = env.FZF_QUERY ? -1 : view.ids.indexOf(options.cur ?? "", 1);
      if (row > 0) {
        writeFileSync(path(id, "pos"), `${view.ids.length - 1} pos(${row})+unbind(result)\n`);
        actions += "rebind(result)+";
      }
      actions += `reload-sync(cat ${quote(path(id, "rows"))})${view.prompt ? `+${view.prompt}` : ""}`;
    }
  }
  save(id, state);
  return actions;
}

/** Does a key, and returns the fzf actions. */
function key(id: string, state: Saved, name: string, kind: string, target: string): string {
  const query = env.FZF_QUERY ?? "";
  const redraw = (prefix = "", live = false) => prefix + draw(id, state, { cur: target, live });
  if (state.help && name !== "q") {
    state.help = false;
    return redraw();
  }
  switch (name) {
    case "enter":
      return ["s", "a", "d"].includes(kind) ? `become(${run(`_go ${kind} ${quote(target)}`)})` : "";
    case "q":
      return "abort";
    case "bspace":
      return query || state.find === 2 ? "backward-delete-char" : key(id, state, "esc", kind, target);
    case "esc":
      if (state.find === 1) {
        state.find = 0;
        return redraw(`clear-query+rebind(${LETTERS})+`);
      }
      if (state.filter) state.filter = "";
      else if (state.flat) {
        state.flat = false;
        tmux("set-option", "-g", "@radar-panel-view", "sessions");
      } else return "abort";
      return redraw();
    case "/":
      state.find = 1;
      return redraw(`unbind(${LETTERS})+`);
    case "tab":
      state.agents = !state.agents;
      return redraw();
    case "v":
      state.flat = !state.flat;
      tmux("set-option", "-g", "@radar-panel-view", state.flat ? "agents" : "sessions");
      return redraw();
    case "a": case "w": case "d": case "i": {
      const filter = ({ a: "awaiting", w: "working", d: "done", i: "idle" } as const)[name];
      state.filter = state.filter === filter ? "" : filter;
      return redraw();
    }
    case "s":
      state.sort = state.sort === "grouped" ? "priority" : "grouped";
      state.order = [];
      tmux("set-option", "-g", "@radar-panel-sort", state.sort);
      return redraw();
    case "z":
      state.zen = state.zen === "on" ? "off" : "on";
      tmux("set-option", "-g", "@radar-panel-zen", state.zen);
      return redraw();
    case "?":
      if (state.find && query) return "put(?)";
      state.help = true;
      return redraw();
    case "ctrl-x":
      if (kind === "s") tmux("kill-session", "-t", `=${target}`);
      return redraw("", true);
  }
  if (/^\d$/.test(name)) {
    if (state.find && query) return `put(${name})`;
    const model = buildModel(parseSnapshot(state.scan, PANEL_FIELDS), { processes: false });
    const to = session(model, name === "0" ? "10" : name, "");
    return to ? `become(${run(`_go s ${quote(to)}`)})` : "";
  }
  return "";
}

/** Opens the panel in this terminal, and returns the exit code of fzf. */
export async function openPanel(): Promise<number> {
  if (!Bun.which("fzf")) {
    console.error("radar: the panel needs fzf");
    await Bun.sleep(2000);
    return 1;
  }
  mkdirSync(PANELS, { recursive: true });
  const id = String(process.pid);
  const cleanup = () => {
    for (const name of readdirSync(PANELS)) if (name.startsWith(`${id}.`)) rmSync(`${PANELS}/${name}`, { force: true });
  };
  for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"] as const) process.on(signal, () => (cleanup(), process.exit(130)));

  // One tmux read for the whole open. In a popup, display-message sees the pane under the popup.
  const scan = readTmux(PANEL_FIELDS);
  const { fields } = parseSnapshot(scan, PANEL_FIELDS);
  const state: Saved = {
    agents: false, flat: fields.view === "agents", filter: "", sort: fields.sort === "grouped" ? "grouped" : "priority",
    find: env.RADAR_SEARCH === "1" ? 2 : 0, help: false, zen: fields.zen === "off" ? "off" : "on",
    here: env.RADAR_PANE || fields.here, order: [], scan, rows: "", prompt: "",
  };
  env.FZF_COLUMNS ||= String(process.stdout.columns || process.stderr.columns || 60);
  let start = draw(id, state, { opening: true });
  if (state.find === 2) start = `unbind(${LETTERS})+${start}`;
  const { layout, frames, colors } = fzfLayout(buildModel(parseSnapshot(scan, PANEL_FIELDS), { processes: false }).colors);
  const transform = (command: string) => `transform(${run(command)})`;

  const fzf = Bun.spawn(["fzf", "--ansi", "--layout=reverse", "--info=hidden", "--no-separator", "--footer-border=none",
    "--delimiter=\t", `--with-nth=${layout}`, "--nth=2", "--tabstop=1", "--header-lines=2", "--no-input",
    "--pointer=▌", "--marker=", "--gutter= ", "--gutter-raw= ", "--highlight-line", "--prompt= 󰍉  ",
    `--listen=${path(id, "sock")}`, "--no-mouse", `--color=${colors}`,
    `--bind=start:unbind(result)+${start}`,
    // Apply pos() only after fzf loads the new row count.
    `--bind=result:transform(read -r n l < ${quote(path(id, "pos"))}; [ "$n" = "$FZF_TOTAL_COUNT" ] && echo "$l")`,
    `--bind=every(2):${transform(`_reload ${id} {2}`)}`, `--bind=every(0.25):change-with-nth(${frames})`,
    "--bind=j:down,k:up,ctrl-j:down,ctrl-n:down,ctrl-k:up,ctrl-p:up,g:first,G:last,home:first,end:last",
    `--bind=r:${transform(`_reload ${id} {2}`)}`, "--bind=change:best",
    "--bind=alt-space:abort,alt-a:abort,alt-s:abort,ctrl-c:abort",
    `--bind=enter:${transform(`_key ${id} enter {1} {2}`)},l:${transform(`_key ${id} enter {1} {2}`)}`,
    ...KEYS.map((k) => `--bind=${k}:${transform(`_key ${id} ${k} {1} {2}`)}`)], {
    stdin: Bun.file(path(id, "rows")), stdout: "inherit", stderr: "inherit",
    env: { ...env, FZF_DEFAULT_OPTS: "", FZF_DEFAULT_OPTS_FILE: "", SHELL: "/bin/sh" },
  });
  const code = await fzf.exited;
  cleanup();
  return code;
}

/** The fzf commands: _reload, _key, and _go. They print fzf actions. */
export async function panelCommand(command: string, args: string[]): Promise<string> {
  if (command === "_go") return go(args[0], args[1]), "";
  const [id] = args;
  let state: Saved;
  try {
    state = await load(id);
  } catch {
    return ""; // the panel is closed
  }
  if (command === "_reload") return draw(id, state, { live: true, rescan: true, cur: args[1] });
  return key(id, state, args[1], args[2] ?? "", args[3] ?? "");
}

// Outside tmux there is no client to switch. Bare `radar` attaches after fzf exits, so these give it the target.
export function goPane(pane: string) {
  if (tmux("switch-client", "-t", pane, ";", "select-window", "-t", pane, ";", "select-pane", "-t", pane).ok) return;
  if (tmux("select-window", "-t", pane, ";", "select-pane", "-t", pane).ok) attachLater(pane);
}

export function goSession(name: string) {
  if (!tmux("switch-client", "-t", `=${name}`).ok) attachLater(`=${name}`);
}

function attachLater(target: string) {
  if (!env.TMUX && env.RADAR_ATTACH) writeFileSync(env.RADAR_ATTACH, `${target}\n`);
}

function go(kind: string, target: string) {
  if (kind === "a") goPane(target);
  else if (kind === "s") goSession(target);
  else if (kind === "d") goSession(openProject(target));
}

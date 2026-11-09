// panel-view.ts: draws the panel. It gives the rows for fzf and the fzf actions for the top line and footer.
//
// The row layout. Each row is tab separated, and fzf shows a tab as one column (--tabstop=1):
//   1 kind (H header, s session, a agent, d folder, h heading, n note, k help)   2 id
//   3 prefix   4 name (find matches this field)   5 pad
//   6..19 status icons, one field per spinner frame   20 age
// fzf shows fields 3, 4, 5, one icon field, and 20. Each 250 ms, fzf moves to the next icon field with no process.
import { age, type Agent, BOLD, cleanTitle, color, fit, GLYPH, type Model, position, RESET, sessionOf, sortBy, spaces,
  type State, width } from "./model";
import { adapter } from "./paths";

export interface PanelState {
  agents: boolean; // show the agents under their sessions (Tab)
  flat: boolean; // the agents of all sessions, without the sessions (v)
  filter: State | "";
  sort: "priority" | "grouped";
  find: 0 | 1 | 2; // 1: find mode; 2: the panel opened in find mode, and Esc closes it
  help: boolean;
  zen: "on" | "off";
  here: string; // the pane under the popup
  order: string[]; // the frozen priority order of the agents while the panel is open
  folders?: string[]; // the project folders, found the first time find needs them
}

export interface PanelView {
  rows: string; // the text that fzf loads
  ids: string[]; // the id of each row after the rule row
  prompt: string; // the fzf actions for the top line
  footer: string;
  order: string[];
}

const SPIN = ["󰪞", "󰪟", "󰪠", "󰪡", "󰪢", "󰪣", "󰪤", "󰪥", "󰪤", "󰪣", "󰪢", "󰪡", "󰪠", "󰪟"];
const FIRST_FRAME = 6;
const statusIcon = (state: State, frame: number) => (state === "working" ? SPIN[frame] : GLYPH[state]);
const WORD_JOINER = "\u2060"; // after the padding, it stops fzf from stripping Kitty's styled second icon cell

/** The fzf options that come from the layout: the fields to show, the field sets for each spinner frame. */
export function fzfLayout(colors: Record<string, string>) {
  const frames = SPIN.map((_, f) => `3,4,5,${FIRST_FRAME + f},${FIRST_FRAME + SPIN.length}..`);
  const c = colors;
  return {
    layout: frames[0],
    frames: frames.join("|"),
    colors: `fg:${c.text},bg:-1,bg+:${c.selection},fg+:-1,hl:${c.match}:bold,hl+:${c.match}:bold,pointer:${c.accent},` +
      `gutter:-1,nomatch:dim,prompt:${c.accent},ghost:${c.detail},query:${c.text},header:-1,footer:-1,scrollbar:${c.rule}`,
  };
}

export function renderPanel(model: Model, state: PanelState, cols: number): PanelView {
  const c = (name: string) => color(model.colors[name]);
  const { find, filter, flat } = state;
  const EDGE = cols - 2; // the age ends here
  const ICONS = EDGE - 12; // the status icons start here
  const rows: string[] = [];
  const add = (row: string) => rows.push(row);

  // The first header row: a rule, or a space in zen mode.
  const ruleRow = `H\t-\t${c("rule")}${state.zen === "on" ? " " : "─".repeat(Math.max(cols - 2, 1))}${RESET}\t\t`;
  const pill = (tint: string, icon: string, count: number, word: string) =>
    `${tint}${icon} ${BOLD}${count}${RESET}${c("detail")} ${word}${RESET}`;

  function footer(): string {
    const [key, word] = [BOLD + c("accent"), RESET + c("detail")];
    if (state.zen === "on") return "";
    if (find === 0)
      return ` ${key}↵${word} jump  ${key}/${word} find  ${key}tab${word} agents  ${key}a/w/d/i${word} filter  ` +
        `${key}?${word} help${state.sort === "grouped" ? "    grouped" : ""}${RESET}`;
    return ` ${key}↵${word} go  ${key}^j ^k${word} move  ${key}tab${word} agents  ${key}esc${word}` +
      `${find === 2 ? " close" : " back"}${RESET}`;
  }

  // The top line has one height in all modes, so the rows never move. Find shows the input. Browse hides it and
  // shows pills: the view (and the agents after Tab), or the filter.
  function prompt(): string {
    if (find)
      return `show-input+change-header()+change-prompt( ${BOLD}${c("accent")}󰍉  ${RESET})` +
        "+change-ghost(sessions, agents, directories)";
    const agents = model.agents.length;
    let top: string;
    if (filter) top = pill(c(filter), statusIcon(filter, 3), model.agents.filter((a) => a.state === filter).length, filter);
    else if (flat) top = pill(c("accent"), "󰚩", agents, "agents");
    else
      top = pill(c("accent"), "󰆍", model.sessions.length, "sessions") +
        (state.agents ? `${c("rule")}  │  ${pill(c("accent"), "󰚩", agents, "agents")}` : "");
    return `hide-input+change-header(${top})`;
  }

  if (state.help) {
    const keys = [["j k g G", "move, first, last"], ["↵ l", "go to the selection"], ["1-9 0", "go to session"],
      ["tab", "show or hide the agents"], ["v", "sessions or agents view"],
      ["a w d i", "filter: awaiting, working, done, idle"], ["s", "sort by priority or by session"],
      ["/", "find sessions, agents, directories"], ["^x", "kill the selected session"], ["z", "zen view"],
      ["r", "rescan"], ["esc", "back: find, filter, view; or close"], ["q", "close"], ["?", "close this help"]];
    add(`H\t-\t${BOLD}${c("subtext")}keys${RESET}\t\t`);
    for (const [key, text] of keys) add(`k\t-\t${BOLD}${c("accent")}${key.padEnd(9)}${RESET}\t${c("detail")}${text}${RESET}\t`);
    return { rows: [ruleRow, ...rows].join("\n") + "\n", ids: [], prompt: "", footer: footer(), order: state.order };
  }

  // The icons of the awaiting, working, and done agents of a session, each with its number when it is more than 1.
  // Kitty draws an icon two cells wide only when a space in the same bold style comes after it.
  function counts(name: string, frame: number): string {
    const count = model.count.get(name)!;
    let out = "";
    for (const s of ["awaiting", "working", "done"] as const) {
      if (!count[s]) continue;
      out += `${BOLD}${c(s)}${statusIcon(s, frame)} ${count[s] > 1 ? `${count[s]} ` : ""}`;
    }
    if (!out && (count.idle || count.unknown)) out = `${BOLD}${c("idle")}${GLYPH.idle} `;
    return `${out} ${WORD_JOINER}${RESET}`;
  }

  function sessionRow(number: number, name: string, current: boolean) {
    const top = model.top.get(name);
    const tag = current ? " current" : "";
    const shown = fit(name, ICONS - 5 - width(tag));
    const tint = current ? c("accent") : top ? c(top) : c("detail");
    const icons = SPIN.map((_, f) => counts(name, f));
    add([`s`, name, `${BOLD}${tint}${String(number).padEnd(2)}${RESET}`,
      `${BOLD}${current ? c("accent") : c("text")}${shown}${RESET}`,
      `${c("tag")}${tag}${spaces(ICONS - 5 - width(shown) - width(tag))}`, ...icons].join("\t"));
  }

  function agentRow(agent: Agent, last: boolean) {
    const s = agent.state;
    const room = flat ? ICONS - 4 : ICONS - 8;
    const clean = cleanTitle(agent.title);
    const title = clean === "-" ? "new agent" : fit(clean, room);
    const untitled = agent.title === "" || agent.title === adapter.title;
    const since = ["awaiting", "working", "done"].includes(s) ? age(agent.since) : "";
    const icons = SPIN.map((_, f) => `${BOLD}${c(s)}${statusIcon(s, f)}  ${WORD_JOINER}${RESET}`);
    add(["a", agent.pane, flat ? " " : `${c("rule")}   ${last ? "╰─" : "├─"}${RESET}`,
      `${untitled ? `\x1b[3m${c("detail")}` : c("subtext")}${title}${RESET}`, spaces(room - width(title)), ...icons,
      `${c("detail")}${spaces(EDGE - ICONS - 7)}${since.padStart(3)}${RESET}`].join("\t"));
  }

  // The priority order does not change while the panel is open: an agent keeps its row, and new agents go last.
  const rank = new Map(state.order.map((pane, i) => [pane, i]));
  const agents = sortBy(model.agents, (a) => state.sort === "grouped" ? position(model, a.pane)
    : rank.has(a.pane) ? [0, rank.get(a.pane)!] : [1, model.agents.indexOf(a)]);
  const order = state.sort === "grouped" ? state.order : agents.map((a) => a.pane);
  const matches = (a: Agent) => !filter || a.state === filter;

  if (find) add("H\t-\t \t \t");
  else
    add(`H\t-\t${c("detail")}${flat ? ` \tagent\t${spaces(ICONS - 8)}` : `# \tsession · agent\t${spaces(ICONS - 19)}`}` +
      `status${spaces(EDGE - ICONS - 9)}age${RESET}`);

  let shown = 0;
  if (flat)
    for (const agent of agents.filter(matches)) {
      shown++;
      agentRow(agent, false);
    }
  else {
    const current = sessionOf(model, state.here);
    model.sessions.forEach((name, i) => {
      const own = agents.filter((a) => a.session === name);
      if (filter && !find && !own.some(matches)) return;
      shown++;
      sessionRow(i + 1, name, name === current);
      if (!(state.agents || filter || find)) return;
      const list = own.filter((a) => find || matches(a));
      list.forEach((agent, j) => agentRow(agent, j === list.length - 1));
    });
  }
  if (!shown) {
    const note = !filter ? (flat ? " no agents" : " no sessions")
      : ` no agents are ${filter}${filter === "awaiting" ? " you" : ""}`;
    add(`n\t-\t${c("detail")}${note}${RESET}\t\t`);
  }

  if (find && !flat) {
    let heading = false;
    for (const folder of state.folders ?? []) {
      const name = folder.replace(/\/$/, "").replace(/.*\//, "");
      if (model.sessions.includes(name.replaceAll(".", "_"))) continue; // tmux changes "." in a session name to "_"
      if (!heading) add(`h\t-\t${BOLD}${c("folder")} directories${RESET}\t\t`);
      heading = true;
      add(`d\t${folder}\t ${c("folder")}󰉖${RESET}\t${c("text")}${fit(name, EDGE - 4)}${RESET}\t`);
    }
  }

  return { rows: [ruleRow, ...rows].join("\n") + "\n", ids: rows.map((row) => row.split("\t")[1]), prompt: prompt(),
    footer: footer(), order };
}

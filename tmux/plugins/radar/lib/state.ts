// state.ts: the agent state machine. It is the only code that writes the agent state of a pane:
//   @radar_state       awaiting, working, done, or idle
//   @radar_since       the time of the last change, in epoch seconds
// An adapter gives an event, and the focus hook calls ack.
//
//   event   new state
//   start   idle, but a working or awaiting agent keeps its state (a resumed session)
//   work    working
//   ask     awaiting
//   stop    done when it was working, else idle. Idle when you look at the pane: it is the current pane of a
//           client whose terminal has focus. In another app, you get done. This needs focus-events on: without
//           it, tmux cannot know that you are in another app, so stop always gives done.
//   error   idle
//   end     no state: the options go away
//
// Each change is two tmux calls: one reads the panes, and one writes the new state and the status bar.
import { readdirSync, rmSync } from "node:fs";
import type { RadarEvent } from "./agents/adapter";
import { buildModel, FIELDS } from "./model";
import { PANELS, SELF } from "./paths";
import { statusCommands } from "./status";
import { parseSnapshot, quote, readTmux, type Snapshot, tmuxAll } from "./tmux";

const scan = () => parseSnapshot(readTmux(FIELDS), FIELDS);

/** The next state, "keep" for no change, or null to forget the state. */
export function nextState(old: string, event: RadarEvent, seen: boolean): string | null | "keep" {
  switch (event) {
    case "start": return old === "working" || old === "awaiting" ? "keep" : "idle";
    case "work": return "working";
    case "ask": return "awaiting";
    case "stop": return old === "working" && !seen ? "done" : "idle";
    case "error": return "idle";
    case "end": return null;
  }
}

/** Moves the agent in a pane to its next state. Returns false when the pane is not there. */
export async function event(paneId: string, radarEvent: RadarEvent): Promise<boolean> {
  const snapshot = scan();
  const pane = snapshot.panes.find((p) => p.id === paneId);
  if (!pane) return false;
  const seen = snapshot.clients.some((client) => client.sees && client.pane === paneId);
  const next = nextState(pane.state, radarEvent, seen);
  const set = ["set-option", "-p", "-t", paneId];
  let writes: string[][] = [];
  if (next === null) {
    writes = [["set-option", "-pu", "-t", paneId, "@radar_state"], ["set-option", "-pu", "-t", paneId, "@radar_since"]];
    [pane.state, pane.since] = ["", 0];
  } else if (next !== "keep") {
    [pane.state, pane.since] = [next, Math.floor(Date.now() / 1000)];
    writes = [[...set, "@radar_state", pane.state], [...set, "@radar_since", String(pane.since)]];
  }
  if (process.env.RADAR_REFRESH === "0") tmuxAll(writes);
  else await refresh({ notify: true, snapshot, writes });
  return true;
}

/** A done agent that you look at becomes idle. */
export async function ack(paneId: string): Promise<void> {
  const snapshot = scan();
  const pane = snapshot.panes.find((p) => p.id === paneId);
  if (pane?.state !== "done") return;
  pane.state = "idle";
  await refresh({ notify: true, snapshot, writes: [["set-option", "-p", "-t", paneId, "@radar_state", "idle"]] });
}

/**
 * Writes the status bar data (after `writes`, in the same tmux call), runs the on-change command, and asks the
 * open panels to draw again. `snapshot` is the scan to use, with the changes of `writes` in it.
 */
export async function refresh(options: { notify?: boolean; snapshot?: Snapshot; writes?: string[][] } = {}) {
  const snapshot = options.snapshot ?? scan();
  const model = buildModel(snapshot);
  tmuxAll([...(options.writes ?? []), ...statusCommands(model), ["refresh-client", "-S"]]);
  if (options.notify && process.env.RADAR_NOTIFY !== "0") {
    const onChange = process.env.RADAR_ON_CHANGE ?? snapshot.fields.onChange;
    if (onChange) Bun.spawn(["/bin/sh", "-c", onChange], { stdio: ["ignore", "ignore", "ignore"] }).unref();
  }
  await pokePanels();
}

/** Each open panel listens on a socket (fzf --listen). A panel that does not answer is gone. */
async function pokePanels() {
  let sockets: string[] = [];
  try {
    sockets = readdirSync(PANELS).filter((name) => name.endsWith(".sock"));
  } catch {
    return;
  }
  await Promise.all(sockets.map(async (name) => {
    const id = name.slice(0, -".sock".length);
    try {
      await fetch("http://radar", { unix: `${PANELS}/${name}`, method: "POST",
        body: `transform(${quote(SELF)} _reload ${id} {2})`, signal: AbortSignal.timeout(1000) });
    } catch {
      rmSync(`${PANELS}/${name}`, { force: true });
    }
  }));
}

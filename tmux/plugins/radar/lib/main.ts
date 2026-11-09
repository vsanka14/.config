// main.ts: radar: agent status and sessions for tmux. No daemon: each command reads tmux, acts, and exits.
//
// The modules (lib/):
//   state.ts           the agent state machine; the only writer of @radar_state and @radar_since
//   agents/NAME.ts     an adapter: it changes the hook events of one agent CLI into state events
//   tmux.ts            runs tmux, and reads the options, panes, and clients in one call
//   model.ts           one scan of tmux (and ps): sessions, agents, states, colors
//   status.ts          the status view: tmux options for the status bar
//   query.ts           the list, notify, cycle, and session views
//   panel.ts, panel-view.ts   the fzf panel: its driver and its view
//   projects.ts        the sessionizer: the project folders, and a session for each
//   setup.ts           the hook file of the agent, and the doctor
//   init.ts            radar.tmux: the option defaults, the tmux hooks, the status fragment, and the keys
//   theme.conf         the colors
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { EVENTS, type RadarEvent } from "./agents/adapter";
import { buildModel, FIELDS } from "./model";
import { adapter } from "./paths";
import { cycle, list, notify, session } from "./query";
import { parseSnapshot, readTmux, tmux } from "./tmux";

const env = process.env;
const [command = "", ...args] = process.argv.slice(2);
const scan = (processes = true) => buildModel(parseSnapshot(readTmux(FIELDS), FIELDS), { processes });
const usage = (text: string) => (console.error(`usage: radar ${text}`), 2);

async function main(): Promise<number> {
  switch (command) {
    // No command: find sessions, agents, and folders, then go to the selection. Outside tmux, this starts the server
    // (with no session, so exit-empty keeps it up while you choose) and attaches.
    case "": {
      const { openPanel } = await import("./panel");
      env.RADAR_SEARCH = "1";
      if (env.TMUX) return openPanel();
      tmux("start-server", ";", "set", "-s", "exit-empty", "off");
      const dir = mkdtempSync(`${tmpdir()}/radar.`);
      env.RADAR_ATTACH = `${dir}/target`;
      await openPanel();
      let target = "";
      try {
        target = readFileSync(env.RADAR_ATTACH, "utf8").trim();
      } catch {}
      rmSync(dir, { recursive: true, force: true });
      tmux("set", "-s", "exit-empty", "on");
      if (!target) return 0;
      return Bun.spawn(["tmux", "attach-session", "-t", target], { stdio: ["inherit", "inherit", "inherit"] }).exited;
    }
    // tmux shows a nonzero exit of a hook's run-shell in the pane (view mode), so these always exit 0. A failing agent
    // hook can also stop the agent, so the hook ignores all errors.
    case "hook":
      try {
        const radarEvent = adapter.event(args[0], await Bun.stdin.text());
        if (radarEvent && /^%\d/.test(env.TMUX_PANE ?? "")) await (await import("./state")).event(env.TMUX_PANE!, radarEvent);
      } catch {}
      return 0;
    case "ack":
      await (await import("./state")).ack(args[0]);
      return 0;
    case "refresh":
      await (await import("./state")).refresh({ notify: args[0] === "--notify" });
      return 0;
    case "event":
      if (!EVENTS.includes(args[1] as RadarEvent)) return usage(`event PANE ${EVENTS.join("|")}`);
      return (await (await import("./state")).event(args[0], args[1] as RadarEvent)) ? 0 : 1;
    case "list":
      process.stdout.write(list(scan(), Boolean(env.NO_COLOR)));
      return 0;
    case "notifications":
      process.stdout.write(notify(scan()));
      return 0;
    case "cycle": {
      const direction = args[0];
      if (direction !== "attention" && direction !== "next" && direction !== "prev")
        return usage("cycle attention|next|prev PANE");
      const pane = cycle(scan(), direction, args[1] || env.TMUX_PANE || "");
      const { goPane } = await import("./panel");
      if (pane) goPane(pane);
      else tmux("display-message", `󰚩 ${direction === "attention" ? "no agent needs you" : "no other agent"}`);
      return 0;
    }
    case "session": {
      if (!/^(next|prev|\d\d?)$/.test(args[0] ?? "")) return usage("session next|prev|N PANE");
      const name = session(scan(false), args[0], args[1] || env.TMUX_PANE || "");
      if (name) (await import("./panel")).goSession(name);
      return 0;
    }
    case "projects": {
      const folders = (await import("./projects")).projects();
      process.stdout.write(folders.map((folder) => `${folder}\n`).join(""));
      return 0;
    }
    case "panel":
      return (await import("./panel")).openPanel();
    case "_reload": case "_key": case "_go":
      process.stdout.write(await (await import("./panel")).panelCommand(command, args));
      return 0;
    case "setup":
      return (await import("./setup")).setup(args[0]);
    case "init":
      (await import("./init")).init();
      return 0;
  }
  return usage("[hook|event|ack|refresh|list|notifications|cycle|session|projects|panel|setup|init]");
}

process.exitCode = await main();

// paths.ts: where radar is, where it keeps its state, and the agent adapter.
import { realpathSync } from "node:fs";
import type { Adapter } from "./agents/adapter";

export const SELF = realpathSync(process.argv[1]); // bin/radar, after links
export const LIB = import.meta.dir;
export const STATE = process.env.RADAR_STATE_DIR ||
  `${process.env.XDG_STATE_HOME || `${process.env.HOME}/.local/state`}/radar`;
export const PANELS = `${STATE}/panels`;

export const adapter: Adapter = (await import(`./agents/${process.env.RADAR_AGENT || "copilot"}.ts`)).default;

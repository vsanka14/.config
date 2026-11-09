// adapter.ts: the interface of an agent adapter. An adapter changes the hook events of one agent CLI into radar
// events. To add an agent, copy copilot.ts to NAME.ts, change it, and set RADAR_AGENT=NAME.

/** The public events of the state machine (state.ts). */
export const EVENTS = ["start", "work", "ask", "stop", "error", "end"] as const;
export type RadarEvent = (typeof EVENTS)[number];

export interface Adapter {
  name: string; // the name in messages
  commands: string; // the process names of the agent, space separated (@radar-agent-commands replaces them)
  title: string; // the text that the agent adds to its pane title; the views remove it
  hookFile: string; // the file that `radar setup install` writes
  /** The text of the hook file. `command` runs radar's hook command; the event name comes after it. */
  descriptor(command: string): string;
  /** Changes one hook call into a radar event, or undefined to ignore it. `body` is the JSON on stdin. */
  event(hook: string | undefined, body: string): RadarEvent | undefined;
}

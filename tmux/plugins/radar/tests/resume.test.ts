import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { Lab, waitFor } from "./harness";

let lab: Lab;
let file: string;
beforeAll((): void => {
  lab = Lab.start(["main", "other"]);
  file = join(lab.env.RADAR_STATE_DIR!, "agents.tsv");
});
afterAll((): void => lab.stop());

const address = (pane: string): string => lab.tmux("display-message", "-p", "-t", pane, "#{session_name}:#{window_index}.#{pane_index}");
const screen = (pane: string): string => lab.tmux("capture-pane", "-p", "-t", pane);
// macOS /bin/sh is bash: a login shell shows as bash.
const shellReady = (pane: string): Promise<boolean> =>
  waitFor((): boolean => ["sh", "bash"].includes(lab.tmux("display-message", "-p", "-t", pane, "#{pane_current_command}")), "shell");

describe("radar save", (): void => {
  test("writes the address and the ID of each agent that has an ID", (): void => {
    const agent = lab.agent("other");
    const unknown = lab.agent("main");
    const shell = lab.shell("main");
    lab.hook(agent, "sessionStart", { sessionId: "0cb916d4-aaaa" });
    lab.tmux("set-option", "-p", "-t", shell, "@radar_session", "not-an-agent");
    expect(lab.radar(["save"])).toEqual({ code: 0, out: "", err: "" });
    expect(readFileSync(file, "utf8")).toBe(`${address(agent)}\t0cb916d4-aaaa\n`);
    for (const pane of [agent, unknown, shell]) lab.tmux("kill-pane", "-t", pane);
  });

  test("with no agents, the file is empty", (): void => {
    writeFileSync(file, "main:9.9\told\n");
    lab.radar(["save"]);
    expect(readFileSync(file, "utf8")).toBe("");
  });
});

describe("radar restore", (): void => {
  test("resumes a saved agent in the shell at the same address", async (): Promise<void> => {
    const agent = lab.agent("main");
    lab.hook(agent, "sessionStart", { sessionId: "0cb916d4-bbbb" });
    lab.radar(["save"]);
    // A restored layout: a shell at the same address, in a new pane.
    lab.tmux("respawn-pane", "-k", "-t", agent, "/bin/sh");
    await shellReady(agent);
    expect(lab.radar(["restore"])).toEqual({ code: 0, out: "", err: "" });
    await waitFor((): boolean => screen(agent).includes("copilot --resume=0cb916d4-bbbb"), "the resume command");
    lab.tmux("kill-pane", "-t", agent);
  });

  test("types nothing into a program, an unsafe ID, or a missing pane", async (): Promise<void> => {
    const program = lab.agent("main");
    const unsafe = lab.shell("main");
    await shellReady(unsafe);
    writeFileSync(file, `${address(program)}\tgood-id\n${address(unsafe)}\tx; touch pwned\nmain:99.1\tgood-id\n\n`);
    expect(lab.radar(["restore"]).code).toBe(0);
    await Bun.sleep(200);
    expect(screen(program)).not.toContain("copilot");
    expect(screen(unsafe)).not.toContain("copilot");
    for (const pane of [program, unsafe]) lab.tmux("kill-pane", "-t", pane);
  });

  test("with no file, it does nothing", (): void => {
    lab.run(["rm", "-f", file]);
    expect(existsSync(file)).toBe(false);
    expect(lab.radar(["restore"])).toEqual({ code: 0, out: "", err: "" });
  });
});

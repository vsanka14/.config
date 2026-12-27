import { afterEach, describe, expect, test } from "bun:test";
import { copyFileSync, cpSync, mkdirSync, writeFileSync } from "node:fs";
import { BIN, Lab, PLUGIN } from "./harness";

let lab: Lab;
afterEach((): void => lab?.stop());

const rootKey = (key: string): string => lab.tryTmux("list-keys", "-T", "root", key);

describe("entry point", (): void => {
  test("adds the status fragment once, at the end", (): void => {
    lab = Lab.start();
    lab.tmux("set-option", "-g", "status-right", "%H:%M ");
    lab.load();
    lab.load();
    expect(lab.option("status-right")).toBe("%H:%M #{@radar-status-text}");
  });

  test("binds the panel and the Alt keys in the root table", (): void => {
    lab = Lab.start();
    lab.load();
    expect(rootKey("M-Space")).toContain("display-popup");
    for (const key of ["M-a", "M-'", "M-\\;", "M->", "M-<", "M-1", "M-9"]) expect(rootKey(key)).not.toBe("");
    expect(rootKey("M-a")).toContain("cycle attention");
    expect(rootKey("M->")).toContain("session next");
    expect(rootKey("M-3")).toContain("session 3");
  });

  test("sets the focus and session hooks at index 90", (): void => {
    lab = Lab.start();
    lab.load();
    const hooks = ["-g", "-gw", "-gp"].map((scope): string => lab.tryTmux("show-hooks", scope)).join("\n");
    for (const hook of ["after-select-pane", "after-select-window", "client-session-changed", "pane-focus-in"])
      expect(hooks).toContain(`${hook}[90]`);
    for (const hook of ["session-created", "session-closed", "session-renamed"]) expect(hooks).toContain(`${hook}[90]`);
  });

  test("refreshes the status bar at load", async (): Promise<void> => {
    lab = Lab.start(["a-main", "b-web"]);
    lab.load();
    const { waitFor } = await import("./harness");
    await waitFor((): boolean => lab.statusText("a-main").includes("#[default]"), "status text at load");
  });
});

describe("setup", (): void => {
  const EVENTS = ["sessionStart", "userPromptSubmitted", "permissionRequest", "notification", "preToolUse", "postToolUse",
    "postToolUseFailure", "errorOccurred", "agentStop", "sessionEnd", "subagentStart", "subagentStop"];
  const descriptorPath = (): string => `${lab.env.HOME}/.copilot/hooks/tmux-agent-status.json`;

  test("a symlink to bin/radar finds lib/", (): void => {
    lab = Lab.start();
    const link = `${lab.env.HOME}/bin/radar`;
    lab.run(["mkdir", "-p", `${lab.env.HOME}/bin`]);
    lab.run(["ln", "-s", BIN, link]);
    const { code, err } = lab.run([link, "list"]);
    expect(err).not.toContain("No such file");
    expect(code).toBe(0);
  });

  test("a missing model export cannot block a tool call, but the CLI still reports it", (): void => {
    lab = Lab.start();
    const root = `${lab.dir}/broken`;
    mkdirSync(`${root}/bin`, { recursive: true });
    copyFileSync(BIN, `${root}/bin/radar`);
    cpSync(`${PLUGIN}/lib`, `${root}/lib`, { recursive: true });
    writeFileSync(`${root}/lib/model.ts`, "export const STATES = []\n");
    const radar = `${root}/bin/radar`;
    const hook = lab.run([radar, "hook", "preToolUse"], { stdin: '{"toolName":"view"}', env: { TMUX_PANE: "%0" } });
    expect(hook).toEqual({ code: 0, out: "", err: "" });
    expect(lab.run([radar, "list"]).code).not.toBe(0);
  });

  test("a stalled tmux read ends before the five-second hook deadline", (): void => {
    lab = Lab.start();
    writeFileSync(`${lab.bin}/tmux`, "#!/bin/sh\nexec sleep 6\n");
    const start = performance.now();
    const hook = lab.radar(["hook", "preToolUse"], { stdin: '{"toolName":"bash"}', env: { TMUX_PANE: "%0" } });
    expect(hook).toEqual({ code: 0, out: "", err: "" });
    expect(performance.now() - start).toBeLessThan(5000);
  });

  test("install writes the hook file", (): void => {
    lab = Lab.start();
    const install = lab.radar(["setup", "install"]);
    expect(install.code).toBe(0);
    expect(install.out).toContain(`installed ${descriptorPath()}`);
  });

  test("the descriptor names every event, and its commands drive the hook", async (): Promise<void> => {
    lab = Lab.start();
    lab.radar(["setup", "install"]);
    const json = JSON.parse(await Bun.file(descriptorPath()).text());
    expect(json.version).toBe(1);
    expect(json.disableAllHooks).toBe(false);
    expect(Object.keys(json.hooks).sort()).toEqual([...EVENTS].sort());
    expect(json.hooks.notification[0].matcher).toBe("permission_prompt|elicitation_dialog");
    for (const event of EVENTS) {
      expect(json.hooks[event]).toHaveLength(1);
      expect(json.hooks[event][0]).toMatchObject({ type: "command", timeoutSec: 5 });
      expect(json.hooks[event][0].command).toEndWith(` hook ${event}`);
    }
    const pane = lab.agent("main");
    const run = lab.run(["/bin/sh", "-c", json.hooks.userPromptSubmitted[0].command], {
      stdin: "{}",
      env: { TMUX_PANE: pane },
    });
    expect(run.code).toBe(0);
    expect(lab.status(pane)).toBe("working");
  });
});

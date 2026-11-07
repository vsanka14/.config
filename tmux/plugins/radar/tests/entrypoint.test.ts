import { afterEach, describe, expect, test } from "bun:test";
import { BIN, Lab } from "./harness";

let lab: Lab;
afterEach(() => lab?.stop());

const rootKey = (key: string) => lab.tryTmux("list-keys", "-T", "root", key);

describe("entry point", () => {
  test("sets the default options", () => {
    lab = Lab.start();
    lab.load();
    expect(lab.option("@radar-status")).toBe("on");
    expect(lab.option("@radar-color-awaiting")).toBe("#f7768e");
    expect(lab.option("@radar-color-accent")).toBe("#7dcfff");
  });

  test("keeps user options", () => {
    lab = Lab.start();
    lab.tmux("set-option", "-g", "@radar-color-awaiting", "#ff0000");
    lab.load();
    expect(lab.option("@radar-color-awaiting")).toBe("#ff0000");
  });

  test("adds the status fragment once, at the end", () => {
    lab = Lab.start();
    lab.tmux("set-option", "-g", "status-right", "%H:%M ");
    lab.load();
    lab.load();
    expect(lab.option("status-right")).toBe("%H:%M #{@radar-status-text}");
  });

  test("@radar-status off removes the fragment", () => {
    lab = Lab.start();
    lab.tmux("set-option", "-g", "status-right", "x");
    lab.load();
    lab.tmux("set-option", "-g", "@radar-status", "off");
    lab.load();
    expect(lab.option("status-right")).toBe("x");
  });

  test("binds the panel and the Alt keys in the root table", () => {
    lab = Lab.start();
    lab.load();
    expect(rootKey("M-Space")).toContain("display-popup");
    for (const key of ["M-a", "M-'", "M-\\;", "M->", "M-<", "M-1", "M-9"]) expect(rootKey(key)).not.toBe("");
    expect(rootKey("M-a")).toContain("cycle attention");
    expect(rootKey("M->")).toContain("session next");
    expect(rootKey("M-3")).toContain("session 3");
  });

  test("an empty key option binds nothing, and a key option moves the binding", () => {
    lab = Lab.start();
    lab.tmux("set-option", "-g", "@radar-cycle-attention-key", "");
    lab.tmux("set-option", "-g", "@radar-panel-key", "M-p");
    lab.tmux("set-option", "-g", "@radar-session-jump-prefix", "");
    lab.load();
    expect(rootKey("M-a")).toBe("");
    expect(rootKey("M-1")).toBe("");
    expect(rootKey("M-Space")).toBe("");
    expect(rootKey("M-p")).toContain("display-popup");
  });

  test("@radar-keys off binds no keys, but keeps the hooks and the fragment", () => {
    lab = Lab.start();
    lab.tmux("set-option", "-g", "@radar-keys", "off");
    lab.load();
    for (const key of ["M-Space", "M-a", "M->", "M-1"]) expect(rootKey(key)).toBe("");
    expect(lab.tryTmux("show-hooks", "-g")).toContain("after-select-pane[90]");
    expect(lab.option("status-right")).toContain("#{@radar-status-text}");
  });

  test("sets the focus and session hooks at index 90", () => {
    lab = Lab.start();
    lab.load();
    const hooks = ["-g", "-gw", "-gp"].map((scope) => lab.tryTmux("show-hooks", scope)).join("\n");
    for (const hook of ["after-select-pane", "after-select-window", "client-session-changed", "pane-focus-in"])
      expect(hooks).toContain(`${hook}[90]`);
    for (const hook of ["session-created", "session-closed", "session-renamed"]) expect(hooks).toContain(`${hook}[90]`);
  });

  test("refreshes the status bar at load", async () => {
    lab = Lab.start(["a-main", "b-web"]);
    lab.load();
    const { waitFor } = await import("./harness");
    await waitFor(() => lab.statusText("a-main").includes("#[default]"), "status text at load");
  });
});

describe("setup", () => {
  const EVENTS = ["sessionStart", "userPromptSubmitted", "permissionRequest", "notification", "preToolUse", "postToolUse",
    "postToolUseFailure", "errorOccurred", "agentStop", "sessionEnd", "subagentStart", "subagentStop"];
  const descriptorPath = () => `${lab.env.HOME}/.copilot/hooks/tmux-agent-status.json`;

  test("a symlink to bin/radar finds lib/", () => {
    lab = Lab.start();
    const link = `${lab.env.HOME}/bin/radar`;
    lab.run(["mkdir", "-p", `${lab.env.HOME}/bin`]);
    lab.run(["ln", "-s", BIN, link]);
    const { code, err } = lab.run([link, "list"]);
    expect(err).not.toContain("No such file");
    expect(code).toBe(0);
  });

  test("doctor fails before install and passes after it", () => {
    lab = Lab.start();
    const before = lab.radar(["setup", "doctor"]);
    expect(before.code).not.toBe(0);
    expect(before.out).toContain("not ok - Copilot hook descriptor");
    const install = lab.radar(["setup", "install"]);
    expect(install.code).toBe(0);
    expect(install.out).toContain(`installed ${descriptorPath()}`);
    const after = lab.radar(["setup", "doctor"]);
    expect(after.out).not.toContain("not ok");
    expect(after.code).toBe(0);
  });

  test("the descriptor names every event, and its commands drive the hook", async () => {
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

import { afterEach, describe, expect, test } from "bun:test";
import { Lab, waitFor, BIN, COLORS, type Result } from "./harness";

let lab: Lab;
afterEach((): void => lab?.stop());

describe("list --json", (): void => {
  test("limits review targets to live agents in the caller's session", (): void => {
    lab = Lab.start(["my app", "other"]);
    const caller = lab.shell("my app");
    lab.tmux("select-pane", "-t", caller, "-T", "stale - GitHub Copilot");
    lab.agent("other");
    const args = ["list", "--json", "--session-of", caller];
    expect(JSON.parse(lab.radar(args).out)).toEqual([]);
    const pane = lab.agent("my app", "Review");
    lab.hook(pane, "userPromptSubmitted");
    const path = lab.tmux("display-message", "-p", "-t", pane, "#{pane_current_path}");
    expect(JSON.parse(lab.radar(args).out)).toEqual([
      expect.objectContaining({ pane, session: "my app", title: "Review - GitHub Copilot", state: "working", path }),
    ]);
    expect(JSON.parse(lab.radar(["list", "--json"]).out)).toHaveLength(2);
    expect(lab.radar(["list", "--json", "--session-of"]).code).not.toBe(0);
  });
});

describe("session", (): void => {
  test("number, next, and prev move in creation order and wrap", async (): Promise<void> => {
    lab = Lab.start(["a-one", "b-two", "c-three"]);
    await lab.attach("b-two");
    const go = (to: string): Result => lab.radar(["session", to, lab.here()]);
    go("next");
    expect(lab.clientSession()).toBe("c-three");
    go("next");
    expect(lab.clientSession()).toBe("a-one");
    go("prev");
    expect(lab.clientSession()).toBe("c-three");
    go("2");
    expect(lab.clientSession()).toBe("b-two");
    go("1");
    expect(lab.clientSession()).toBe("a-one");
  });

  test("a missing number, 0, or bad input changes nothing", async (): Promise<void> => {
    lab = Lab.start(["one", "two"]);
    await lab.attach("one");
    for (const to of ["3", "0", "x"]) lab.radar(["session", to, lab.here()]);
    expect(lab.clientSession()).toBe("one");
    expect(lab.radar(["session", "x", lab.here()]).code).not.toBe(0);
  });

  test("session names with spaces work", async (): Promise<void> => {
    lab = Lab.start(["a-one", "my app"]);
    await lab.attach("a-one");
    lab.radar(["session", "2", lab.here()]);
    expect(lab.clientSession()).toBe("my app");
  });
});

describe("cycle", (): void => {
  test("next and prev move between agents in session order and wrap", async (): Promise<void> => {
    lab = Lab.start(["a-first", "b-second", "c-third"]);
    const one = lab.agent("a-first");
    const two = lab.agent("c-third");
    await lab.attach("b-second");
    const cycle = (direction: string): Result => lab.radar(["cycle", direction, lab.here()]);
    cycle("next");
    expect(lab.here()).toBe(two);
    cycle("next");
    expect(lab.here()).toBe(one);
    cycle("prev");
    expect(lab.here()).toBe(two);
  });

  test("attention goes to awaiting, then done agents, and acks done on arrival", async (): Promise<void> => {
    lab = Lab.start(["a-first", "b-second", "c-third"]);
    lab.load();
    const done = lab.agent("a-first");
    const awaiting = lab.agent("c-third");
    const idle = lab.agent("b-second");
    await lab.attach("b-second");
    const start = lab.here();
    lab.radar(["cycle", "attention", start]);
    expect(lab.here()).toBe(start);
    lab.hook(done, "userPromptSubmitted");
    lab.hook(done, "agentStop");
    lab.hook(awaiting, "preToolUse", { toolName: "ask_user" });
    lab.radar(["cycle", "attention", lab.here()]);
    expect(lab.here()).toBe(awaiting);
    lab.radar(["cycle", "attention", lab.here()]);
    expect(lab.here()).toBe(done);
    await waitFor((): boolean => lab.status(done) === "idle", "done to clear after the user saw it");
    void idle;
  });

  test("no agents shows a message and stays", async (): Promise<void> => {
    lab = Lab.start(["first", "second"]);
    await lab.attach("first");
    const start = lab.here();
    expect(lab.radar(["cycle", "next", start]).code).toBe(0);
    expect(lab.here()).toBe(start);
  });
});

describe("ack", (): void => {
  test("focus on a done pane through the plugin hooks makes it idle", async (): Promise<void> => {
    lab = Lab.start(["a-main", "b-web"]);
    lab.load();
    const pane = lab.agent("b-web");
    await lab.attach("a-main");
    lab.hook(pane, "userPromptSubmitted");
    lab.hook(pane, "agentStop");
    expect(lab.status(pane)).toBe("done");
    lab.tmux("switch-client", "-t", "=b-web");
    lab.tmux("select-window", "-t", pane);
    await waitFor((): boolean => lab.status(pane) === "idle", "the ack");
    await waitFor((): boolean => !lab.statusText("a-main").includes(COLORS.done), "the status bar after the ack");
  });

  test("an agent that stops in the pane you look at goes to idle, not done", async (): Promise<void> => {
    lab = Lab.start(["a-main", "b-web"]);
    const seen = lab.agent("a-main");
    const away = lab.agent("b-web");
    lab.tmux("set-option", "-s", "focus-events", "on");
    await lab.attach("a-main");
    lab.tmux("select-window", "-t", seen);
    for (const pane of [seen, away]) {
      lab.hook(pane, "userPromptSubmitted");
      lab.hook(pane, "agentStop");
    }
    expect(lab.status(seen)).toBe("idle");
    expect(lab.status(away)).toBe("done");
  });

  test("a second ack for one jump does not put the pane in view mode", async (): Promise<void> => {
    lab = Lab.start(["a-main", "b-web"]);
    lab.load();
    const pane = lab.agent("b-web");
    await lab.attach("b-web");
    // One jump fires two focus hooks; the second ack finds the agent idle. tmux shows a failed run-shell in view mode.
    lab.tmux("run-shell", "-t", pane, `${BIN} ack ${pane}`);
    await Bun.sleep(300);
    expect(lab.tmux("display-message", "-p", "-t", pane, "#{pane_in_mode}").trim()).toBe("0");
  });

  test("without focus-events, an agent that stops in the pane you look at stays done", async (): Promise<void> => {
    lab = Lab.start(["main"]);
    lab.load();
    const pane = lab.agent("main");
    await lab.attach("main");
    lab.tmux("select-window", "-t", pane);
    lab.hook(pane, "userPromptSubmitted");
    lab.hook(pane, "agentStop");
    expect(lab.status(pane)).toBe("done");
  });
});

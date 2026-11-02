import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { Lab, type Status } from "./harness";

let lab: Lab;
beforeAll(() => {
  lab = Lab.start(["main", "other"]);
});
afterAll(() => lab.stop());

type Step = [event: string, payload?: object];
const prompt: Step = ["userPromptSubmitted"];

// Each case starts from a new agent pane, sends the steps, and checks the status that `radar list` shows.
const cases: [name: string, steps: Step[], expected: Status][] = [
  ["a new agent is idle", [], "idle"],
  ["a prompt makes it work", [prompt], "working"],
  ["sessionStart on a new agent is idle", [["sessionStart"]], "idle"],
  ["sessionStart keeps a working agent working", [prompt, ["sessionStart"]], "working"],
  ["sessionStart keeps an awaiting agent awaiting", [["preToolUse", { toolName: "ask_user" }], ["sessionStart"]], "awaiting"],
  ["permissionRequest works", [["permissionRequest"]], "working"],
  ["postToolUse works", [["postToolUse"]], "working"],
  ["postToolUseFailure works", [["postToolUseFailure"]], "working"],
  ["subagentStart works", [["subagentStart"]], "working"],
  ["subagentStop works", [["subagentStop"]], "working"],
  ["ask_user awaits", [["preToolUse", { toolName: "ask_user" }]], "awaiting"],
  ["AskUserQuestion awaits", [["preToolUse", { tool_name: "AskUserQuestion" }]], "awaiting"],
  ["exit_plan_mode awaits", [["preToolUse", { toolName: "exit_plan_mode" }]], "awaiting"],
  ["another tool works", [["preToolUse", { toolName: "bash" }]], "working"],
  ["ask_user in toolCalls awaits", [["preToolUse", { toolCalls: [{ name: "view" }, { name: "ask_user" }] }]], "awaiting"],
  ["the first toolCalls name decides", [["preToolUse", { toolCalls: [{ name: "view" }, { name: "edit" }] }]], "working"],
  ["a permission prompt awaits", [prompt, ["notification", { notification_type: "permission_prompt" }]], "awaiting"],
  ["an elicitation awaits", [prompt, ["notification", { notification_type: "elicitation_dialog" }]], "awaiting"],
  ["another notification changes nothing", [prompt, ["notification", { notification_type: "idle_prompt" }]], "working"],
  ["a recoverable error keeps working", [prompt, ["errorOccurred", { recoverable: true }]], "working"],
  ["a fatal error makes it idle", [prompt, ["errorOccurred", { recoverable: false }]], "idle"],
  ["abort makes it idle", [prompt, ["abort"]], "idle"],
  ["agentStop after work is done", [prompt, ["agentStop"]], "done"],
  ["agentStop while awaiting is idle", [["preToolUse", { toolName: "ask_user" }], ["agentStop"]], "idle"],
  ["agentStop on an idle agent is idle", [["agentStop"]], "idle"],
  ["a new prompt clears done", [prompt, ["agentStop"], prompt], "working"],
  ["sessionStart after done is idle", [prompt, ["agentStop"], ["sessionStart"]], "idle"],
  ["sessionEnd forgets the state", [prompt, ["sessionEnd"]], "idle"],
  ["an unknown event changes nothing", [prompt, ["somethingNew"]], "working"],
];

describe("hook transitions", () => {
  for (const [name, steps, expected] of cases) {
    test(name, () => {
      const pane = lab.agent("main");
      for (const [event, payload] of steps) {
        const result = lab.hook(pane, event, payload);
        expect(result.code).toBe(0);
      }
      expect(lab.status(pane)).toBe(expected);
      lab.tmux("kill-pane", "-t", pane);
    });
  }
});

describe("radar event", () => {
  test("any agent can drive the state machine with the public events", () => {
    const pane = lab.agent("main");
    const step = (event: string) => expect(lab.radar(["event", pane, event]).code).toBe(0);
    step("work");
    expect(lab.status(pane)).toBe("working");
    step("ask");
    expect(lab.status(pane)).toBe("awaiting");
    step("work");
    step("stop");
    expect(lab.status(pane)).toBe("done");
    step("end");
    expect(lab.option("@radar_state", pane)).toBe("");
    expect(lab.radar(["event", pane, "bogus"]).code).toBe(2);
    lab.tmux("kill-pane", "-t", pane);
  });
});

describe("hook input", () => {
  test("the event name can come from the JSON", () => {
    const pane = lab.agent("main");
    for (const key of ["hookEventName", "hookName", "eventName", "event"]) {
      lab.hook(pane, undefined, { [key]: "userPromptSubmitted" });
      expect(lab.status(pane)).toBe("working");
      lab.hook(pane, "abort");
      expect(lab.status(pane)).toBe("idle");
    }
    lab.tmux("kill-pane", "-t", pane);
  });

  test("bad input is silent and changes nothing", () => {
    const pane = lab.agent("main");
    lab.hook(pane, "userPromptSubmitted");
    for (const result of [
      lab.radar(["hook", "agentStop"], { stdin: "not json", env: { TMUX_PANE: pane } }),
      lab.hook(pane, undefined, {}),
      lab.hook("%999", "agentStop"),
      lab.hook("bogus", "agentStop"),
    ]) {
      expect(result.code).toBe(0);
      expect(result.err).toBe("");
    }
    expect(lab.status(pane)).toBe("working");
    lab.tmux("kill-pane", "-t", pane);
  });

  test("an empty body is accepted", () => {
    const pane = lab.agent("main");
    expect(lab.radar(["hook", "userPromptSubmitted"], { stdin: "", env: { TMUX_PANE: pane } }).code).toBe(0);
    expect(lab.status(pane)).toBe("working");
    lab.tmux("kill-pane", "-t", pane);
  });

  test("a hook refreshes the status bar", () => {
    const pane = lab.agent("other");
    lab.hook(pane, "preToolUse", { toolName: "ask_user" });
    expect(lab.statusText("main")).toContain("#[fg=#f7768e,bold]2 ");
    lab.hook(pane, "sessionEnd");
    expect(lab.statusText("main")).toContain("#[fg=#565f89,nobold]2 ");
    lab.tmux("kill-pane", "-t", pane);
  });
});

describe("agent detection", () => {
  test("only panes that run copilot are agents", () => {
    const shell = lab.shell("main");
    const agent = lab.agent("main");
    lab.hook(shell, "userPromptSubmitted");
    const panes = lab.list().map((row) => row.pane);
    expect(panes).toContain(agent);
    expect(panes).not.toContain(shell);
    lab.tmux("kill-pane", "-t", shell);
    lab.tmux("kill-pane", "-t", agent);
  });

  test("a wrapped agent (copilot under another foreground process) is found when it has a state", () => {
    const wrapped = lab.agent("main", undefined, true);
    expect(lab.list().map((row) => row.pane)).not.toContain(wrapped);
    lab.hook(wrapped, "userPromptSubmitted");
    expect(lab.status(wrapped)).toBe("working");
    lab.tmux("kill-pane", "-t", wrapped);
  });

  test("rows sort by urgency, then the longest wait", () => {
    const working = lab.agent("main");
    const awaiting = lab.agent("other");
    const idle = lab.agent("main");
    lab.hook(working, "userPromptSubmitted");
    lab.hook(awaiting, "preToolUse", { toolName: "ask_user" });
    const rows = lab.list().filter((row) => [working, awaiting, idle].includes(row.pane));
    expect(rows.map((row) => row.pane)).toEqual([awaiting, working, idle]);
    for (const pane of [working, awaiting, idle]) lab.tmux("kill-pane", "-t", pane);
  });

  test("list shows the target, the label, and a clean title", () => {
    const pane = lab.agent("other", "Fix the sidebar");
    const plain = lab.agent("other");
    lab.tmux("select-pane", "-t", plain, "-T", "GitHub Copilot");
    lab.hook(pane, "preToolUse", { toolName: "ask_user" });
    const rows = lab.list();
    const row = rows.find((entry) => entry.pane === pane)!;
    const window = lab.tmux("display-message", "-p", "-t", pane, "#{window_index}.#{pane_index}");
    expect(row).toEqual({ rank: 1, pane, session: "other", target: `other:${window}`, label: "⏸ awaiting", title: "Fix the sidebar" });
    expect(rows.find((entry) => entry.pane === plain)!.title).toBe("-");
    expect(rows.find((entry) => entry.pane === plain)!.label).toBe("✓ idle");
    lab.tmux("kill-pane", "-t", pane);
    lab.tmux("kill-pane", "-t", plain);
  });
});

// A model of the transition table. Random event sequences must give the same status as the model.
describe("hook transitions (property)", () => {
  type State = Status | undefined;
  const events: [string, object, (s: State) => State][] = [
    ["sessionStart", {}, (s) => (s === "working" || s === "awaiting" ? s : "idle")],
    ["userPromptSubmitted", {}, () => "working"],
    ["postToolUse", {}, () => "working"],
    ["preToolUse", { toolName: "ask_user" }, () => "awaiting"],
    ["preToolUse", { toolName: "bash" }, () => "working"],
    ["notification", { notification_type: "permission_prompt" }, () => "awaiting"],
    ["notification", { notification_type: "idle_prompt" }, (s) => s],
    ["errorOccurred", { recoverable: true }, () => "working"],
    ["errorOccurred", { recoverable: false }, () => "idle"],
    ["abort", {}, () => "idle"],
    ["agentStop", {}, (s) => (s === "working" ? "done" : "idle")],
    ["sessionEnd", {}, () => undefined],
  ];

  test("any event sequence ends in the status of the model", async () => {
    const fc = (await import("fast-check")).default;
    fc.assert(
      fc.property(fc.array(fc.integer({ min: 0, max: events.length - 1 }), { maxLength: 6 }), (picks) => {
        const pane = lab.agent("main");
        let model: State;
        for (const i of picks) {
          const [event, payload, next] = events[i];
          lab.hook(pane, event, payload);
          model = next(model);
        }
        const actual = lab.status(pane);
        lab.tmux("kill-pane", "-t", pane);
        expect(actual).toBe(model ?? "idle");
      }),
      { numRuns: 25 },
    );
  }, 120000);
});

import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { COLORS, Lab, type Status } from "./harness";

let lab: Lab;
beforeAll((): void => {
  lab = Lab.start(["main", "other"]);
});
afterAll((): void => lab.stop());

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
  ["a recoverable error makes it idle", [prompt, ["errorOccurred", { recoverable: true }]], "idle"],
  ["a retry that works is working", [prompt, ["errorOccurred", { recoverable: true }], ["postToolUse"]], "working"],
  ["a fatal error makes it idle", [prompt, ["errorOccurred", { recoverable: false }]], "idle"],
  ["agentStop after work is done", [prompt, ["agentStop"]], "done"],
  ["agentStop while awaiting is idle", [["preToolUse", { toolName: "ask_user" }], ["agentStop"]], "idle"],
  ["agentStop on an idle agent is idle", [["agentStop"]], "idle"],
  ["a new prompt clears done", [prompt, ["agentStop"], prompt], "working"],
  ["sessionStart after done is idle", [prompt, ["agentStop"], ["sessionStart"]], "idle"],
  ["sessionEnd forgets the state", [prompt, ["sessionEnd"]], "idle"],
  ["an unknown event changes nothing", [prompt, ["somethingNew"]], "working"],
];

describe("hook transitions", (): void => {
  for (const [name, steps, expected] of cases) {
    test(name, (): void => {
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

describe("radar event", (): void => {
  test("any agent can drive the state machine with the public events", (): void => {
    const pane = lab.agent("main");
    const step = (event: string): void => expect(lab.radar(["event", pane, event]).code).toBe(0);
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

describe("hook input", (): void => {
  test("bad input is silent and changes nothing", (): void => {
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

  test("an empty body is accepted", (): void => {
    const pane = lab.agent("main");
    expect(lab.radar(["hook", "userPromptSubmitted"], { stdin: "", env: { TMUX_PANE: pane } }).code).toBe(0);
    expect(lab.status(pane)).toBe("working");
    lab.tmux("kill-pane", "-t", pane);
  });

  test("a hook refreshes the status bar", (): void => {
    const pane = lab.agent("other");
    lab.hook(pane, "preToolUse", { toolName: "ask_user" });
    expect(lab.statusText("main")).toContain(`#[fg=${COLORS.awaiting},bg=${COLORS.keycap},bold] 2 `);
    lab.hook(pane, "sessionEnd");
    expect(lab.statusText("main")).toContain(`#[fg=${COLORS.keyText},bg=${COLORS.keycap},nobold] 2 `);
    lab.tmux("kill-pane", "-t", pane);
  });
});

describe("session ID", (): void => {
  const id = (pane: string): string => lab.tmux("show-option", "-pqv", "-t", pane, "@radar_session");

  test("a hook stores the ID, a new ID replaces it, and sessionEnd removes it", (): void => {
    const pane = lab.agent("main");
    lab.hook(pane, "sessionStart", { sessionId: "first" });
    expect(id(pane)).toBe("first");
    lab.hook(pane, "postToolUse");
    expect(id(pane)).toBe("first");
    lab.hook(pane, "userPromptSubmitted", { sessionId: "second" });
    expect(id(pane)).toBe("second");
    lab.hook(pane, "sessionEnd", { sessionId: "second" });
    expect(id(pane)).toBe("");
    lab.tmux("kill-pane", "-t", pane);
  });

  test("sessionStart on a working agent keeps the state and stores the new ID", (): void => {
    const pane = lab.agent("main");
    lab.hook(pane, "userPromptSubmitted", { sessionId: "first" });
    lab.hook(pane, "sessionStart", { sessionId: "second" });
    expect(lab.status(pane)).toBe("working");
    expect(id(pane)).toBe("second");
    lab.tmux("kill-pane", "-t", pane);
  });
});

describe("agent detection", (): void => {
  test("only panes that run copilot are agents", (): void => {
    const shell = lab.shell("main");
    const agent = lab.agent("main");
    lab.hook(shell, "userPromptSubmitted");
    const panes = lab.list().map((row): string => row.pane);
    expect(panes).toContain(agent);
    expect(panes).not.toContain(shell);
    lab.tmux("kill-pane", "-t", shell);
    lab.tmux("kill-pane", "-t", agent);
  });

  test("rows sort by urgency, then the longest wait", (): void => {
    const working = lab.agent("main");
    const awaiting = lab.agent("other");
    const idle = lab.agent("main");
    lab.hook(working, "userPromptSubmitted");
    lab.hook(awaiting, "preToolUse", { toolName: "ask_user" });
    const rows = lab.list().filter((row): boolean => [working, awaiting, idle].includes(row.pane));
    expect(rows.map((row): string => row.pane)).toEqual([awaiting, working, idle]);
    for (const pane of [working, awaiting, idle]) lab.tmux("kill-pane", "-t", pane);
  });

  test("list shows the target, the label, and a clean title", (): void => {
    const pane = lab.agent("other", "Fix the sidebar");
    const plain = lab.agent("other");
    lab.tmux("select-pane", "-t", plain, "-T", "GitHub Copilot");
    lab.hook(pane, "preToolUse", { toolName: "ask_user" });
    const rows = lab.list();
    const row = rows.find((entry): boolean => entry.pane === pane)!;
    const window = lab.tmux("display-message", "-p", "-t", pane, "#{window_index}.#{pane_index}");
    expect(row).toEqual({ rank: 1, pane, session: "other", target: `other:${window}`, label: "⏸ awaiting", title: "Fix the sidebar" });
    expect(rows.find((entry): boolean => entry.pane === plain)!.title).toBe("-");
    expect(rows.find((entry): boolean => entry.pane === plain)!.label).toBe("✓ idle");
    lab.tmux("kill-pane", "-t", pane);
    lab.tmux("kill-pane", "-t", plain);
  });
});

// A model of the transition table. Random event sequences must give the same status as the model.
describe("hook transitions (property)", (): void => {
  type State = Status | undefined;
  const events: [string, object, (s: State) => State][] = [
    ["sessionStart", {}, (s): "awaiting" | "working" | "idle" => (s === "working" || s === "awaiting" ? s : "idle")],
    ["userPromptSubmitted", {}, (): "working" => "working"],
    ["postToolUse", {}, (): "working" => "working"],
    ["preToolUse", { toolName: "ask_user" }, (): "awaiting" => "awaiting"],
    ["preToolUse", { toolName: "bash" }, (): "working" => "working"],
    ["notification", { notification_type: "permission_prompt" }, (): "awaiting" => "awaiting"],
    ["notification", { notification_type: "idle_prompt" }, (s): Status | undefined => s],
    ["errorOccurred", { recoverable: true }, (): "idle" => "idle"],
    ["errorOccurred", { recoverable: false }, (): "idle" => "idle"],
    ["agentStop", {}, (s): "done" | "idle" => (s === "working" ? "done" : "idle")],
    ["sessionEnd", {}, (): undefined => undefined],
  ];

  test("any event sequence ends in the status of the model", async (): Promise<void> => {
    const fc = (await import("fast-check")).default;
    fc.assert(
      fc.property(fc.array(fc.integer({ min: 0, max: events.length - 1 }), { maxLength: 6 }), (picks): void => {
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

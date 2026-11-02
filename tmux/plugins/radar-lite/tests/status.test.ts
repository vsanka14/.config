import { afterEach, describe, expect, test } from "bun:test";
import { COLORS, Lab, waitFor } from "./harness";

let lab: Lab;
afterEach(() => lab?.stop());

const current = (color: string, label: string) => `#[fg=${color},bg=${COLORS.pill},bold] ${label} #[default] `;
const signal = (color: string, label: string) => `#[fg=${color},bold]${label} `;
const quiet = (label: string) => `#[fg=${COLORS.muted},nobold]${label} `;

describe("status bar", () => {
  test("one session shows nothing", () => {
    lab = Lab.start(["main"]);
    lab.radar(["refresh"]);
    expect(lab.statusText("main")).toBe("");
  });

  test("each session sees itself as the current pill", () => {
    lab = Lab.start(["a-main", "b-web", "c-notes"]);
    lab.radar(["refresh"]);
    expect(lab.statusText("a-main")).toBe(current(COLORS.idle, "1") + quiet("2") + quiet("3") + "#[default]");
    expect(lab.statusText("b-web")).toBe(quiet("1") + current(COLORS.idle, "2") + quiet("3") + "#[default]");
  });

  test("the most urgent agent colors its session", () => {
    lab = Lab.start(["a-main", "b-web", "c-notes", "d-api"]);
    const awaiting = lab.agent("b-web");
    const working = lab.agent("b-web");
    const done = lab.agent("c-notes");
    const busy = lab.agent("d-api");
    lab.hook(working, "userPromptSubmitted");
    lab.hook(awaiting, "preToolUse", { toolName: "ask_user" });
    lab.hook(done, "userPromptSubmitted");
    lab.hook(done, "agentStop");
    lab.hook(busy, "userPromptSubmitted");
    expect(lab.statusText("a-main")).toBe(
      current(COLORS.idle, "1") +
        signal(COLORS.awaiting, "2") +
        signal(COLORS.done, "3") +
        signal(COLORS.working, "4") +
        "#[default]",
    );
    expect(lab.statusText("b-web")).toBe(
      quiet("1") + current(COLORS.awaiting, "2") + signal(COLORS.done, "3") + signal(COLORS.working, "4") + "#[default]",
    );
  });

  test("done stays until the pane is seen", () => {
    lab = Lab.start(["main", "web"]);
    const pane = lab.agent("web");
    lab.hook(pane, "userPromptSubmitted");
    lab.hook(pane, "agentStop");
    expect(lab.statusText("main")).toContain(signal(COLORS.done, "2"));
    expect(lab.status(pane)).toBe("done");
  });

  test("the data options give the top state, the number, and the counts for your own formats", () => {
    lab = Lab.start(["main", "web"]);
    const asking = lab.agent("web");
    const busy = lab.agent("web");
    lab.hook(asking, "preToolUse", { toolName: "ask_user" });
    lab.hook(busy, "userPromptSubmitted");
    expect(lab.option("@radar_top", "=web:")).toBe("awaiting");
    expect(lab.option("@radar_num", "=web:")).toBe("2");
    expect(lab.option("@radar_top", "=main:")).toBe("");
    expect([lab.option("@radar_awaiting"), lab.option("@radar_working"), lab.option("@radar_done")]).toEqual(["1", "1", "0"]);
  });

  test("session ten shows as 0, then numbers go on", () => {
    const names = Array.from({ length: 11 }, (_, index) => `s${String(index + 1).padStart(2, "0")}`);
    lab = Lab.start(names);
    lab.radar(["refresh"]);
    const text = lab.statusText("s11");
    expect(text).toContain(quiet("9") + quiet("0") + current(COLORS.idle, "11"));
  });

  test("sessions sort by creation time, then by name", () => {
    lab = Lab.start(["main"]);
    lab.newSession("zeta");
    lab.newSession("alpha");
    lab.radar(["refresh"]);
    const created = lab.tmux("list-sessions", "-F", "#{session_created}\t#{session_name}").split("\n");
    const order = created
      .map((line) => line.split("\t"))
      .sort(([a, x], [b, y]) => Number(a) - Number(b) || (x < y ? -1 : x > y ? 1 : 0))
      .map(([, name]) => name);
    const position = order.indexOf("zeta") + 1;
    expect(lab.statusText("zeta")).toContain(current(COLORS.idle, String(position)));
  });

  test("a new or closed session refreshes the bar through the plugin hooks", async () => {
    lab = Lab.start(["main"]);
    lab.load();
    lab.newSession("web");
    await waitFor(() => lab.statusText("main").includes(quiet("2")), "status after session-created");
    lab.tmux("kill-session", "-t", "=web");
    await waitFor(() => lab.statusText("main") === "", "status after session-closed");
  });
});

describe("notifications", () => {
  test("no agents print nothing", () => {
    lab = Lab.start(["main", "web"]);
    expect(lab.radar(["notifications"]).out.trim()).toBe("");
  });

  test("the color follows the most urgent session and lines list awaiting and done sessions", () => {
    lab = Lab.start(["a-main", "b-web", "c-notes", "d-api"]);
    const idle = lab.agent("a-main");
    const done = lab.agent("b-web");
    const awaiting = lab.agent("c-notes");
    const working = lab.agent("d-api");
    lab.hook(done, "userPromptSubmitted");
    lab.hook(done, "agentStop");
    lab.hook(working, "userPromptSubmitted");
    expect(lab.radar(["notifications"]).out.trim()).toBe(`COLOR\t${COLORS.done}\nLINE\tb-web\tdone`);
    lab.hook(awaiting, "preToolUse", { toolName: "ask_user" });
    expect(lab.radar(["notifications"]).out.trim()).toBe(
      `COLOR\t${COLORS.awaiting}\nLINE\tb-web\tdone\nLINE\tc-notes\tawaiting`,
    );
    void idle;
  });

  test("only idle or working agents use the accent color", () => {
    lab = Lab.start(["main"]);
    const pane = lab.agent("main");
    lab.hook(pane, "userPromptSubmitted");
    expect(lab.radar(["notifications"]).out.trim()).toBe(`COLOR\t${COLORS.accent}`);
  });

  test("done shows in notifications only for the TTL", async () => {
    lab = Lab.start(["main"]);
    const pane = lab.agent("main");
    lab.hook(pane, "userPromptSubmitted");
    lab.tmux("set-option", "-g", "@radar-done-ttl", "2");
    lab.hook(pane, "agentStop", {}, { RADAR_DONE_TTL: "2" });
    expect(lab.radar(["notifications"]).out).toContain("LINE\tmain\tdone");
    await Bun.sleep(3100);
    expect(lab.radar(["notifications"]).out.trim()).toBe(`COLOR\t${COLORS.accent}`);
    expect(lab.status(pane)).toBe("done");
  });
});

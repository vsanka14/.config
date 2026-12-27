import { afterEach, describe, expect, test } from "bun:test";
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { COLORS, Lab, waitFor } from "./harness";

let lab: Lab;
afterEach((): void => lab?.stop());

const current = (color: string, label: string, bg = COLORS.currentKeycap.idle): string =>
  `🮊#[fg=${color},bg=${bg}]${label}#[fg=${bg},bg=default,nobold]▊`;
const signal = (color: string, label: string): string => current(color, label, COLORS.keycap);
const quiet = (label: string): string => signal(COLORS.keyText, label);
const visible = (text: string): string => text.replace(/#\[[^\]]*\]/g, "");

describe("status bar", (): void => {
  test("one session shows nothing", (): void => {
    lab = Lab.start(["main"]);
    lab.radar(["refresh"]);
    expect(lab.statusText("main")).toBe("");
  });

  test("Kitty uses rounded keys only when the Midnight font is installed", (): void => {
    lab = Lab.start(["main", "web"]);
    lab.env.KITTY_WINDOW_ID = "1";
    lab.radar(["refresh"]);
    expect(visible(lab.statusText("main"))).toBe("🮊1▊🮊2▊");
    const fonts = join(lab.env.HOME!, "Library", "Fonts");
    mkdirSync(fonts, { recursive: true });
    writeFileSync(join(fonts, "MidnightRadar.ttf"), "");
    lab.hook(lab.agent("web"), "userPromptSubmitted");
    const keys = lab.statusText("main");
    expect(visible(keys)).toBe("\u{f5010}1\u{f5011}\u{f5010}2\u{f5011}");
    expect(keys).toContain(`#[fg=${COLORS.working},bg=${COLORS.keycap}]2`);
  });

  test("switching sessions moves the highlight without moving the keys", (): void => {
    lab = Lab.start(["a-main", "b-web", "c-notes"]);
    lab.radar(["refresh"]);
    const a = lab.statusText("a-main");
    const b = lab.statusText("b-web");
    expect(visible(a)).toBe("🮊1▊🮊2▊🮊3▊");
    expect(visible(b)).toBe(visible(a));
    expect(a).toContain(current(COLORS.currentKeyText, "1"));
    expect(a).toContain(quiet("2"));
    expect(b).toContain(quiet("1"));
    expect(b).toContain(current(COLORS.currentKeyText, "2"));
  });

  test("the most urgent agent colors its session", (): void => {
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
    const a = lab.statusText("a-main");
    const b = lab.statusText("b-web");
    expect(a).toContain(signal(COLORS.awaiting, "2"));
    expect(a).toContain(signal(COLORS.done, "3"));
    expect(a).toContain(signal(COLORS.working, "4"));
    expect(b).toContain(current(COLORS.awaiting, "2", COLORS.currentKeycap.awaiting));
    expect(lab.statusText("c-notes")).toContain(current(COLORS.done, "3", COLORS.currentKeycap.done));
    expect(lab.statusText("d-api")).toContain(current(COLORS.working, "4", COLORS.currentKeycap.working));
    expect(visible(b)).toBe(visible(a));
  });

  test("done stays until the pane is seen", (): void => {
    lab = Lab.start(["main", "web"]);
    const pane = lab.agent("web");
    lab.hook(pane, "userPromptSubmitted");
    lab.hook(pane, "agentStop");
    expect(lab.statusText("main")).toContain(signal(COLORS.done, "2"));
    expect(lab.status(pane)).toBe("done");
  });

  test("session ten shows as 0, then numbers go on", (): void => {
    const names = Array.from({ length: 11 }, (_, index): string => `s${String(index + 1).padStart(2, "0")}`);
    lab = Lab.start(names);
    lab.radar(["refresh"]);
    const text = lab.statusText("s11");
    expect(visible(text)).toEndWith("🮊 9▊🮊 0▊🮊11▊");
    expect(text).toContain(current(COLORS.currentKeyText, "11"));
  });

  test("sessions sort by creation time, then by name", (): void => {
    lab = Lab.start(["main"]);
    lab.newSession("zeta");
    lab.newSession("alpha");
    lab.radar(["refresh"]);
    const created = lab.tmux("list-sessions", "-F", "#{session_created}\t#{session_name}").split("\n");
    const order = created
      .map((line): string[] => line.split("\t"))
      .sort(([a, x], [b, y]): number => Number(a) - Number(b) || (x < y ? -1 : x > y ? 1 : 0))
      .map(([, name]): string => name);
    const position = order.indexOf("zeta") + 1;
    expect(lab.statusText("zeta")).toContain(current(COLORS.currentKeyText, String(position)));
  });

  test("a new or closed session refreshes the bar through the plugin hooks", async (): Promise<void> => {
    lab = Lab.start(["main"]);
    lab.load();
    lab.newSession("web");
    await waitFor((): boolean => lab.statusText("main").includes(quiet("2")), "status after session-created");
    lab.tmux("kill-session", "-t", "=web");
    await waitFor((): boolean => lab.statusText("main") === "", "status after session-closed");
  });
});

describe("notifications", (): void => {
  test("no agents print nothing", (): void => {
    lab = Lab.start(["main", "web"]);
    expect(lab.radar(["notifications"]).out.trim()).toBe("");
  });

  test("the color follows the most urgent session and lines list awaiting and done sessions", (): void => {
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

  test("only idle or working agents use the accent color", (): void => {
    lab = Lab.start(["main"]);
    const pane = lab.agent("main");
    lab.hook(pane, "userPromptSubmitted");
    expect(lab.radar(["notifications"]).out.trim()).toBe(`COLOR\t${COLORS.accent}`);
  });

  test("done stays in notifications until the pane is acked, as in the status bar", async (): Promise<void> => {
    lab = Lab.start(["main"]);
    const pane = lab.agent("main");
    lab.hook(pane, "userPromptSubmitted");
    lab.hook(pane, "agentStop");
    await Bun.sleep(4000);
    expect(lab.radar(["notifications"]).out).toContain("LINE\tmain\tdone");
    lab.radar(["ack", pane]);
    expect(lab.radar(["notifications"]).out.trim()).toBe(`COLOR\t${COLORS.accent}`);
  });
});

import { afterEach, describe, expect, test } from "bun:test";
import { chmodSync, mkdirSync, writeFileSync } from "fs";
import { join } from "path";
import { BIN, Lab, waitFor } from "./harness";

let lab: Lab;
afterEach((): void => lab?.stop());

interface Panel {
  pane: string;
  screen(): string;
  lines(): string[];
  keys(...keys: string[]): void;
  see(text: string | RegExp, ms?: number): Promise<string>;
  gone(text: string): Promise<string>;
  closed(): Promise<string>;
  pointer(): string;
}

/** Opens the panel in a new window of `session`, as the popup key does, and returns a small driver for it. */
async function open(session: string, env: Record<string, string> = {}): Promise<Panel> {
  const here = lab.tmux("display-message", "-p", "-t", `=${session}:1`, "#{pane_id}");
  const vars = Object.entries({ PATH: lab.env.PATH, ...env }).map(([k, v]): string => `${k}='${v}'`).join(" ");
  const pane = lab.tmux("new-window", "-d", "-P", "-F", "#{pane_id}", "-t", `=${session}:`, "-e", `RADAR_PANE=${here}`,
    `env ${vars} ${BIN} panel; echo EXIT=$?; sleep 60`);
  lab.tmux("resize-window", "-t", pane, "-x", "60", "-y", "24");
  const screen = (): string => lab.tmux("capture-pane", "-p", "-t", pane);
  const panel: Panel = {
    pane,
    screen,
    lines: (): string[] => screen().split("\n"),
    keys: (...keys: string[]): void => { for (const key of keys) { lab.tmux("send-keys", "-t", pane, key); Bun.sleepSync(250); } },
    see: (text: string | RegExp, ms = 4000): Promise<string> =>
      waitFor((): string | false => (typeof text === "string" ? screen().includes(text) : text.test(screen())) && screen(), `screen to show ${text}`, ms),
    gone: (text: string): Promise<string> => waitFor((): string | false => !screen().includes(text) && screen(), `screen to hide ${text}`),
    closed: (): Promise<string> => panel.see("EXIT=").catch((e): never => { throw new Error(`${e.message}\n${screen()}`); }),
    pointer: (): string => panel.lines().find((line): boolean => line.startsWith("▌")) ?? "",
  };
  await panel.see("▌");
  return panel;
}

describe("panel", (): void => {
  test("lists the sessions by number, with no hints", async (): Promise<void> => {
    lab = Lab.start(["main", "other"]);
    const panel = await open("main");
    expect(panel.screen()).toMatch(/1 {2}main/);
    expect(panel.screen()).toMatch(/2 {2}other/);
    expect(panel.screen()).not.toContain("jump");
  });

  test("Kitty uses Midnight icons and keeps the age aligned as the working icon fills", async (): Promise<void> => {
    lab = Lab.start(["main"]);
    const fonts = join(lab.env.HOME!, "Library", "Fonts");
    mkdirSync(fonts, { recursive: true });
    writeFileSync(join(fonts, "MidnightRadar.ttf"), "");
    lab.hook(lab.agent("main", "Busy task"), "userPromptSubmitted");
    const panel = await open("main", { KITTY_WINDOW_ID: "1" });
    await panel.see(/\u{f5004} +1 sessions/u);
    await panel.see(/main +current/);
    panel.keys("Tab");
    await panel.see(/Busy task +[\u{f5008}-\u{f500f}].*\d+[smhd]/u);
    panel.keys("/");
    await panel.see(/\u{f5005} +sessions, agents, directories/u);
  });

  test("the status heading centers single icons and groups with counts", async (): Promise<void> => {
    lab = Lab.start(["main", "other"]);
    for (const title of ["First", "Second"]) {
      lab.hook(lab.agent("main", title), "preToolUse", { toolName: "ask_user" });
    }
    lab.hook(lab.agent("main", "Busy"), "userPromptSubmitted");
    lab.agent("other", "Quiet");
    const panel = await open("main");
    panel.keys("Tab");
    await panel.see("Quiet");
    const lines = panel.lines();
    expect(lines[0]).toMatch(/2 sessions +\S+ +4 agents/);
    expect(lines[1]).toContain("session · agent");
    const center = lines[1].indexOf("status") + 3;
    expect(lines.find((line): boolean => line.includes("main"))!.indexOf("󰏦 2 ")).toBe(center - 3);
    expect(lines.find((line): boolean => line.includes("other"))!.indexOf("󰖔")).toBe(center - 1);
    expect(lines.find((line): boolean => line.includes("Quiet"))!.indexOf("󰖔")).toBe(center - 1);
  });

  test("q and Esc close the panel", async (): Promise<void> => {
    lab = Lab.start(["main"]);
    let panel = await open("main");
    panel.keys("q");
    await panel.closed();
    panel = await open("main");
    panel.keys("Escape");
    await panel.closed();
  });

  test("an fzf that is too old gets a clear message", (): void => {
    lab = Lab.start(["main"]);
    const fzf = join(lab.bin, "fzf");
    writeFileSync(fzf, '#!/bin/sh\n[ "$1" = --version ] && echo "0.70.0 (brew)" && exit 0\necho "unknown event" >&2\nexit 2\n');
    chmodSync(fzf, 0o755);
    const result = lab.radar(["panel"]);
    expect(result.code).toBe(2);
    expect(result.err).toContain("radar: the panel needs fzf 0.73 or later (for every), not 0.70.0 (brew)");
  });

  test("C-j and C-k move the pointer", async (): Promise<void> => {
    lab = Lab.start(["main", "other"]);
    const panel = await open("main");
    expect(panel.pointer()).toContain("main");
    panel.keys("C-j");
    await waitFor((): boolean => panel.pointer().includes("other"), "pointer on other");
    panel.keys("C-k");
    await waitFor((): boolean => panel.pointer().includes("main"), "pointer on main");
  });

  test("/ starts find, and Esc goes back to browse; RADAR_SEARCH=1 closes on Esc", async (): Promise<void> => {
    lab = Lab.start(["main"]);
    let panel = await open("main");
    panel.keys("/");
    await panel.see("agents, directories");
    panel.keys("Escape");
    await panel.see("1 sessions");
    await panel.gone("agents, directories");
    panel.keys("q");
    await panel.closed();
    panel = await open("main", { RADAR_SEARCH: "1" });
    await panel.see("agents, directories");
    panel.keys("Escape");
    await panel.closed();
  });

  test("Esc after a find query shows all the sessions again", async (): Promise<void> => {
    lab = Lab.start(["main", "other", "tscp-assets"]);
    const panel = await open("main");
    panel.keys("/", "t", "s", "c", "p");
    await panel.gone("other");
    panel.keys("Escape");
    await panel.see("3 sessions");
    await panel.see(/1 {2}main/);
    await panel.see(/2 {2}other/);
  });

  test("find shows the project folders, and Enter makes a session for one", async (): Promise<void> => {
    lab = Lab.start(["main"]);
    await lab.attach("main");
    mkdirSync(join(lab.env.HOME!, "code", "zeta.proj"));
    lab.tmux("set-option", "-g", "@radar-projects", "~/code/*");
    const panel = await open("main");
    panel.keys("/", "z", "e", "t", "a");
    await waitFor((): boolean => panel.pointer().includes("zeta.proj"), "pointer on the project");
    panel.keys("Enter");
    await waitFor((): boolean => lab.clientSession() === "zeta_proj", "client on the new session");
  });

  test("Enter and the digits go to a session; C-x kills the selected session", async (): Promise<void> => {
    lab = Lab.start(["main", "other", "third"]);
    await lab.attach("main");
    let panel = await open("main");
    panel.keys("C-j", "Enter");
    await waitFor((): boolean => lab.clientSession() === "other", "client on other");
    panel = await open("main");
    panel.keys("3");
    await waitFor((): boolean => lab.clientSession() === "third", "client on third");
    panel = await open("main");
    panel.keys("C-j", "C-x");
    await waitFor((): boolean => !lab.tmux("list-sessions", "-F", "#{session_name}").includes("other"), "other killed");
    await panel.gone("other");
  });

  test("Tab shows the agents; a filter with no match shows a note; Esc clears the filter, then closes", async (): Promise<void> => {
    lab = Lab.start(["main"]);
    const agent = lab.agent("main", "Fix the sidebar");
    lab.hook(agent, "preToolUse", { toolName: "ask_user" });
    const panel = await open("main");
    expect(panel.screen()).not.toContain("Fix the sidebar");
    panel.keys("Tab");
    await panel.see("╰─ Fix the sidebar");
    panel.keys("w");
    await panel.see("no agents are working");
    panel.keys("w");
    await panel.see("Fix the sidebar");
    panel.keys("i");
    await panel.see("no agents are idle");
    panel.keys("Escape");
    await panel.see("╰─ Fix the sidebar");
    panel.keys("Escape");
    await panel.closed();
  });

  test("v shows the agents of all sessions with their status and age, and remembers the view", async (): Promise<void> => {
    lab = Lab.start(["main", "other"]);
    await lab.attach("main");
    lab.agent("main", "Main task");
    const other = lab.agent("other", "Other task");
    lab.hook(other, "userPromptSubmitted");
    let panel = await open("main");
    panel.keys("v");
    await panel.see(/agent +status +age/);
    const row = await waitFor((): string | undefined => panel.lines().find((line): boolean => line.includes("Other task")), "flat agent row");
    expect(row).toMatch(/\d+[smhd]$/);
    expect(panel.screen()).not.toMatch(/[╰├]─|··|session ·/);
    expect(lab.option("@radar-panel-view")).toBe("agents");
    panel.keys("q");
    await panel.closed();
    panel = await open("main");
    await panel.see(/agent +status +age/);
    panel.keys("w");
    await panel.gone("Main task");
    panel.keys("Enter");
    await waitFor((): boolean => lab.here() === other, "client on the agent pane");
  });

  test("Esc in the agents view clears the filter, then goes back to sessions, then closes", async (): Promise<void> => {
    lab = Lab.start(["main", "other"]);
    lab.agent("main", "Main task");
    lab.hook(lab.agent("other", "Other task"), "userPromptSubmitted");
    const panel = await open("main");
    panel.keys("v");
    await panel.see(/agent +status +age/);
    panel.keys("w");
    await panel.gone("Main task");
    panel.keys("Escape");
    await panel.see("Main task");
    await panel.see(/agent +status +age/);
    panel.keys("Escape");
    await panel.see("session · agent");
    expect(lab.option("@radar-panel-view")).toBe("sessions");
    panel.keys("Escape");
    await panel.closed();
  });

  test("the selection stays on its row when Tab adds rows above it", async (): Promise<void> => {
    lab = Lab.start(["main", "other"]);
    lab.hook(lab.agent("main", "Busy task"), "userPromptSubmitted");
    const panel = await open("main");
    panel.keys("C-j");
    await waitFor((): boolean => panel.pointer().includes("other"), "pointer on other");
    panel.keys("Tab");
    await panel.see("Busy task");
    await waitFor((): boolean => panel.pointer().includes("other"), "pointer still on other").catch((e): never => { throw new Error(e.message + "\n" + panel.screen()); });
  });

  test("fast typing in find loses no keys while the rows refresh", async (): Promise<void> => {
    lab = Lab.start(["main"]);
    const agent = lab.agent("main", "Busy task");
    const panel = await open("main");
    panel.keys("/");
    await panel.see("sessions, agents, directories");
    for (const word of ["abc", "def", "ghi", "jkl"]) {
      lab.tmux("send-keys", "-t", panel.pane, "-l", word);
      lab.hook(agent, "userPromptSubmitted");
    }
    await panel.see("abcdefghijkl");
  });

  test("rows do not move when an agent changes status while the panel is open", async (): Promise<void> => {
    lab = Lab.start(["main"]);
    const first = lab.agent("main", "First task");
    const second = lab.agent("main", "Second task");
    lab.hook(first, "userPromptSubmitted");
    lab.hook(second, "userPromptSubmitted");
    const panel = await open("main");
    panel.keys("Tab");
    await panel.see("Second task");
    const order = (): string[] => panel.lines().filter((line): boolean => /task/.test(line)).map((line): string => line.match(/(\w+) task/)![1]);
    const before = order();
    panel.keys("j");
    const selected = panel.pointer();
    lab.hook(before[1] === "First" ? first : second, "preToolUse", { toolName: "ask_user" });
    await waitFor((): boolean => lab.list().some((row): boolean => row.rank === 1), "an agent awaiting");
    await Bun.sleep(2500);
    expect(order()).toEqual(before);
    expect(panel.pointer().slice(0, 20)).toBe(selected.slice(0, 20));
  });

  test("the working icon spins with constant color on the agent and session rows", async (): Promise<void> => {
    lab = Lab.start(["main"]);
    lab.hook(lab.agent("main", "Busy task"), "userPromptSubmitted");
    const panel = await open("main", { NO_COLOR: "" });
    panel.keys("Tab");
    await panel.see("Busy task");
    const seen = new Map(["Busy task", "main"].map((row): readonly [string, { readonly icons: Set<string>; readonly colors: Set<string>; }] =>
      [row, { icons: new Set<string>(), colors: new Set<string>() }] as const));
    for (let i = 0; i < 16; i++, await Bun.sleep(150)) {
      const lines = lab.tmux("capture-pane", "-p", "-e", "-N", "-t", panel.pane).split("\n");
      for (const [row, frames] of seen) {
        const line = lines.find((line): boolean => line.includes(row))!;
        const frame = line.match(/\x1b\[38;2;(\d+;\d+;\d+)m([\u{f0a9e}-\u{f0aa5}]) /u);
        expect(frame).not.toBeNull();
        if (frame) {
          frames.colors.add(frame[1]);
          frames.icons.add(frame[2]);
        }
      }
    }
    for (const frames of seen.values()) {
      expect(frames.icons.size).toBeGreaterThan(2);
      expect(frames.colors.size).toBe(1);
    }
  });

  test("icons keep a styled second cell with and without an age when the selection moves", async (): Promise<void> => {
    lab = Lab.start(["main"]);
    lab.hook(lab.agent("main", "Busy task"), "userPromptSubmitted");
    lab.agent("main", "Quiet task");
    const panel = await open("main", { NO_COLOR: "" });
    panel.keys("Tab");
    await panel.see("Quiet task");
    for (const key of ["", "j", "j", "k", "k"]) {
      if (key) panel.keys(key);
      const lines = lab.tmux("capture-pane", "-p", "-e", "-N", "-t", panel.pane).split("\n");
      for (const row of ["main", "Busy task", "Quiet task"]) {
        const icon = row === "Quiet task" ? /󰖔 / : /[\u{f0a9e}-\u{f0aa5}] /u;
        expect(lines.find((line): boolean => line.includes(row))).toMatch(icon);
      }
    }
  });
});

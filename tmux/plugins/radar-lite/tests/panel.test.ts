import { afterEach, describe, expect, test } from "bun:test";
import { mkdirSync } from "fs";
import { join } from "path";
import { BIN, Lab, waitFor } from "./harness";

let lab: Lab;
afterEach(() => lab?.stop());

/** Opens the panel in a new window of `session`, as the popup key does, and returns a small driver for it. */
async function open(session: string, env: Record<string, string> = {}) {
  const here = lab.tmux("display-message", "-p", "-t", `=${session}:1`, "#{pane_id}");
  const vars = Object.entries({ PATH: lab.env.PATH, ...env }).map(([k, v]) => `${k}='${v}'`).join(" ");
  const pane = lab.tmux("new-window", "-d", "-P", "-F", "#{pane_id}", "-t", `=${session}:`, "-e", `RADAR_PANE=${here}`,
    `env ${vars} ${BIN} panel; echo EXIT=$?; sleep 60`);
  lab.tmux("resize-window", "-t", pane, "-x", "60", "-y", "24");
  const screen = () => lab.tmux("capture-pane", "-p", "-t", pane);
  const panel = {
    pane,
    screen,
    lines: () => screen().split("\n"),
    keys: (...keys: string[]) => { for (const key of keys) { lab.tmux("send-keys", "-t", pane, key); Bun.sleepSync(250); } },
    see: (text: string | RegExp, ms = 4000) =>
      waitFor(() => (typeof text === "string" ? screen().includes(text) : text.test(screen())) && screen(), `screen to show ${text}`, ms),
    gone: (text: string) => waitFor(() => !screen().includes(text) && screen(), `screen to hide ${text}`),
    closed: () => panel.see("EXIT=").catch((e) => { throw new Error(`${e.message}\n${screen()}`); }),
    pointer: () => panel.lines().find((line) => line.startsWith("▌")) ?? "",
  };
  await panel.see("▌");
  return panel;
}

describe("panel", () => {
  test("lists the sessions by number; zen hides the hints and z shows them and saves the choice", async () => {
    lab = Lab.start(["main", "other"]);
    const panel = await open("main");
    expect(panel.screen()).toMatch(/1 {2}main/);
    expect(panel.screen()).toMatch(/2 {2}other/);
    expect(panel.screen()).not.toContain("jump");
    panel.keys("z");
    await panel.see("↵ jump");
    expect(lab.option("@radar-panel-zen")).toBe("off");
  });

  test("? shows the help, a panel key closes it, and q and Esc close the panel", async () => {
    lab = Lab.start(["main"]);
    let panel = await open("main");
    panel.keys("?");
    await panel.see("close this help");
    panel.keys("Escape");
    await panel.gone("close this help");
    panel.keys("q");
    await panel.closed();
    panel = await open("main");
    panel.keys("Escape");
    await panel.closed();
  });

  test("C-j and C-k move the pointer", async () => {
    lab = Lab.start(["main", "other"]);
    const panel = await open("main");
    expect(panel.pointer()).toContain("main");
    panel.keys("C-j");
    await waitFor(() => panel.pointer().includes("other"), "pointer on other");
    panel.keys("C-k");
    await waitFor(() => panel.pointer().includes("main"), "pointer on main");
  });

  test("/ starts find, and Esc goes back to browse; RADAR_SEARCH=1 closes on Esc", async () => {
    lab = Lab.start(["main"]);
    lab.tmux("set-option", "-g", "@radar-panel-zen", "off");
    let panel = await open("main");
    panel.keys("/");
    await panel.see("esc back");
    panel.keys("Escape");
    await panel.see("↵ jump");
    panel.keys("q");
    await panel.closed();
    panel = await open("main", { RADAR_SEARCH: "1" });
    await panel.see("esc close");
    panel.keys("Escape");
    await panel.closed();
  });

  test("find shows the project folders, and Enter makes a session for one", async () => {
    lab = Lab.start(["main"]);
    await lab.attach("main");
    mkdirSync(join(lab.env.HOME!, "code", "zeta.proj"));
    lab.tmux("set-option", "-g", "@radar-projects", "~/code/*");
    lab.tmux("set-option", "-g", "@radar-projects-zoxide", "off");
    const panel = await open("main");
    panel.keys("/", "z", "e", "t", "a");
    await waitFor(() => panel.pointer().includes("zeta.proj"), "pointer on the project");
    panel.keys("Enter");
    await waitFor(() => lab.clientSession() === "zeta_proj", "client on the new session");
  });

  test("Enter and the digits go to a session; C-x kills the selected session", async () => {
    lab = Lab.start(["main", "other", "third"]);
    await lab.attach("main");
    let panel = await open("main");
    panel.keys("C-j", "Enter");
    await waitFor(() => lab.clientSession() === "other", "client on other");
    panel = await open("main");
    panel.keys("3");
    await waitFor(() => lab.clientSession() === "third", "client on third");
    panel = await open("main");
    panel.keys("C-j", "C-x");
    await waitFor(() => !lab.tmux("list-sessions", "-F", "#{session_name}").includes("other"), "other killed");
    await panel.gone("other");
  });

  test("Tab shows the agents; a filter with no match shows a note; Esc clears the filter, then closes", async () => {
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

  test("v shows the agents of all sessions with their status and age, and remembers the view", async () => {
    lab = Lab.start(["main", "other"]);
    await lab.attach("main");
    lab.agent("main", "Main task");
    const other = lab.agent("other", "Other task");
    lab.hook(other, "userPromptSubmitted");
    let panel = await open("main");
    panel.keys("v");
    await panel.see(/agent +status +age/);
    const row = await waitFor(() => panel.lines().find((line) => line.includes("Other task")), "flat agent row");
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
    await waitFor(() => lab.here() === other, "client on the agent pane");
  });

  test("Esc in the agents view clears the filter, then goes back to sessions, then closes", async () => {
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

  test("the selection stays on its row when Tab adds rows above it", async () => {
    lab = Lab.start(["main", "other"]);
    lab.hook(lab.agent("main", "Busy task"), "userPromptSubmitted");
    const panel = await open("main");
    panel.keys("C-j");
    await waitFor(() => panel.pointer().includes("other"), "pointer on other");
    panel.keys("Tab");
    await panel.see("Busy task");
    await waitFor(() => panel.pointer().includes("other"), "pointer still on other").catch((e) => { throw new Error(e.message + "\n" + panel.screen()); });
  });

  test("fast typing in find loses no keys while the rows refresh", async () => {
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

  test("rows do not move when an agent changes status while the panel is open", async () => {
    lab = Lab.start(["main"]);
    const first = lab.agent("main", "First task");
    const second = lab.agent("main", "Second task");
    lab.hook(first, "userPromptSubmitted");
    lab.hook(second, "userPromptSubmitted");
    const panel = await open("main");
    panel.keys("Tab");
    await panel.see("Second task");
    const order = () => panel.lines().filter((line) => /task/.test(line)).map((line) => line.match(/(\w+) task/)![1]);
    const before = order();
    panel.keys("j");
    const selected = panel.pointer();
    lab.hook(before[1] === "First" ? first : second, "preToolUse", { toolName: "ask_user" });
    await waitFor(() => lab.list().some((row) => row.rank === 1), "an agent awaiting");
    await Bun.sleep(2500);
    expect(order()).toEqual(before);
    expect(panel.pointer().slice(0, 20)).toBe(selected.slice(0, 20));
  });

  test("the working icon spins with constant color on the agent and session rows", async () => {
    lab = Lab.start(["main"]);
    lab.hook(lab.agent("main", "Busy task"), "userPromptSubmitted");
    const panel = await open("main", { NO_COLOR: "" });
    panel.keys("Tab");
    await panel.see("Busy task");
    const seen = new Map(["Busy task", "main"].map((row) =>
      [row, { icons: new Set<string>(), colors: new Set<string>() }] as const));
    for (let i = 0; i < 16; i++, await Bun.sleep(150)) {
      const lines = lab.tmux("capture-pane", "-p", "-e", "-N", "-t", panel.pane).split("\n");
      for (const [row, frames] of seen) {
        const line = lines.find((line) => line.includes(row))!;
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

  test("icons keep a styled second cell with and without an age when the selection moves", async () => {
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
        expect(lines.find((line) => line.includes(row))).toMatch(icon);
      }
    }
  });
});

import { afterEach, describe, expect, test } from "bun:test";
import { chmodSync, mkdirSync, readFileSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { BIN, Lab, waitFor } from "./harness";

let lab: Lab;
afterEach((): void => lab?.stop());

const [PASS, FAIL, WAIT, SKIP, UNKNOWN, MISSING] = ["󰗠", "󰅙", "󰔟", "󰒭", "󰋗", "\u{f0130}"];
const strip = (text: string): string => text.replace(/\x1b\[[0-9;]*m/g, "");
const check = (name: string, conclusion = "SUCCESS", status = "COMPLETED"): object => ({ name, conclusion, status });
/** A PR node from the GitHub GraphQL search. */
const node = (repo: string, number: number, contexts: object[] | null = [], extra: object = {}): object => ({
  number, title: `Change ${number}`, isDraft: false, headRefName: "user/topic", headRefOid: `sha${number}`,
  reviewDecision: "APPROVED", repository: { nameWithOwner: repo },
  commits: { nodes: [{ commit: { statusCheckRollup: contexts && { contexts: { nodes: contexts } } } }] }, ...extra,
});
const pr = (number: number, contexts: object[] | null = [], extra: object = {}): object =>
  node("acme/web", number, contexts, extra);
const id = (number: number, repo = "acme/web"): string => `github.com/${repo}#${number}`;
const dataFile = (): string => join(lab.dir, "prs.json");
const stateFile = (): string => join(lab.dir, "state.json");
const put = (prs: object[]): void => writeFileSync(dataFile(), JSON.stringify({ data: { search: { nodes: prs } } }));
const putAll = (nodes: object[]): void =>
  writeFileSync(join(lab.dir, "global.json"), JSON.stringify({ data: { search: { nodes } } }));
const state = (extra: object = {}): void =>
  writeFileSync(stateFile(), JSON.stringify({ paths: [], scope: "repo", repo: "github.com/acme/web", prs: [], loading: true, ...extra }));
const acl = (file: string, team: string): string =>
  `<code>${file}</code><br>[linkedin-multiproduct/${team}](https://github.com/orgs/linkedin-multiproduct/teams/${team})`;
const OR = "<br><b>── OR ──</b><br>";
const OWNER = [
  "## Owner approval", "", "| Status | Path | Approved By | ACL(s) |", "| --- | --- | --- | --- |",
  `| ⏳ | \`app/a.*\` | | ${acl("ads.acl", "ads-web")}${OR}${acl("acl-of-last-resort.acl", "last-web")} |`,
  `| 🔁 | \`app/b.*\` | | ${acl("acl-of-last-resort.acl", "last-web")}${OR}${acl("ads.acl", "ads-web")} |`,
  `| ⏳ | \`lib/c.*\` | | ${acl("lib.acl", "lib-web")} |`,
  "| ✅ | [Release Owners](https://x)<br>`.*` | [keantan](https://github.com/keantan_LinkedIn) | " + acl("release.acl", "rel") + " |",
  "", "<details><summary>Global owners</summary>", "", "| Status | Path | Approved By | ACL(s) |",
  `| ⏳ | \`.*\` | | ${acl("global.acl", "global")} |`, "</details>",
].join("\n");

function setup(): void {
  lab = Lab.start();
  put([]);
  putAll([]);
  const gh = join(lab.bin, "gh");
  writeFileSync(gh, `#!${process.execPath}
import { appendFileSync, existsSync, readFileSync } from "node:fs";
const args = process.argv.slice(2);
appendFileSync(${JSON.stringify(join(lab.dir, "calls"))}, JSON.stringify({ args, cwd: process.cwd(), override: process.env.GH_REPO }) + "\\n");
if (existsSync(${JSON.stringify(join(lab.dir, "fail"))})) {
  console.error("GitHub unavailable"); process.exit(1);
}
if (existsSync(${JSON.stringify(join(lab.dir, "slow"))})) Bun.sleepSync(3000);
if (args[0] === "repo") console.log(JSON.stringify({nameWithOwner:"acme/web",url:"https://github.com/acme/web"}));
else if (args.includes("graphql")) console.log(readFileSync(args.some((a) => a.includes(" repo:")) ? ${JSON.stringify(dataFile())} : ${JSON.stringify(join(lab.dir, "global.json"))}, "utf8"));
else if (args[0] === "api") console.log(existsSync(${JSON.stringify(join(lab.dir, "owner.json"))}) ? readFileSync(${JSON.stringify(join(lab.dir, "owner.json"))}, "utf8") : "{}");
else if (args[1] === "view" && args.includes("--web")) console.log("");
else process.exit(2);
`);
  chmodSync(gh, 0o755);
  state();
}

function load(): string {
  const result = lab.prs(["_load", stateFile()], { env: { FZF_COLUMNS: "94" } });
  expect(result.code).toBe(0);
  return strip(result.out);
}

interface Panel {
  pane: string;
  screen(): string;
  keys(...keys: string[]): void;
  see(text: string): Promise<string>;
}

async function open(givenPane?: string, remote?: string, ready = "github.com/acme/web"): Promise<Panel> {
  const repo = join(lab.dir, "checkout with spaces");
  mkdirSync(repo);
  expect(lab.run(["git", "init", "-q", repo]).code).toBe(0);
  if (remote) expect(lab.run(["git", "-C", repo, "remote", "add", "origin", remote]).code).toBe(0);
  const source = lab.tmux("new-window", "-d", "-P", "-F", "#{pane_id}", "-t", "main:", "-c", repo);
  const pane = lab.tmux("new-window", "-d", "-P", "-F", "#{pane_id}", "-t", "main:", "-c", lab.dir,
    "-e", `PATH=${lab.env.PATH}`, "-e", `PRS_PANE=${givenPane ?? source}`,
    "-e", `TMPDIR=${lab.dir}`, `${BIN} show; echo EXIT=$?; sleep 60`);
  lab.tmux("resize-window", "-t", pane, "-x", "96", "-y", "24");
  const screen = (): string => lab.tmux("capture-pane", "-p", "-t", pane);
  const panel: Panel = {
    pane, screen,
    keys: (...keys: string[]): void => { for (const key of keys) lab.tmux("send-keys", "-t", pane, key); },
    see: (text: string): Promise<string> => waitFor((): string | false => screen().includes(text) && screen(), `PR panel to show ${text}`, 6000),
  };
  await panel.see(ready);
  return panel;
}

describe("entry point", (): void => {
  test("prs.tmux binds M-p to the panel popup", (): void => {
    lab = Lab.start();
    lab.load();
    const key = lab.tmux("list-keys", "-T", "root", "M-p");
    expect(key).toContain("display-popup");
    expect(key).toContain("show");
  });
});

describe("PR status", (): void => {
  test("uses the aggregate check and keeps owner approval separate from review approval", (): void => {
    setup();
    put([pr(42, [
      check("Pre-merge"), check("Pre-merge validations / Teardown", "SKIPPED"),
      check("Owner Approval", "", "IN_PROGRESS"),
    ])]);
    const row = load().split("\n").find((row): boolean => row.startsWith(`${id(42)}\t`))!;
    expect(row).toMatch(new RegExp(`${PASS}\\s+${WAIT}\\s*$`));
    expect(strip(lab.prs(["_preview", stateFile(), id(42)]).out)).toMatch(/review\s+approved/);
    const calls = readFileSync(join(lab.dir, "calls"), "utf8");
    expect(calls).toContain("author:@me");
    expect(calls).toContain("repo:acme/web");
  });

  test("distinguishes failed, queued, skipped, missing, and unknown checks, including legacy contexts", (): void => {
    setup();
    put([
      pr(1, [check("Pre-merge", "CANCELLED"), check("Owner Approval", "SKIPPED")]),
      pr(2, [check("Pre-merge", "", "QUEUED"), check("Owner Approval", "")]),
      pr(3, null),
      pr(4, [{ context: "Pre-merge", state: "ERROR" }, { context: "Owner Approval", state: "SUCCESS" }]),
      pr(5, [check("Pre-merge", "NEUTRAL")], { isDraft: true }),
    ]);
    const rows = new Map(load().split("\n").map((row): [string, string] => {
      const [id, text] = row.split("\t"); return [id, text];
    }));
    expect(rows.get(id(1))).toMatch(new RegExp(`${FAIL}\\s+${SKIP}\\s*$`));
    expect(rows.get(id(2))).toMatch(new RegExp(`${WAIT}\\s+${UNKNOWN}\\s*$`));
    expect(rows.get(id(3))).toMatch(new RegExp(`${MISSING}\\s+${MISSING}\\s*$`));
    expect(rows.get(id(4))).toMatch(new RegExp(`${FAIL}\\s+${PASS}\\s*$`));
    expect(rows.get(id(5))).toMatch(new RegExp(`draft ·.*${SKIP}\\s+${MISSING}\\s*$`));
    const widths = [1, 2, 3, 4, 5].map((n): number => Bun.stringWidth(rows.get(id(n))!));
    expect(new Set(widths).size).toBe(1);
  });

  test("combines pre-merge jobs only when the aggregate is absent", (): void => {
    setup();
    put([
      pr(1, [check("Pre-merge validations / tests"), check("Pre-merge validations / teardown", "SKIPPED")]),
      pr(2, [check("Pre-merge validations / tests"), check("Pre-merge validations / lint", "FAILURE")]),
      pr(3, [check("Other", "FAILURE"), check("Build", "", "IN_PROGRESS")]),
    ]);
    const text = load();
    expect(text).toMatch(new RegExp(`Change 1[^\\n]*${PASS}`));
    expect(text).toMatch(new RegExp(`Change 2[^\\n]*${FAIL}`));
    expect(text).toMatch(new RegExp(`Change 3[^\\n]*${MISSING}[^\\n]*${MISSING}`));
  });

  test("preserves stale results on errors, clears them on an empty success, and shows initial errors", (): void => {
    setup();
    put([pr(42, [check("Pre-merge")])]);
    load();
    writeFileSync(join(lab.dir, "fail"), "");
    const stale = load();
    expect(stale).toContain("STALE");
    expect(stale).toContain("#42");
    expect(stale).toContain("GitHub unavailable");
    rmSync(join(lab.dir, "fail"));
    put([]);
    const empty = load();
    expect(empty).not.toContain("#42");
    expect(empty).not.toContain("STALE");
    expect(empty).toContain("No open PRs by you");
    state();
    writeFileSync(join(lab.dir, "fail"), "");
    const error = load();
    expect(error).toContain("r retry");
    expect(error).not.toContain("No open PRs");
  });

  test("lists the ACLs that still must approve, with their teams, paths, and approvers", (): void => {
    setup();
    writeFileSync(join(lab.dir, "owner.json"), JSON.stringify({ title: "Waiting", summary: OWNER }));
    put([pr(42, [check("Pre-merge"), check("Owner Approval", "", "IN_PROGRESS")], { headRefOid: "abc" })]);
    expect(load()).toMatch(new RegExp(`#42\\t.*${PASS}\\s+${WAIT}\\s*$`, "m"));
    const text = strip(lab.prs(["_preview", stateFile(), id(42)]).out);
    expect(text).toMatch(/owner\s+󰔟 needs 2\s+1 approved/);
    expect(text).toMatch(/󰔟 waiting\s+ads\s+ads-web\s+—\s+2\n\s+󰘍 or\s+acl-of-last-resort\s+last-web\n/);
    expect(text).toMatch(/󰔟 waiting\s+lib\s+lib-web\s+—\s+1\n/);
    expect(text).toMatch(/󰗠 approved\s+release\s+rel\s+keantan\s+1\n/);
    expect(text).toMatch(/󰔟 ads\s+󰈔 app\/a\.\*\n\s+󰈔 app\/b\.\*\n\s+󰔟 lib\s+󰈔 lib\/c\.\*/);
    expect(text).not.toContain("global.acl");
    expect(readFileSync(join(lab.dir, "calls"), "utf8")).toContain("repos/acme/web/commits/abc/check-runs");
  });

  test("shows the owner check's note when it has no ACL table, such as for drafts", (): void => {
    setup();
    writeFileSync(join(lab.dir, "owner.json"), JSON.stringify({ title: "Publish this PR to begin review" }));
    put([pr(42, [check("Owner Approval", "", "QUEUED")], { headRefOid: "abc", isDraft: true })]);
    expect(load()).toMatch(new RegExp(`#42\\t.*${SKIP}\\s*$`, "m"));
    expect(strip(lab.prs(["_preview", stateFile(), id(42)]).out)).toMatch(/owner\s+󰒭 draft/);
    expect(strip(lab.prs(["_preview", stateFile(), id(42)]).out)).toContain("Publish this PR to begin review");
  });

  test("reads the repository from the Git remote without asking GitHub", (): void => {
    setup();
    for (const url of ["ssh://org-1@github.com/acme/web", "git@github.com:acme/web.git", "https://github.com/acme/web/"]) {
      const repo = join(lab.dir, `repo-${url.length}`);
      expect(lab.run(["git", "init", "-q", repo]).code).toBe(0);
      expect(lab.run(["git", "-C", repo, "remote", "add", "origin", url]).code).toBe(0);
      state({ paths: [repo], repo: undefined });
      expect(load()).toContain("github.com/acme/web");
    }
    expect(readFileSync(join(lab.dir, "calls"), "utf8")).not.toContain('"repo","view"');
  });

  test("finds a fallback checkout, ignores GH_REPO, and removes terminal controls from titles", (): void => {
    setup();
    const repo = join(lab.dir, "repo");
    mkdirSync(repo);
    expect(lab.run(["git", "init", "-q", repo]).code).toBe(0);
    state({ paths: [lab.dir, repo], repo: undefined });
    put([pr(42, [], { title: "title\nwith\ttabs\u001b]0;bad\u0007" })]);
    const result = lab.prs(["_load", stateFile()], { env: { GH_REPO: "wrong/repo" } });
    expect(result.code).toBe(0);
    expect(strip(result.out)).toContain("github.com/acme/web");
    expect(strip(result.out)).toContain("title with tabs");
    expect(result.out).not.toContain("\u001b]0;");
    const calls = readFileSync(join(lab.dir, "calls"), "utf8");
    expect(calls).toContain(`"cwd":${JSON.stringify(realpathSync(repo))}`);
    expect(calls).not.toContain('"override"');
  });
});

describe("PR panel", (): void => {
  test("shows rows, moves selection, refreshes without losing it, opens the selected PR, and closes cleanly", async (): Promise<void> => {
    setup();
    put([pr(42, [check("Pre-merge"), check("Owner Approval", "", "IN_PROGRESS")]), pr(41, [], { isDraft: true })]);
    const panel = await open();
    await panel.see("Change 42");
    expect(panel.screen()).toContain("pre-merge");
    expect(panel.screen()).toMatch(/pre-merge  ACL/);
    const header = panel.screen().split("\n").find((line): boolean => line.includes("pre-merge"));
    panel.keys("j");
    await waitFor((): boolean => panel.screen().split("\n").some((line): boolean => line.startsWith("▌") && line.includes("#41")), "selection on 41");
    put([pr(43), pr(42), pr(41, [check("Owner Approval")], { isDraft: true })]);
    panel.keys("r");
    await panel.see("Change 43");
    expect(panel.screen().split("\n").find((line): boolean => line.includes("pre-merge"))).toBe(header);
    await waitFor((): boolean => panel.screen().split("\n").some((line): boolean => line.startsWith("▌") && line.includes("#41")), "selection still on 41");
    await panel.see("user/topic");
    panel.keys("Tab");
    await waitFor((): boolean => !panel.screen().includes("user/topic"), "details to hide");
    panel.keys("Enter");
    await waitFor((): boolean => readFileSync(join(lab.dir, "calls"), "utf8").includes('"view","41","--repo","github.com/acme/web","--web"'), "browser request for selected PR");
    panel.keys("q");
    await panel.see("EXIT=0");
    expect(panel.screen()).not.toContain("EISDIR");
  });

  test("finds the session's repository when the popup gets an unexpanded pane format", async (): Promise<void> => {
    setup();
    put([pr(42)]);
    const panel = await open("#{pane_id}", undefined, "Change 42");
    await panel.see("Change 42");
    expect(panel.screen()).not.toContain("No Git repository");
  });

  test("shows the cached list at once while it loads new results", async (): Promise<void> => {
    setup();
    const cache = join(lab.env.XDG_STATE_HOME!, "tmux-prs");
    mkdirSync(cache, { recursive: true });
    writeFileSync(join(cache, "github.com_acme_web.json"), JSON.stringify({
      prs: [{ repository: "github.com/acme/web", number: 7, title: "Change 7", isDraft: false, headRefName: "x", reviewDecision: null, checks: [] }],
      updated: "09:00:00",
    }));
    writeFileSync(join(lab.dir, "slow"), "");
    put([pr(8)]);
    const panel = await open(undefined, "git@github.com:acme/web.git");
    const first = await panel.see("Change 7");
    expect(first).toContain("cached 09:00:00 · updating");
    rmSync(join(lab.dir, "slow"));
    await panel.see("Change 8");
    expect(JSON.parse(readFileSync(join(cache, "github.com_acme_web.json"), "utf8")).prs[0].number).toBe(8);
  });

  test("empty results and failures remain usable and can be retried", async (): Promise<void> => {
    setup();
    const panel = await open();
    await panel.see("No open PRs by you");
    writeFileSync(join(lab.dir, "fail"), "");
    panel.keys("r");
    await panel.see("STALE");
    rmSync(join(lab.dir, "fail"));
    put([pr(42)]);
    panel.keys("r");
    await panel.see("Change 42");
    panel.keys("Escape");
    await panel.see("EXIT=0");
  });
});

describe("global scope", (): void => {
  const globalState = (): void => state({ scope: "global", repo: undefined });

  test("groups your PRs from all repositories under a header for each repository", (): void => {
    setup();
    globalState();
    putAll([
      node("acme/web", 41), {},
      node("acme/lib", 7, [check("Pre-merge"), check("Owner Approval", "", "IN_PROGRESS")]),
      node("acme/web", 42),
    ]);
    const lines = load().split("\n").filter(Boolean);
    expect(lines[0]).toContain("all repositories");
    expect(lines.slice(3).map((line): string => line.split("\t")[0])).toEqual([
      "@github.com/acme/lib", "github.com/acme/lib#7", "@github.com/acme/web", "github.com/acme/web#42", "github.com/acme/web#41",
    ]);
    expect(lines[3]).toMatch(/acme\/lib\s+1$/);
    expect(lines[4]).toMatch(new RegExp(`#7.*${PASS}\\s+${WAIT}\\s*$`));
    const calls = readFileSync(join(lab.dir, "calls"), "utf8");
    expect(calls).toContain("author:@me");
    expect(calls).toContain("repos/acme/lib/commits/sha7/check-runs");
    expect(strip(lab.prs(["_preview", stateFile(), "github.com/acme/lib#7"]).out)).toMatch(/repo\s+acme\/lib/);
    const cache = join(lab.env.XDG_STATE_HOME!, "tmux-prs", "global.json");
    expect(JSON.parse(readFileSync(cache, "utf8")).prs).toHaveLength(3);
  });

  test("a load that ends after a scope change does not replace the new scope", async (): Promise<void> => {
    setup();
    put([pr(42)]);
    writeFileSync(join(lab.dir, "slow"), "");
    const child = Bun.spawn([BIN, "_load", stateFile()], { env: lab.env as Record<string, string>, stdout: "pipe" });
    await Bun.sleep(500);
    globalState();
    await child.exited;
    const saved = JSON.parse(readFileSync(stateFile(), "utf8"));
    expect(saved.scope).toBe("global");
    expect(saved.prs).toHaveLength(0);
  });

  test("a switches the panel between this repository and all repositories", async (): Promise<void> => {
    setup();
    put([pr(42)]);
    putAll([node("acme/lib", 7)]);
    const panel = await open(undefined, "git@github.com:acme/web.git", "Change 42");
    expect(panel.screen()).toContain("a all repos");
    panel.keys("a");
    await panel.see("all repositories");
    await panel.see("Change 7");
    expect(panel.screen()).toContain("a this repo");
    expect(panel.screen()).not.toContain("Change 42");
    panel.keys("j", "Enter");
    await waitFor((): boolean => readFileSync(join(lab.dir, "calls"), "utf8").includes('"view","7","--repo","github.com/acme/lib","--web"'), "browser request for the global PR");
    panel.keys("a");
    await panel.see("Change 42");
    expect(panel.screen()).not.toContain("all repositories");
  });

  test("opens in global scope when the session has no Git repository", async (): Promise<void> => {
    setup();
    putAll([node("acme/lib", 7)]);
    const empty = join(lab.dir, "empty");
    mkdirSync(empty);
    lab.tmux("new-session", "-d", "-s", "solo", "-c", empty);
    const pane = lab.tmux("new-window", "-d", "-P", "-F", "#{pane_id}", "-t", "solo:", "-c", empty,
      "-e", `PATH=${lab.env.PATH}`, "-e", `TMPDIR=${lab.dir}`, `${BIN} show; echo EXIT=$?; sleep 60`);
    lab.tmux("resize-window", "-t", pane, "-x", "96", "-y", "24");
    const screen = await waitFor((): string | false => {
      const text = lab.tmux("capture-pane", "-p", "-t", pane);
      return text.includes("Change 7") && text;
    }, "global list", 6000);
    expect(screen).toContain("all repositories");
    lab.tmux("send-keys", "-t", pane, "a");
    await waitFor((): boolean => lab.tmux("capture-pane", "-p", "-t", pane).includes("No Git repository"), "scope refusal");
  });
});

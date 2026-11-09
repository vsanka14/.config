// setup.ts: radar setup install|doctor. The adapter gives the hook file.
//   install   write the hook file of the agent: it runs `radar hook EVENT` for each agent event
//   doctor    check tmux, fzf, the hook file, and the state folder
import { chmodSync, mkdirSync, readFileSync, renameSync, statSync, writeFileSync } from "node:fs";
import { dirname } from "node:path";
import { adapter, SELF, STATE as DEFAULT_STATE } from "./paths";
import { formats } from "./tmux";

export function setup(command: string | undefined): number {
  const state = process.env.RADAR_STATE_DIR ? DEFAULT_STATE : formats("#{@radar-state-dir}")[0] || DEFAULT_STATE;
  const descriptor = adapter.descriptor(`env RADAR_STATE_DIR=${state} ${process.env.RADAR_BIN || SELF} hook`);
  if (command === "install") {
    mkdirSync(state, { recursive: true });
    chmodSync(state, 0o700);
    mkdirSync(dirname(adapter.hookFile), { recursive: true });
    writeFileSync(`${adapter.hookFile}.tmp`, descriptor);
    renameSync(`${adapter.hookFile}.tmp`, adapter.hookFile);
    console.log(`installed ${adapter.hookFile}`);
    return 0;
  }
  if (command === "doctor") {
    const read = (path: string) => {
      try {
        return readFileSync(path, "utf8");
      } catch {
        return undefined;
      }
    };
    const mode = (path: string) => {
      try {
        const stat = statSync(path);
        return stat.isDirectory() && (stat.mode & 0o777) === 0o700;
      } catch {
        return false;
      }
    };
    const checks: [string, boolean][] = [
      ["tmux", Boolean(Bun.which("tmux"))],
      ["fzf", Boolean(Bun.which("fzf"))],
      [`${adapter.name} hook descriptor`, read(adapter.hookFile) === descriptor],
      ["state directory permissions", mode(state)],
    ];
    for (const [name, ok] of checks) console.log(`${ok ? "ok" : "not ok"} - ${name}`);
    if (checks.every(([, ok]) => ok)) return 0;
    console.error("radar: doctor found problems; run `radar setup install`");
    return 1;
  }
  console.error("usage: radar setup install|doctor");
  return 2;
}

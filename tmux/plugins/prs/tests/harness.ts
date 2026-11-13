// Black-box test lab: a private tmux server, a private HOME, and a fake `gh` in the test's bin directory.
import { chmodSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

export const PLUGIN = resolve(import.meta.dir, "..");
export const BIN = join(PLUGIN, "bin/prs");
const REAL_TMUX = Bun.which("tmux") ?? "tmux";

type Env = Record<string, string | undefined>;

export interface Result {
  code: number;
  out: string;
  err: string;
}

export async function waitFor<T>(probe: () => T | undefined | false, what: string, ms = 3000): Promise<T> {
  const end = Date.now() + ms;
  let last: T | undefined | false;
  while (Date.now() < end) {
    last = probe();
    if (last) return last;
    await Bun.sleep(20);
  }
  throw new Error(`timed out waiting for ${what} (last: ${JSON.stringify(last)})`);
}

export class Lab {
  readonly dir = mkdtempSync(join(tmpdir(), "prs-test-"));
  readonly server = `prs-test-${process.pid}-${Math.random().toString(36).slice(2, 8)}`;
  readonly bin = join(this.dir, "bin");
  readonly env: Env;

  constructor() {
    const home = join(this.dir, "home");
    for (const path of [this.bin, home]) mkdirSync(path, { recursive: true });
    writeFileSync(join(this.bin, "tmux"), `#!/bin/sh\nexec "${REAL_TMUX}" -L "${this.server}" "$@"\n`);
    chmodSync(join(this.bin, "tmux"), 0o755);
    this.env = {
      PATH: `${this.bin}:${process.env.PATH}`,
      HOME: home,
      XDG_STATE_HOME: join(this.dir, "xdg-state"),
      XDG_CONFIG_HOME: join(this.dir, "xdg-config"),
      SHELL: "/bin/sh",
      TERM: "xterm-256color",
      LANG: "en_US.UTF-8",
      LC_ALL: "en_US.UTF-8",
      TMPDIR: this.dir,
      NO_COLOR: "1",
    };
  }

  /** Starts the server with session `main`. */
  static start(): Lab {
    const lab = new Lab();
    lab.tmux("-f", "/dev/null", "new-session", "-d", "-s", "main", "-x", "120", "-y", "30");
    lab.tmux("set-option", "-g", "default-shell", "/bin/sh");
    return lab;
  }

  run(argv: string[], options: { env?: Env } = {}): Result {
    const env = { ...this.env, ...options.env };
    for (const key of Object.keys(env)) if (env[key] === undefined) delete env[key];
    const result = Bun.spawnSync(argv, { env: env as Record<string, string>, stdin: "ignore", stdout: "pipe", stderr: "pipe" });
    return { code: result.exitCode, out: result.stdout.toString(), err: result.stderr.toString() };
  }

  tmux(...args: string[]): string {
    const result = this.run([REAL_TMUX, "-L", this.server, ...args]);
    if (result.code !== 0) throw new Error(`tmux ${args.join(" ")}: ${result.err}`);
    return result.out.replace(/\n$/, "");
  }

  prs(args: string[], options: { env?: Env } = {}): Result {
    return this.run([BIN, ...args], options);
  }

  /** Loads the plugin entry point into the server, as `run-shell prs.tmux` in tmux.conf does. */
  load(): void {
    this.tmux("run-shell", join(PLUGIN, "prs.tmux"));
  }

  stop(): void {
    this.run([REAL_TMUX, "-L", this.server, "kill-server"]);
    rmSync(this.dir, { recursive: true, force: true });
  }
}

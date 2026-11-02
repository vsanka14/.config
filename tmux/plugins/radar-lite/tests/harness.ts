// Black-box test lab: a private tmux server, a private HOME, and a fake `copilot` process.
// RADAR_IMPL=rust runs the same tests against the Rust reference version.
import { chmodSync, copyFileSync, existsSync, mkdirSync, mkdtempSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

/**
 * A copy of sleep with the file name `copilot`. tmux names a pane's foreground command from the executable file,
 * so a symlink to /bin/sleep shows as `sleep`. macOS kills a copied system binary, so the copy is signed again.
 */
let fake = "";
function fakeCopilot(): string {
  if (fake) return fake;
  const dir = join(tmpdir(), "radar-lite-fake");
  fake = join(dir, "copilot");
  if (!existsSync(fake)) {
    mkdirSync(dir, { recursive: true });
    copyFileSync("/bin/sleep", `${fake}.tmp`);
    Bun.spawnSync(["codesign", "--force", "-s", "-", `${fake}.tmp`]);
    Bun.spawnSync(["mv", `${fake}.tmp`, fake]);
  }
  return fake;
}

export const IMPL = process.env.RADAR_IMPL === "rust" ? "rust" : "lite";
export const PLUGIN = resolve(import.meta.dir, IMPL === "rust" ? "../../radar" : "..");
export const BIN = join(PLUGIN, "bin/radar");
const REAL_TMUX = Bun.which("tmux") ?? "tmux";

export const COLORS = {
  awaiting: "#f7768e",
  working: "#e0af68",
  done: "#3fb950",
  idle: "#9ece6a",
  accent: "#7dcfff",
  muted: "#565f89",
  pill: "#292e42",
};

export type Status = "awaiting" | "working" | "done" | "idle" | "unknown";
export const RANK: Record<Status, number> = { awaiting: 1, working: 2, done: 3, idle: 4, unknown: 5 };

export interface Row {
  rank: number;
  pane: string;
  session: string;
  target: string;
  label: string;
  title: string;
}

type Env = Record<string, string | undefined>;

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
  readonly dir = mkdtempSync(join(tmpdir(), "radar-test-"));
  readonly server = `radar-test-${process.pid}-${Math.random().toString(36).slice(2, 8)}`;
  readonly bin = join(this.dir, "bin");
  readonly env: Env;
  private clients: ReturnType<typeof Bun.spawn>[] = [];

  constructor() {
    const home = join(this.dir, "home");
    for (const path of [this.bin, home, join(home, "code")]) mkdirSync(path, { recursive: true });
    writeFileSync(join(this.bin, "tmux"), `#!/bin/sh\nexec "${REAL_TMUX}" -L "${this.server}" "$@"\n`);
    chmodSync(join(this.bin, "tmux"), 0o755);
    symlinkSync(fakeCopilot(), join(this.bin, "copilot"));
    this.env = {
      PATH: `${this.bin}:${process.env.PATH}`,
      HOME: home,
      XDG_STATE_HOME: join(this.dir, "xdg-state"),
      XDG_CONFIG_HOME: join(this.dir, "xdg-config"),
      RADAR_STATE_DIR: join(this.dir, "xdg-state", "radar"),
      SHELL: "/bin/sh",
      TERM: "xterm-256color",
      LANG: "en_US.UTF-8",
      LC_ALL: "en_US.UTF-8",
      TMPDIR: this.dir,
      NO_COLOR: "1",
    };
  }

  /** Starts the server with session `main` (base index 1, as most users have it). */
  static start(sessions: string[] = ["main"]): Lab {
    const lab = new Lab();
    lab.tmux("-f", "/dev/null", "new-session", "-d", "-s", sessions[0], "-x", "120", "-y", "30");
    lab.tmux("set-option", "-g", "base-index", "1");
    lab.tmux("set-option", "-g", "pane-base-index", "1");
    lab.tmux("set-option", "-g", "default-shell", "/bin/sh");
    lab.tmux("move-window", "-s", `${sessions[0]}:0`, "-t", `${sessions[0]}:1`);
    for (const name of sessions.slice(1)) lab.newSession(name);
    return lab;
  }

  run(argv: string[], options: { stdin?: string; env?: Env } = {}) {
    const env = { ...this.env, ...options.env };
    for (const key of Object.keys(env)) if (env[key] === undefined) delete env[key];
    const result = Bun.spawnSync(argv, {
      env: env as Record<string, string>,
      stdin: options.stdin === undefined ? "ignore" : new TextEncoder().encode(options.stdin),
      stdout: "pipe",
      stderr: "pipe",
    });
    return { code: result.exitCode, out: result.stdout.toString(), err: result.stderr.toString() };
  }

  tmux(...args: string[]): string {
    const result = this.run([REAL_TMUX, "-L", this.server, ...args]);
    if (result.code !== 0) throw new Error(`tmux ${args.join(" ")}: ${result.err}`);
    return result.out.replace(/\n$/, "");
  }

  /** Like tmux(), but returns "" instead of throwing. */
  tryTmux(...args: string[]): string {
    return this.run([REAL_TMUX, "-L", this.server, ...args]).out;
  }

  radar(args: string[], options: { stdin?: string; env?: Env } = {}) {
    return this.run([BIN, ...args], options);
  }

  newSession(name: string): string {
    this.tmux("new-session", "-d", "-s", name, "-x", "120", "-y", "30");
    return this.tmux("display-message", "-p", "-t", `=${name}:`, "#{pane_id}");
  }

  /**
   * Opens a window in `session` with a pane that runs a process named `copilot` in the foreground, as an
   * interactive shell does. `wrapped` puts a shell in the foreground and copilot under it, as a wrapper does.
   */
  agent(session: string, title?: string, wrapped = false): string {
    const command = wrapped ? `${this.bin}/copilot 86400; true` : `exec ${this.bin}/copilot 86400`;
    const pane = this.tmux("new-window", "-d", "-t", `=${session}:`, "-P", "-F", "#{pane_id}", command);
    const pid = this.tmux("display-message", "-p", "-t", pane, "#{pane_pid}");
    for (let tries = 0; tries < 200; tries++) {
      const ps = Bun.spawnSync(["ps", "-axo", "pid=,ppid=,comm="]).stdout.toString();
      const running = ps.split("\n").some((line) => {
        const [self, parent] = line.trim().split(/\s+/);
        return (self === pid || parent === pid) && line.endsWith("/copilot");
      });
      const foreground = this.tmux("display-message", "-p", "-t", pane, "#{pane_current_command}");
      if (running && (foreground === "copilot") !== wrapped) break;
      Bun.sleepSync(10);
    }
    if (title) this.tmux("select-pane", "-t", pane, "-T", `${title} - GitHub Copilot`);
    return pane;
  }

  shell(session: string): string {
    return this.tmux("new-window", "-d", "-t", `=${session}:`, "-P", "-F", "#{pane_id}");
  }

  hook(pane: string | undefined, event: string | undefined, payload: object = {}, env: Env = {}) {
    return this.radar(event ? ["hook", event] : ["hook"], {
      stdin: JSON.stringify(payload),
      env: { TMUX_PANE: pane, ...env },
    });
  }

  list(): Row[] {
    const { out, code, err } = this.radar(["list"]);
    if (code !== 0) throw new Error(`radar list failed: ${err}`);
    return out
      .split("\n")
      .filter(Boolean)
      .map((line) => {
        const [rank, pane, session, target, label, title] = line.split("\t");
        return { rank: Number(rank), pane, session, target, label, title };
      });
  }

  status(pane: string): Status | undefined {
    const row = this.list().find((entry) => entry.pane === pane);
    return row ? (["awaiting", "working", "done", "idle", "unknown"] as Status[])[row.rank - 1] : undefined;
  }

  statusText(session: string): string {
    return this.tmux("show-option", "-qv", "-t", `=${session}:`, "@radar-status-text");
  }

  option(name: string, target?: string): string {
    return target ? this.tmux("show-option", "-qv", "-t", target, name) : this.tmux("show-option", "-gqv", name);
  }

  /** Loads the plugin entry point into the server, as `run-shell radar.tmux` in tmux.conf does. */
  load(): void {
    this.tmux("run-shell", join(PLUGIN, "radar.tmux"));
  }

  /** Attaches a control-mode client, so commands that need a client (switch-client) work. */
  async attach(session: string): Promise<void> {
    const client = Bun.spawn([REAL_TMUX, "-L", this.server, "-C", "attach-session", "-t", `=${session}`], {
      env: this.env as Record<string, string>,
      stdin: "pipe",
      stdout: "ignore",
      stderr: "ignore",
    });
    this.clients.push(client);
    await waitFor(() => this.tmux("list-clients", "-F", "#{session_name}").split("\n").includes(session), "client");
  }

  here(): string {
    return this.tmux("list-clients", "-F", "#{pane_id}").split("\n")[0];
  }

  clientSession(): string {
    return this.tmux("list-clients", "-F", "#{session_name}").split("\n")[0];
  }

  stop(): void {
    for (const client of this.clients) client.kill();
    this.run([REAL_TMUX, "-L", this.server, "kill-server"]);
    rmSync(this.dir, { recursive: true, force: true });
  }
}

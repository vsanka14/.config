// prs.ts: your open PRs in a popup, for the session's repository or for all repositories. Only an open panel polls
// GitHub. The panel shows the cached results for the scope at once, then loads new ones.
import { mkdirSync, mkdtempSync, readFileSync, renameSync, rmSync, writeFileSync } from "node:fs"
import { tmpdir } from "node:os"
import { checks } from "./checks"
import { checkout, fetchOwner, localRepository, openPR, repository, search } from "./github"
import { keyOf, type Owner, type PullRequest, type State } from "./model"
import { FZF_COLORS } from "./style"
import { paths, PRS, quote } from "./tmux"
import { footer, preview, rows } from "./view"

const env = process.env
const CACHE = `${env.XDG_STATE_HOME || `${env.HOME}/.local/state`}/tmux-prs`
const now = (): string => new Date().toLocaleTimeString("en-GB", { hour12: false })
const read = (file: string): State => JSON.parse(readFileSync(file, "utf8"))

function save(file: string, data: object): void {
  writeFileSync(`${file}.tmp`, JSON.stringify(data))
  renameSync(`${file}.tmp`, file)
}

async function pool<T>(items: T[], size: number, work: (item: T) => Promise<void>): Promise<void> {
  let next = 0
  const worker = async (): Promise<void> => { while (next < items.length) await work(items[next++]) }
  await Promise.all(Array.from({ length: Math.min(size, items.length) }, worker))
}

const cacheFile = (state: State): string | undefined => {
  const name = state.scope === "global" ? "global" : state.repo
  return name && `${CACHE}/${name.replace(/[^\w.-]+/g, "_")}.json`
}

/** Replaces the state's PRs with the cache for its scope. It starts no network request. */
function cached(state: State): void {
  state.prs = []
  delete state.updated
  try {
    Object.assign(state, JSON.parse(readFileSync(cacheFile(state)!, "utf8")))
  } catch {}
}

async function load(file: string, selected: string): Promise<string> {
  const state = read(file)
  try {
    // Ask for the owner details of the known commits while the list loads. Most refreshes change no commit.
    const owners = new Map<string, Promise<Owner>>()
    const wanted = (pr: PullRequest): boolean => Boolean(pr.headRefOid && checks(pr, "owner").length)
    const owner = (pr: PullRequest): Promise<Owner> => {
      const key = `${pr.repository}@${pr.headRefOid}`
      if (!owners.has(key)) owners.set(key, fetchOwner(pr.repository, pr.headRefOid!))
      return owners.get(key)!
    }
    state.prs.slice(0, 20).filter(wanted).forEach(owner)
    if (state.scope === "repo") state.repo ||= await repository(state.paths)
    const prs = await search(state.repo?.split("/")[0] ?? "github.com", state.scope === "repo" ? state.repo : undefined)
    await pool(prs.filter(wanted), 8, async (pr): Promise<void> => { pr.owner = await owner(pr) })
    Object.assign(state, { prs, updated: now(), error: undefined })
    mkdirSync(CACHE, { recursive: true })
    save(cacheFile(state)!, { prs, updated: state.updated })
  } catch (error) {
    state.error = error instanceof Error ? error.message : String(error)
  }
  // The scope can change while GitHub answers. Then this result is old: show the current state and keep it.
  const current = read(file)
  if (current.scope !== state.scope) return rows(current).join("\n") + "\n"
  state.loading = false
  save(file, state)
  const list = rows(state)
  const index = list.slice(3).findIndex((line): boolean => line.startsWith(`${selected}\t`))
  writeFileSync(`${file}.pos`, `${list.length - 3} ${index >= 0 ? `pos(${index + 1})` : "ignore"}\n`)
  return list.join("\n") + "\n"
}

/** The a key: switches between this repository and all repositories. It shows the cache; the load event loads. */
function toggle(file: string): string {
  const state = read(file)
  if (state.scope === "global" && !checkout(state.paths))
    return `change-footer(No Git repository in this session ·${footer(state)})`
  state.scope = state.scope === "global" ? "repo" : "global"
  state.loading = true
  delete state.error
  cached(state)
  save(file, state)
  writeFileSync(`${file}.rows`, rows(state).join("\n") + "\n")
  return `change-footer(${footer(state)})+reload(cat ${quote(`${file}.rows`)})`
}

/** The commands that fzf runs. They print rows, a preview, or fzf actions. */
export async function command(name: string, [file, key = ""]: string[]): Promise<string> {
  if (name === "_load") return load(file, key)
  if (name === "_scope") return toggle(file)
  const state = read(file)
  if (name === "_next") return state.loading ? `reload(${PRS} _load ${quote(file)})` : ""
  if (name === "_preview") return preview(state, key)
  const pr = state.prs.find((pr): boolean => keyOf(pr) === key)
  if (name !== "_open" || !pr) return "ignore"
  try {
    await openPR(pr)
    return "change-footer(Opened in browser)"
  } catch {
    return "change-footer(Could not open browser · r refresh · q close)"
  }
}

export async function show(): Promise<number> {
  if (!Bun.which("gh") || !Bun.which("fzf")) {
    console.error("prs: the PR panel needs gh and fzf")
    await Bun.sleep(2000)
    return 1
  }
  const dir = mkdtempSync(`${tmpdir()}/tmux-prs-`)
  const file = `${dir}/state.json`
  const where = paths()
  const cwd = checkout(where)
  const state: State = { paths: where, scope: cwd ? "repo" : "global", repo: cwd && localRepository(cwd), prs: [], loading: true }
  cached(state)
  save(file, state)
  writeFileSync(`${file}.pos`, "0 ignore\n")
  const run = `${PRS} _load ${quote(file)} {1}`
  const fzf = Bun.spawn([
    "fzf", "--ansi", "--layout=reverse", "--info=hidden", "--no-separator", "--footer-border=none",
    "--delimiter=\t", "--with-nth=2..", "--header-lines=3", "--no-input", "--no-sort",
    "--pointer=▌", "--marker=", "--gutter= ", "--gutter-raw= ", "--highlight-line", "--no-mouse",
    `--color=${FZF_COLORS}`, `--footer=${footer(state)}`,
    // A start reload drops the rows on stdin before fzf draws them, so the load event starts each scope's first load.
    `--bind=load:transform(${PRS} _next ${quote(file)})`,
    `--bind=r:reload(${run}),every(60):reload(${run})`,
    `--bind=result:transform(read -r n action < ${quote(`${file}.pos`)}; [ "$n" = "$FZF_TOTAL_COUNT" ] && echo "$action")`,
    "--bind=j:down,k:up,ctrl-j:down,ctrl-k:up,g:first,G:last",
    "--bind=ctrl-d:preview-half-page-down,ctrl-u:preview-half-page-up",
    `--bind=a:transform(${PRS} _scope ${quote(file)})`,
    "--bind=q:abort,esc:abort,alt-p:abort,ctrl-c:abort,tab:toggle-preview",
    `--bind=enter:transform(${PRS} _open ${quote(file)} {1})`,
    `--preview=${PRS} _preview ${quote(file)} {1}`,
    "--preview-window=down,65%,border-top",
  ], {
    stdin: "pipe", stdout: "inherit", stderr: "inherit",
    env: { ...env, FZF_DEFAULT_OPTS: "", FZF_DEFAULT_OPTS_FILE: "", SHELL: "/bin/sh" },
  })
  fzf.stdin.write(rows(state).join("\n") + "\n")
  fzf.stdin.end()
  const stop = (): void => { fzf.kill() }
  for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"] as const) process.on(signal, stop)
  try {
    const code = await fzf.exited
    return code === 130 ? 0 : code
  } finally {
    for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"] as const) process.off(signal, stop)
    rmSync(dir, { recursive: true, force: true })
  }
}

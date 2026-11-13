// prs.ts: open PRs for the repository under a popup. Only an open panel polls GitHub.
// The panel shows the last results for the repository at once (from a cache file), then loads new ones.
import { existsSync, mkdirSync, mkdtempSync, readFileSync, renameSync, rmdirSync, rmSync, writeFileSync } from "node:fs"
import { tmpdir } from "node:os"
import { BOLD, color, COLORS, FZF_COLORS, PRS, quote, RESET, tmux } from "./style"

interface Check {
  name?: string
  context?: string
  workflowName?: string
  status?: string
  conclusion?: string
  state?: string
}

/** One row of the Owner Approval table: a path rule, its approvers, and the ACLs that can approve it. */
export interface Rule {
  status: "approved" | "waiting" | "reapprove"
  path: string
  approvers: string[]
  acls: { file: string; teams: string[] }[] // alternatives: one approval from any of them is enough
}

interface Owner {
  sha: string
  rules: Rule[]
  note?: string
  error?: string
}

interface PullRequest {
  number: number
  title: string
  isDraft: boolean
  headRefName: string
  headRefOid?: string
  reviewDecision: string
  statusCheckRollup: Check[] | null
  owner?: Owner
}

interface Saved {
  paths: string[]
  repo?: string
  prs: PullRequest[]
  updated?: string
  loading?: boolean
  error?: string
}

type Status = "pass" | "fail" | "pending" | "skipped" | "unknown" | "missing"
const BADGES: Record<Status, [string, string, string]> = {
  pass: ["󰗠", "pass", COLORS.done],
  fail: ["󰅙", "fail", COLORS.awaiting],
  pending: ["󰔟", "pending", COLORS.working],
  skipped: ["󰒭", "skipped", COLORS.detail],
  unknown: ["󰋗", "unknown", COLORS.working],
  missing: ["\u{f0130}", "not run", COLORS.detail],
}
const LIMIT = 100
const FIELDS = "number,title,isDraft,headRefName,headRefOid,reviewDecision,statusCheckRollup"
const env = process.env
const CACHE = `${env.XDG_STATE_HOME || `${env.HOME}/.local/state`}/tmux-prs`
const clean = (text: string): string => text.replace(/[\x00-\x1f\x7f-\x9f]/g, " ")
const normalized = (text: string): string => text.toLowerCase().replace(/[\s_-]+/g, " ").trim()
const label = (check: Check): string => check.name ?? check.context ?? ""
const now = (): string => new Date().toLocaleTimeString("en-GB", { hour12: false })
const tint = (hex: string, text: string): string => `${color(hex)}${text}${RESET}`

function status(check: Check): Status {
  if (check.status && check.status !== "COMPLETED") return "pending"
  const result = check.conclusion || check.state || ""
  if (result === "SUCCESS") return "pass"
  if (["FAILURE", "ERROR", "TIMED_OUT", "CANCELLED", "ACTION_REQUIRED", "STARTUP_FAILURE", "STALE"].includes(result))
    return "fail"
  if (["PENDING", "EXPECTED"].includes(result)) return "pending"
  if (["SKIPPED", "NEUTRAL"].includes(result)) return "skipped"
  return "unknown"
}

function checks(pr: PullRequest, kind: "pre-merge" | "owner"): Check[] {
  const all = pr.statusCheckRollup ?? []
  const name = kind === "owner" ? "owner approval" : "pre merge"
  const exact = all.filter((check): boolean => normalized(label(check)) === name)
  // The aggregate Pre-merge check is authoritative; its optional jobs can be skipped.
  if (exact.length || kind === "owner") return exact
  return all.filter((check): boolean =>
    /^pre merge(?:\b)/.test(normalized(label(check))) ||
    /^pre merge(?:\b)/.test(normalized(check.workflowName ?? "")),
  )
}

function summary(list: Check[]): Status {
  const states = list.map(status)
  if (!states.length) return "missing"
  return (["fail", "pending", "unknown", "pass", "skipped"] as const).find((state): boolean => states.includes(state))!
}

function badge(value: Status, text = BADGES[value][1]): string {
  const [icon, , hex] = BADGES[value]
  return `${BOLD}${color(hex)}${icon} ${RESET}${color(hex)}${text.padEnd(7)}${RESET}`
}

function cell(text: string, size: number): string {
  let result = ""
  for (const char of clean(text)) {
    if (Bun.stringWidth(result + char) > size) break
    result += char
  }
  if (result !== clean(text) && size > 0) {
    while (Bun.stringWidth(result + "…") > size) result = [...result].slice(0, -1).join("")
    result += "…"
  }
  return result + " ".repeat(Math.max(0, size - Bun.stringWidth(result)))
}

// Owner Approval details. The li-acl app writes a Markdown table in the check summary:
//   Status | Path | Approved By | ACL(s)
// The ACL cell has alternatives, split by "── OR ──". Later tables (global owners) and the help are not read.

const user = (login: string): string => login.replace(/_LinkedIn$/, "")
const links = (text: string): string[] => [...text.matchAll(/\[([^\]]+)\]\(/g)].map((m): string => m[1])

export function parseOwner(markdown: string): Rule[] {
  const rules: Rule[] = []
  for (const line of markdown.split(/<details>/)[0].split("\n")) {
    const cells = line.replace(/^\s*\|/, "").replace(/\|\s*$/, "").split("|").map((c): string => c.trim())
    if (cells.length < 4 || !/^(✅|⏳|🔁)/u.test(cells[0])) continue
    const name = cells[1].match(/^\[([^\]]+)\]/)?.[1]
    const globs = [...cells[1].matchAll(/`"?([^`"]+)"?`/g)].map((m): string => m[1]).join(", ")
    rules.push({
      status: cells[0].startsWith("✅") ? "approved" : cells[0].startsWith("🔁") ? "reapprove" : "waiting",
      path: name ? `${name} ${globs}` : globs,
      approvers: links(cells[2]).map(user),
      acls: cells[3]
        .split(/<b>\s*─+\s*OR\s*─+\s*<\/b>/)
        .map((part): { file: string; teams: string[] } => ({
          file: part.match(/<code>([^<]+)<\/code>/)?.[1] ?? "",
          teams: links(part).map((team): string => team.replace(/^[^/]+\//, "")),
        }))
        .filter((acl): boolean => Boolean(acl.file || acl.teams.length))
        .sort((a, b): number => Number(/last-resort/.test(a.file)) - Number(/last-resort/.test(b.file))),
    })
  }
  return rules
}

const aclKey = (rule: Rule): string => rule.acls.map((acl): string => acl.file).join(" | ")

/** The number of distinct ACL approvals that are still needed. */
function needed(owner?: Owner): number {
  return new Set(owner?.rules.filter((r): boolean => r.status !== "approved").map(aclKey)).size
}

function ownerState(pr: PullRequest): [Status, string?] {
  const value = summary(checks(pr, "owner"))
  const n = needed(pr.owner)
  if (pr.isDraft && value === "pending" && !n) return ["skipped", "draft"]
  return value === "pending" && n ? ["pending", `needs ${n}`] : [value]
}

const ownerBadge = (pr: PullRequest): string => badge(...ownerState(pr))

/** A list cell: only the status icon, centered in a column of the given width. */
function mark(value: Status, width: number): string {
  const [icon, , hex] = BADGES[value]
  const left = Math.floor((width - 1) / 2)
  return `${" ".repeat(left)}${BOLD}${color(hex)}${icon}${RESET}${" ".repeat(width - 1 - left)}`
}

function rows(state: Saved): string {
  const cols = Math.max(50, Number(env.FZF_COLUMNS) || Number(env.PRS_COLUMNS) || 94)
  const titleWidth = cols - 32
  const count = state.prs.length === LIMIT ? `${LIMIT}+` : String(state.prs.length)
  const heading = state.repo ?? "pull requests"
  const note = state.error
    ? `${state.updated ? `STALE · last update ${state.updated} · ` : ""}${state.error}`
    : state.loading
      ? state.updated ? `${count} open · cached ${state.updated} · updating…` : "Loading from GitHub…"
      : `${count} open · updated ${state.updated} · refresh 60s`
  const lines = [
    `-\t${BOLD}${color(COLORS.accent)}${cell(heading, cols - 3)}${RESET}`,
    `-\t${color(state.error ? COLORS.awaiting : COLORS.detail)}${cell(note, cols - 3)}${RESET}`,
    `-\t${color(COLORS.detail)}${"PR".padEnd(10)}${cell("title", titleWidth)}  pre-merge  ACL${RESET}`,
  ]
  for (const pr of state.prs) {
    const title = `${pr.isDraft ? "draft · " : ""}${pr.title}`
    lines.push(`${pr.number}\t${color(pr.isDraft ? COLORS.detail : COLORS.folder)}${pr.isDraft ? "\u{f068c}" : "\u{f407}"} ${RESET}` +
      `${color(COLORS.subtext)}${`#${pr.number}`.padEnd(8)}${RESET}` +
      `${color(COLORS.text)}${cell(title, titleWidth)}${RESET}  ` +
      `${mark(summary(checks(pr, "pre-merge")), 9)}  ${mark(ownerState(pr)[0], 3)}`)
  }
  if (!state.prs.length && !state.loading)
    lines.push(`-\t${color(COLORS.detail)}${state.error ? "r retry · q close" : "No open PRs by you"}${RESET}`)
  return lines.join("\n") + "\n"
}

async function gh(args: string[], cwd?: string): Promise<string> {
  const vars: NodeJS.ProcessEnv = { ...env, GH_PROMPT_DISABLED: "1", GH_PAGER: "cat" }
  delete vars.GH_REPO // the panel follows tmux, not a shell's repository override
  const child = Bun.spawn(["gh", ...args], { cwd, env: vars, stdout: "pipe", stderr: "pipe", stdin: "ignore" })
  const timer = setTimeout((): void => { child.kill() }, 30000)
  try {
    const [out, err, code] = await Promise.all([
      new Response(child.stdout).text(),
      new Response(child.stderr).text(),
      child.exited,
    ])
    if (code !== 0) throw new Error(clean(err.trim()) || "GitHub request failed or timed out")
    return out
  } finally {
    clearTimeout(timer)
  }
}

function paths(): string[] {
  // display-popup -e does not expand formats. In a popup, display-message sees the pane under the popup.
  const given = [env.PRS_PANE, env.TMUX_PANE].find((p): boolean => /^%\d+$/.test(p ?? ""))
  const pane = given || tmux("display-message", "-p", "#{pane_id}").out.trim()
  if (!pane) return [process.cwd()]
  const result = tmux("display-message", "-p", "-t", pane, "#{pane_current_path}\n#{session_path}",
    ";", "list-panes", "-s", "-t", pane, "-F", "#{pane_current_path}")
  return [...new Set(result.out.trim().split("\n").filter(Boolean))]
}

/** HOST/OWNER/REPO from a remote URL: ssh://, https://, or scp-like. Empty when the host is an SSH alias. */
export function parseRemote(url: string): string {
  const m = url.match(/^(?:[a-z+]+:\/\/)?(?:[^@/]+@)?([^/:]+)(?::\d+)?[:/]([^/]+)\/([^/]+?)(?:\.git)?\/?$/)
  if (!m || !m[1].includes(".")) return ""
  return `${m[1] === "ssh.github.com" ? "github.com" : m[1]}/${m[2]}/${m[3]}`
}

/** Finds the repository from the Git config, with no network. The gh default (gh-resolved) wins, then upstream. */
function localRepository(cwd: string): string | undefined {
  const config = Bun.spawnSync(["git", "-C", cwd, "config", "--get-regexp", "^remote\\..*\\.(url|gh-resolved)$"], { stderr: "ignore" })
  const remotes = new Map<string, { url?: string; base?: boolean }>()
  for (const line of config.stdout.toString().split("\n")) {
    const m = line.match(/^remote\.(.+)\.(url|gh-resolved) (.*)$/)
    if (!m) continue
    const remote = remotes.get(m[1]) ?? {}
    if (m[2] === "url") remote.url = m[3]
    else remote.base = m[3] === "base" || m[3].includes("/")
    remotes.set(m[1], remote)
  }
  const pick = [...remotes.values()].find((r): boolean => Boolean(r.base)) ?? remotes.get("upstream") ??
    remotes.get("origin") ?? [...remotes.values()][0]
  return pick?.url ? parseRemote(pick.url) || undefined : undefined
}

function checkout(candidates: string[]): string | undefined {
  return candidates.find((cwd): boolean =>
    Bun.spawnSync(["git", "-C", cwd, "rev-parse", "--show-toplevel"], { stderr: "ignore" }).exitCode === 0)
}

async function repository(candidates: string[]): Promise<string> {
  const cwd = checkout(candidates)
  if (!cwd) throw new Error("No Git repository in this session")
  const local = localRepository(cwd)
  if (local) return local
  const repo: { nameWithOwner: string; url: string } = JSON.parse(await gh(["repo", "view", "--json", "nameWithOwner,url"], cwd))
  return `${new URL(repo.url).host}/${repo.nameWithOwner}`
}

const cacheFile = (repo: string): string => `${CACHE}/${repo.replace(/[^\w.-]+/g, "_")}.json`

async function fetchOwner(repo: string, sha: string): Promise<Owner> {
  const [host, ...name] = repo.split("/")
  try {
    const text = await gh(["api", "--hostname", host,
      `repos/${name.join("/")}/commits/${sha}/check-runs?check_name=Owner%20Approval&filter=latest`,
      "--jq", ".check_runs[0].output // {}"])
    const output: { title?: string; summary?: string; text?: string } = JSON.parse(text || "{}")
    const rules = parseOwner(`${output.summary ?? ""}\n${output.text ?? ""}`)
    return rules.length ? { sha, rules } : { sha, rules, note: clean(output.title || output.summary?.split("\n")[0] || "") }
  } catch (error) {
    return { sha, rules: [], error: error instanceof Error ? error.message : String(error) }
  }
}

async function pool<T, R>(items: T[], size: number, work: (item: T) => Promise<R>): Promise<R[]> {
  const out: R[] = []
  let next = 0
  const worker = async (): Promise<void> => {
    while (next < items.length) {
      const i = next++
      out[i] = await work(items[i])
    }
  }
  await Promise.all(Array.from({ length: Math.min(size, items.length) }, (): Promise<void> => worker()))
  return out
}

async function load(file: string, selected: string): Promise<string> {
  const state: Saved = JSON.parse(readFileSync(file, "utf8"))
  const before = new Map(state.prs.map((pr): [number, PullRequest] => [pr.number, pr]))
  try {
    state.repo ||= await repository(state.paths)
    const repo = state.repo
    // Ask for the owner details of the known commits while the list loads. Most refreshes change no commit.
    const early = new Map<string, Promise<Owner>>()
    for (const pr of state.prs.slice(0, 20))
      if (pr.headRefOid && checks(pr, "owner").length) early.set(pr.headRefOid, fetchOwner(repo, pr.headRefOid))
    const prs: PullRequest[] = JSON.parse(await gh(["pr", "list", "--repo", repo, "--author", "@me", "--state", "open",
      "--limit", String(LIMIT), "--json", FIELDS]))
    prs.sort((a, b): number => b.number - a.number)
    await pool(prs, 8, async (pr): Promise<void> => {
      if (!pr.headRefOid || !checks(pr, "owner").length) return
      const owner = await (early.get(pr.headRefOid) ?? fetchOwner(repo, pr.headRefOid))
      const old = before.get(pr.number)?.owner
      pr.owner = owner.error && old?.sha === owner.sha && !old.error ? { ...old, error: owner.error } : owner
    })
    state.prs = prs
    state.updated = now()
    delete state.error
    mkdirSync(CACHE, { recursive: true })
    writeFileSync(`${cacheFile(repo)}.tmp`, JSON.stringify({ prs, updated: state.updated }))
    renameSync(`${cacheFile(repo)}.tmp`, cacheFile(repo))
  } catch (error) {
    state.error = error instanceof Error ? error.message : String(error)
  }
  delete state.loading
  writeFileSync(`${file}.tmp`, JSON.stringify(state))
  renameSync(`${file}.tmp`, file)
  const index = state.prs.findIndex((pr): boolean => String(pr.number) === selected)
  writeFileSync(`${file}.pos`, `${state.prs.length || 1} ${index >= 0 ? `pos(${index + 1})` : "ignore"}\n`)
  return rows(state)
}

const ICONS = { approved: "󰗠", waiting: "󰔟", reapprove: "󰑓", or: "󰘍", path: "󰈔", branch: "󰘬", review: "󰊤" }
const STATES: Record<Rule["status"], [string, string, string]> = {
  approved: [ICONS.approved, "approved", COLORS.done],
  waiting: [ICONS.waiting, "waiting", COLORS.working],
  reapprove: [ICONS.reapprove, "again", COLORS.awaiting],
}

/** Rules grouped by the approval that they need: waiting groups by ACL set, approved groups by approvers. */
function groups(owner: Owner): Rule[][] {
  const map = new Map<string, Rule[]>()
  const key = (r: Rule): string => (r.status === "approved" ? `a ${r.approvers.join(",")}` : `w ${aclKey(r)}`)
  for (const rule of owner.rules) map.set(key(rule), [...(map.get(key(rule)) ?? []), rule])
  const rank = (list: Rule[]): number => ({ reapprove: 0, waiting: 1, approved: 2 })[list[0].status]
  return [...map.values()].sort((a, b): number => rank(a) - rank(b))
}

const aclName = (file: string): string => file.replace(/\.acl$/, "")

function ownerTable(pr: PullRequest, width: number): string[] {
  const owner = pr.owner
  if (!owner) return checks(pr, "owner").length ? [tint(COLORS.detail, "  Loading ACL details…")] : []
  const lines = owner.error ? [tint(COLORS.awaiting, `  ACL details: ${clean(owner.error)}`)] : []
  if (!owner.rules.length)
    return owner.error ? lines : [...lines, tint(COLORS.detail, `  ${owner.note || "No ACL rules reported"}`)]

  const list = groups(owner)
  const rest = Math.max(24, width - 2 - 12 - 2 - 16 - 2 - 5 - 3)
  const aclWidth = Math.floor(rest * 0.45)
  const teamWidth = rest - aclWidth
  const row = (status: string, acl: string, team: string, who: string, paths: string): string =>
    `  ${status}${acl}  ${team}  ${who}  ${paths}`.replace(/(?: |\x1b\[[0-9;]*m)+$/, (end): string => end.replaceAll(" ", ""))
  lines.push(
    tint(COLORS.detail, row(cell("STATUS", 12), cell("ACL", aclWidth), cell("TEAM", teamWidth), cell("APPROVED BY", 16), "PATHS".padStart(5))),
    tint(COLORS.rule, `  ${"─".repeat(12 + aclWidth + 2 + teamWidth + 2 + 16 + 2 + 5)}`),
  )
  for (const group of list) {
    const rule = group[0]
    const [icon, text, hex] = STATES[rule.status]
    const acls = rule.status === "approved" ? rule.acls.slice(0, 1) : rule.acls
    acls.forEach((acl, i): void => {
      const fallback = /last-resort/.test(acl.file)
      const status = i
        ? tint(COLORS.detail, cell(`  ${ICONS.or} or`, 12))
        : `${BOLD}${color(hex)}${icon} ${RESET}${tint(hex, cell(text, 10))}`
      const who = i ? cell("", 16) : tint(rule.approvers.length ? COLORS.text : COLORS.detail,
        cell(rule.approvers.join(", ") || "—", 16))
      lines.push(row(status,
        tint(fallback ? COLORS.detail : COLORS.folder, cell(aclName(acl.file), aclWidth)),
        tint(COLORS.detail, cell(acl.teams.join(", "), teamWidth)),
        who,
        i ? "" : tint(COLORS.subtext, String(group.length).padStart(5))))
    })
  }

  const waiting = list.filter((g): boolean => g[0].status !== "approved")
  if (waiting.length) lines.push("", tint(COLORS.detail, `  ${cell("WAITING ON", 12 + aclWidth)}  PATH`),
    tint(COLORS.rule, `  ${"─".repeat(12 + aclWidth + 2 + teamWidth + 2 + 16 + 2 + 5)}`))
  for (const group of waiting) {
    const [icon, , hex] = STATES[group[0].status]
    const name = cell(aclName(group[0].acls[0]?.file ?? "owners"), 10 + aclWidth)
    group.forEach((rule, i): void => {
      const head = i ? cell("", 12 + aclWidth) : `${BOLD}${color(hex)}${icon} ${RESET}${tint(COLORS.folder, name)}`
      lines.push(`  ${head}  ` +
        `${tint(COLORS.detail, ICONS.path)} ${tint(COLORS.subtext, clean(rule.path))}`)
    })
  }
  return lines
}

function preview(state: Saved, number: number): string {
  const pr = state.prs.find((pr): boolean => pr.number === number)
  if (!pr) return clean(state.error ?? "No PR selected")
  const width = Number(env.FZF_PREVIEW_COLUMNS) || 94
  const review = (pr.reviewDecision || "none").toLowerCase().replaceAll("_", " ")
  const owner = pr.owner?.rules ?? []
  const approved = groups({ sha: "", rules: owner.filter((r): boolean => r.status === "approved") }).length
  const field = (icon: string, name: string, value: string): string =>
    `  ${tint(COLORS.detail, `${icon} ${name.padEnd(11)}`)}${value}`
  const lines = [
    `${BOLD}${tint(COLORS.subtext, ` #${pr.number}`)}  ${BOLD}${tint(COLORS.text, clean(pr.title))}${RESET}`,
    "",
    field(ICONS.branch, "branch", tint(COLORS.folder, `${clean(pr.headRefName)}${pr.isDraft ? "  ·  draft" : ""}`)),
    field(ICONS.review, "review", tint(review === "approved" ? COLORS.done : COLORS.subtext, review)),
    field("󰙨", "pre-merge", badge(summary(checks(pr, "pre-merge")))),
    field("󰡉", "owner", `${ownerBadge(pr)}${approved ? tint(COLORS.detail, `  ${approved} approved`) : ""}`),
    "",
    ...ownerTable(pr, width),
  ]
  if (state.error) lines.push("", `${color(COLORS.awaiting)}STALE: ${clean(state.error)}${RESET}`)
  return lines.join("\n")
}

export async function command(name: string, args: string[]): Promise<string> {
  const [file, number] = args
  if (name === "_load") return load(file, number)
  const state: Saved = JSON.parse(readFileSync(file, "utf8"))
  if (name === "_preview") return preview(state, Number(number))
  if (state.repo && state.prs.some((pr): boolean => pr.number === Number(number))) {
    try {
      await gh(["pr", "view", number, "--repo", state.repo, "--web"])
      return "change-footer(Opened in browser)"
    } catch {
      return "change-footer(Could not open browser · r refresh · q close)"
    }
  }
  return "ignore"
}

/** The first state: the repository from the local Git config, and its cached PRs. It starts no network request. */
function initial(): Saved {
  const state: Saved = { paths: paths(), prs: [], loading: true }
  const cwd = checkout(state.paths)
  state.repo = cwd ? localRepository(cwd) : undefined
  if (state.repo && existsSync(cacheFile(state.repo))) {
    try {
      const cached: { prs: PullRequest[]; updated: string } = JSON.parse(readFileSync(cacheFile(state.repo), "utf8"))
      state.prs = cached.prs
      state.updated = cached.updated
    } catch {}
  }
  return state
}

export async function show(): Promise<number> {
  if (!Bun.which("gh") || !Bun.which("fzf")) {
    console.error("prs: the PR panel needs gh and fzf")
    await Bun.sleep(2000)
    return 1
  }
  env.PRS_COLUMNS = String(process.stdout.columns || 94)
  const dir = mkdtempSync(`${tmpdir()}/tmux-prs-`)
  const file = `${dir}/state.json`
  const cleanup = (): void => {
    for (const path of [file, `${file}.tmp`, `${file}.pos`, `${file}.once`]) rmSync(path, { force: true })
    rmdirSync(dir)
  }
  const state = initial()
  writeFileSync(file, JSON.stringify(state))
  writeFileSync(`${file}.pos`, "0 ignore\n")
  const run = `${PRS} _load ${quote(file)} {1}`
  const fzf = Bun.spawn([
    "fzf", "--ansi", "--layout=reverse", "--info=hidden", "--no-separator", "--footer-border=none",
    "--delimiter=\t", "--with-nth=2..", "--header-lines=3", "--no-input", "--no-sort",
    "--pointer=▌", "--marker=", "--gutter= ", "--gutter-raw= ", "--highlight-line", "--no-mouse",
    `--color=${FZF_COLORS}`, "--footer= j/k move · enter open · tab hide details · r refresh · q close",
    // A start reload drops the cached rows on stdin before fzf draws them. The first load event starts it instead.
    `--bind=load:transform([ -e ${quote(`${file}.once`)} ] || { : > ${quote(`${file}.once`)}; echo ${quote(`reload(${PRS} _load ${quote(file)})`)}; })`,
    `--bind=r:reload(${run}),every(60):reload(${run})`,
    `--bind=result:transform(read -r n action < ${quote(`${file}.pos`)}; [ "$n" = "$FZF_TOTAL_COUNT" ] && echo "$action")`,
    "--bind=j:down,k:up,ctrl-j:down,ctrl-k:up,g:first,G:last",
    "--bind=ctrl-d:preview-half-page-down,ctrl-u:preview-half-page-up",
    "--bind=q:abort,esc:abort,alt-p:abort,ctrl-c:abort,tab:toggle-preview",
    `--bind=enter:transform(${PRS} _open ${quote(file)} {1})`,
    `--preview=${PRS} _preview ${quote(file)} {1}`,
    "--preview-window=down,65%,border-top",
  ], {
    stdin: "pipe", stdout: "inherit", stderr: "inherit",
    env: { ...env, FZF_DEFAULT_OPTS: "", FZF_DEFAULT_OPTS_FILE: "", SHELL: "/bin/sh" },
  })
  fzf.stdin.write(rows(state))
  fzf.stdin.end()
  const stop = (): void => { fzf.kill() }
  for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"] as const) process.on(signal, stop)
  try {
    const code = await fzf.exited
    return code === 130 ? 0 : code
  } finally {
    for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"] as const) process.off(signal, stop)
    cleanup()
  }
}

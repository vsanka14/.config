// prs.ts: your open PRs in a popup, for the session's repository or for all repositories. Only an open panel polls
// GitHub. The panel shows the cached results for the scope at once, then loads new ones.
import { mkdirSync, mkdtempSync, readFileSync, renameSync, rmSync, writeFileSync } from "node:fs"
import { tmpdir } from "node:os"
import { BOLD, color, COLORS, FZF_COLORS, PRS, quote, RESET, tmux } from "./style"

interface Check {
  name?: string
  context?: string
  workflowName?: string
  status?: string
  conclusion?: string | null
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
  rules: Rule[]
  note?: string
  error?: string
}

interface PullRequest {
  repository: string // HOST/OWNER/REPO
  number: number
  title: string
  isDraft: boolean
  headRefName: string
  headRefOid?: string
  reviewDecision: string | null
  checks: Check[]
  owner?: Owner
}

/** The panel state. fzf commands share it through a JSON file. */
interface State {
  paths: string[] // the session's directories, to find its checkout
  scope: "repo" | "global"
  repo?: string // HOST/OWNER/REPO of the session's checkout; found on the first repo-scope load when not known
  prs: PullRequest[] // sorted by repository, then newest first
  updated?: string
  loading: boolean // true until the scope's first load ends; the load event starts it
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
const REPO_ICON = "\u{f401}"
const env = process.env
const CACHE = `${env.XDG_STATE_HOME || `${env.HOME}/.local/state`}/tmux-prs`
const clean = (text: string): string => text.replace(/[\x00-\x1f\x7f-\x9f]/g, " ")
const normalized = (text: string): string => text.toLowerCase().replace(/[\s_-]+/g, " ").trim()
const now = (): string => new Date().toLocaleTimeString("en-GB", { hour12: false })
const tint = (hex: string, text: string): string => `${color(hex)}${text}${RESET}`
const short = (repo: string): string => repo.replace(/^[^/]+\//, "")
const keyOf = (pr: PullRequest): string => `${pr.repository}#${pr.number}`
const read = (file: string): State => JSON.parse(readFileSync(file, "utf8"))
const footer = (state: State): string =>
  ` j/k move · enter open · a ${state.scope === "global" ? "this repo" : "all repos"} · tab details · r refresh · q close`

function save(file: string, data: object): void {
  writeFileSync(`${file}.tmp`, JSON.stringify(data))
  renameSync(`${file}.tmp`, file)
}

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
  const name = kind === "owner" ? "owner approval" : "pre merge"
  const exact = pr.checks.filter((c): boolean => normalized(c.name ?? c.context ?? "") === name)
  // The aggregate Pre-merge check is authoritative; its optional jobs can be skipped.
  if (exact.length || kind === "owner") return exact
  return pr.checks.filter((c): boolean => [c.name ?? c.context ?? "", c.workflowName ?? ""]
    .some((text): boolean => /^pre merge\b/.test(normalized(text))))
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

/** A list cell: only the status icon, centered in a column of the given width. */
function mark(value: Status, width: number): string {
  const [icon, , hex] = BADGES[value]
  const left = Math.floor((width - 1) / 2)
  return `${" ".repeat(left)}${BOLD}${color(hex)}${icon}${RESET}${" ".repeat(width - 1 - left)}`
}

function cell(text: string, size: number): string {
  const full = clean(text)
  let result = ""
  for (const char of full) {
    if (Bun.stringWidth(result + char) > size) break
    result += char
  }
  if (result !== full && size > 0) {
    while (Bun.stringWidth(result + "…") > size) result = [...result].slice(0, -1).join("")
    result += "…"
  }
  return result + " ".repeat(Math.max(0, size - Bun.stringWidth(result)))
}

// Owner Approval details. The li-acl app writes a Markdown table in the check summary:
//   Status | Path | Approved By | ACL(s)
// The ACL cell has alternatives, split by "── OR ──". Later tables (global owners) and the help are not read.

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
      approvers: links(cells[2]).map((login): string => login.replace(/_LinkedIn$/, "")),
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

function ownerState(pr: PullRequest): [Status, string?] {
  const value = summary(checks(pr, "owner"))
  // The number of distinct ACL approvals that are still needed.
  const n = new Set(pr.owner?.rules.filter((r): boolean => r.status !== "approved").map(aclKey)).size
  if (pr.isDraft && value === "pending" && !n) return ["skipped", "draft"]
  return value === "pending" && n ? ["pending", `needs ${n}`] : [value]
}

/** The list rows for fzf: three header lines, then one row per PR. Global scope adds a row per repository. */
function rows(state: State): string[] {
  const cols = Math.max(50, Number(env.FZF_COLUMNS) || process.stdout.columns || 94)
  const titleWidth = cols - 32
  const global = state.scope === "global"
  const count = state.prs.length === LIMIT ? `${LIMIT}+` : String(state.prs.length)
  const note = state.error
    ? `${state.updated ? `STALE · last update ${state.updated} · ` : ""}${state.error}`
    : state.loading
      ? state.updated ? `${count} open · cached ${state.updated} · updating…` : "Loading from GitHub…"
      : `${count} open · updated ${state.updated}`
  const lines = [
    `-\t${BOLD}${color(COLORS.accent)}${cell(global ? "\u{f0ac} all repositories" : state.repo ?? "pull requests", cols - 3)}${RESET}`,
    `-\t${color(state.error ? COLORS.awaiting : COLORS.detail)}${cell(note, cols - 3)}${RESET}`,
    `-\t${color(COLORS.detail)}${"PR".padEnd(10)}${cell("title", titleWidth)}  pre-merge  ACL${RESET}`,
  ]
  let group = ""
  for (const pr of state.prs) {
    if (global && pr.repository !== group) {
      group = pr.repository
      const size = state.prs.filter((p): boolean => p.repository === group).length
      lines.push(`@${group}\t${BOLD}${tint(COLORS.title, `${REPO_ICON} ${short(group)}`)}  ${tint(COLORS.detail, String(size))}`)
    }
    lines.push(`${keyOf(pr)}\t${color(pr.isDraft ? COLORS.detail : COLORS.folder)}${pr.isDraft ? "\u{f068c}" : "\u{f407}"} ${RESET}` +
      `${color(COLORS.subtext)}${`#${pr.number}`.padEnd(8)}${RESET}` +
      `${color(COLORS.text)}${cell(`${pr.isDraft ? "draft · " : ""}${pr.title}`, titleWidth)}${RESET}  ` +
      `${mark(summary(checks(pr, "pre-merge")), 9)}  ${mark(ownerState(pr)[0], 3)}`)
  }
  if (!state.prs.length && !state.loading)
    lines.push(`-\t${color(COLORS.detail)}${state.error ? "r retry · q close" : "No open PRs by you"}${RESET}`)
  return lines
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

const SEARCH = `query($q: String!) { search(query: $q, type: ISSUE, first: ${LIMIT}) { nodes { ... on PullRequest {
  number title isDraft headRefName headRefOid reviewDecision repository { nameWithOwner }
  commits(last: 1) { nodes { commit { statusCheckRollup { contexts(first: 100) { nodes {
    ... on CheckRun { name status conclusion checkSuite { workflowRun { workflow { name } } } }
    ... on StatusContext { context state } } } } } } } } } } }`

type SearchCheck = Omit<Check, "workflowName"> & { checkSuite?: { workflowRun: { workflow: { name: string } } | null } }
type SearchNode = Omit<PullRequest, "repository" | "checks"> & {
  repository: { nameWithOwner: string }
  commits: { nodes: { commit: { statusCheckRollup: { contexts: { nodes: SearchCheck[] } } | null } }[] }
}

/** Your open PRs on one host, from one GraphQL search. `repo` limits the search to that repository. */
async function search(host: string, repo?: string): Promise<PullRequest[]> {
  const q = `is:pr is:open author:@me archived:false${repo ? ` repo:${short(repo)}` : ""}`
  const out: { data: { search: { nodes: Partial<SearchNode>[] } } } =
    JSON.parse(await gh(["api", "--hostname", host, "graphql", "-f", `query=${SEARCH}`, "-f", `q=${q}`]))
  return (out.data.search.nodes.filter((node): boolean => Boolean(node.number)) as SearchNode[])
    .map(({ repository, commits, ...pr }): PullRequest => ({
      ...pr,
      repository: `${host}/${repository.nameWithOwner}`,
      checks: (commits.nodes[0]?.commit.statusCheckRollup?.contexts.nodes ?? []).map(({ checkSuite, ...check }): Check =>
        ({ ...check, workflowName: checkSuite?.workflowRun?.workflow.name })),
    }))
    .sort((a, b): number => a.repository.localeCompare(b.repository) || b.number - a.number)
}

async function fetchOwner(repo: string, sha: string): Promise<Owner> {
  const [host, ...name] = repo.split("/")
  try {
    const text = await gh(["api", "--hostname", host,
      `repos/${name.join("/")}/commits/${sha}/check-runs?check_name=Owner%20Approval&filter=latest`,
      "--jq", ".check_runs[0].output // {}"])
    const output: { title?: string; summary?: string; text?: string } = JSON.parse(text || "{}")
    const rules = parseOwner(`${output.summary ?? ""}\n${output.text ?? ""}`)
    return rules.length ? { rules } : { rules, note: clean(output.title || output.summary?.split("\n")[0] || "") }
  } catch (error) {
    return { rules: [], error: error instanceof Error ? error.message : String(error) }
  }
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

const ICONS = { approved: "󰗠", waiting: "󰔟", reapprove: "󰑓", or: "󰘍", path: "󰈔", branch: "󰘬", review: "󰊤" }
const STATES: Record<Rule["status"], [string, string, string]> = {
  approved: [ICONS.approved, "approved", COLORS.done],
  waiting: [ICONS.waiting, "waiting", COLORS.working],
  reapprove: [ICONS.reapprove, "again", COLORS.awaiting],
}

/** Rules grouped by the approval that they need: waiting groups by ACL set, approved groups by approvers. */
function groups(rules: Rule[]): Rule[][] {
  const map = new Map<string, Rule[]>()
  const key = (r: Rule): string => (r.status === "approved" ? `a ${r.approvers.join(",")}` : `w ${aclKey(r)}`)
  for (const rule of rules) map.set(key(rule), [...(map.get(key(rule)) ?? []), rule])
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

  const list = groups(owner.rules)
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


function preview(state: State, key: string): string {
  const pr = state.prs.find((pr): boolean => keyOf(pr) === key)
  if (!pr) return clean(state.error ?? "")
  const review = (pr.reviewDecision || "none").toLowerCase().replaceAll("_", " ")
  const approved = groups(pr.owner?.rules.filter((r): boolean => r.status === "approved") ?? []).length
  const field = (icon: string, name: string, value: string): string =>
    `  ${tint(COLORS.detail, `${icon} ${name.padEnd(11)}`)}${value}`
  const lines = [
    `${BOLD}${tint(COLORS.subtext, ` #${pr.number}`)}  ${BOLD}${tint(COLORS.text, clean(pr.title))}${RESET}`,
    "",
    field(REPO_ICON, "repo", tint(COLORS.title, short(pr.repository))),
    field(ICONS.branch, "branch", tint(COLORS.folder, `${clean(pr.headRefName)}${pr.isDraft ? "  ·  draft" : ""}`)),
    field(ICONS.review, "review", tint(review === "approved" ? COLORS.done : COLORS.subtext, review)),
    field("󰙨", "pre-merge", badge(summary(checks(pr, "pre-merge")))),
    field("󰡉", "owner", `${badge(...ownerState(pr))}${approved ? tint(COLORS.detail, `  ${approved} approved`) : ""}`),
    "",
    ...ownerTable(pr, Number(env.FZF_PREVIEW_COLUMNS) || 94),
  ]
  if (state.error) lines.push("", tint(COLORS.awaiting, `STALE: ${clean(state.error)}`))
  return lines.join("\n")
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
    await gh(["pr", "view", String(pr.number), "--repo", pr.repository, "--web"])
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

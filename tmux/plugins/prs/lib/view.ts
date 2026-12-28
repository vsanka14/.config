import { checks, groups, ownerState, type Status, summary } from "./checks"
import { clean, keyOf, LIMIT, type PullRequest, type Rule, short, type State } from "./model"
import { BOLD, color, COLORS, RESET } from "./style"

const BADGES: Record<Status, [string, string, string]> = {
  pass: ["󰗠", "pass", COLORS.done],
  fail: ["󰅙", "fail", COLORS.awaiting],
  pending: ["󰔟", "pending", COLORS.working],
  skipped: ["󰒭", "skipped", COLORS.detail],
  unknown: ["󰋗", "unknown", COLORS.working],
  missing: ["\u{f0130}", "not run", COLORS.detail],
}

const REPO_ICON = "\u{f401}"
const env = process.env
const tint = (hex: string, text: string): string => `${color(hex)}${text}${RESET}`

export const footer = (state: State): string =>
  ` j/k move · enter open · a ${state.scope === "global" ? "this repo" : "all repos"} · tab details · r refresh · q close`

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

/** The list rows for fzf: three header lines, then one row per PR. Global scope adds a row per repository. */
export function rows(state: State): string[] {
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

const ICONS = { approved: "󰗠", waiting: "󰔟", reapprove: "󰑓", or: "󰘍", path: "󰈔", branch: "󰘬", review: "󰊤" }
const STATES: Record<Rule["status"], [string, string, string]> = {
  approved: [ICONS.approved, "approved", COLORS.done],
  waiting: [ICONS.waiting, "waiting", COLORS.working],
  reapprove: [ICONS.reapprove, "again", COLORS.awaiting],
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

export function preview(state: State, key: string): string {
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

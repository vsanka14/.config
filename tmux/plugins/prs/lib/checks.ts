import type { Check, PullRequest, Rule } from "./model"

export type Status = "pass" | "fail" | "pending" | "skipped" | "unknown" | "missing"
const normalized = (text: string): string => text.toLowerCase().replace(/[\s_-]+/g, " ").trim()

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

export function checks(pr: PullRequest, kind: "pre-merge" | "owner"): Check[] {
  const name = kind === "owner" ? "owner approval" : "pre merge"
  const exact = pr.checks.filter((c): boolean => normalized(c.name ?? c.context ?? "") === name)
  // The aggregate Pre-merge check is authoritative; its optional jobs can be skipped.
  if (exact.length || kind === "owner") return exact
  return pr.checks.filter((c): boolean => [c.name ?? c.context ?? "", c.workflowName ?? ""]
    .some((text): boolean => /^pre merge\b/.test(normalized(text))))
}

export function summary(list: Check[]): Status {
  const states = list.map(status)
  if (!states.length) return "missing"
  return (["fail", "pending", "unknown", "pass", "skipped"] as const).find((state): boolean => states.includes(state))!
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

export function ownerState(pr: PullRequest): [Status, string?] {
  const value = summary(checks(pr, "owner"))
  // The number of distinct ACL approvals that are still needed.
  const n = new Set(pr.owner?.rules.filter((r): boolean => r.status !== "approved").map(aclKey)).size
  if (pr.isDraft && value === "pending" && !n) return ["skipped", "draft"]
  return value === "pending" && n ? ["pending", `needs ${n}`] : [value]
}

/** Group waiting rules by ACL set and approved rules by approvers. */
export function groups(rules: Rule[]): Rule[][] {
  const map = new Map<string, Rule[]>()
  const key = (r: Rule): string => (r.status === "approved" ? `a ${r.approvers.join(",")}` : `w ${aclKey(r)}`)
  for (const rule of rules) map.set(key(rule), [...(map.get(key(rule)) ?? []), rule])
  const rank = (list: Rule[]): number => ({ reapprove: 0, waiting: 1, approved: 2 })[list[0].status]
  return [...map.values()].sort((a, b): number => rank(a) - rank(b))
}

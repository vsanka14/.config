export interface Check {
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

export interface Owner {
  rules: Rule[]
  note?: string
  error?: string
}

export interface PullRequest {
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
export interface State {
  paths: string[] // the session's directories, to find its checkout
  scope: "repo" | "global"
  repo?: string // HOST/OWNER/REPO of the session's checkout; found on the first repo-scope load when not known
  prs: PullRequest[] // sorted by repository, then newest first
  updated?: string
  loading: boolean // true until the scope's first load ends; the load event starts it
  error?: string
}

export const LIMIT = 100
export const clean = (text: string): string => text.replace(/[\x00-\x1f\x7f-\x9f]/g, " ")
export const short = (repo: string): string => repo.replace(/^[^/]+\//, "")
export const keyOf = (pr: PullRequest): string => `${pr.repository}#${pr.number}`

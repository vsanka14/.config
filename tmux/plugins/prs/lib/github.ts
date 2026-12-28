import { parseOwner } from "./checks"
import { type Check, clean, LIMIT, type Owner, type PullRequest, short } from "./model"

async function gh(args: string[], cwd?: string): Promise<string> {
  const vars: NodeJS.ProcessEnv = { ...process.env, GH_PROMPT_DISABLED: "1", GH_PAGER: "cat" }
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

/** HOST/OWNER/REPO from a remote URL: ssh://, https://, or scp-like. Empty when the host is an SSH alias. */
export function parseRemote(url: string): string {
  const m = url.match(/^(?:[a-z+]+:\/\/)?(?:[^@/]+@)?([^/:]+)(?::\d+)?[:/]([^/]+)\/([^/]+?)(?:\.git)?\/?$/)
  if (!m || !m[1].includes(".")) return ""
  return `${m[1] === "ssh.github.com" ? "github.com" : m[1]}/${m[2]}/${m[3]}`
}

/** Finds the repository from the Git config, with no network. The gh default (gh-resolved) wins, then upstream. */
export function localRepository(cwd: string): string | undefined {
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

export function checkout(candidates: string[]): string | undefined {
  return candidates.find((cwd): boolean =>
    Bun.spawnSync(["git", "-C", cwd, "rev-parse", "--show-toplevel"], { stderr: "ignore" }).exitCode === 0)
}

export async function repository(candidates: string[]): Promise<string> {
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
export async function search(host: string, repo?: string): Promise<PullRequest[]> {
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

export async function fetchOwner(repo: string, sha: string): Promise<Owner> {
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

export async function openPR(pr: PullRequest): Promise<void> {
  await gh(["pr", "view", String(pr.number), "--repo", pr.repository, "--web"])
}

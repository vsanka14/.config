// projects.ts: the sessionizer. The panel's find shows these folders, and Enter on one opens a session for it.
// The folders come from @radar-projects (DIR/* means each subfolder of DIR). The folders that zoxide knows go first.
import { existsSync, readdirSync, statSync } from "node:fs"
import { option, tmux } from "./tmux"

const isFolder = (path: string): boolean => statSync(path, { throwIfNoEntry: false })?.isDirectory() ?? false

/** The project folders, in the order that find shows them. */
export function projects(): string[] {
  const folders = (option("@radar-projects") || "~/code/*")
    .split(/\s+/)
    .filter(Boolean)
    .map((word): string => word.replace(/^~\//, `${process.env.HOME}/`))
    .flatMap((word): string[] => {
      if (!word.endsWith("/*")) return [word]
      const parent = word.slice(0, -2)
      if (!existsSync(parent)) return []
      return readdirSync(parent)
        .filter((name): boolean => !name.startsWith("."))
        .sort()
        .map((name): string => `${parent}/${name}`)
    })
    .filter(isFolder)
  const known = Bun.which("zoxide")
    ? Bun.spawnSync(["zoxide", "query", "-l"], { stderr: "ignore" }).stdout.toString()
    : ""
  const wanted = new Set(folders)
  return [...new Set([...known.split("\n").filter((folder): boolean => wanted.has(folder)), ...folders])]
}

/** Makes the session of a folder with @radar-new-session when it is not there, and returns its name. */
export function open(folder: string): string {
  const name = folder.replace(/\/$/, "").replace(/.*\//, "").replaceAll(".", "_") // tmux changes "." to "_"
  if (tmux("has-session", "-t", `=${name}`).ok) return name
  const command = option("@radar-new-session") || `tmux new-session -ds "$1" -c "$2"`
  Bun.spawnSync(["/bin/sh", "-c", command, "sh", name, folder], { stdin: "ignore", stderr: "ignore" })
  return name
}

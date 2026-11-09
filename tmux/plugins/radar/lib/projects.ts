// projects.ts: the sessionizer. The panel's find shows these folders, and Enter on one opens a session for it.
// @radar-projects-command replaces the list with your own command. Otherwise the folders come from @radar-projects
// (DIR/* means each subfolder of DIR), and the folders that zoxide knows come first.
import { readdirSync, statSync } from "node:fs";
import { formats, tmux } from "./tmux";

const isFolder = (path: string) => {
  try {
    return statSync(path).isDirectory();
  } catch {
    return false;
  }
};

const lines = (out: string) => out.split("\n").filter(Boolean);
const sh = (command: string, ...args: string[]) =>
  Bun.spawnSync(["/bin/sh", "-c", command, "sh", ...args], { stdin: "ignore", stderr: "ignore" }).stdout.toString();

/** The project folders, in the order that find shows them. */
export function projects(): string[] {
  const [command, spec, zoxide] = formats("#{@radar-projects-command}", "#{@radar-projects}", "#{@radar-projects-zoxide}");
  if (command) return lines(sh(command));
  const folders: string[] = [];
  for (let word of (spec || "~/code/*").split(/\s+/).filter(Boolean)) {
    if (word.startsWith("~/")) word = `${process.env.HOME}/${word.slice(2)}`;
    if (word.endsWith("/*")) {
      const parent = word.slice(0, -2);
      let names: string[] = [];
      try {
        names = readdirSync(parent).filter((name) => !name.startsWith(".")).sort();
      } catch {}
      folders.push(...names.map((name) => `${parent}/${name}`).filter(isFolder));
    } else if (isFolder(word)) folders.push(word);
  }
  const known = zoxide !== "off" && Bun.which("zoxide")
    ? lines(Bun.spawnSync(["zoxide", "query", "-l"], { stderr: "ignore" }).stdout.toString())
    : [];
  const wanted = new Set(folders);
  return [...new Set([...known.filter((folder) => wanted.has(folder)), ...folders])];
}

/** Makes the session of a folder with @radar-new-session when it is not there, and returns its name. */
export function openProject(folder: string): string {
  const name = folder.replace(/\/$/, "").replace(/.*\//, "").replaceAll(".", "_"); // tmux changes "." to "_"
  if (tmux("has-session", "-t", `=${name}`).ok) return name;
  const [command] = formats("#{@radar-new-session}");
  sh(command || `tmux new-session -ds "$1" -c "$2"`, name, folder);
  return name;
}

// main.ts: the prs command. `prs` opens the panel, `prs init` binds M-p, and fzf calls the `_` commands.
import { COLORS, PRS, tmux } from "./style"

async function main(): Promise<number> {
  const [name = "show", ...args] = process.argv.slice(2)
  if (name === "show") return (await import("./prs")).show()
  if (["_load", "_preview", "_open"].includes(name)) {
    process.stdout.write(await (await import("./prs")).command(name, args))
    return 0
  }
  if (name === "init") {
    tmux("bind-key", "-n", "M-p", "display-popup", "-E", "-b", "rounded", "-x", "0", "-y", "0", "-w", "96",
      "-h", "100%", "-S", `fg=${COLORS.rule}`, "-T", `#[fg=${COLORS.title},bold]  pull requests `,
      "-d", "#{pane_current_path}", `${PRS} show`) // prettier-ignore
    return 0
  }
  console.error("usage: prs [show|init]")
  return 2
}

process.exitCode = await main()

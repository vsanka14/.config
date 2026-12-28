export const targets = ["shell", "theme", "nvim", "prs", "radar"]

function run(argv: string[], cwd = "."): void {
  const result = Bun.spawnSync(argv, { cwd, stdio: ["ignore", "inherit", "inherit"] })
  if (!result.success) {
    console.error(`Failed in ${cwd}: ${argv.join(" ")}`)
    process.exit(result.exitCode || 1)
  }
}

function shell(): void {
  const scripts = [
    "aerospace/*.sh", "display/*.sh", "kitty/*.sh", "sketchybar/*.sh", "sketchybar/plugins/*.sh", "tmux/scripts/*.sh",
  ]
  for (const pattern of scripts) {
    for (const file of new Bun.Glob(pattern).scanSync(".")) run(["/bin/bash", "-n", file])
  }
  for (const file of ["bin/chrome-debug", "bin/rdev-info", "bin/rdev-warmup", "sketchybar/sketchybarrc"])
    run(["/bin/bash", "-n", file])
  for (const plugin of ["prs", "radar"]) run(["/bin/sh", "-n", `tmux/plugins/${plugin}/${plugin}.tmux`])
  run(["/bin/zsh", "-fn", "zsh/.zshrc"])
  run(["/usr/bin/perl", "-c", "aerospace/gaps.pl"])
}

export function check(names: string[]): void {
  for (const name of names) {
    console.log(`\nChecking ${name}`)
    if (name === "shell") shell()
    else if (name === "theme") run([process.execPath, "theme/generate.ts", "--check"])
    else if (name === "nvim") {
      for (const test of new Bun.Glob("nvim/tests/*.lua").scanSync("."))
        run(["nvim", "--headless", "-u", "NONE", "-l", test])
    } else {
      for (const task of ["lint", "typecheck", "test"])
        run([process.execPath, "run", task], `tmux/plugins/${name}/tests`)
    }
  }
  console.log(`\nPassed: ${names.join(", ")}`)
}

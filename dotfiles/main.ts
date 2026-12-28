#!/usr/bin/env bun
import { resolve } from "node:path"
import { check, targets } from "./check"
import { doctor } from "./doctor"

process.chdir(resolve(import.meta.dir, ".."))
const [command, ...args] = process.argv.slice(2)
const usage = `Usage: dotfiles doctor
       dotfiles check [${targets.join("|")}] ...`

if (command === "doctor" && !args.length) {
  doctor()
} else if (command === "check" && args.every((name) => targets.includes(name))) {
  check(args.length ? args : targets)
} else if (command === "--help" || command === "-h") {
  console.log(usage)
} else {
  console.error(usage)
  process.exitCode = 2
}

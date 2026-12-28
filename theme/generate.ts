import { chmodSync, readFileSync, renameSync, statSync, unlinkSync, writeFileSync } from "node:fs"
import { resolve } from "node:path"
import { parseArgs } from "node:util"
import midnight from "./midnight.json"

const root = resolve(import.meta.dir, "..")
const files = [
  "tmux/plugins/radar/lib/style.ts",
  "tmux/plugins/prs/lib/style.ts",
  "tmux/theme.conf",
  "tmux/passthrough.conf",
  "tmux/bindings.conf",
  "tmux/scripts/pair-window.sh",
  "sketchybar/sketchybarrc",
  "sketchybar/workspace-muted.sh",
  "sketchybar/plugins/battery.sh",
  "kitty/kitty.conf",
  "nvim/lua/midnight.lua",
  "ohmyposh-theme.json",
  "yazi/theme.toml",
]
const palette = new Map(Object.entries(midnight))
const aliases = new Map([["idle", "detail"], ["folder", "lavender"], ["title", "accent"]])

// Match only the RGB part. Keep the alpha byte, Kitty opacity, and ANSI escapes.
const color = /(?:(?<=[#=])|(?<=0x[0-9a-f]{2}))[0-9a-f]{6}\b|(?<=38;2;)\d+;\d+;\d+(?=m)/gi

function paint(line: string, roles: string[]): string {
  let index = 0
  const result = line.replace(color, (value): string => {
    const role = roles[index++]
    if (!role || role === "-") return value
    const hex = palette.get(role)
    if (!hex) throw new Error(`unknown color: ${role}`)
    const rgb = hex.slice(1)
    return value.includes(";") ? [...Buffer.from(rgb, "hex")].join(";") : rgb
  })
  if (index !== roles.length) throw new Error(`expected ${roles.length} colors: ${line.trim()}`)
  return result
}

function renderBlocks(name: string, lines: string[]): void {
  const required = new Set(["colors"])
  if (name.includes("/radar/")) required.add("tints")
  const paletteHeader = name.endsWith(".lua") ? "return {" : '"palette": {'
  let block = ""
  for (const [i, line] of lines.entries()) {
    const field = line.trim()
    if (line.startsWith("export const COLORS =") || field === paletteHeader) {
      block = "colors"
    } else if (line.startsWith("export const CURRENT_KEYCAP:")) {
      block = "tints"
    } else if (field.startsWith("}")) {
      block = ""
    } else if (block && field) {
      const key = field.split(/[:=]/, 1)[0].trim().replace(/^"|"$/g, "")
      const role = block === "tints" ? `${key}Tint` : aliases.get(key) ?? key
      lines[i] = paint(line, [role])
      required.delete(block)
    }
  }
  if (required.size) throw new Error(`missing palette blocks: ${[...required].join(", ")}`)
}

function render(name: string, source: string): string {
  const lines = source.split("\n")
  if (name.endsWith(".ts") || name.endsWith(".json") || name.endsWith(".lua")) {
    renderBlocks(name, lines)
  } else {
    const marker = "# @midnight "
    if (!source.includes(marker)) throw new Error("missing @midnight markers")
    for (const [i, line] of lines.entries()) {
      const start = line.indexOf(marker)
      if (start < 0) continue
      const target = line.slice(0, start).trim() ? i : i + 1
      const roles = line.slice(start + marker.length).trim().split(/\s+/)
      lines[target] = paint(lines[target] ?? "", roles)
    }
  }
  return lines.join("\n")
}

// Radar hooks can read the file while the palette changes.
function install(path: string, result: string): void {
  const mode = statSync(path).mode & 0o7777
  const temp = `${path}.${crypto.randomUUID()}.tmp`
  writeFileSync(temp, result, { flag: "wx", mode: 0o600 })
  try {
    chmodSync(temp, mode)
    renameSync(temp, path)
  } catch (error) {
    unlinkSync(temp)
    throw error
  }
}

function main(): void {
  const { values } = parseArgs({
    options: { check: { type: "boolean" }, help: { type: "boolean", short: "h" } },
  })
  if (values.help) {
    console.log("Usage: bun theme/generate.ts [--check]\n  --check  List stale files without writing them.")
    return
  }
  for (const [key, value] of palette) {
    if (typeof value !== "string" || !/^#[0-9a-f]{6}$/.test(value)) {
      throw new Error(`${key}: expected lowercase #rrggbb`)
    }
  }
  const changes = new Map<string, string>()
  for (const name of files) {
    const path = resolve(root, name)
    const source = readFileSync(path, "utf8")
    try {
      const result = render(name, source)
      if (source === result) continue
      console.log(name)
      changes.set(path, result)
    } catch (error) {
      throw new Error(`${name}: ${error instanceof Error ? error.message : error}`)
    }
  }
  if (values.check) {
    if (changes.size) process.exitCode = 1
    return
  }
  for (const [path, result] of changes) install(path, result)
}

try {
  main()
} catch (error) {
  console.error(error instanceof Error ? error.message : error)
  process.exitCode = 2
}

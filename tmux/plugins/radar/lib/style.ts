// Terminal colors and symbols shared by the panel, status bar, and command output.
import { existsSync } from "node:fs"
import type { State } from "./model"

const nerd = {
  capLeft: "🮊", capRight: "▊",
  radar: "󰚩", sessions: "󰆍", search: "󰍉", folder: "󰉖", agents: "󰚩",
  awaiting: "󰏦", working: "󰝥", done: "󰗠", idle: "󰖔", firstSlice: 0xf0a9e,
}

// Only commands that draw icons need to check for the optional Kitty font.
export function icons(): typeof nerd {
  if (!process.env.KITTY_WINDOW_ID || !existsSync(`${process.env.HOME}/Library/Fonts/MidnightRadar.ttf`)) return nerd
  return {
    capLeft: "\u{f5010}", capRight: "\u{f5011}",
    radar: "\u{f5000}", sessions: "\u{f5004}", search: "\u{f5005}", folder: "\u{f5006}", agents: "",
    awaiting: "\u{f5001}", working: "\u{f500b}", done: "\u{f5002}", idle: "\u{f5003}", firstSlice: 0xf5008,
  }
}

export const COLORS = {
  awaiting: "#fa8996",
  working: "#edc386",
  done: "#7ed6ad",
  idle: "#697795",
  accent: "#a4daff",
  keycap: "#101523",
  keyText: "#7e8cb2",
  text: "#d6d5de",
  subtext: "#a1aac6",
  detail: "#697795",
  rule: "#3b4261",
  tree: "#343d56",
  pointer: "#a7b6eb",
  lavender: "#b69af5",
  popupTitle: "#bb9af7",
  tag: "#545c7e",
  selection: "#1c253c",
  match: "#ff9e64",
}

export const CURRENT_KEYCAP: Record<State, string> = {
  idle: "#243654",
  working: "#443626",
  awaiting: "#432a37",
  done: "#1c3931",
}

export const RESET = "\x1b[0m"
export const BOLD = "\x1b[1m"

type Color = keyof typeof COLORS
const ansi: Partial<Record<Color, string>> = {}

export function color(name: Color): string {
  if (ansi[name]) return ansi[name]
  const rgb = parseInt(COLORS[name].slice(1), 16)
  return (ansi[name] = `\x1b[38;2;${rgb >> 16};${(rgb >> 8) & 255};${rgb & 255}m`)
}

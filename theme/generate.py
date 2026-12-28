"""Update native Midnight colors without replacing unrelated configuration."""

import argparse
import json
import re
import stat
import tempfile
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
FILES = (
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
    "ohmyposh-theme.json",
    "yazi/theme.toml",
)

# Keep the alpha byte, Kitty opacity suffixes, and ANSI escape sequences in place.
COLOR = re.compile(
    r"(?:(?<=[#=])|(?<=0x[0-9a-f]{2}))[0-9a-f]{6}\b|(?<=38;2;)\d+;\d+;\d+(?=m)",
    re.IGNORECASE,
)


def paint(line, roles, palette):
    matches = list(COLOR.finditer(line))
    if len(matches) != len(roles):
        raise ValueError(f"expected {len(roles)} colors: {line.strip()}")
    for match, role in zip(reversed(matches), reversed(roles)):
        if role == "-":
            continue
        rgb = palette[role][1:]
        if ";" in match.group():
            rgb = ";".join(map(str, bytes.fromhex(rgb)))
        line = line[:match.start()] + rgb + line[match.end():]
    return line


def render(path, source, palette):
    lines = source.splitlines(keepends=True)
    if path.suffix in (".ts", ".json"):
        aliases = {"idle": "detail", "folder": "lavender", "title": "accent"}
        required = {"colors"}
        if "radar" in path.parts:
            required.add("tints")
        block = None
        for i, line in enumerate(lines):
            if line.startswith("export const COLORS =") or line.strip() == '"palette": {':
                block = "colors"
            elif line.startswith("export const CURRENT_KEYCAP:"):
                block = "tints"
            elif line.lstrip().startswith("}"):
                block = None
            elif block and line.strip():
                key = line.split(":")[0].strip().strip('"')
                role = key + "Tint" if block == "tints" else aliases.get(key, key)
                lines[i] = paint(line, [role], palette)
                required.discard(block)
        if required:
            raise ValueError(f"missing palette blocks: {sorted(required)}")
    else:
        if "# @midnight " not in source:
            raise ValueError("missing @midnight markers")
        for i, line in enumerate(lines):
            before, marker, names = line.partition("# @midnight ")
            if marker:
                target = i if before.strip() else i + 1
                lines[target] = paint(lines[target], names.split(), palette)
    return "".join(lines)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="report stale files without writing")
    args = parser.parse_args()
    palette = json.loads((ROOT / "theme/midnight.json").read_text())
    for key, value in palette.items():
        if not re.fullmatch("#[0-9a-f]{6}", value):
            parser.error(f"{key}: expected lowercase #rrggbb")

    changes = {}
    for name in FILES:
        path = ROOT / name
        source = path.read_text()
        try:
            result = render(path, source, palette)
        except (KeyError, ValueError, IndexError) as error:
            parser.error(f"{name}: {error}")
        if source != result:
            changes[path] = result
            print(name)
    if args.check:
        return int(bool(changes))
    for path, result in changes.items():
        with tempfile.NamedTemporaryFile("w", dir=path.parent, delete=False) as out:
            temp = Path(out.name)
            out.write(result)
        temp.chmod(stat.S_IMODE(path.stat().st_mode))
        temp.replace(path)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

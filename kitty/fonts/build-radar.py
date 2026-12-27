"""Build Midnight Radar from radar-icons.svg with fontTools."""

from math import cos, pi, sin
from pathlib import Path
from xml.etree import ElementTree

from fontTools.fontBuilder import FontBuilder
from fontTools.pens.cu2quPen import Cu2QuPen
from fontTools.pens.transformPen import TransformPen
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.svgLib.path import parse_path


def glyph(path):
    pen = TTGlyphPen(None)
    # Each path uses local 100-unit coordinates. Center it on JetBrains Mono's cap height.
    parse_path(path, TransformPen(Cu2QuPen(pen, 0.5), (10, 0, 0, -10, 0, 860)))
    return pen.glyph()


source = Path(__file__).with_name("radar-icons.svg")
paths = {p.attrib["id"]: p.attrib["d"] for p in ElementTree.parse(source).getroot()}
glyphs = {".notdef": TTGlyphPen(None).glyph(), "space": TTGlyphPen(None).glyph()}
cmap = {32: "space"}
for code, name in enumerate(("radar", "awaiting", "done", "idle", "sessions", "search", "folder"), 0xF5000):
    glyphs[name] = glyph(paths[name])
    cmap[code] = name

# Fill from twelve o'clock in eighths. Keep the same rim in every frame.
for step in range(1, 9):
    angle = step * pi / 4
    x, y = 50 + 25 * sin(angle), 50 - 25 * cos(angle)
    sector = f"M50 50 V25 A25 25 0 {int(step > 4)} 1 {x} {y} Z"
    if step == 8:
        sector = "M50 25 A25 25 0 1 1 50 75 A25 25 0 1 1 50 25 Z"
    name = f"working{step}"
    glyphs[name] = glyph(paths["working"] + sector)
    cmap[0xF5007 + step] = name

font = FontBuilder(1000, isTTF=True)
font.setupGlyphOrder(list(glyphs))
font.setupCharacterMap(cmap)
font.setupGlyf(glyphs)
font.setupHorizontalMetrics({name: (1000, getattr(g, "xMin", 0)) for name, g in glyphs.items()})
font.setupHorizontalHeader(ascent=1020, descent=-300)
font.setupNameTable({
    "familyName": "Midnight Radar",
    "styleName": "Regular",
    "fullName": "Midnight Radar Regular",
    "psName": "MidnightRadar-Regular",
})
font.setupOS2(sTypoAscender=1020, sTypoDescender=-300, usWinAscent=1020, usWinDescent=300)
font.font["OS/2"].panose.bProportion = 9
font.setupPost(isFixedPitch=1)
font.font.recalcTimestamp = False
font.font["head"].created = font.font["head"].modified = 3860179200
font.save(source.with_name("MidnightRadar.ttf"))

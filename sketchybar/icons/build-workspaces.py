"""Build the private SketchyBar font from workspace-icons.svg with fontTools."""

from pathlib import Path
from xml.etree import ElementTree

from fontTools.fontBuilder import FontBuilder
from fontTools.pens.cu2quPen import Cu2QuPen
from fontTools.pens.transformPen import TransformPen
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.svgLib.path import parse_path


def glyph(path):
    pen = TTGlyphPen(None)
    # Map the 100-unit SVG tile to a 1000-unit em with an 800-unit baseline.
    outline = TransformPen(Cu2QuPen(pen, 0.5), (10, 0, 0, -10, 0, 800))
    parse_path(path.attrib["d"], outline)
    return pen.glyph()


source = Path(__file__).with_name("workspace-icons.svg")
glyphs = {".notdef": TTGlyphPen(None).glyph()}
cmap = {}
for tile in ElementTree.parse(source).getroot():
    base, detail, *accents = tile
    key = tile.attrib["id"][0]
    layers = [(key.upper(), base), (key, detail)]
    layers.extend((path.attrib["data-glyph"], path) for path in accents)
    for letter, layer in layers:
        glyphs[letter] = glyph(layer)
        cmap[ord(letter)] = letter

font = FontBuilder(1000, isTTF=True)
font.setupGlyphOrder(list(glyphs))
font.setupCharacterMap(cmap)
font.setupGlyf(glyphs)
font.setupHorizontalMetrics({name: (1000, getattr(g, "xMin", 0)) for name, g in glyphs.items()})
font.setupHorizontalHeader(ascent=800, descent=-200)
font.setupNameTable({
    "familyName": "Midnight Symbols",
    "styleName": "Regular",
    "fullName": "Midnight Symbols Regular",
    "psName": "MidnightSymbols-Regular",
})
font.setupOS2(sTypoAscender=800, sTypoDescender=-200, usWinAscent=800, usWinDescent=200)
font.setupPost()
font.save(source.with_name("MidnightSymbols.ttf"))

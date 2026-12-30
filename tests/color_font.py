"""Rebuild the original layered test font with fontTools 4.62.1."""

from io import BytesIO
from pathlib import Path

from fontTools.fontBuilder import FontBuilder
from fontTools.pens.ttGlyphPen import TTGlyphPen


def fixture(axis=False):
    # The base has no contours. The two fixed colors surround a narrow
    # foreground stripe. No glyph outlines or palettes come from a system font.
    bounds = {".notdef": None, "space": None, "A": None, "left": (50, 400),
              "middle": (430, 570), "right": (600, 950)}
    if axis:
        bounds = {".notdef": None, "space": None, "A": (50, 350)}
    builder = FontBuilder(1000, isTTF=True)
    builder.setupGlyphOrder(list(bounds))
    builder.setupCharacterMap({32: "space", 65: "A"})
    glyphs = {}
    for name, pair in bounds.items():
        pen = TTGlyphPen(None)
        if pair:
            x, end = pair
            pen.moveTo((x, 0))
            pen.lineTo((x, 700))
            pen.lineTo((end, 700))
            pen.lineTo((end, 0))
            pen.closePath()
        glyphs[name] = pen.glyph()
    builder.setupGlyf(glyphs)
    builder.setupHorizontalMetrics({name: (1000, v[0] if v else 0) for name, v in bounds.items()})
    builder.setupHorizontalHeader(ascent=800, descent=-200)
    builder.setupNameTable({
        "familyName": "Crowser Layers", "styleName": "Regular",
        "uniqueFontIdentifier": "Crowser-Layers-1", "fullName": "Crowser Layers",
        "psName": "CrowserLayers-Regular", "version": "Version 1.0",
    })
    builder.setupOS2(sTypoAscender=800, sTypoDescender=-200, usWinAscent=800, usWinDescent=200)
    builder.setupPost()
    if axis:
        from fontTools.ttLib.tables.TupleVariation import TupleVariation
        builder.setupFvar([("WIDE", 0, 0, 1, "Ink width")], [])
        # Change the right edge only. Leave the four phantom points
        # unchanged so every instance has exactly the same advance.
        delta = [(0, 0), (0, 0), (500, 0), (500, 0)] + [(0, 0)] * 4
        builder.setupGvar({"A": [TupleVariation({"WIDE": (0, 1, 1)}, delta)]})
    else:
        builder.setupCOLR({"A": [("left", 0), ("right", 1), ("middle", 65535)]}, version=0)
        builder.setupCPAL([
            [(1, 0, 0, 1), (0, 0, 1, 1)],
            [(1, 1, 0, 1), (0, 1, 1, 1)],
            [(1, 0, 1, 1), (0, 1, 0, 1)],
        ], paletteTypes=[0, 1, 2])
    builder.font.recalcTimestamp = False
    builder.font["head"].created = builder.font["head"].modified = 3786912000
    result = BytesIO()
    builder.save(result)
    return result.getvalue()


if __name__ == "__main__":
    Path(__file__).with_name("color-layers.ttf").write_bytes(fixture())
    Path(__file__).with_name("glyph-axis.ttf").write_bytes(fixture(axis=True))

"""Rebuild the original fullwidth punctuation font fixture with fontTools 4.62.1."""

from io import BytesIO
from pathlib import Path

from fontTools.feaLib.builder import addOpenTypeFeaturesFromString
from fontTools.fontBuilder import FontBuilder
from fontTools.pens.ttGlyphPen import TTGlyphPen


def fixture():
    # At 100 px the glyph advances are one tenth of the values below.
    widths = {
        ".notdef": 500, "space": 250, "square": 1000, "left": 1000,
        "right": 1000, "dot": 1000, "stop": 1000, "colon": 1000,
        "narrow": 500, "astral": 1000,
    }
    fb = FontBuilder(1000, isTTF=True)
    fb.setupGlyphOrder(list(widths))
    fb.setupCharacterMap({
        32: "space", 0x56FD: "square", 0xFF08: "left", 0xFF09: "right",
        0x30FB: "dot", 0x3002: "stop", 0xFF1A: "colon", 40: "narrow",
        0x20000: "astral",
    })
    glyphs = {}
    for name, width in widths.items():
        pen = TTGlyphPen(None)
        if name not in (".notdef", "space"):
            pen.moveTo((0, 0))
            pen.lineTo((0, 700))
            pen.lineTo((width - 80, 700))
            pen.lineTo((width - 80, 0))
            pen.closePath()
        glyphs[name] = pen.glyph()
    fb.setupGlyf(glyphs)
    fb.setupHorizontalMetrics({name: (width, 0) for name, width in widths.items()})
    fb.setupHorizontalHeader(ascent=800, descent=-200)
    fb.setupNameTable({
        "familyName": "Crowser Spacing", "styleName": "Regular",
        "uniqueFontIdentifier": "Crowser-Spacing-1", "fullName": "Crowser Spacing",
        "psName": "CrowserSpacing-Regular", "version": "Version 1.0",
    })
    fb.setupOS2(sTypoAscender=800, sTypoDescender=-200, usWinAscent=800, usWinDescent=200)
    fb.setupPost()
    addOpenTypeFeaturesFromString(fb.font, """
        languagesystem DFLT dflt;
        languagesystem hani dflt;
        feature halt {
          pos left <-500 0 -500 0>;
          pos right -500;
          pos dot <-250 0 -500 0>;
          pos stop -500;
          pos colon -500;
        } halt;
    """)
    fb.font.recalcTimestamp = False
    fb.font["head"].created = fb.font["head"].modified = 3786912000
    result = BytesIO()
    fb.save(result)
    return result.getvalue()


if __name__ == "__main__":
    Path(__file__).with_name("punctuation.ttf").write_bytes(fixture())

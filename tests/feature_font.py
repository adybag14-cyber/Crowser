"""Rebuild the original metrics-only font fixture with fontTools 4.62.1."""

from io import BytesIO
from pathlib import Path

from fontTools.feaLib.builder import addOpenTypeFeaturesFromString
from fontTools.fontBuilder import FontBuilder
from fontTools.pens.ttGlyphPen import TTGlyphPen


def fixture():
    # At 100 px the glyph advances are one tenth of the values below.
    widths = {
        ".notdef": 500, "space": 250, "A": 500, "V": 500, "f": 500, "i": 500,
        "fi": 700, "zero": 400, "zero.tab": 600, "zero.slashed": 800,
        "a": 500, "a.sc": 650,
    }
    fb = FontBuilder(1000, isTTF=True)
    fb.setupGlyphOrder(list(widths))
    fb.setupCharacterMap({
        32: "space", 48: "zero", 65: "A", 86: "V", 97: "a", 102: "f", 105: "i"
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
        "familyName": "Crowser Metrics", "styleName": "Regular",
        "uniqueFontIdentifier": "Crowser-Metrics-1", "fullName": "Crowser Metrics",
        "psName": "CrowserMetrics-Regular", "version": "Version 1.0",
    })
    fb.setupOS2(sTypoAscender=800, sTypoDescender=-200, usWinAscent=800, usWinDescent=200)
    fb.setupPost()
    addOpenTypeFeaturesFromString(fb.font, """
        languagesystem DFLT dflt;
        languagesystem latn dflt;
        feature kern { pos A V -200; } kern;
        feature liga { sub f i by fi; } liga;
        feature tnum { sub zero by zero.tab; } tnum;
        feature zero { sub zero by zero.slashed; } zero;
        feature smcp { sub a by a.sc; } smcp;
    """)
    fb.font.recalcTimestamp = False
    fb.font["head"].created = fb.font["head"].modified = 3786912000
    result = BytesIO()
    fb.save(result)
    return result.getvalue()


if __name__ == "__main__":
    Path(__file__).with_name("feature-metrics.ttf").write_bytes(fixture())

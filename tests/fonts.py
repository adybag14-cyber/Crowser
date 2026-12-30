"""Check page-local font selection in actual pixels. Uses the pinned WPT checkout."""
import argparse
from pathlib import Path
import io
import shutil
import sys
import subprocess
import tempfile

from PIL import Image, ImageChops


def main():
    p = argparse.ArgumentParser()
    p.add_argument("binary", type=Path)
    p.add_argument("wpt", type=Path)
    p.add_argument("--require-han", action="store_true",
                   help="Require a usable installed or configured Chinese face")
    args = p.parse_args()
    source = args.wpt
    with tempfile.TemporaryDirectory() as directory:
        folder = Path(directory)
        for filename in ("fonts/Ahem.ttf", "fonts/pass.woff", "css/WOFF2/support/valid-001.woff2"):
            shutil.copyfile(source / filename, folder / Path(filename).name)
        page = folder / "index.html"
        def render(resource, text, *options):
            page.write_text(f"""<!doctype html><meta charset=utf-8><style>
                @font-face {{font-family: 'Custom Face'; src: url('{resource}')}}
                body {{margin:0; color:black; background:white; font: 40px/40px 'Custom Face',serif}}
                </style>{text}""", encoding="utf8")
            png = subprocess.check_output([args.binary, "screenshot", page.as_uri(),
                    "--viewport", "320x96", *options], timeout=12)
            return Image.open(io.BytesIO(png)).convert("RGB")
        # Ahem has no Han coverage. Verify a page-local collection, a
        # blocked web font and the shared renderer with real pixel data.
        system = Path("/System/Library/Fonts")
        if args.require_han or (sys.platform == "darwin" and any(
            (system / name).is_file() for name in
            ("Hiragino Sans GB.ttc", "STHeiti Light.ttc", "PingFang.ttc")
        )):
            for flags in ((), ("--block", "font")):
                for source_name in ("Ahem.ttf", "missing.ttf"):
                    glyphs = [render(source_name, ch, *flags) for ch in "中文"]
                    assert all(ImageChops.invert(im).getbbox() for im in glyphs)
                    assert ImageChops.difference(*glyphs).getbbox(), (source_name, flags)
            print("Distinct Han glyphs with page fonts loaded, missing and blocked")

        block = render("Ahem.ttf", "XX")
        ink = ImageChops.invert(block).getbbox()
        print("Ahem ink bounds", ink)
        assert ink == (0, 0, 80, 40), ink
        metric = render("Ahem.ttf", '<div style="height:10px;width:3ch;background:black"></div>')
        assert ImageChops.invert(metric).getbbox() == (0, 0, 120, 10), ImageChops.invert(metric).getbbox()
        indented = render("Ahem.ttf", '<div style="text-indent:1ch">XX</div>')
        assert ImageChops.invert(indented).getbbox() == (40, 0, 120, 40), ImageChops.invert(indented).getbbox()
        print("Document-based ch units and text indentation passed")
        preserve = render("Ahem.ttf", '<div style="width:4ch;white-space:break-spaces"> XX  XX</div>')
        expected = render("Ahem.ttf", '<div style="width:4ch;white-space:pre"> XX <br> XX</div>')
        assert preserve.tobytes() == expected.tobytes(), "Preserved space should wrap to the next line"
        hanging = render("Ahem.ttf", '<div style="width:2ch;white-space:pre-wrap">XX       X</div>')
        assert hanging.tobytes() == render("Ahem.ttf", "XX<br>X").tobytes(), "Trailing spaces should hang"
        print("Preserved and hanging whitespace passed")
        # A right-aligned final line starts halfway across this 4em box.
        # The next inline box belongs at its logical end. Converting its
        # visual position twice would move it out of the containing block.
        for flow, bounds in [("horizontal-tb", (20,20,40,40)),
                             ("vertical-lr", (20,20,40,40)),
                             ("vertical-rl", (40,20,60,40))]:
            fig=render("Ahem.ttf", f"""<div style="position:relative;direction:rtl;
                writing-mode:{flow};font-size:20px;line-height:20px;width:80px;
                height:80px;color:transparent">1 2 34<span
                style="position:absolute;color:black">X</span></div>""")
            observed=ImageChops.invert(fig).getbbox()
            assert observed==bounds,(flow,observed)
        print("RTL inline static positions use the last line in all three writing modes")
        styles = folder / "sheets"
        styles.mkdir()
        (styles / "face.css").write_text("""@import "cycle.css";
            @font-face { font-family: 'Custom Face'; src: url('../Ahem.ttf') }
            body { margin:0; font:40px/40px 'Custom Face',serif }""")
        (styles / "cycle.css").write_text('@import url(face.css);')
        page.write_text("""<!doctype html><style><![CDATA[@import url("sheets/face.css") screen;]]></style>XX""")
        png = subprocess.check_output([args.binary, "screenshot", page.as_uri(),
                                       "--viewport", "320x96"], timeout=12)
        assert Image.open(io.BytesIO(png)).convert("RGB").tobytes() == block.tobytes()
        for name in ("Ahem.ttf", "pass.woff", "valid-001.woff2"):
            active = render(name, "P")
            off = render(name, "P", "--block", "font")
            missing = render("missing.ttf", "P")
            assert off.tobytes() == missing.tobytes(), name
            assert active.tobytes() != off.tobytes(), name
            print(name, "passed with fallback and blocking")
        assert render("Ahem.ttf", "XX").tobytes() == block.tobytes()


if __name__ == "__main__":
    main()

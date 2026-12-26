"""Check page-local font selection in actual pixels. Uses the pinned WPT checkout."""
import argparse
from pathlib import Path
import io
import shutil
import subprocess
import tempfile

from PIL import Image, ImageChops


def main():
    p = argparse.ArgumentParser()
    p.add_argument("binary", type=Path)
    p.add_argument("wpt", type=Path)
    args = p.parse_args()
    source = args.wpt
    with tempfile.TemporaryDirectory() as directory:
        folder = Path(directory)
        for filename in ("fonts/Ahem.ttf", "fonts/pass.woff", "css/WOFF2/support/valid-001.woff2"):
            shutil.copyfile(source / filename, folder / Path(filename).name)
        page = folder / "index.html"
        def render(resource, text, *options):
            page.write_text(f"""<!doctype html><style>
                @font-face {{font-family: 'Custom Face'; src: url('{resource}')}}
                body {{margin:0; color:black; background:white; font: 40px/40px 'Custom Face',serif}}
                </style>{text}""")
            png = subprocess.check_output([args.binary, "screenshot", page.as_uri(),
                    "--viewport", "320x96", *options], timeout=12)
            return Image.open(io.BytesIO(png)).convert("RGB")
        block = render("Ahem.ttf", "XX")
        ink = ImageChops.invert(block).getbbox()
        print("Ahem ink bounds", ink)
        assert ink == (0, 0, 80, 40), ink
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

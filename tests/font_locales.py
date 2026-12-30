"""Render all distinct primary exemplar letters and sample each CLDR locale.

This is a glyph-coverage diagnostic. Shaping, translation, shaping of
multi-character exemplars and linguistic correctness need separate tests.
Use a pinned cldr-misc-full/main tree and UnicodeData.txt + Scripts.txt.
"""
import argparse
import csv
import gzip
import hashlib
import html
import io
import json
import re
import subprocess
from xml.etree import ElementTree
from zipfile import ZipFile
from collections import defaultdict
from pathlib import Path
from tempfile import TemporaryDirectory

from PIL import Image, ImageChops

CELL, COLS, ROWS = 48, 24, 20
CONTROLS = ["\u0378", "\ufffd"]
UCD = {
    "UnicodeData.txt": "2e1efc1dcb59c575eedf5ccae60f95229f706ee6d031835247d843c11d96470c",
    "Scripts.txt": "9f5e50d3abaee7d6ce09480f325c706f485ae3240912527e651954d2d6b035bf",
}


def digest(path):
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def ranges(path):
    for line in path.read_text(encoding="utf8").splitlines():
        value = line.split("#")[0].strip()
        if not value:
            continue
        interval, script = value.split(";")
        ends = interval.strip().split("..")
        yield int(ends[0], 16), int(ends[-1], 16), script.strip()


def letters(path):
    chars = set()
    start = None
    for line in path.read_text(encoding="utf8").splitlines():
        code, name, category = line.split(";")[:3]
        if category[0] != "L":
            continue
        scalar = int(code, 16)
        if name.endswith(", First>"):
            start = scalar
        elif name.endswith(", Last>"):
            assert start is not None
            chars.update(range(start, scalar + 1))
            start = None
        else:
            chars.add(scalar)
    assert start is None
    return chars


def primary(value, alphabet):
    # CLDR 49.1's main exemplar sets enumerate their members explicitly.
    # Count component letters of a string only once. Fail on unhandled
    # UnicodeSet operations instead of silently inventing characters.
    assert value.startswith("[") and value.endswith("]"), value[:60]
    s = value[1:-1].replace(r"\-", "").replace(r"\:", "")
    s = re.sub(r"\\u([0-9a-fA-F]{4})", lambda m: chr(int(m[1], 16)), s)
    assert not any(c in s for c in "\\[]^-&"), s[:64]
    return sorted(set(c for c in s if ord(c) in alphabet))


def inventory(cldr, ucd, delta=None):
    for name, checksum in UCD.items():
        assert digest(ucd / name) == checksum, name
    alphabet = letters(ucd / "UnicodeData.txt")
    inputs = hashlib.sha256()
    locales = {}
    languages = {}
    scripts = {}
    for lo, hi, script in ranges(ucd / "Scripts.txt"):
        scripts.update((chr(cp), script) for cp in range(lo, hi + 1) if cp in alphabet)
    for file in sorted(cldr.glob("*/characters.json")):
        locale = file.parent.name
        assert re.fullmatch("[A-Za-z0-9-]+", locale)
        inputs.update(locale.encode() + b"\0" + file.read_bytes())
        item = json.loads(file.read_bytes())["main"][locale]
        languages[locale] = item["identity"]["language"]
        locales[locale] = primary(item["characters"]["exemplarCharacters"], alphabet)
    if not locales:
        raise ValueError("No CLDR characters.json files")
    # The release delta also contains low-coverage locales. Include
    # explicit additional primary sets, never inferred parent languages.
    added = 0
    if delta:
        assert digest(delta) == "431005849467937da777c8ee70009a8d45042fcd5a25e9e5b432b50d081d8c67"
        with ZipFile(delta) as z:
            for key in sorted(z.namelist()):
                if not re.fullmatch(r"common/main/[A-Za-z0-9_-]+\.xml",key):
                    continue
                tag=Path(key).stem.replace("_","-")
                if tag in locales:
                    continue
                data=z.read(key)
                root=ElementTree.fromstring(data)
                item=next((e for e in root.findall("characters/exemplarCharacters")
                           if not e.get("type") and not e.get("alt")),None)
                if item is None or not item.text or "↑" in item.text:
                    continue
                locales[tag]=primary(item.text,alphabet)
                languages[tag]=root.find("identity/language").get("type")
                inputs.update(key.encode()+b"\0"+data)
                added+=1
    return locales, languages, scripts, inputs.hexdigest(), added


def font_coverage(roots, letters):
    """Compare pixel misses with the actual cmaps of the available faces."""
    from fontTools.ttLib import TTFont
    wanted = set(map(ord, letters))
    covered, files, unreadable = set(), 0, 0
    for root in roots:
        if not root.is_dir():
            raise ValueError("Unavailable font directory: " + str(root))
        for path in sorted(root.rglob("*")):
            extension = path.suffix.lower()
            if extension not in (".otf", ".ttf", ".ttc", ".otc") or not path.is_file():
                continue
            collection = extension in (".ttc", ".otc")
            try:
                if collection:
                    with path.open("rb") as stream:
                        count = int.from_bytes(stream.read(12)[8:12], "big")
                    assert 0 < count <= 256
                else:
                    count = 1
                for i in range(count):
                    with TTFont(str(path), fontNumber=i, lazy=True) as font:
                        mapped = font.getBestCmap() or {}
                        covered.update(wanted.intersection(mapped))
                files += 1
            except Exception:
                unreadable += 1
    return set(map(chr, covered)), files, unreadable


def outline(im, index):
    y, x = divmod(index, COLS)
    left, top = x * CELL, y * CELL
    crop = im.crop((left, top, left + CELL, top + CELL))
    box = ImageChops.invert(crop).getbbox()
    if not box:
        return ""
    ink = crop.crop(box)
    return hashlib.sha256(bytes(ink.size) + ink.tobytes()).hexdigest()


def capture(binary, folder, batch, block):
    page = folder / "glyphs.html"
    values = [("und", c) for c in CONTROLS] + batch
    markup = ["<!doctype html><meta charset=utf-8><style>body{margin:0;background:white}",
              "span{position:absolute;display:block;overflow:hidden;color:black;",
              "font:28px/48px sans-serif;text-align:center;width:48px;height:48px}</style>"]
    for i, (tag, char) in enumerate(values):
        y, x = divmod(i, COLS)
        markup.append(f'<span lang="{tag}" style="left:{x*CELL}px;top:{y*CELL}px">'
                      f'{html.escape(char)}</span>')
    page.write_text("".join(markup), encoding="utf8")
    args = [str(binary), "screenshot", page.as_uri(), "--viewport", f"{COLS*CELL}x{ROWS*CELL}",
            "--timeout", "60000"]
    if block:
        args += ["--block", "font"]
    png = subprocess.check_output(args, timeout=75)
    im = Image.open(io.BytesIO(png)).convert("RGB")
    assert im.size == (COLS*CELL, ROWS*CELL), im.size
    controls = {outline(im, k) for k in range(len(CONTROLS))} | {""}
    return [("" if h in controls else h) for h in
            (outline(im, k) for k in range(len(CONTROLS),len(values)))]


def table(path, columns, rows):
    with path.open("x", encoding="utf8", newline="") as f:
        writer = csv.writer(f, lineterminator="\n")
        writer.writerow(columns)
        writer.writerows(rows)


def measure(args):
    locales, languages, classes, inputs, added = inventory(args.cldr, args.ucd, args.delta)
    unique = sorted(set().union(*locales.values()))
    if args.catalog:
        supported, files, unreadable = font_coverage(args.catalog, unique)
        print("Readable font files", files, "unreadable", unreadable, "mapped", len(supported), flush=True)
    else:
        supported, files, unreadable = set(), 0, 0
    # Run the complete repertoire once with no regional preference.
    # Separately test a spread of up to six letters under every lang tag.
    cases = [("und", c) for c in unique]
    selected = {}
    for locale, chars in locales.items():
        selected[locale] = sorted({chars[(len(chars)-1)*i//5] for i in range(6)}) if chars else []
        cases.extend((locale, c) for c in selected[locale])
    assert len(set(cases)) == len(cases)
    print("Locale records",len(locales),"letters",len(unique),"test cells",len(cases),flush=True)
    if args.inventory:
        return
    args.out.mkdir()
    results = {}
    step = COLS*ROWS-len(CONTROLS)
    with TemporaryDirectory() as temp:
        for offset in range(0,len(cases),step):
            batch=cases[offset:offset+step]
            observed=capture(args.binary,Path(temp),batch,args.block)
            assert len(observed)==len(batch)
            results.update(zip(batch,observed))
            if offset%(step*10)==0:
                print("Rendered",len(results),"of",len(cases),flush=True)
    assert len(results)==len(cases)
    hashes={c:results["und",c] for c in unique}
    visible={c for c,h in hashes.items() if h}
    by_script=defaultdict(set)
    for c in unique:
        by_script[classes[c]].add(c)
    rows=[]
    for tag, chars in locales.items():
        seen=[results[tag,c] for c in selected[tag]]
        count=len(set(seen)-{""})
        passed=bool(seen) and all(seen) and count>=min(2,len(seen))
        missing=[f"U+{ord(c):04X}" for c in chars if c not in visible]
        rows.append([tag,languages[tag],len(chars),len(chars)-len(missing),len(seen),sum(map(bool,seen)),count,
                     "distinct" if passed else "incomplete" if seen else "no letters"," ".join(missing)])
    table(args.out/"locales.csv",["locale","language","letters","global_ink","sampled","sample_ink",
          "distinct_shapes","sample_status","global_missing"],rows)
    table(args.out/"scripts.csv",["script","letters","ink","distinct_shapes","mapped"],
          ([s,len(cs),len(cs&visible),len({hashes[c] for c in cs if hashes[c]}),
            len(cs&supported) if files else ""] for s,cs in sorted(by_script.items())))
    records=[[tag,f"U+{ord(c):04X}",classes[c],h,c in supported if files else None]for (tag,c),h in results.items()]
    with (args.out/"cells.json.gz").open("xb") as f:
        f.write(gzip.compress(json.dumps(records,separators=(",",":")).encode(),mtime=0))
    summary={
        "binary":digest(args.binary),"driver":digest(Path(__file__)),"inputs":inputs,"ucd":UCD,
        "block":args.block,"additional_locales":added,"locales":len(rows),"languages":len(set(languages.values())-{"root"}),
        "locales_with_letters":sum(bool(v) for v in locales.values()),
        "distinct_samples":sum(r[7]=="distinct" for r in rows),
        "complete_alphabets":sum(bool(v) and all(c in visible for c in v) for v in locales.values()),
        "letters":len(unique),"ink":len(visible),"scripts":len(by_script),
        "scripts_with_ink":sum(bool(cs&visible) for cs in by_script.values()),
        "scripts_complete":sum(cs<=visible for cs in by_script.values()),
        "mapped":len(supported) if files else None,
        "unmapped_missing":len(set(unique)-visible-supported) if files else None,
        "mapped_missing":len(supported-visible) if files else None,
        "readable_font_files":files,"unreadable_font_files":unreadable,
    }
    (args.out/"summary.json").write_text(json.dumps(summary,sort_keys=True,indent=2)+"\n",encoding="utf8")
    print({k:v for k,v in summary.items() if isinstance(v,int)})


if __name__=="__main__":
    p=argparse.ArgumentParser()
    p.add_argument("binary",type=lambda v:Path(v).resolve())
    p.add_argument("cldr",type=Path)
    p.add_argument("ucd",type=Path)
    p.add_argument("out",type=Path)
    p.add_argument("--delta",type=Path,help="Optional CLDR 49 exemplars delta ZIP")
    p.add_argument("--block",action="store_true")
    p.add_argument("--catalog",type=Path,action="append")
    p.add_argument("--inventory",action="store_true")
    measure(p.parse_args())

"""Probe every Unicode script containing assigned letters, independent of CLDR."""
import argparse
import json
from collections import defaultdict
from pathlib import Path
from tempfile import TemporaryDirectory

from font_locales import UCD, capture, digest, font_coverage, letters, ranges, table


def main():
    p = argparse.ArgumentParser()
    p.add_argument("binary", type=lambda v: Path(v).resolve())
    p.add_argument("ucd", type=Path)
    p.add_argument("out", type=Path)
    p.add_argument("--catalog", action="append", type=Path, required=True)
    args = p.parse_args()
    for name, checksum in UCD.items():
        assert digest(args.ucd / name) == checksum
    alphabet = letters(args.ucd / "UnicodeData.txt")
    scripts = defaultdict(list)
    for start, end, script in ranges(args.ucd / "Scripts.txt"):
        scripts[script].extend(chr(c) for c in range(start, end+1) if c in alphabet)
    scripts = {k: sorted(v) for k, v in scripts.items() if v}
    assert sum(map(len, scripts.values())) == len(alphabet)
    mapped, files, unreadable = font_coverage(args.catalog, map(chr, alphabet))
    print("Catalog", files, "readable,", unreadable, "unreadable,", len(mapped),
          "mappings for", len(alphabet), "letters", flush=True)
    # Sample at most six supported and six unsupported letters in each
    # script. Keep the two populations identifiable in the output.
    probes = {}
    for name, repertoire in scripts.items():
        sample = set()
        for supported in (True, False):
            group = [c for c in repertoire if (c in mapped) == supported]
            if group:
                sample.update(group[(len(group)-1)*i//5] for i in range(6))
        probes[name] = sorted(sample)
    chars = sorted(set().union(*probes.values()))
    output = {}
    with TemporaryDirectory() as temp:
        # Keep misses per document bounded so slow fallback is visible.
        for i in range(0, len(chars), 96):
            batch = [("und", ch) for ch in chars[i:i+96]]
            on = capture(args.binary, Path(temp), batch, False)
            off = capture(args.binary, Path(temp), batch, True)
            assert on == off, ("changed with --block font", i)
            output.update((ch, h) for (_, ch), h in zip(batch, on))
            print("Checked", len(output), "of", len(chars), flush=True)
    assert len(output) == len(chars)
    args.out.mkdir()
    rows = []
    for name, glyphs in sorted(scripts.items()):
        group = probes[name]
        samples = sum(c in mapped for c in group)
        rows.append([name, len(glyphs), sum(c in mapped for c in glyphs), len(group), samples,
                     sum(bool(output[c]) for c in group), len({output[c] for c in group if output[c]}),
                     sum(c in mapped and not output[c] for c in group),
                     sum(c not in mapped and bool(output[c]) for c in group)])
    table(args.out/"scripts.csv",
          ["script", "assigned_letters", "mapped", "samples", "mapped_samples", "ink",
           "shapes", "mapped_without_ink", "ink_without_direct_mapping"], rows)
    table(args.out/"samples.csv", ["script","codepoint","mapped","shape_sha256"],
          ([s, f"U+{ord(c):04X}", c in mapped, output[c]] for s in sorted(probes) for c in probes[s]))
    totals = dict(scripts=len(rows), assigned=len(alphabet), mapped=len(mapped), fonts=files,
                  unreadable=unreadable, samples=len(chars), ink=sum(r[5] for r in rows),
                  scripts_with_fonts=sum(r[2]>0 for r in rows),
                  scripts_with_ink=sum(r[5]>0 for r in rows),
                  mapped_without_ink=sum(r[7] for r in rows),
                  indirect=sum(r[8] for r in rows), mapped_samples=sum(r[4] for r in rows))
    print(totals)
    totals.update(binary=digest(args.binary), driver=digest(Path(__file__)),
                  helper=digest(Path(__file__).with_name("font_locales.py")), ucd=UCD)
    (args.out/"summary.json").write_text(json.dumps(totals, indent=2, sort_keys=True)+"\n",encoding="utf8")


if __name__ == "__main__":
    main()

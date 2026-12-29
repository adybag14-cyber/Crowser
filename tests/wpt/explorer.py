"""Generate an offline, searchable comparison from the published WPT evidence."""
import argparse
import base64
import csv
import gzip
import io
import json
from pathlib import Path

from compare import LABELS, ROOT, read
from progress import validate_controls
from recheck import FIELDS, count_cases

TEMPLATE = Path(__file__).with_name("explorer.html")
MARK = "@@WPT_RESULTS@@"
STATES = ("pass", "pass-blank", "fail", "timeout", "error")


def inventory(version, previous):
    trial = read(version)
    prior = read(previous)
    baseline = read("blood-0.1.1")
    validate_controls(prior, trial)
    validate_controls(baseline, trial)
    with gzip.open(ROOT / version / "recheck.csv.gz", "rt", encoding="utf8", newline="") as f:
        reader = csv.DictReader(f)
        if reader.fieldnames != FIELDS:
            raise ValueError("Incorrect control columns")
        cases = list(reader)
    count_cases(cases, trial[1], baseline[1])
    data, now = trial
    kinds = list(LABELS)
    rows = []
    for r in cases:
        key = r["kind"], r["id"]
        old = prior[1][key]
        status = [r["crowser"], old["crowser"], r["blood"], r["chromium"],
                  r["blood_fixed"], r["chromium_fixed"]]
        counts = []
        if key[0] == "testharness":
            for case, field in [(now[key], "crowser"), (old, "crowser"),
                                (r, "blood"), (r, "chromium"),
                                (baseline[1][key], "blood"), (now[key], "chromium")]:
                total = case[field + "_total"]
                passed = case[field + "_passed"]
                counts.append(f"{passed}/{total}" if total and passed else "")
        rows.append([kinds.index(key[0]), key[1], *map(STATES.index, status), *counts])
    rows.sort(key=lambda row: (row[0], row[1]))
    return {"version": version, "previous": previous, "revision": data["revision"],
            "chrome": data["chromium"], "binary": data["crowser_sha256"],
            "states": STATES, "rows": rows}


def generate(data, path, check):
    template = TEMPLATE.read_text(encoding="utf8")
    before, after = template.split(MARK)
    payload = json.dumps(data, ensure_ascii=False, separators=(",", ":")).encode("utf8")
    if check:
        source = path.read_text(encoding="utf8")
        if not source.startswith(before) or not source.endswith(after):
            raise ValueError("The page does not match the template")
        # Compare the contents independently of the encoder's zlib version.
        encoded = source[len(before):-len(after)]
        if gzip.decompress(base64.b64decode(encoded, validate=True)) != payload:
            raise ValueError("The file inventory or results differ")
        return
    out = io.BytesIO()
    with gzip.GzipFile(fileobj=out, mode="wb", mtime=0) as compressed:
        compressed.write(payload)
    path.write_bytes(before.encode() + base64.b64encode(out.getvalue()) + after.encode())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--version", default="0.3.0")
    parser.add_argument("--previous", default="0.3.0-dev.135")
    parser.add_argument("--out", type=Path)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    data = inventory(args.version, args.previous)
    path = args.out or ROOT / args.version / "explore.html"
    generate(data, path, args.check)
    print(f"{len(data['rows']):,} files, {path.stat().st_size:,} bytes, {path.name}")


if __name__ == "__main__":
    main()

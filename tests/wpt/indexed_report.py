"""Compare full IndexedDB runs without changing the historical inventory."""
import argparse
import collections
import csv
import gzip
import hashlib
import io
import json
from pathlib import Path

from choose import PIN
from report import load, status

ROOT = Path(__file__).resolve().parents[2] / "bench" / "wpt"
DIGEST = "1163e7eb10372789711fbb2ffd59702c735990c1d313d0949ea359f57dd244d6"
BLOOD = "6cd83be6e387386ed6bb9106ce8cf79604e10cb27baed76771a5b1b610de897b"
CHROME = "7b719beae531fa7a2d17e07e7f3482052e0e35c4ef763eb5d5c0761a73cd4010"
ENGINES = ("Crowser", "Blood", "Chrome")


def sha(data):
    return hashlib.sha256(data).hexdigest()


def inventory(data):
    if sha(data) != DIGEST:
        raise ValueError("IndexedDB test list changed")
    doc = json.loads(data)
    expected = {r["id"]: r for r in doc["tests"]}
    if (doc["pin"] != PIN or len(expected) != 829 or len(doc["tests"]) != len(expected)
            or any(r["kind"] != "testharness" for r in expected.values())):
        raise ValueError("Unexpected WPT inventory")
    return expected


def export(args, path, meta):
    data = (args.lab / "js301" / "indexed-list.json").read_bytes()
    ids = inventory(data)
    names = [args.binary, "blood-browser", "chrome-headless-shell-linux64/chrome-headless-shell"]
    inputs = (meta["crowser_sha256"], BLOOD, CHROME)
    rows = {key: {"id": key} for key in sorted(ids)}
    for engine, binary, digest, name in zip(ENGINES, names, inputs, args.runs):
        if sha((args.lab / binary).read_bytes()) != digest:
            raise ValueError(f"Wrong executable for {engine}")
        for key, row in load(args.lab / "results" / (name + ".jsonl"), ids).items():
            rows[key].update({engine: status(row), engine+"_passed": row.get("passed", ""),
                              engine+"_total": row.get("total", ""), engine+"_ms": row["ms"]})
    buf = io.StringIO()
    writer = csv.DictWriter(buf, fieldnames=list(next(iter(rows.values()))), lineterminator="\n")
    writer.writeheader()
    writer.writerows(rows.values())
    path.mkdir(parents=True, exist_ok=True)
    (path / "ids.json.gz").write_bytes(gzip.compress(data, mtime=0))
    (path / "per-file.csv.gz").write_bytes(gzip.compress(buf.getvalue().encode(), mtime=0))


def read(path):
    ids = inventory(gzip.decompress((path / "ids.json.gz").read_bytes()))
    with gzip.open(path / "per-file.csv.gz", "rt", encoding="utf-8", newline="") as stream:
        rows = list(csv.DictReader(stream))
    if [r["id"] for r in rows] != sorted(ids):
        raise ValueError("Wrong, duplicate or missing IndexedDB IDs")
    for row in rows:
        for engine in ENGINES:
            result = row[engine]
            passed, total = row[engine+"_passed"], row[engine+"_total"]
            if result not in {"pass", "fail", "timeout", "error"} or not float(row[engine+"_ms"]) >= 0:
                raise ValueError(row)
            if passed or total:
                if not 0 <= int(passed) <= int(total):
                    raise ValueError(row)
            if result == "pass" and (not total or int(total) == 0 or passed != total):
                raise ValueError(row)
    return rows


def report(rows, version, meta):
    lines = [
        f"# IndexedDB supplement for Crowser {version}", "",
        f"All {len(rows)} files were selected from [WPT {PIN[:8]}](https://github.com/web-platform-tests/wpt/tree/{PIN}/IndexedDB). "
        "This separate group contributes no files to the 50,743-file comparison. Each pass requires a completed harness with all subtests passing.", "",
        "| Browser | Passed | Failed | Timeout | Error |",
        "| --- | ---: | ---: | ---: | ---: |",
    ]
    passed = {}
    for engine in ENGINES:
        counts = collections.Counter(r[engine] for r in rows)
        passed[engine] = {r["id"] for r in rows if r[engine] == "pass"}
        lines.append(f"| {engine} | {counts['pass']} | {counts['fail']} | {counts['timeout']} | {counts['error']} |")
    lines.extend(["", "| Control | Both pass | Both pass with equal counts | Crowser only | Control only |",
                  "| --- | ---: | ---: | ---: | ---: |"])
    for engine in ENGINES[1:]:
        mine, theirs = passed["Crowser"], passed[engine]
        both = mine & theirs
        matching = sum(r["id"] in both and r["Crowser_total"] == r[engine+"_total"] for r in rows)
        lines.append(f"| {engine} | {len(both)} | {matching} | {len(mine-theirs)} | {len(theirs-mine)} |")
    lines += ["", "Equal subtest counts do not establish that every subtest had the same identity. "
              "The same Linux x64 harness ran the [selected IDs](ids.json.gz) separately in each browser. "
              "See [results by ID](per-file.csv.gz), [method](../../../../tests/wpt/README.md) and the [main comparison](../README.md).",
              "", "## Executable SHA-256", "",
              "- Crowser `"+meta["crowser_sha256"]+"`", "- Blood 0.1.1 `"+BLOOD+"`",
              "- Chrome "+meta["chromium"]+" `"+CHROME+"`", ""]
    return "\n".join(lines), passed


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--version", required=True)
    parser.add_argument("--lab", type=Path)
    parser.add_argument("--binary")
    parser.add_argument("--runs", nargs=3, metavar=("CROWSER", "BLOOD", "CHROME"))
    parser.add_argument("--check", action="store_true")
    parser.add_argument("--require-blood-lead", action="store_true")
    parser.add_argument("--require-parity", action="store_true")
    args = parser.parse_args()
    if not args.version.startswith("0.") or Path(args.version).name != args.version:
        parser.error("Expected a version name")
    base = ROOT / args.version
    path = base / "indexed-db"
    meta = json.loads((base / "summary.json").read_bytes())
    if meta["chromium_sha256"] != CHROME or meta["pin"] != PIN:
        raise ValueError("Browser or WPT revision mismatch")
    if not args.check:
        if not all((args.lab, args.binary, args.runs)):
            parser.error("Specify --lab, --binary and --runs to prepare results")
        export(args, path, meta)
    text, passed = report(read(path), args.version, meta)
    output = path / "README.md"
    if args.check:
        if output.read_text(encoding="utf-8") != text:
            raise ValueError("The IndexedDB report is stale")
    else:
        output.write_bytes(text.encode())
    print({name:len(ids) for name,ids in passed.items()})
    if args.require_blood_lead and len(passed["Crowser"]) <= len(passed["Blood"]):
        raise SystemExit("No Blood lead")
    if args.require_parity and (passed["Blood"] | passed["Chrome"]) - passed["Crowser"]:
        raise SystemExit("Some control passes are still missing")


if __name__ == "__main__":
    main()

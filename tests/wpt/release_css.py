"""Check the 32 CSS follow-up cases on the packaged Linux musl executable."""
import argparse
import csv
import hashlib
import io
import json
from pathlib import Path

from compare import ROOT
from lost import run_subset
from report import load, status

VERSION = "0.3.1"
CHECKS = ROOT / "0.3.1-dev.17-focused" / "results.csv"
DEST = ROOT / VERSION
PROOF = DEST / "portable-css.json"


def digest(file):
    return hashlib.sha256(file.read_bytes()).hexdigest()


def read_cases():
    with CHECKS.open(newline="", encoding="utf8") as stream:
        rows = list(csv.DictReader(stream))
    if len(rows) != 32 or len({r["id"] for r in rows}) != 32:
        raise ValueError("Expected 32 distinct CSS files")
    return {r["id"]: r for r in rows}


def measure(lab, binary, name, cases, meta):
    if (lab / "results" / (name + "-testharness.jsonl")).exists():
        raise ValueError("Use a fresh diagnostic name")
    run_subset(lab, binary, name, meta, {("testharness", key) for key in cases}, {})
    data = load(lab / "results" / (name + "-testharness.jsonl"),
                {key: {"kind": "testharness"} for key in cases})
    return {"version": VERSION, "binary_sha256": meta["crowser_sha256"],
            "selection_sha256": meta["selection_sha256"],
            "cases_sha256": digest(CHECKS), "rows": [data[k] for k in sorted(data)]}


def render(obj, cases, meta):
    if (obj["version"] != VERSION or obj["binary_sha256"] != meta["crowser_sha256"]
            or obj["selection_sha256"] != meta["selection_sha256"]
            or obj["cases_sha256"] != digest(CHECKS)):
        raise ValueError("Binary, full manifest or case list differs")
    records = {r["id"]: r for r in obj["rows"]}
    if len(records) != len(obj["rows"]) or records.keys() != cases.keys():
        raise ValueError("Expected exactly the original file IDs")
    out = io.StringIO(newline="")
    writer = csv.writer(out, lineterminator="\n")
    writer.writerow(["id", "dev.16_native", "dev.17_debug", "stable_musl", "passed", "total", "ms"])
    for key, row in sorted(records.items()):
        if type(row.get("pass")) is not bool or row["ms"] < 0:
            raise ValueError(f"Invalid result for {key}")
        if "error" not in row:
            if not 0 <= row["passed"] <= row["total"]:
                raise ValueError(f"Invalid subtest counts for {key}")
            success = row["status"] == 0 and row["total"] > 0 and row["passed"] == row["total"]
        else:
            success = False
        if success != row["pass"]:
            raise ValueError(f"Invalid verdict for {key}")
        writer.writerow([key, cases[key]["dev.16_native_full"], cases[key]["dev.17_debug_focused"],
                         status(row), row.get("passed", ""), row.get("total", ""), row["ms"]])
    return out.getvalue()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--lab", type=Path)
    parser.add_argument("--binary", default="cli-musl031")
    parser.add_argument("--name", default="stable031-css")
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    cases = read_cases()
    binary = json.loads((ROOT.parent / "js" / VERSION / "portable-linux-musl-x64.json").read_bytes())
    if (binary["version"], binary["arch"], binary["platform"]) != (VERSION, "x64", "linux"):
        raise ValueError("Expected the packaged x64 Linux browser")
    baseline = json.loads((ROOT / "0.3.1-dev.16" / "summary.json").read_bytes())
    meta = {"selection_sha256": baseline["selection_sha256"], "crowser_sha256": binary["sha256"]}
    if not args.check and not args.lab:
        parser.error("Supply the lab path or --check")
    obj = json.loads(PROOF.read_bytes()) if args.check else measure(
        args.lab.resolve(), args.binary, args.name, cases, meta)
    table = render(obj, cases, meta)
    path = DEST / "portable-css.csv"
    if args.check:
        if path.read_text(encoding="utf8") != table:
            raise SystemExit("CSS result table differs")
    else:
        DEST.mkdir(parents=True, exist_ok=True)
        PROOF.write_bytes((json.dumps(obj, indent=2) + "\n").encode())
        path.write_bytes(table.encode())
    hits = {r["id"] for r in obj["rows"] if r["pass"]}
    prior = {key for key, r in cases.items() if r["dev.17_debug_focused"] == "pass"}
    print(f"Passed {len(hits)}/32. Changes since dev.17 debug: +{len(hits-prior)}, -{len(prior-hits)}.")
    for name in sorted(hits ^ prior):
        print("+" if name in hits else "-", name)


if __name__ == "__main__":
    main()

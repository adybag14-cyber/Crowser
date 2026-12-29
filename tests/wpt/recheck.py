"""Report a complete fresh Blood and Chrome control beside the archived controls."""
import argparse
import collections
import csv
import gzip
import hashlib
import io
import json
from pathlib import Path

from compare import LABELS, ROOT, read
from progress import validate_controls
from report import load, status

SUFFIXES = {"testharness": "harness", "reftest": "ref", "crashtest": "crash"}
PASS = {"pass", "pass-blank"}
FIELDS = ["kind", "id", "crowser", "blood_fixed", "chromium_fixed"]
ENGINES = ("blood", "chromium")
for engine in ENGINES:
    FIELDS.extend([engine, engine + "_passed", engine + "_total", engine + "_ms"])
TOTALS = {"testharness": 21686, "reftest": 27375, "crashtest": 1682}


def digest(file):
    return hashlib.sha256(file.read_bytes()).hexdigest()


def lab_rows(args, current, reference):
    meta, trial = current
    baseline, archive = reference
    inputs = [("list.json", meta["selection_sha256"]),
              ("blood-browser", baseline["blood_sha256"]),
              ("chrome-headless-shell-linux64/chrome-headless-shell", meta["chromium_sha256"]),
              (args.binary, meta["crowser_sha256"])]
    for file, expected in inputs:
        if digest(args.lab / file) != expected:
            raise ValueError(f"Input hash mismatch for {file}")
    tests = json.loads((args.lab / "list.json").read_text(encoding="utf8"))["tests"]
    for kind, suffix in SUFFIXES.items():
        ids = {r["id"]: r for r in tests if r["kind"] == kind}
        if len(ids) != TOTALS[kind]:
            raise ValueError(f"Wrong selection size for {kind}")
        controls = {engine: load(args.lab / "results" / f"{prefix}-{suffix}.jsonl", ids)
                    for engine, prefix in zip(ENGINES, (args.blood, args.chrome))}
        for key in sorted(ids):
            test = (kind, key)
            row = [kind, key, trial[test]["crowser"], archive[test]["blood"], trial[test]["chromium"]]
            for engine in ENGINES:
                obj = controls[engine][key]
                row.extend([status(obj), obj.get("passed", ""), obj.get("total", ""), obj["ms"]])
            yield row


def encode(rows):
    text = io.StringIO()
    writer = csv.writer(text, lineterminator="\n")
    writer.writerow(FIELDS)
    writer.writerows(rows)
    buf = io.BytesIO()
    with gzip.GzipFile(fileobj=buf, mode="wb", mtime=0) as stream:
        stream.write(text.getvalue().encode("utf8"))
    return buf.getvalue()


def count_cases(rows, trial, archive):
    seen = set()
    summary = {kind: collections.Counter() for kind in LABELS}
    for row in rows:
        key = row["kind"], row["id"]
        if key in seen or key not in trial:
            raise ValueError(f"Duplicate or unrecognised row {key}")
        seen.add(key)
        if (row["crowser"] != trial[key]["crowser"] or row["blood_fixed"] != archive[key]["blood"]
                or row["chromium_fixed"] != trial[key]["chromium"]):
            raise ValueError(f"Archived outcome changed for {key}")
        counts = summary[row["kind"]]
        counts["files"] += 1
        passes = row["crowser"] in PASS
        counts["crowser"] += passes
        for engine in ENGINES:
            fresh = row[engine] in PASS
            fixed = row[engine + "_fixed"] in PASS
            if row[engine] not in PASS | {"error", "timeout", "fail"}:
                raise ValueError(f"Unknown status for {engine}, {key}")
            if not float(row[engine + "_ms"]) >= 0:
                raise ValueError(f"Invalid elapsed time for {engine}, {key}")
            if row["kind"] == "testharness":
                passed, total = (row[engine + suffix] for suffix in ("_passed", "_total"))
                if (passed != "") != (total != "") or (passed and not 0 <= int(passed) <= int(total)):
                    raise ValueError(f"Bad subtest counts for {engine}, {key}")
                if fresh and (not total or int(total) <= 0 or int(passed) != int(total)):
                    raise ValueError(f"Invalid functional pass for {engine}, {key}")
            counts[engine] += fresh
            counts[engine + "_fixed"] += fixed
            counts[engine + "_gained"] += fresh and not fixed
            counts[engine + "_lost"] += fixed and not fresh
            counts[engine + "_missed"] += fresh and not passes
            counts[engine + "_extra"] += passes and not fresh
            counts[engine + "_timeouts"] += row[engine] == "timeout"
            counts[engine + "_errors"] += row[engine] == "error"
    if seen != trial.keys():
        raise ValueError("Incomplete recheck inventory")
    return summary


def markdown(version, counts):
    out = [
        f"# Fresh browser controls for Crowser {version}", "",
        "This comparison pairs each Crowser file with fresh runs of both reference browsers. "
        "The [release report](README.md) uses the archived controls to keep historical comparisons consistent.",
        "",
        "| WPT group | Files | Crowser | Blood 0.1.1 | Chrome 151 | Crowser minus Blood | Crowser minus Chrome | Chrome passes missed |",
        "| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |",
    ]
    for kind, label in LABELS.items():
        x = counts[kind]
        out.append(f"| {label} | {x['files']:,} | {x['crowser']:,} | {x['blood']:,} | {x['chromium']:,} | "
                   f"{x['crowser']-x['blood']:+,} | {x['crowser']-x['chromium']:+,} | {x['chromium_missed']:,} |")
    out.extend(["", "## Change from the archived control runs", "",
                "| Browser | Group | Archived | Fresh | Gained | Lost | Fresh timeouts | Other errors |",
                "| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |"])
    for engine, name in [("blood", "Blood"), ("chromium", "Chrome")]:
        for kind, label in LABELS.items():
            x = counts[kind]
            out.append(f"| {name} | {label} | {x[engine+'_fixed']:,} | {x[engine]:,} | "
                       f"{x[engine+'_gained']:,} | {x[engine+'_lost']:,} | "
                       f"{x[engine+'_timeouts']:,} | {x[engine+'_errors']:,} |")
    out.extend(["", "## Method", "",
        "Every group uses the same file inventory, browser binaries, viewport, server certificates and deadlines "
        "as the archived control for that group. Each functional file needs a completed harness and all reported "
        "subtests passing. Crash checks measure completion within the budget. A timeout or a stopped process can fail one.",
        "",
        "The first Chrome crash run stopped after 876 rows with resource errors. It was kept for diagnosis. "
        "The complete rerun uses fresh browser processes in deterministic batches. A batch that loses its browser "
        "retains all recorded outcomes, including failures, and resumes with the unrun IDs. The complete run "
        "resumed after 1,536 crash checks and 20,159 visual references. No failed ID gets a replacement score. "
        "The [runner instructions](../../../tests/wpt/README.md) describe the order and batch sizes.",
        "",
        "A Chrome pass missed by Crowser is a file that passed in Chrome and failed in Crowser. Files where "
        "only Crowser passed do not reduce that count. Differences between reruns include timeout and scheduling variation.",
        "",
        "[All paired results (CSV, gzip)](recheck.csv.gz) · [Release summary with pinned hashes](summary.json)", ""])
    return "\n".join(out)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--lab", type=Path)
    parser.add_argument("--version", default="0.3.0")
    parser.add_argument("--binary", default="independent301")
    parser.add_argument("--chrome", default="fresh030chrome")
    parser.add_argument("--blood", default="full030blood")
    parser.add_argument("--check", action="store_true")
    parser.add_argument("--require-blood-lead", action="store_true")
    parser.add_argument("--require-parity", action="store_true")
    args = parser.parse_args()
    if not args.lab and not args.check:
        parser.error("Pass --lab to generate a report or --check to verify the published files")
    current = read(args.version)
    reference = read("blood-0.1.1")
    validate_controls(reference, current)
    out = ROOT / args.version
    csv_file = out / "recheck.csv.gz"
    md_file = out / "RECHECK.md"
    raw = (encode(lab_rows(args, current, reference)) if args.lab else csv_file.read_bytes())
    table = csv.DictReader(io.StringIO(gzip.decompress(raw).decode("utf8"), newline=""))
    if table.fieldnames != FIELDS:
        raise ValueError("Unexpected results schema")
    counts = count_cases(table, current[1], reference[1])
    text = markdown(args.version, counts)
    if args.check:
        if raw != csv_file.read_bytes() or text != md_file.read_text(encoding="utf8"):
            raise ValueError("Published results do not match the recheck")
    else:
        csv_file.write_bytes(raw)
        md_file.write_bytes(text.encode("utf8"))
    print(text.partition("## Method")[0])
    if args.require_blood_lead and any(counts[k]["crowser"] <= counts[k]["blood"]
                                       for k in ("testharness", "reftest")):
        raise SystemExit(1)
    if args.require_parity and any(x["chromium_missed"] for x in counts.values()):
        raise SystemExit(1)


if __name__ == "__main__":
    main()

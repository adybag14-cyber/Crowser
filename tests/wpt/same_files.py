"""Check reference coverage and changes on identical WPT files."""
import argparse
import csv
import gzip
from collections import Counter

from compare import LABELS, ROOT, read
from progress import validate_controls
from recheck import FIELDS, PASS, count_cases


def table(version, baseline):
    current = read(version)
    validate_controls(baseline, current)
    with gzip.open(ROOT / version / "recheck.csv.gz", "rt", encoding="utf-8", newline="") as f:
        data = csv.DictReader(f)
        if data.fieldnames != FIELDS:
            raise ValueError("Unexpected control schema")
        rows = list(data)
    count_cases(rows, current[1], baseline[1])
    return {(r["kind"], r["id"]): r for r in rows}


def compare(previous, current):
    if current.keys() != previous.keys():
        raise ValueError("The inventories differ")
    results = {}
    for (kind, path), row in current.items():
        old = previous[kind, path]
        mine, before = row["crowser"] in PASS, old["crowser"] in PASS
        controls = {}
        for key, name in [("blood", "Blood"), ("chromium", "Chrome")]:
            if row[key] != old[key]:
                raise ValueError(f"{name} control changed for {path}")
            controls[name] = row[key] in PASS
        controls["Either"] = any(controls.values())
        for ref, passed in controls.items():
            counts = results.setdefault((kind, ref), Counter())
            counts["control"] += passed
            counts["both"] += passed and mine
            counts["extra"] += mine and not passed
            counts["missing"] += passed and not mine
            counts["gained"] += passed and mine and not before
            counts["lost"] += passed and not mine and before
            counts["earlier"] += passed and not before
    return results


def render(version, previous, results):
    lines = [
        f"# Reference coverage in Crowser {version}", "",
        "A miss means that the reference passed a file and Crowser did not. "
        "The Either rows use the union of Blood and Chrome passes. A Crowser-only pass adds to the total score "
        "without closing a miss on another file.", "",
        f"Changes use [{previous}](../{previous}/RECHECK.md) and the same [control outcomes](RECHECK.md) "
        "on all 50,743 IDs. A recovery is a previous miss now passed. A loss is a previously shared pass now missed. "
        "Unchanged scores can include both.", "",
        "| Group | Reference | Reference passes | Shared passes | Crowser only | Prior misses | Recovered | Lost | Current misses |",
        "| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |",
    ]
    for kind, label in LABELS.items():
        for ref in ("Blood", "Chrome", "Either"):
            counts = results[kind, ref]
            if (counts["earlier"] - counts["gained"] + counts["lost"] != counts["missing"]
                    or counts["missing"] + counts["both"] != counts["control"]):
                raise ValueError(f"Inconsistent reference coverage for {kind} and {ref}")
            numbers = [counts[k] for k in ("control", "both", "extra", "earlier", "gained", "lost", "missing")]
            lines.append(f"| {label} | {ref} | " + " | ".join(f"{value:,}" for value in numbers) + " |")
    lines.extend(["", "Each browser runs separately. The report retains the full run's timeouts, errors and "
                  "plain white visual passes. Passing a file in two browsers does not prove that all subtests "
                  "were identical. A crash check only requires completion within the budget. "
                  "See [per-file outcomes](recheck.csv.gz) and [separate retries](REGRESSIONS.md).", ""])
    return "\n".join(lines)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--version", required=True)
    parser.add_argument("--previous", required=True)
    parser.add_argument("--check", action="store_true")
    parser.add_argument("--require-coverage", choices=["blood", "chrome", "either"])
    args = parser.parse_args()
    baseline = read("blood-0.1.1")
    results = compare(table(args.previous, baseline), table(args.version, baseline))
    text = render(args.version, args.previous, results)
    path = ROOT / args.version / "COVERAGE.md"
    if args.check:
        if path.read_text(encoding="utf-8") != text:
            raise ValueError("Published reference coverage is stale")
    else:
        path.write_bytes(text.encode())
    print(text)
    if args.require_coverage:
        target = args.require_coverage.title()
        missing = sum(results[k, target]["missing"] for k in LABELS)
        if missing:
            raise SystemExit(f"{target} reference coverage is incomplete by {missing:,} files")


if __name__ == "__main__":
    main()

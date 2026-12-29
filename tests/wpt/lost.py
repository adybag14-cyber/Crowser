"""Rerun every lost WPT file once, without updating either full-run score."""
import argparse
from collections import Counter
import csv
import hashlib
import io
import json
from pathlib import Path
import re
import subprocess
import tempfile

from compare import LABELS, ROOT, read
from progress import ok, validate_controls
from report import load, status

COLUMNS = ["kind", "id", "previous", "full", "repeat", "ms"]
STATES = {"pass", "pass-blank", "fail", "timeout", "error"}


def digest(file):
    return hashlib.sha256(file.read_bytes()).hexdigest()


def run_subset(lab, binary, name, full, keys, output):
    if not re.fullmatch(r"[A-Za-z0-9_-]+", binary) or not re.fullmatch(r"[A-Za-z0-9_-]+", name):
        raise ValueError("Expected a lab executable and unused diagnostic name")
    if digest(lab / binary) != full["crowser_sha256"]:
        raise ValueError("Different executable")
    if digest(lab / "list.json") != full["selection_sha256"]:
        raise ValueError("Different WPT manifest")
    manifest = json.loads((lab / "list.json").read_text(encoding="utf8"))
    selected = [r for r in manifest["tests"] if (r["kind"], r["id"]) in keys]
    if len(selected) != len(keys) or {(r["kind"], r["id"]) for r in selected} != keys:
        raise ValueError("Subset is missing files")
    # Run the unchanged driver from a separate directory. The full list,
    # result paths and executable are never overwritten or renamed.
    manifest["tests"] = selected
    with tempfile.TemporaryDirectory(prefix="regressions-", dir=lab) as tmp:
        folder = Path(tmp)
        for entry in ("suite", "aliases", "config.json", "hosts", "tlsclose", "results",
                      "node", "isolate.sh", "run.cjs", "png.mjs", binary):
            (folder / entry).symlink_to(lab / entry)
        (folder / "list.json").write_text(json.dumps(manifest), encoding="utf8")
        (folder / "list.json").chmod(0o644)
        folder.chmod(0o755)
        for kind in LABELS:
            records = {row["id"]: row for row in selected if row["kind"] == kind}
            if not records:
                continue
            label = name + "-" + kind
            raw = lab / "results" / (label + ".jsonl")
            if not raw.exists():
                subprocess.run(["./isolate.sh", binary, kind, label, "3"], cwd=folder, check=True)
            for key, row in load(raw, records).items():
                output[(kind, key)] = (status(row), row["ms"])


def summarize(args, keys, current, previous, results):
    if set(results) != keys:
        raise ValueError("Diagnostic has extra or missing rows")
    csv_text = io.StringIO()
    writer = csv.writer(csv_text, lineterminator="\n")
    writer.writerow(COLUMNS)
    summary = []
    for kind in LABELS:
        totals = Counter()
        for k in sorted(k for k in keys if k[0] == kind):
            again, ms = results[k]
            if again not in STATES or not 0 <= float(ms) < float("inf"):
                raise ValueError(f"Invalid diagnostic for {k}")
            old, full = previous[k]["crowser"], current[k]["crowser"]
            writer.writerow([*k, old, full, again, ms])
            totals["lost"] += 1
            totals["timeout"] += full == "timeout"
            totals["repeat_pass"] += again in ("pass", "pass-blank")
            totals["repeat_timeout"] += again == "timeout"
            totals["repeat_error"] += again == "error"
        summary.append(f"| {LABELS[kind]} | {totals['lost']:,} | {totals['timeout']:,} | "
                       f"{totals['repeat_pass']:,} | {totals['lost']-totals['repeat_pass']:,} | "
                       f"{totals['repeat_timeout']:,} | {totals['repeat_error']:,} |")
    text = [
        f"# Repeat of lost passes in {args.version}", "",
        f"Each file passed on [{args.previous}](../{args.previous}/README.md) and missed a pass in "
        f"the [{args.version} full run](README.md). The original scores are unchanged. "
        "A repeat pass signals a difference between runs. It does not establish the cause.", "",
        "| Group | Lost | Full run timeouts | Passed on repeat | Still failed | Repeat timeouts | Repeat errors |",
        "| --- | ---: | ---: | ---: | ---: | ---: | ---: |", *summary, "",
        "The repeat runs each nonempty group separately with three workers. It uses the same optimized "
        "executable, manifest entries, harness, server and per-file deadlines as the original run. "
        "The last two columns are subsets of the remaining failures.", "",
        "[Every lost file and both outcomes](lost.csv) · [Reproduction](../../../tests/wpt/README.md#repeating-lost-passes)", "",
    ]
    return csv_text.getvalue(), "\n".join(text)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--version", default="0.3.0")
    p.add_argument("--previous", default="0.3.0-dev.135")
    p.add_argument("--binary", default="independent301")
    p.add_argument("--name", default="losses301")
    how = p.add_mutually_exclusive_group(required=True)
    how.add_argument("--lab", type=Path)
    how.add_argument("--check", action="store_true")
    args = p.parse_args()
    full, now = read(args.version)
    prev, old = read(args.previous)
    validate_controls((prev, old), (full, now))
    keys = {k for k in now if ok(old[k]) and not ok(now[k])}
    folder = ROOT / args.version
    evidence = folder / "lost.csv"
    report = folder / "REGRESSIONS.md"
    results = {}
    if args.check:
        with evidence.open(encoding="utf8", newline="") as f:
            for r in csv.DictReader(f):
                k = r["kind"], r["id"]
                if k in results:
                    raise ValueError("Duplicate diagnostic ID")
                results[k] = (r["repeat"], r["ms"])
    else:
        run_subset(args.lab.resolve(), args.binary, args.name, full, keys, results)
    rows, text = summarize(args, keys, now, old, results)
    for dest, data in [(evidence, rows), (report, text)]:
        if args.check:
            if dest.read_text(encoding="utf8") != data:
                raise ValueError("Published diagnostic differs")
        else:
            dest.write_bytes(data.encode("utf8"))
    print(text)


if __name__ == "__main__":
    main()

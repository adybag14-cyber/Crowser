"""Verify a separate, one-worker run of the 0.3.4 functional and visual losses."""
import argparse
import csv
import gzip
from html import escape
import json
from pathlib import Path
import shlex

from dashboard_collect import complete, direct, validate_meta
from dashboard_explorer import load_report

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "bench" / "wpt" / "0.3.4"
GROUPS = ("testharness", "reftest")
PREFIXES = ("dom/nodes/NodeList-static-length-getter-tampered-",
            "encoding/encodeInto-tail-unmodified.any.")


def inventory(folder):
    with gzip.open(folder / "urls.csv.gz", "rt", encoding="utf8", newline="") as stream:
        return {(r["kind"], r["id"]): r["crowser_complete"] == "1"
                for r in csv.DictReader(stream) if r["kind"] in GROUPS}


def batches():
    previous = inventory(OUT.parent / "0.3.3")
    current = inventory(OUT)
    if previous.keys() != current.keys():
        raise ValueError("Different URL sets")
    losses = {key for key in current if previous[key] and not current[key]}
    if [sum(k == group for k, url in losses) for group in GROUPS] != [23, 13]:
        raise ValueError("Different loss counts")
    chosen = {(kind, next((p for p in PREFIXES if url.startswith(p)), url)) for kind, url in losses}
    for index, (kind, prefix) in enumerate(sorted(chosen, reverse=True)):
        ids = {url for k, url in current if k == kind and url.startswith(prefix)}
        if any((kind, url) not in losses for url in ids):
            raise ValueError("Prefix matches an unrelated URL")
        yield kind, prefix, f"lost-independent034-{index}", sorted(ids)


def collect(lab, plans):
    documents = []
    for kind, _, label, _ in plans:
        f = lab / "results" / label
        rows = []
        with f.with_suffix(".jsonl").open("rb") as lines:
            for line in lines:
                data = json.loads(line)
                url, status, pairs, blank = direct(data, kind)
                rows.append(dict(url=url, status=status, reported=pairs, blank=blank,
                                 ms=data["ms"], passed=data["pass"]))
        documents.append(dict(meta=json.loads(f.with_suffix(".meta.json").read_bytes()), rows=rows))
    return documents


def validated(plans, sessions, version):
    full = load_report(OUT)
    timing = ROOT / "bench" / "js" / version / "current" / "frameworks.json"
    digest = json.loads(timing.read_bytes())["browsers"]["crowser"]["sha256"]
    if version == "0.3.4" and digest != full["binaries"]["crowser"]:
        raise ValueError("Different 0.3.4 binary")
    results = {group: {} for group in GROUPS}
    if len(plans) != len(sessions):
        raise ValueError("Incomplete study")
    for (kind, prefix, _, expected), session in zip(plans, sessions):
        meta = session["meta"]
        validate_meta(meta, kind, full["selection"], digest, version, prefix=prefix)
        if meta["concurrency"] != 1 or sorted(x["url"] for x in session["rows"]) != expected:
            raise ValueError("Invalid input set")
        for row in session["rows"]:
            if row["passed"] != complete(row["status"], row["reported"], kind):
                raise ValueError("Changed outcome")
            results[kind][row["url"]] = row
    return results


def earlier_plans(results):
    missed = sorted((k, url) for k, group in results.items() for url, row in group.items()
                    if not row["passed"])
    return [(k, url, f"baseline-lost-{i}", [url]) for i, (k, url) in enumerate(missed)]


def cell(row):
    if row is None:
        return "—"
    outcome = "PASS" if row["passed"] else row["status"]
    if outcome == "OK":
        pairs = row["reported"]
        outcome = f'{sum(s == "PASS" for _, s in pairs)}/{len(pairs)} passed'
    if row["blank"]:
        outcome += " (blank)"
    return f'{outcome} ({row["ms"]/1000:.2f} s)'


def report(results, earlier):
    lines = ["# Rechecking lost URL passes", "",
             "These are all the functional and visual URLs that passed in the 0.3.3 comparison and "
             "missed in 0.3.4. Each ran again once under 0.3.4 with the same executable, limits, "
             "runner and fixtures. Each batch used one worker. The number of simultaneous tests, "
             "batch sizes and host load differed from the main run. A pass here does not establish "
             "a cause or change the original result.", "",
             "The [Test262 study](DEADLINES.md) covers the other nine lost URLs. "
             "All nine passed in that separate run.", "",
             "| Group | Lost in full run | Passed on repeat | Still missed |", "| --- | ---: | ---: | ---: |"]
    for kind, rows in results.items():
        passed = sum(row["passed"] for row in rows.values())
        lines.append(f"| {kind} | {len(rows)} | {passed} | {len(rows)-passed} |")
    n = sum(len(group) for group in earlier.values())
    matched = sum(row["passed"] for group in earlier.values() for row in group.values())
    lines += ["", "## One-worker results", "",
              f"We then ran the {n} remaining misses once with the native 0.3.3 timing build on the same "
              f"machine. That build passed {matched} and missed {n-matched}. The 0.3.3 timing build has a "
              "different executable digest from the archived 0.3.3 WPT run. These repeats are diagnostic "
              "and cannot establish whether code or run conditions caused any particular difference.", "",
              "Times include launch. A fraction is the number of local checks passed over those reported. "
              "A dash means we did not repeat that URL on the earlier build.", "",
              "| URL | 0.3.4 repeat | 0.3.3 repeat |", "| --- | --- | --- |"]
    for kind, group in results.items():
        for url, row in sorted(group.items()):
            lines.append(f'| <code>{escape(url)}</code> | {cell(row)} | {cell(earlier[kind].get(url))} |')
    lines += ["", "[0.3.4 repeats](rechecks.json) · [0.3.3 repeats](rechecks-prior.json) · "
              "[All original changes](CHANGES.md) · [Reproduce](../../../tests/wpt/recheck_losses.py)", ""]
    return "\n".join(lines)


def commands(engine, plans):
    for kind, prefix, label, _ in plans:
        print(shlex.join(["sudo", "./isolate.sh", engine, kind, label, "1", "0", prefix, "0"]))


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--lab", type=Path)
    p.add_argument("--commands", action="store_true", help="print commands for a fresh isolated lab")
    p.add_argument("--prior-commands", action="store_true", help="show older-build commands for remaining misses")
    p.add_argument("--check", action="store_true")
    args = p.parse_args()
    plans = list(batches())
    if args.commands:
        commands("independent034", plans)
        raise SystemExit(0)
    records = OUT / "rechecks.json"
    prior_records = OUT / "rechecks-prior.json"
    target = OUT / "RECHECKS.md"
    sessions = collect(args.lab, plans) if args.lab else json.loads(records.read_bytes())
    current = validated(plans, sessions, "0.3.4")
    baseline = earlier_plans(current)
    if args.prior_commands:
        commands("independent033", baseline)
        raise SystemExit(0)
    previous = collect(args.lab, baseline) if args.lab else json.loads(prior_records.read_bytes())
    content = report(current, validated(baseline, previous, "0.3.3"))
    if args.check:
        if (json.loads(records.read_bytes()) != sessions or json.loads(prior_records.read_bytes()) != previous
                or target.read_text(encoding="utf8") != content):
            raise ValueError("Recheck records differ")
    else:
        for file, data in ((records, sessions), (prior_records, previous)):
            file.write_bytes((json.dumps(data, sort_keys=True, indent=2) + "\n").encode())
        target.write_bytes(content.encode())
    print("\n".join(content.splitlines()[:14]))

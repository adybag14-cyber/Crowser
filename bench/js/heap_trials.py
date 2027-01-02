"""Recompute the small, exploratory collection-budget comparison."""
from argparse import ArgumentParser
from hashlib import sha256
import gzip
import json
from pathlib import Path
from statistics import geometric_mean, mean, median

from current_controls import control_version
from framework_report import FRAMEWORKS, OPERATIONS
from memory_report import LISTS, APPS, OPS
from report import BASE, ENGINES, ROOT, digest, read
from tree_memory import generate

BUDGETS = {"default": (12, 24), "old": (16, 32), "small": (8, 20), "roomy": (20, 32)}
SUBJECT = "e4449db620fc72854d6da80501518bc367c751ab12801ee413a0759f64ff35bc"
REV = "f1da3c894336324d7937040d1b2ad1ceeb219b07"


def pack(source):
    data = {}
    for setting in BUDGETS:
        data[setting] = [read(source / f"tune-4-{setting}-{kind}.json") for kind in ("framework", "mem")]
    return gzip.compress(json.dumps(data, sort_keys=False, separators=(",", ":")).encode(), mtime=0)


def verify(study, memory):
    base = read(ROOT / BASE / "frameworks.json")
    ids = study["browsers"]
    if (ids["crowser"]["sha256"] != SUBJECT or ids["crowser"]["product"] != "Crowser/0.3.4-dev.4"
            or control_version(ids) != "0.1.14" or ids["chrome"] != base["browsers"]["chrome"]
            or study["manifest"] != base["manifest"] or study["driver"] != digest(ROOT / "frameworks.mjs")
            or study["transport"] != digest(ROOT / "transport.mjs") or study["orders"] != base["orders"]
            or study["runs"] != 6 or study["warmup"] != 1
            or tuple(s["id"] for s in study["scenarios"]) != FRAMEWORKS):
        raise ValueError("Different build, timing input, order or run count")
    if (memory["browser"] != ids["crowser"] or memory["runs"] != 1 or memory["units"] != "KiB"
            or memory["driver"] != sha256(generate()).hexdigest()
            or memory["sampler"] != digest(ROOT / "process_tree.mjs")
            or memory["manifest"] != study["manifest"] or memory["cpu"] != study["cpu"]
            or memory["node"] != study["node"] or memory["engine"] != "crowser"
            or tuple(t["kind"] for t in memory["trials"]) != LISTS + APPS):
        raise ValueError("Different memory study")
    for trial in memory["trials"]:
        ops = (trial["kind"],) if trial["kind"] in LISTS else OPS
        steps = [(op, 3001 + step * 73) for step in range(96 if len(ops)==1 else 8) for op in ops]
        samples = trial["samples"]
        if trial["trial"] or [(r["op"], r["seed"]) for r in samples] != steps:
            raise ValueError("Different memory workload")
        peak = max(s["pss"] for s in [trial["empty"], trial["loaded"], *samples])
        if peak != samples[-1]["peakPSS"] or not all(0 < r["pss"] <= r["rss"] for r in samples):
            raise ValueError("Different process samples")
    elapsed = []
    for group in study["scenarios"]:
        if group["errors"] or len(group["samples"]) != 6:
            raise ValueError("Incomplete timing study")
        for i, sample in enumerate(group["samples"]):
            if sample["seed"] != 111+(i+1)*71 or list(sample["ns"]) != study["orders"][i]:
                raise ValueError("Different sample order")
            for name in ENGINES:
                if any(type(sample["ns"][name][op]) is not int or sample["ns"][name][op]<=0 for op in OPERATIONS):
                    raise ValueError("Invalid timing")
        for op in OPERATIONS:
            elapsed.append([median(row["ns"][name][op] for row in group["samples"]) for name in ENGINES])
    return elapsed


def render(archive):
    lines = ["# Choosing the collection budget", "",
             f"This exploratory study used [0.3.4-dev.4](https://github.com/adybag14-cyber/Crowser/commit/{REV}). "
             "The release adds later frame fixes and has fixed memory settings. Use the "
             "[release study](README.md) for its final timings and process memory.", "",
             "Each row ran the 20 framework operations for six balanced rounds and one fresh process per memory workload. "
             "The time column sums Crowser’s 20 medians. The ratio is the geometric mean of Crowser time divided by "
             "Blood 0.1.14 time across those operations. Lower is better in both time columns. Final and peak PSS are "
             "averages across the six process trees. The trials ran in the order shown. Differences can include host variation.", "",
             "| Young allocation MiB | Major floor MiB | Time ms | Relative time | Final PSS MiB | Peak PSS MiB |",
             "| ---: | ---: | ---: | ---: | ---: | ---: |"]
    data = json.loads(gzip.decompress(archive))
    if list(data) != list(BUDGETS):
        raise ValueError("Missing or reordered configuration")
    for name, pair in data.items():
        times = verify(*pair)
        total = sum(row[0] for row in times) / 1e6
        relative = geometric_mean(row[0] / row[1] for row in times)
        last = [r["samples"][-1] for r in pair[1]["trials"]]
        pss = mean(r["pss"] for r in last)/1024
        peak = mean(r["peakPSS"] for r in last)/1024
        young, floor = BUDGETS[name]
        lines.append(f"| {young} | {floor} | {total:.2f} | {relative:.3f} | {pss:.1f} | {peak:.1f} |")
    lines += ["", "The release uses 12 and 24 MiB. That combination reduced average final memory relative to "
              "the previous 16 and 32 MiB settings while keeping similar relative speed. The older settings had "
              "the lowest sum of absolute times. The smallest allocation budget used the least memory but took longer. "
              "These figures cover process memory, including data outside the JavaScript heap.", "",
              f"[Samples](gc-samples.json.gz) · [Verifier](../heap_trials.py) · Executable SHA-256 `{SUBJECT}`", ""]
    return "\n".join(lines)


if __name__ == "__main__":
    p = ArgumentParser(description=__doc__)
    p.add_argument("--source", type=Path)
    p.add_argument("--folder", type=Path, required=True)
    p.add_argument("--check", action="store_true")
    args = p.parse_args()
    samples = args.folder / "gc-samples.json.gz"
    report = args.folder / "TUNING.md"
    raw = pack(args.source) if args.source else samples.read_bytes()
    content = render(raw)
    if args.check:
        if raw != samples.read_bytes() or content != report.read_text(encoding="utf8"):
            raise ValueError("Report differs from the sample archive")
    else:
        args.folder.mkdir(exist_ok=True, parents=True)
        if args.source:
            with samples.open("xb") as output:
                output.write(raw)
        report.write_bytes(content.encode())
    print("\n".join(row for row in content.splitlines() if row.startswith("| ")))

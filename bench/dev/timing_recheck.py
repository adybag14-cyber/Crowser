"""Validate the second complete timing run against the original 0.3.0 measurements."""
import argparse
from collections import Counter
from datetime import datetime
import json
from pathlib import Path
from statistics import median

from report import verify
from cdp_latency import interval, render as validate_cdp

HERE = Path(__file__).resolve().parent


def read(name):
    return json.loads((HERE / name).read_text(encoding="utf8"))


def verdicts(jobs):
    count = Counter(j["winner"] for j in jobs)
    return [count[k] for k in ("Crowser", "Blood", "Unclear")]


def same_fields(a, b, fields):
    for field in fields:
        if a[field] != b[field]:
            raise ValueError("Different " + field)


def report():
    one = read("0.3.0-repeat.json")
    two = read("0.3.0-recheck.json")
    check = read("../replication.json")
    meta = read("../wpt/0.3.0/summary.json")
    same_fields(one, two, ["platform", "python", "cpu", "cores", "runs", "warmup", "binaries"])
    if two["runs"] != 1000 or two["warmup"] != 4 or two["binaries"][1]["sha256"] != meta["crowser_sha256"]:
        raise ValueError("Different release or trial settings")
    for run in (one, two):
        verify(run, check)
    if datetime.fromisoformat(two["utc"]) <= datetime.fromisoformat(one["utc"]):
        raise ValueError("The repeat must follow the first sample")
    cdp = [read("0.3.0-cdp-latency.json"), read("0.3.0-cdp-recheck.json")]
    same_fields(*cdp, ["script", "png", "cpu", "platform", "arch", "node", "flags", "orders", "browsers"])
    for data in cdp:
        validate_cdp(data, "0.3.0")
    lines = [
        "# Independent timing repeat for Crowser 0.3.0", "",
        "Both trials use the same three executables, machine and workload definitions. "
        "Each comparison keeps the original sample order, output checks and paired resampling. "
        "The trials are shown separately. Neither trial selects the better sample from a pair of runs.", "",
        "## Fresh CLI processes and persistent HTTP workers", "",
        "| Start (UTC) | Crowser faster | Blood faster | Inconclusive |",
        "| --- | ---: | ---: | ---: |",
    ]
    for run in (one, two):
        when = datetime.fromisoformat(run["utc"]).strftime("%Y-%m-%d %H:%M:%S")
        faster, slower, unclear = verdicts(run["jobs"])
        lines.append(f"| {when} | {faster} | {slower} | {unclear} |")
    lines += [
        "", "Each job has 1,000 measured pairs after four warmups. Ratios divide the median Blood time "
        "by the median Crowser time. Intervals are 95% paired bootstrap intervals. The two PDF jobs "
        "are unranked because only document structure is comparable.", "",
        "| Mode | Job | First ratio | Repeat Blood ms | Repeat Crowser ms | Repeat ratio | Repeat interval | Repeat winner |",
        "| --- | --- | ---: | ---: | ---: | ---: | --- | --- |",
    ]
    for a, b in zip(one["jobs"], two["jobs"]):
        lo, hi = b["ci95"]
        lines.append(f"| {b['mode']} | {b['name']} | {a['ratio']:.3f} | {b['blood_ms']:.3f} | "
                     f"{b['crowser_ms']:.3f} | {b['ratio']:.3f} | {lo:.3f}–{hi:.3f} | {b['winner']} |")
    lines += [
        "", "[First CLI and HTTP report](0.3.0-repeat.md) · [Repeat samples](0.3.0-recheck.json) · "
        "[Separate Markdown follow-up](0.3.0-markdown.md)", "",
        "## Persistent DevTools connections", "",
        "Each operation has 300 measured rounds and 12 warmups, with the six possible browser orders "
        "equally represented. The repeat table gives medians, Crowser’s direction relative to each control "
        "and the 95% interval for the control median divided by Crowser’s median.", "",
        "| Repeat operation | Crowser ms | Blood ms | Chrome ms | vs Blood | vs Chrome |",
        "| --- | ---: | ---: | ---: | --- | --- |",
    ]
    counts = [Counter(), Counter()]
    for old, new in zip(cdp[0]["jobs"], cdp[1]["jobs"]):
        same_fields(old, new, ["label"])
        samples = new["samples_ns"]
        times = [f"{median(column)/1e6:.3f}" for column in zip(*samples)]
        details = []
        for other in (1, 2):
            detail, result = interval(samples, other)
            details.append(detail)
            counts[other - 1][result] += 1
        lines.append("| " + " | ".join([new["label"], *times, *details]) + " |")
    lines += [
        "", "| Reference | Crowser faster | Reference faster | Inconclusive |", "| --- | ---: | ---: | ---: |",
    ]
    for name, count in zip(("Blood", "Chrome"), counts):
        lines.append(f"| {name} | {count['Faster']} | {count['Slower']} | {count['Unclear']} |")
    lines += [
        "", "[First DevTools report](0.3.0-cdp-latency.md) · [Repeat samples](0.3.0-cdp-recheck.json) · "
        "[Verification script](timing_recheck.py)", "",
        "Both trials measure local browser work. They do not predict performance on arbitrary websites or establish WPT conformance.", "",
    ]
    return "\n".join(lines)


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--check", action="store_true")
    args = p.parse_args()
    result = report()
    target = HERE / "0.3.0-recheck.md"
    if args.check:
        if result != target.read_text(encoding="utf8"):
            raise ValueError("Timing repeat report has changed")
    else:
        target.write_bytes(result.encode())
    print("\n".join(result.splitlines()[:10] + result.splitlines()[-9:]))

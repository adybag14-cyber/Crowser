"""Generate and verify the additional 24 paired rounds against Blood 0.1.14."""
from argparse import ArgumentParser
from hashlib import sha256
from pathlib import Path
from statistics import median

from cycles import DEST, NEW, OLD, validated_samples
from framework_report import FRAMEWORKS, OPERATIONS, load
from report import ROOT, digest, interval, read

SOURCE = "39c35c53465c9f687b18c30771d3b562c20be954cd02ed0a6624b7da427046d0"
ROUNDS = 24
ORDERS = [["crowser", "blood"], ["blood", "crowser"]]


def driver():
    path = ROOT / "cycles.mjs"
    if digest(path) != SOURCE:
        raise ValueError("Review the paired driver against cycles.mjs")
    script = path.read_text(encoding="utf8")
    # Keep the process lifetime, warmup, fixtures, validation and timing code
    # unchanged. The extra trial uses new seeds and alternates two browsers.
    script = script.replace("[prior, crowser, blood, chrome, bundles, output]",
                            "[crowser, blood, bundles, output]")
    script = script.replace("{prior, crowser, blood, chrome}", "{crowser, blood}")
    start = script.index("// Across each block")
    end = script.index("const operations", start)
    script = script[:start] + "const orders = [['crowser','blood'], ['blood','crowser']];\n" + script[end:]
    script = script.replace("rounds:8, cycles:8", "rounds:24, cycles:8")
    script = script.replace("round*977", "(round+8)*977")
    script = script.replace("(r + frameworks.indexOf(app) + Math.floor(r / 4)) % 4",
                            "(r + frameworks.indexOf(app)) % 2")
    return script.encode("utf8")


def validate(data):
    original = read(DEST / "cycles.json")
    validated_samples(original, load(ROOT / OLD / "current"), load(ROOT / NEW / "current"))
    for key in ("operations", "cycles", "warmup", "cpu", "node", "platform", "arch", "manifest", "transport"):
        if data[key] != original[key]:
            raise ValueError("Changed setting " + key)
    if (data["rounds"] != ROUNDS or data["orders"] != ORDERS
            or data["driver"] != sha256(driver()).hexdigest()
            or data["browsers"] != {k: original["browsers"][k] for k in ORDERS[0]}):
        raise ValueError("Different binary, sample size or driver")
    expected = []
    for r in range(ROUNDS):
        for offset in range(4):
            index = (offset + r) % 4
            for engine in ORDERS[(r + index) % 2]:
                expected.append((r, FRAMEWORKS[index], engine))
    if [(x["round"], x["app"], x["engine"]) for x in data["trials"]] != expected:
        raise ValueError("Missing or reordered runs")
    samples = {}
    for trial in data["trials"]:
        r = trial["round"]
        if [s["seed"] for s in trial["samples"]] != [3001 + (r+8)*977 + 73*i for i in range(8)]:
            raise ValueError("Different action sequence")
        totals = dict.fromkeys(OPERATIONS[1:], 0)
        for sample in trial["samples"]:
            ns = sample["ns"]
            if tuple(ns) != OPERATIONS[1:] or any(type(v) is not int or v <= 0 for v in ns.values()):
                raise ValueError("Invalid samples")
            for key, value in ns.items():
                totals[key] += value
        totals["all"] = sum(totals.values())
        samples[trial["app"], r, trial["engine"]] = totals
    return samples


def render(data):
    samples = validate(data)
    lines = ["# Sustained framework comparison with Blood 0.1.14", "",
             "The [initial eight-round comparison](CYCLES.md) had wide intervals for Preact and Vue. "
             "We then fixed a second experiment at 24 additional pairs for **each** of the four frameworks "
             "with fresh seeds. This table keeps those pairs separate. The original [five-operation tests]"
             "(current/README.md#all-five-operations) include page load and remain the main comparison.", "",
             "Each browser ran first in 12 pairs for each framework. A trial launches a fresh process, loads "
             "the same production bundle and completes one warmup cycle. Then eight cycles run on the same page, "
             "each updating, moving, filtering and restoring 1,000 keyed rows. Row counts, order, fields, classes "
             "and geometry are checked after each action. The 192 trials contain 6,144 timed actions.", "",
             "Times include the local DevTools call. Startup, warmup and validation are outside the timer. "
             "Each row uses the median of 24 trial sums. The 95% interval resamples 24 pairs of trials 2,000 "
             "times. A ratio above one favors Crowser. A verdict requires the interval to stay on one side of "
             "one. Intervals are per comparison without correction for multiple tests.", ""]
    for heading, ops in (("All 32 actions", ["all"]), ("Eight repetitions of each action", OPERATIONS[1:])):
        lines += ["## " + heading, "",
                  "| Framework | Action | Crowser 0.3.4 ms | Blood 0.1.14 ms | Blood / Crowser | Crowser verdict |",
                  "| --- | --- | ---: | ---: | --- | --- |"]
        for app in FRAMEWORKS:
            for op in ops:
                pairs = [(samples[app, r, "crowser"][op], samples[app, r, "blood"][op]) for r in range(ROUNDS)]
                a, b = [median(s)/1e6 for s in zip(*pairs)]
                outcome, ratio = interval(pairs)
                lines.append(f"| {app.title()} | {op} | {a:,.2f} | {b:,.2f} | {ratio} | {outcome} |")
        lines.append("")
    lines += ["## Where the time went", "",
              "The table below sums all timed calls across the 24 pairs for each framework, "
              "in seconds. It uses the same samples as the medians above. Each difference is Crowser "
              "time minus Blood time. A negative value offsets part of the total gap. The last column "
              "counts pairs where Crowser took longer to restore the list across the eight cycles.", "",
              "| Framework | Crowser s | Blood s | Update gap | Move gap | Filter gap | Restore gap | Total gap | Slower restores |",
              "| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |"]
    for group in [*FRAMEWORKS, "total"]:
        apps = FRAMEWORKS if group == "total" else [group]
        trials = [(samples[app, r, "crowser"], samples[app, r, "blood"]) for app in apps for r in range(ROUNDS)]
        left, right = [sum(trial["all"] for trial in side) for side in zip(*trials)]
        gaps = {op: sum(a[op]-b[op] for a, b in trials) for op in OPERATIONS[1:]}
        if sum(gaps.values()) != left-right:
            raise ValueError("Differences do not sum to total gap")
        slower = sum(a["restore"] > b["restore"] for a, b in trials)
        cells = [group.title(), f"{left/1e9:.3f}", f"{right/1e9:.3f}"]
        cells.extend(f"{n/1e9:+.3f}" for n in [*gaps.values(), left-right])
        cells.append(f"{slower}/{len(trials)}")
        lines.append("| " + " | ".join(cells) + " |")
    lines += ["", "The restore action brings the list from 666 or 667 rows back to 1,000. "
              "This measurement includes the framework, DOM updates, geometry reads, any garbage collection "
              "during that call and the local DevTools round trip. The breakdown locates the time difference "
              "within the workload without attributing it to a particular browser subsystem.", ""]
    lines += ["[All samples](cycles-blood.json) · [Base driver](../cycles.mjs) · "
              "[Generator and verifier](../cycles_blood.py) · [Reproduction](../README.md#repeated-interactions-on-one-page)", ""]
    return "\n".join(lines)


if __name__ == "__main__":
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--generate", type=Path)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    if args.generate:
        with args.generate.open("xb") as dest:
            dest.write(driver())
    else:
        output = render(read(DEST / "cycles-blood.json"))
        target = DEST / "CYCLES-BLOOD.md"
        if args.check:
            if target.read_text(encoding="utf8") != output:
                raise ValueError("Stale comparison")
        else:
            target.write_bytes(output.encode())
        print("\n".join(row for row in output.splitlines() if " | all | " in row))

"""Verify sustained page interactions and compare whole rounds with earlier trials."""
import argparse
from collections import defaultdict
from statistics import median

from framework_report import FRAMEWORKS, OPERATIONS, load
from paired_builds import render as check_paired
from report import ROOT, digest, interval, read

OLD, NEW = "0.3.3", "0.3.4"
DEST = ROOT / NEW
ENGINES = ("prior", "crowser", "blood", "chrome")
CONTROLS = ("prior", "blood", "chrome")
ORDERS = [[ENGINES[i] for i in row] for row in
          ((0, 1, 3, 2), (1, 2, 0, 3), (2, 3, 1, 0), (3, 0, 2, 1))]


def validated_samples(data, prior, current):
    identities = dict(current["browsers"], prior=prior["browsers"]["crowser"])
    if (data["browsers"] != identities or data["driver"] != digest(ROOT / "cycles.mjs")
            or data["transport"] != digest(ROOT / "transport.mjs") or data["arch"] != "x64"):
        raise ValueError("Different browser or driver")
    if any(data[k] != current[k] or data[k] != prior[k] for k in ("manifest", "cpu", "node", "platform")):
        raise ValueError("Different system or page inputs")
    if (data["rounds"], data["warmup"], data["cycles"], data["orders"], tuple(data["operations"])) != (
            8, 1, 8, ORDERS, OPERATIONS[1:]):
        raise ValueError("Unexpected experiment settings")
    sequence = []
    for r in range(8):
        for offset in range(4):
            index = (r + offset) % 4
            for engine in ORDERS[(r + index + r // 4) % 4]:
                sequence.append((r, FRAMEWORKS[index], engine))
    if sequence != [(t["round"], t["app"], t["engine"]) for t in data["trials"]]:
        raise ValueError("Incomplete or reordered trials")
    records = defaultdict(dict)
    for trial in data["trials"]:
        r = trial["round"]
        if [s["seed"] for s in trial["samples"]] != [3001 + r*977 + i*73 for i in range(8)]:
            raise ValueError("Incorrect input sequence")
        for sample in trial["samples"]:
            values = sample["ns"]
            if tuple(values) != OPERATIONS[1:] or any(type(v) is not int or v <= 0 for v in values.values()):
                raise ValueError("Unexpected operation or duration")
        records[trial["app"], r][trial["engine"]] = trial["samples"]
    return records


def summary(records, app, op=None):
    rounds = []
    for i in range(8):
        durations = {}
        for key, samples in records[app, i].items():
            durations[key] = sum(row["ns"][op] if op else sum(row["ns"].values()) for row in samples)
        rounds.append(durations)
    times = [f"{median(r[e] for r in rounds)/1e6:,.2f}" for e in ENGINES]
    comparisons = [interval([(r["crowser"], r[key]) for r in rounds]) for key in CONTROLS]
    return " | ".join(times + [f"{ratio} · {verdict}" for verdict, ratio in comparisons])


def paired_totals():
    if check_paired(OLD, NEW) != (DEST / "PAIRED.md").read_text(encoding="utf8"):
        raise ValueError("Stale paired release data")
    scenarios = read(DEST / "paired-frameworks.json")["scenarios"]
    for scenario in scenarios:
        pairs = [(sum(r["ns"]["after"].values()), sum(r["ns"]["before"].values()))
                 for r in scenario["samples"]]
        after, before = [median(values)/1e6 for values in zip(*pairs)]
        outcome, ratio = interval(pairs)
        yield (f"| {scenario['id'].title()} | {before:.2f} | {after:.2f} | {after/before - 1:+.1%} | "
               f"{ratio} · {outcome} |")


def render(data):
    prior, current = [load(ROOT / version / "current") for version in (OLD, NEW)]
    records = validated_samples(data, prior, current)
    lines = ["# Repeated interactions on one loaded page", "",
             "Each of the 128 trials started a fresh browser process. The browser loaded a production bundle "
             "and rendered 1,000 keyed rows. On the same page it completed one warmup cycle and eight measured "
             "cycles, each with an update, move, filter and restore. Every action continued from the previous "
             "state. The driver checked the order, fields, classes and geometry after each action.", "",
             "A trial measures all 32 actions in milliseconds, including local DevTools round trips. "
             "Startup, navigation, warmup and validation are outside the timers. The 4,096 measured actions "
             "come from eight matched rounds per framework. Both framework order and browser order rotate. "
             "Each browser occupies every position twice per framework.", "",
             "For each comparison the ratio is the control median divided by the Crowser 0.3.4 median. "
             "The 95% interval resamples whole paired rounds 2,000 times. A ratio above one favors 0.3.4. "
             "A verdict requires the entire interval to favor one browser. The intervals are per comparison "
             "without a multiple-comparison correction.", "",
             "## All 32 actions", ""]
    header = "0.3.3 | 0.3.4 | Blood 0.1.14 | Chrome 151 | vs 0.3.3 | vs Blood | vs Chrome |"
    rule = "| ---: | ---: | ---: | ---: | --- | --- | --- |"
    lines += ["| Framework | " + header, "| --- " + rule]
    for app in FRAMEWORKS:
        lines.append(f"| {app.title()} | {summary(records, app)} |")
    lines += ["", "## Eight repetitions of each action", "",
              "For each action we sum its eight durations within the trial and take the median of the "
              "eight trial sums. The medians need not add to the median of the full trial.", "",
              "| Framework | Action | " + header, "| --- | --- " + rule]
    for app in FRAMEWORKS:
        for op in OPERATIONS[1:]:
            lines.append(f"| {app.title()} | {op} | {summary(records, app, op)} |")
    lines += ["", "## Separate five-operation release comparison", "",
              "These are the [original 12 paired rounds](PAIRED.md) with a fresh page for each round. "
              "Each round includes load, update, move, filter and restore. Here we sum within a round and "
              "then take the median across rounds. The [operation summary](README.md#change-from-033) adds "
              "the five medians instead. Different seeds and resets make these results unsuitable for "
              "subtraction from the repeated trials above.", "",
              "| Framework | 0.3.3 ms | 0.3.4 ms | Change | 0.3.3 / 0.3.4 |",
              "| --- | ---: | ---: | ---: | --- |", *paired_totals(), "",
              f"The measurements used Linux x64, {data['cpu']} and Node {data['node']}. "
              "The native browsers and application hashes match the [main study](current/README.md).", "",
              "[Raw trials](cycles.json) · [Driver](../cycles.mjs) · [Verifier](../cycles.py) · "
              "[Five-operation comparison with Blood and Chrome](current/README.md#all-five-operations)", ""]
    return "\n".join(lines)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    output = render(read(DEST / "cycles.json"))
    target = DEST / "CYCLES.md"
    if args.check:
        if target.read_text(encoding="utf8") != output:
            raise ValueError("Stale cyclic results")
    else:
        target.write_bytes(output.encode())
    print("\n".join(output.splitlines()[12:16]))

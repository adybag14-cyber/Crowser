"""Summarize verified same-file and speed comparisons from one native build."""
from argparse import ArgumentParser
from collections import Counter
import csv
import gzip
from pathlib import Path
import sys

import cdp_latency

ROOT = Path(__file__).resolve().parent
sys.path.insert(0, str(ROOT / "js"))
from framework_report import load
from report import BASE, ENGINES, app_check, read, result_check
from sprint_report import validate, verdict

PASS = {"pass", "pass-blank"}
REFS = ("blood", "chrome")


def inventory(path, count):
    with gzip.open(path, "rt", encoding="utf8", newline="") as stream:
        rows = list(csv.DictReader(stream))
    if len(rows) != count or len({(r.get("kind"), r["id"]) for r in rows}) != count:
        raise ValueError(f"Wrong number of unique cases in {path}")
    return rows


def coverage(v):
    folder = ROOT / "wpt" / v
    main = inventory(folder / "recheck.csv.gz", 50743)
    extra = inventory(folder / "indexed-db/per-file.csv.gz", 829)
    lines = ["## Correctness on the same inputs", "",
             "A miss is a file or case the named reference passed and Crowser missed. "
             "The last two columns count those misses even when Crowser leads by total passes. "
             "A larger total alone cannot establish parity.", "",
             "| Group | Cases | Crowser | Blood | Chrome | Missed vs Blood | Missed vs Chrome |",
             "| --- | ---: | ---: | ---: | ---: | ---: | ---: |"]

    def row(title, count, data):
        if len(data) != count or any(len(r) != 3 or not all(type(x) is bool for x in r) for r in data):
            raise ValueError(f"Incomplete {title}")
        numbers = [count] + [sum(column) for column in zip(*data)]
        numbers.extend(sum(r[i] and not r[0] for r in data) for i in (1, 2))
        lines.append(f"| {title} | " + " | ".join(f"{n:,}" for n in numbers) + " |")

    for name, kind, count in [("Functional", "testharness", 21686), ("Visual", "reftest", 27375),
                              ("Crash", "crashtest", 1682)]:
        row(f"[{name}](wpt/{v}/RECHECK.md)", count,
            [tuple(r[k] in PASS for k in ("crowser", "blood", "chromium")) for r in main if r["kind"] == kind])
    row(f"[IndexedDB](wpt/{v}/indexed-db/README.md)", 829,
        [tuple(r[k] in PASS for k in ("Crowser", "Blood", "Chrome")) for r in extra])
    clients = read(ROOT / "dev" / f"{v}-protocol.json")
    for label, mode in [("Controller defaults", "crowser"), ("Controller with local files", "crowser_local_files")]:
        row(f"[{label}](dev/{v}-protocol.json)", 360,
            [(r[mode], r["blood"], r["chrome"]) for r in clients])
    browsers = result_check(ROOT / "js" / v / "interactions.json")["browsers"]
    baseline = read(ROOT / "js" / BASE / "crowser-apps.json")
    apps = []
    for name in ENGINES:
        path = ROOT / "js" / (v if name == "crowser" else BASE) / (name + "-apps.json")
        app_check(path, name, baseline, browsers[name]["sha256"])
        apps.append([r["pass"] for r in read(path)["rows"]])
    row(f"[Applications](js/{v}/README.md#application-checks)", 92, list(zip(*apps)))
    lines += ["", f"The [50,743 selected WPT IDs](wpt/{v}/SPRINT.md) comprise only the first three rows. "
              "Visual matches include white pairs. Crash checks measure completion within budget. "
              "The remaining groups are separate, and the two controller rows reuse the same cases. "
              "One application expects a WebGL-unavailable fallback. "
              "That case does not establish better graphics support.", ""]
    return lines


def performance(v):
    _, series = validate(v, result_check(ROOT / "js" / BASE / "interactions.json"), load(BASE))
    first = result_check(ROOT / "js" / v / "interactions.json")
    again = result_check(ROOT / "js" / v / "repeat-interactions.json")
    framework_runs = load(v)["runs"]
    cdp = read(ROOT / "dev" / f"{v}-cdp-latency.json")
    for k in ("browsers", "cpu", "sources", "png", "orders", "node", "arch", "platform"):
        if first[k] != again[k]:
            raise ValueError("Changed interaction trial inputs")
    if (first["runs"], again["runs"], cdp["runs"]) != (24, 48, 300):
        raise ValueError("Check the repeat and DevTools records")
    for key in ENGINES:
        if cdp["browsers"][key]["sha256"] != first["browsers"][key]["sha256"]:
            raise ValueError("Different DevTools executable")
    lines = ["## Speed on checked outputs", "",
             "Counts are from Crowser’s perspective. A win or loss requires the entire paired 95% interval "
             "to favor one engine. Inconclusive results cannot establish a lead. "
             "Each repeat is a separate trial of the same operations.", "",
             "| Workload | Reference | Rounds | Faster | Slower | Inconclusive | Unranked |",
             "| --- | --- | ---: | ---: | ---: | ---: | ---: |"]

    def row(title, ref, rounds, count, outcomes):
        if len(outcomes) != count:
            raise ValueError(f"Missing results for {title}")
        c = Counter(outcomes)
        keys = ["faster", "slower", "unclear", "unranked"]
        if set(c) - set(keys):
            raise ValueError(f"Unknown outcomes for {title}")
        lines.append(f"| {title} | {ref.title()} | {rounds:,} | " + " | ".join(str(c[k]) for k in keys) + " |")

    for index, ref in enumerate(REFS, 1):
        row(f"[Interactions](js/{v}/README.md)", ref, first["runs"], 9,
            [verdict(cases, ref) for (kind, _), cases in series.items() if kind == "Interaction"])
        row(f"[Repeat](js/{v}/REPEAT.md)", ref, again["runs"], 9,
            [verdict([p["ns"] for p in s["samples"]], ref) for s in again["jobs"]])
        row(f"[Frameworks](js/{v}/FRAMEWORKS.md)", ref, framework_runs, 20,
            [verdict(cases, ref) for (kind, _), cases in series.items() if kind == "Framework"])
        row(f"[DevTools](dev/{v}-cdp-latency.md)", ref, cdp["runs"], 8,
            [cdp_latency.interval(job["samples_ns"], index)[1].lower() for job in cdp["jobs"]])
    states = {"Blood": "slower", "Crowser": "faster", "Unclear": "unclear", "Different output": "unranked"}
    for suffix, rounds in [("", 100), ("-repeat", 1000)]:
        name = v + suffix
        data = read(ROOT / "dev" / f"{name}.json")
        if (data["runs"] != rounds or [e["sha256"] for e in data["binaries"]] !=
                [first["browsers"][k]["sha256"] for k in ("blood", "crowser")]):
            raise ValueError("Different CLI or HTTP trial")
        row(f"[CLI and HTTP](dev/{name}.md)", "blood", rounds, 26,
            [states[job["winner"]] for job in data["jobs"]])
    lines += ["", "The CLI and HTTP trials compare Crowser with Blood. The two PDF jobs produce different "
              "documents, so they stay unranked. No cross-suite average combines these measurements. "
              "The [sprint history](js/SPRINT.md) shows the earlier builds and the "
              f"[direct comparison with 0.3.0](js/{v}/PAIRED-0.3.0.md) measures the change in Crowser itself.", ""]
    return lines


def main():
    parser = ArgumentParser()
    parser.add_argument("version")
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    v = args.version
    if Path(v).name != v or not v.startswith("0."):
        parser.error("Supply one Crowser version")
    lines = [f"# Crowser {v} compared with Blood and Chrome", "",
             "Linux x64, independent Rust engine, Blood Browser 0.1.1 and Chrome for Testing 151.0.7922.108. "
             "The benchmarks use local inputs and a CPU-specific build. Portable packages use generic CPU flags.", "",
             *coverage(v), *performance(v), "## Checks", "",
             f"Run `python3 -B bench/standings.py {v} --check` after verifying the underlying "
             "[JavaScript](js/README.md), [WPT](../tests/wpt/README.md) and command-line reports. "
             "The [work log](../WORKLOG.md) records the superseded candidate, timeouts, retries and environment.", ""]
    data = "\n".join(lines)
    out = ROOT / "README.md"
    if args.check:
        if data != out.read_text(encoding="utf8"):
            raise SystemExit("Recomputed comparison differs")
    else:
        out.write_bytes(data.encode())
    print(data, end="")


if __name__ == "__main__":
    main()

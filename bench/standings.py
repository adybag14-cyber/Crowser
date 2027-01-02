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


def full_standings(version):
    """Check every URL and the released named-result archive before reporting."""
    from framework_goals import verified, rows
    from current_controls import control_version
    from tree_memory import values
    from memory_report import LISTS, APPS

    sys.path.insert(0, str(ROOT.parent / "tests" / "wpt"))
    from dashboard_explorer import load_report, outcomes
    from dashboard_compare import KINDS, NAMES, RUN, sha
    from dashboard_subtests import summary

    folder = ROOT/"wpt"/version
    report = load_report(folder)
    total = report["total"]
    if report["versions"]["crowser"] != version:
        raise ValueError("Unexpected WPT version")
    outcomes(folder, report, [])
    audit = read(folder/"subtests.json")
    if (audit["run"] != RUN or sha(folder/"subtests.jsonl.gz") != audit["gzip_sha256"] or
            audit["reference"] != total["chrome_reported"] or audit["common"] != total["common"] or
            summary(report, audit) != (folder/"SUBTESTS.md").read_bytes()):
        raise ValueError("Changed named results")
    data = verified((ROOT/"js"/version/"current").resolve())
    blood = control_version(data[0]["browsers"])
    if blood != report["versions"]["blood"]:
        raise ValueError("Blood version differs between applications and WPT")
    for browser in ("crowser", "blood"):
        if data[0]["browsers"][browser]["sha256"] != report["binaries"][browser]:
            raise ValueError(f"{browser} differs between WPT and application checks")

    lines = [
        f"# Crowser {version} compared with Blood and Chrome", "",
        f"The [full comparison](wpt/{version}/README.md) uses every URL in "
        f"[Chrome run {RUN}](https://wpt.fyi/api/runs?run_id={RUN}). "
        "Crowser and Blood ran locally on Linux x64. The same two executable hashes appear "
        "in the application and WPT results. Portable downloads use generic CPU settings.", "",
        "## Web Platform Tests", "",
        f"[Every subtest](wpt/{version}/subtests.jsonl.gz) · "
        f"[URL data](wpt/{version}/urls.csv.gz) · [Explorer](wpt/{version}/explorer.html)", "",
    ]
    for title, count, suffix in (("Named checks","chrome_reported","_passes_on_set"),
                                 ("Complete URLs","ids","")):
        lines += [f"### {title}", "",
                  f"| Group | Total | Crowser | Blood {blood} | Chrome 159 |",
                  "| --- | ---: | ---: | ---: | ---: |"]
        for label, result in [(NAMES[k], report["groups"][k]) for k in KINDS]+[("Total", total)]:
            if result[count]:
                numbers = [result[count], *(result[engine+suffix] for engine in ENGINES)]
                lines.append(f"| {label} | "+" | ".join(f"{n:,}" for n in numbers)+" |")
        lines.append("")
    lines += [
        f"[Named results](wpt/{version}/SUBTESTS.md) match exact URL, name and duplicate occurrence. "
        f"Missing checks earn zero. Of {total['common']:,} names all three reported, "
        f"Crowser passed {total['crowser_common']:,}, Blood {total['blood_common']:,} "
        f"and Chrome {total['chrome_common']:,}. Visual, print and crash checks contribute only page scores.", "",
        f"Crowser missed {total['blood_only']:,} URLs that Blood passed and "
        f"{total['chrome_only']:,} that Chrome passed. "
        "The [inventory guide](wpt/dashboard/README.md) describes testdriver, transport and environment differences.", "",
        "## Application checks and speed", "",
        f"The [three-browser trials](js/{version}/current/README.md) used local Chrome 151. "
        "The WebGL fallback expected by one application can fail when a browser provides WebGL. "
        "Times include protocol handling. A faster verdict requires the paired 95% interval to favor Crowser.", "",
        f"| Measurement | Crowser | Blood {blood} | Chrome 151 |", "| --- | ---: | ---: | ---: |",
        "| Application checks passed | "+" | ".join(f"{data[2][k]} / 92" for k in ENGINES)+" |", "",
        "| Measurement | Compared with | Faster | Slower | Inconclusive |",
        "| --- | --- | ---: | ---: | ---: |"]
    results = list(rows(data))
    for activity, title, expected in [(False,"Framework operations",20),(True,"Other interactions",9)]:
        selected = [result for group, _, _, result in results if (group=="interaction")==activity]
        if len(selected)!=expected:
            raise ValueError("Incomplete timings")
        for engine in REFS:
            score = Counter(row[engine] for row in selected)
            lines.append(f"| {title} | {engine.title()} | {score['faster']} | {score['slower']} | {score['unclear']} |")
    lines += ["", "## Final process-tree memory", "",
              f"Median [proportional set size](js/{version}/current/PROCESS-MEMORY.md) in MiB "
              "across three fresh processes per workload and browser. Lower values use less memory.", "",
              f"| Task | Crowser | Blood {blood} | Chrome 151 |", "| --- | ---: | ---: | ---: |"]
    for task in LISTS+APPS:
        lines.append(f"| {task} | "+" | ".join(f"{values(data[3][k],task)[2]:.2f}" for k in ENGINES)+" |")
    if (folder / "CHANGES.md").is_file():
        lines += ["", f"[URL and named gains and losses](wpt/{version}/CHANGES.md) · "
                  f"[Encoding sensitivity](wpt/{version}/ENCODING.md) · "
                  f"[CLI and HTTP](dev/{version}-cli-http.md) · "
                  f"[Release memory comparison](js/{version}/MEMORY.md)"]
    lines += ["",f"[Paired releases](js/{version}/PAIRED.md) · "
              f"[Other paired actions](js/{version}/PAIRED-INTERACTIONS.md) · "
              "[Earlier benchmark history](0.3.1-dev.16.md)", "",
              f"Run `python3 -B bench/standings.py {version} --check` to verify this summary. "
              "The [WPT guide](../tests/wpt/README.md#all-named-results-for-a-release) "
              "explains verification against the original browser archives.", ""]
    return lines


def main():
    parser = ArgumentParser()
    parser.add_argument("version")
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    v = args.version
    if Path(v).name != v or not v.startswith("0."):
        parser.error("Supply one Crowser version")
    if (ROOT/"wpt"/v/"comparison.json").is_file():
        lines = full_standings(v)
        target = "README.md"
    else:
        # Keep the older directory-based studies separate from the full inventory.
        target = f"{v}.md"
        lines = [f"# Crowser {v} compared with Blood and Chrome", "",
                 "Linux x64, independent Rust engine, Blood Browser 0.1.1 and Chrome for Testing 151.0.7922.108. "
                 "The benchmarks use local inputs and a CPU-specific build. Portable packages use generic CPU flags.", "",
                 *coverage(v), *performance(v), "## Checks", "",
                 f"Run `python3 -B bench/standings.py {v} --check` after verifying the underlying "
                 "[JavaScript](js/README.md), [WPT](../tests/wpt/README.md) and command-line reports. "
                 "The [work log](../WORKLOG.md) records the superseded candidate, timeouts, retries and environment.", ""]
    data = "\n".join(lines)
    out = ROOT / target
    if args.check:
        if data != out.read_text(encoding="utf8"):
            raise SystemExit("Recomputed comparison differs")
    else:
        out.write_bytes(data.encode())
    print(data, end="")


if __name__ == "__main__":
    main()

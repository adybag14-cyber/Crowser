"""Summarize the complete, output-checked JavaScript timing series."""
import argparse
from collections import Counter
from statistics import median

from framework_report import OPERATIONS, load
from report import BASE, ROOT, app_check, interval, read, result_check


def validate(version, start, initial_frameworks):
    path = ROOT / version
    tasks = result_check(path / "interactions.json")
    frameworks = load(version)
    identity = tasks["browsers"]["crowser"]
    if identity["product"] != "Crowser/" + version or identity["flags"]:
        raise ValueError(f"Unexpected Crowser identity or flags for {version}")
    wpt = ROOT.parent / "wpt" / version / "summary.json"
    if read(wpt)["crowser_sha256"] != identity["sha256"]:
        raise ValueError(f"Different WPT and timing builds for {version}")
    for ref in ("blood", "chrome"):
        if tasks["browsers"][ref] != start["browsers"][ref]:
            raise ValueError(f"Changed {ref} executable or flags for {version}")
    for key in ("runs", "warmup", "sources", "orders", "cpu", "platform", "arch", "node", "png"):
        if tasks[key] != start[key]:
            raise ValueError(f"Different interaction {key} for {version}")
    for key in ("runs", "warmup", "manifest", "orders", "driver", "transport"):
        if frameworks[key] != initial_frameworks[key]:
            raise ValueError(f"Different framework {key} for {version}")
    apps, _ = app_check(path / "crowser-apps.json", "crowser",
                        read(ROOT / BASE / "crowser-apps.json"), identity["sha256"])
    series = {}
    for job, baseline in zip(tasks["jobs"], start["jobs"]):
        if job["fixture"] != baseline["fixture"] or job["title"] != baseline["title"]:
            raise ValueError(f"Different page for {job['id']}")
        series["Interaction", job["title"]] = [s["ns"] for s in job["samples"]]
    for app in frameworks["scenarios"]:
        for operation in OPERATIONS:
            key = ("Framework", app["id"] + " " + operation)
            series[key] = [{engine: values[operation] for engine, values in s["ns"].items()
                            if engine not in app["errors"]} for s in app["samples"]]
    return apps, series


def timings(samples, engine):
    values = [s[engine] for s in samples if engine in s]
    return values if len(values) == len(samples) else []


def verdict(samples, engine):
    a = timings(samples, "crowser")
    b = timings(samples, engine)
    if not a or not b:
        return "unranked"
    return interval(list(zip(a, b)))[0]


def ms(samples, engine):
    values = timings(samples, engine)
    return f"{median(values)/1e6:.2f}" if values else "failed"


def render(last):
    if last == 15:
        raise ValueError("Dev.15 did not complete a native trial")
    versions = [BASE] + [f"0.3.1-dev.{i}" for i in range(1, last + 1) if i != 15]
    start = result_check(ROOT / BASE / "interactions.json")
    initial_frameworks = load(BASE)
    lines = [
        "# JavaScript rendering across the sprint", "",
        "Each result compares three browsers on the same inputs in the same trial. "
        "The four counts in each cell mean **Crowser faster / slower / inconclusive / unranked**. "
        "A failed output check cannot be ranked. The application column measures correctness only.", "",
        "| Crowser | Apps / 92 | 9 interactions vs Blood | vs Chrome | 20 framework tasks vs Blood | vs Chrome |",
        "| --- | ---: | ---: | ---: | ---: | ---: |",
    ]
    for version in versions:
        apps, series = validate(version, start, initial_frameworks)
        if version == BASE:
            first = series
        totals = {}
        outcomes = {}
        for group, count in (("Interaction", 9), ("Framework", 20)):
            for ref in ("blood", "chrome"):
                results = {key: verdict(rows, ref) for key, rows in series.items() if key[0] == group}
                if len(results) != count:
                    raise ValueError("Incomplete timing series")
                outcomes.update({(key, ref): result for key, result in results.items()})
                counter = Counter(results.values())
                totals[group, ref] = " / ".join(str(counter[k]) for k in ("faster", "slower", "unclear", "unranked"))
        lines.append(f"| [{version}]({version}/README.md) | {apps} | " + " | ".join(totals.values()) + " |")
    lines.extend(["", "## Endpoint medians", "",
                  "All times are in milliseconds. Lower is better. The two Crowser columns come from "
                  "separate trials. The Blood and Chrome columns use only the final trial. "
                  "The verdicts compare the final Crowser build against those two references.", ""])
    for group in ("Interaction", "Framework"):
        lines.extend([f"| {group} | {BASE} | {versions[-1]} | Blood | Chrome | vs Blood | vs Chrome |",
                      "| --- | ---: | ---: | ---: | ---: | --- | --- |"])
        for key, rows in series.items():
            if key[0] != group:
                continue
            lines.append(f"| {key[1]} | {ms(first[key], 'crowser')} | {ms(rows, 'crowser')} | "
                         f"{ms(rows, 'blood')} | {ms(rows, 'chrome')} | {outcomes[key, 'blood']} | "
                         f"{outcomes[key, 'chrome']} |")
        lines.append("")
    lines.extend([
        "## Interpretation", "",
        *(["Dev.15 failed the large JSON return check on Windows and Linux before its native trial. "
           "See the [work log](../../WORKLOG.md). The paired comparison uses dev.14 and dev.16.", ""]
          if last >= 16 else []),
        f"All {len(versions)} builds used the same controls, test inputs, round counts and CPU. "
        "Each Crowser binary hash matches its full WPT report. A faster result requires the entire "
        "paired bootstrap interval to favor Crowser. These intervals describe individual operations. "
        "No adjustment is made for the number of comparisons. Differences between builds can reflect system load.", "",
        f"See the final [24-round interactions]({versions[-1]}/README.md), "
        f"[12-round framework checks]({versions[-1]}/FRAMEWORKS.md), "
        f"[direct interaction comparison]({versions[-1]}/PAIRED-INTERACTIONS.md) and "
        f"[direct framework comparison]({versions[-1]}/PAIRED.md) with the preceding build. "
        "The [lab guide](README.md) describes output checks, order balancing and the WebGL fallback expected by one application.", "",
        f"Run `python3 -B bench/js/sprint_report.py --through {last} --check` from the repository root.", "",
    ])
    return "\n".join(lines)


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--through", required=True, type=int)
    p.add_argument("--preview", action="store_true")
    p.add_argument("--check", action="store_true")
    args = p.parse_args()
    if args.through < 2:
        p.error("Select a build with a paired comparison")
    result = render(args.through)
    out = ROOT / "SPRINT.md"
    if args.check:
        if out.read_text(encoding="utf8") != result:
            raise SystemExit("Different sprint results")
    elif not args.preview:
        out.write_bytes(result.encode("utf8"))
    print(result, end="")


if __name__ == "__main__":
    main()

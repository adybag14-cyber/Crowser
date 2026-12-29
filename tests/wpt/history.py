"""Rebuild the cross-version view from complete per-file inventories."""
from argparse import ArgumentParser
from collections import Counter
from compare import ROOT, LABELS, read
from progress import assess, validate_controls, ok, goal_report

BUILDS = ["0.2.2", "0.3.0-dev", "0.3.0-dev.2", "0.3.0-dev.3", "0.3.0-dev.5", "0.3.0-dev.7", "0.3.0-dev.8", "0.3.0-dev.9", "0.3.0-dev.11", "0.3.0-dev.12", "0.3.0-dev.13", "0.3.0-dev.17", "0.3.0-dev.23", "0.3.0-dev.26", "0.3.0-dev.33", "0.3.0-dev.40", "0.3.0-dev.49", "0.3.0-dev.56", "0.3.0-dev.60", "0.3.0-dev.65", "0.3.0-dev.72", "0.3.0-dev.79", "0.3.0-dev.85", "0.3.0-dev.90", "0.3.0-dev.98", "0.3.0-dev.106", "0.3.0-dev.112", "0.3.0-dev.116", "0.3.0-dev.133", "0.3.0-dev.135", "0.3.0", "0.3.1-dev.1", "0.3.1-dev.2", "0.3.1-dev.3", "0.3.1-dev.4", "0.3.1-dev.5", "0.3.1-dev.6", "0.3.1-dev.7", "0.3.1-dev.8", "0.3.1-dev.9", "0.3.1-dev.10", "0.3.1-dev.11", "0.3.1-dev.12", "0.3.1-dev.13", "0.3.1-dev.14", "0.3.1-dev.16", "0.3.1"]


def render(versions):
    if len(versions) < 2:
        raise ValueError("Need a baseline and a trial")
    # Only the endpoints and the pair currently being compared need
    # per-file rows. Keep counts for the intermediate tables.
    blood = read("blood-0.1.1")
    first = latest = read(versions[0])
    validate_controls(blood, first)
    checkpoints = [first[0]]
    comparisons = []
    for label in versions[1:]:
        trial = read(label)
        comparisons.append(assess(latest, trial, blood))
        checkpoints.append(trial[0])
        latest = trial
    summary = assess(first, latest, blood)
    lines = [
        "# Independent browser progress", "",
        "All rows use the [same selection](../../tests/wpt/README.md) of 50,743 Web Platform Test IDs. The first Rust release in this table is the baseline for the engine work. The Chromium and Blood executables are controls. Neither participates in rendering or executing pages for Crowser.", "",
        "## Passed files", "",
        "| Engine | Functional / 21,686 | Visual / 27,375 | White visual passes | Crash / 1,682 |",
        "| --- | ---: | ---: | ---: | ---: |",
    ]

    def row(label, data, program):
        counts = [data["groups"][kind]["all"] for kind in LABELS]
        return (f"| {label} | {counts[0][program]:,} | {counts[1][program]:,} | "
                f"{counts[1][program+'_blank']:,} | {counts[2][program]:,} |")

    for label, data in zip(versions, checkpoints):
        report = label + "/README.md" if label != "0.2.2" else "README.md"
        lines.append(row(f"[Crowser {label}]({report})", data, "crowser"))
    lines.append(row("[Blood 0.1.1](blood-0.1.1/summary.json)",blood[0],"blood"))
    lines.append(row("Chromium " + latest[0]["chromium"],latest[0],"chromium"))
    lines.extend(["", *goal_report(summary)])
    lines.extend(["", "## Gained and lost since each preceding checkpoint", "",
        "| Version | Suite | Gained | Lost | Net | Missing Chromium passes | Also passed by Blood |",
        "| --- | --- | ---: | ---: | ---: | ---: | ---: |"])
    for i, changes in enumerate(comparisons, start=1):
        for kind,label in LABELS.items():
            x=changes[kind]
            lines.append(f"| {versions[i]} | {label} | {x['gained']:,} | {x['lost']:,} | {x['current']-x['previous']:+,} | {x['need']:,} | {x['port_gap']:,} |")
    lines.extend(["", "## What remains", "",
        "A pass unique to Crowser cannot compensate for a missing Chromium pass. The counter below further distinguishes features lost from the original implementation from behaviour neither independent browser implements successfully. This is an outcome comparison. Test infrastructure differences and timeouts can also cause a mismatch.", ""])
    for kind,label in LABELS.items():
        x=summary[kind]
        lines.append(f"- {label} still miss **{x['need']:,}** Chromium passes. Blood passes {x['port_gap']:,} of these. Crowser has {x['extra']:,} passes that Chromium lacks.")
    functional=summary["testharness"]
    lines.extend(["",f"The engines both passed {functional['both']:,} functional files. They reported an equal subtest count on {functional['shared_subtests']:,} of these. Comparing totals cannot establish equal subtest identity. References compare an engine with its own expected rendering. White matches and crash-only checks are weak evidence of feature support.","",
        "## Largest remaining groups", ""])
    for kind in ("testharness","reftest"):
        prefix = "Functional files" if kind=="testharness" else "Visual references"
        missed=Counter()
        shared=Counter()
        recovered=Counter()
        regressions=Counter()
        for key,r in latest[1].items():
            if key[0]!=kind:
                continue
            path = key[1].split("/")
            group = "/".join(path[:min(3, max(1,len(path)-1))])
            if ok(r,"chromium") and not ok(r):
                missed[group]+=1
                shared[group]+=ok(blood[1][key],"blood")
            recovered[group]+=ok(r) and not ok(first[1][key])
            regressions[group]+=ok(first[1][key]) and not ok(r)
        if sum(missed.values())!=summary[kind]["need"]:
            raise ValueError("Group totals are inconsistent")
        lines.extend([f"### {prefix}", "",
            "| Group | Missing Chromium passes | Of these, Blood passes | New vs 0.2.2 | Lost vs 0.2.2 |",
            "| --- | ---: | ---: | ---: | ---: |"])
        for group,missing in sorted(missed.items(), key=lambda x:(-x[1],x[0]))[:15]:
            lines.append(f"| {group} | {missing:,} | {shared[group]:,} | {recovered[group]:,} | {regressions[group]:,} |")
        lines.append("")
    lines.extend(["## Reproduction", "",
        f"Run `python3 tests/wpt/history.py --through {versions[-1]}` from the checkout to validate and compare the published results. The [driver and setup](../../tests/wpt/README.md) describe the pinned WPT checkout, custom runner and origin configuration. Linux x64 runs differ in system load and scheduling. The [engine notes](../../ENGINE.md) explain the scope of the Rust port.",""])
    (ROOT/"PROGRESS.md").write_text("\n".join(lines),encoding="utf8")
    print("\n".join(lines[:lines.index("## Blood comparison")]))


if __name__=="__main__":
    cli=ArgumentParser()
    cli.add_argument("--through",choices=BUILDS[1:],default=next(b for b in reversed(BUILDS) if (ROOT/b/"per-file.csv.gz").exists()))
    args=cli.parse_args()
    render(BUILDS[:BUILDS.index(args.through)+1])

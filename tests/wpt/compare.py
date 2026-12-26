"""Publish two complete WPT runs with one fixed Chromium control."""
import csv
import gzip
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2] / "bench" / "wpt"
LABELS = {"testharness":"Functional files", "reftest":"Visual references", "crashtest":"Crash checks"}


def read(version):
    path = ROOT / version
    data = json.loads((path / "summary.json").read_text())
    if data["version"] != version:
        raise ValueError("Version mismatch")
    with gzip.open(path / "per-file.csv.gz", "rt", encoding="utf8", newline="") as f:
        rows = list(csv.DictReader(f))
    ids = {(row["kind"], row["id"]): row for row in rows}
    if len(ids) != len(rows) or len(ids) != 50743:
        raise ValueError("Incomplete or duplicated WPT inventory")
    for kind in LABELS:
        group = data["groups"][kind]["all"]
        cases = [row for row in rows if row["kind"] == kind]
        if len(cases) != group["files"]:
            raise ValueError("Kind mismatch")
        for key in [data["program"],"chromium"]:
            for field, values in [("",{"pass","pass-blank"}), ("_blank",{"pass-blank"}),
                                  ("_timeouts",{"timeout"}),("_errors",{"error"})]:
                if sum(row[key] in values for row in cases) != group[key+field]:
                    raise ValueError("Status count mismatch")
    return data, ids


def count(x, total):
    return f"{x:,} ({x/total:.1%})"


def main():
    initial, first = read("0.2.0")
    a, old = read("0.2.1")
    b, new = read("0.2.2")
    reference, blood = read("blood-0.1.1")
    for key in ["selection_sha256","chromium_sha256","secure_control_repeated","pin"]:
        if initial[key]!=b[key] or a[key] != b[key] or b[key] != reference[key]:
            raise ValueError(f"Runs differ in {key}")
    if new.keys()!=first.keys() or new.keys()!=old.keys() or new.keys()!=blood.keys():
        raise ValueError("Different WPT file IDs")
    for test in new:
        for key in ["chromium","chromium_passed","chromium_total"]:
            if first[test][key]!=new[test][key] or old[test][key]!=new[test][key] or blood[test][key]!=new[test][key]:
                raise ValueError("Chromium control changed")
    lines = ["# Crowser, Blood and Chromium on Web Platform Tests","",
        "Crowser falls short of Chromium on functional and visual tests. Crash checks have a narrower success condition. A browser can skip an unsupported feature and still return an image.","",
        f"Each browser ran **{len(new):,}** IDs in the pinned [Blood Browser selection](https://github.com/context-dot-dev/blood-browser/blob/7930f96fe879378198cea02b83ea434246986418/tests/lab/wpt.json) at [WPT {b['pin'][:8]}](https://github.com/web-platform-tests/wpt/tree/{b['pin']}). This local comparison uses a custom runner with WPT's manifest, server, testharness scripts and references. It covers a subset of WPT and is separate from wpt.fyi.","",
        "| Group | IDs | Crowser 0.2.0 | Crowser 0.2.1 | Crowser 0.2.2 | Blood 0.1.1 | Chromium | Both 0.2.2 and Chromium |",
        "| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |"]
    for kind,label in LABELS.items():
        r=b["groups"][kind]["all"]
        n=r["files"]
        lines.append(f"| {label} | {n:,} | {count(initial['groups'][kind]['all']['crowser'],n)} | {count(a['groups'][kind]['all']['crowser'],n)} | {count(r['crowser'],n)} | {count(reference['groups'][kind]['all']['blood'],n)} | {count(r['chromium'],n)} | {r['both']:,} |")
    harness=b["groups"]["testharness"]["all"]
    visual=b["groups"]["reftest"]["all"]
    lines += ["","## Interpreting the results","",
        f"- A harness file passes only when the harness reports success, at least one subtest ran and every reported subtest passed. Crowser 0.2.2 and Chromium passed **{harness['both_matching_counts']:,}** files with equal reported subtest counts. Subtest names may still differ. Counting all reports including partial files, Crowser returned {harness['crowser_passing_subtests']:,} passing subtests of {harness['crowser_subtests']:,} reported, and Chromium returned {harness['chromium_passing_subtests']:,} of {harness['chromium_subtests']:,}. Different totals make these unsuitable as a shared denominator.",
        f"- Visual references compare a browser's test image to its own reference images at 800 × 600 using manifest match rules and fuzzy tolerances. The pass totals include {visual['crowser_blank']:,} plain white Crowser screenshots and {visual['chromium_blank']:,} plain white Chromium screenshots. Some tests intentionally produce a blank page. Removing every white pass leaves {visual['crowser']-visual['crowser_blank']:,} and {visual['chromium']-visual['chromium_blank']:,} respectively.",
        "- Crash checks count returned screenshots. Timeouts, navigation and capture errors also count as non-passes. The results cannot establish that one browser crashes less often in use.",
        "- Every selected ID is present once per version. Counts include all errors and timeouts. The suites ran with concurrent jobs, so small differences can reflect scheduling and machine load. There is no speed comparison in this test.","",
        "## Results by outcome","","| Group | Crowser only | Chromium only | Neither | Timeouts, Crowser / Chromium | Other errors, Crowser / Chromium |",
        "| --- | ---: | ---: | ---: | ---: | ---: |"]
    for kind,label in LABELS.items():
        r=b["groups"][kind]["all"]
        lines.append(f"| {label} | {r['crowser']-r['both']:,} | {r['chromium']-r['both']:,} | {r['files']-r['crowser']-r['chromium']+r['both']:,} | {r['crowser_timeouts']:,} / {r['chromium_timeouts']:,} | {r['crowser_errors']:,} / {r['chromium_errors']:,} |")
    lines += ["","Timeouts and errors are diagnostic subsets of non-passes. An unclassified process termination counts as an error. They exclude ordinary assertion and image mismatches.","",
        "## Comparing Crowser 0.2.2 and Blood 0.1.1","","Both CLIs used the same per-process memory cap and timeout settings. The table counts paired file outcomes, including plain white visual passes. The last two columns show the number of files that also passed in Chromium.","",
        "| Group | Both | Crowser only | Blood only | Neither | Crowser + Chromium | Blood + Chromium |",
        "| --- | ---: | ---: | ---: | ---: | ---: | ---: |"]
    for kind,label in LABELS.items():
        r=b["groups"][kind]["all"]
        t=reference["groups"][kind]["all"]
        shared=sum(new[k]["crowser"].startswith("pass") and blood[k]["blood"].startswith("pass") for k in new if k[0]==kind)
        lines.append(f"| {label} | {shared:,} | {r['crowser']-shared:,} | {t['blood']-shared:,} | {r['files']-r['crowser']-t['blood']+shared:,} | {r['both']:,} | {t['both']:,} |")
    txt=reference["groups"]["testharness"]["all"]
    img=reference["groups"]["reftest"]["all"]
    lines.extend(["",f"Blood reported {txt['blood_passing_subtests']:,} passing subtests out of {txt['blood_subtests']:,} reported. Its visual passes include {img['blood_blank']:,} white screenshots. Dropping those leaves {img['blood']-img['blood_blank']:,}."])
    lines += ["","## Changes in Crowser","","The table counts all pass transitions. A file that regressed from passing in 0.2.1 to failing in 0.2.2 offsets one newly passing file. The Chrome control is identical in both comparisons.","",
        "| Group | New pass | Lost pass | Net |","| --- | ---: | ---: | ---: |"]
    for kind,label in LABELS.items():
        gained = lost = 0
        for test in new:
            if test[0] != kind:
                continue
            x,y=(version[test]["crowser"].startswith("pass") for version in (old,new))
            gained += y and not x
            lost += x and not y
        lines.append(f"| {label} | {gained:,} | {lost:,} | {gained-lost:+,} |")
    visual_same=all(old[k]["crowser"].startswith("pass")==new[k]["crowser"].startswith("pass")
                    and (old[k]["crowser"]=="pass-blank")==(new[k]["crowser"]=="pass-blank")
                    for k in new if k[0]=="reftest")
    if visual_same:
        lines.extend(["","The 0.2.1 and 0.2.2 visual results have identical passes, non-passes and white-image flags for every file. Timeout and error details can still differ."])
    lost_tests=[test for test in new if old[test]["crowser"].startswith("pass") and not new[test]["crowser"].startswith("pass")]
    if lost_tests and len(lost_tests)<=10:
        lines.extend(["","The files below changed from passing to a non-pass in the final run.",""])
        for kind,name in lost_tests:
            lines.append(f"- {LABELS[kind]} • `{name}` • {new[(kind,name)]['crowser']}")
    old_ref=initial["groups"]["reftest"]
    new_ref=b["groups"]["reftest"]
    changes=sorted((new_ref[k]["crowser"]-old_ref[k]["crowser"],k) for k in old_ref if k!="all" and new_ref[k]["crowser"]!=old_ref[k]["crowser"])
    if changes:
        lines += ["","### Largest net visual changes since 0.2.0","","| Directory | 0.2.0 | 0.2.2 | Change | Chromium |","| --- | ---: | ---: | ---: | ---: |"]
        for delta,name in dict.fromkeys([*changes[:5],*reversed(changes[-5:])]):
            lines.append(f"| {name} | {old_ref[name]['crowser']:,} | {new_ref[name]['crowser']:,} | {delta:+,} | {new_ref[name]['chromium']:,} |")
    lines += ["", "## Selected areas","","These rows include encoding, selected CSS and font groups and the five largest remaining gaps in each of the functional and visual groups. The JSON includes every directory.","",
        "| Group | Directory | IDs | 0.2.1 | 0.2.2 | Blood | Chromium |","| --- | --- | ---: | ---: | ---: | ---: | ---: |"]
    for kind in ["testharness","reftest"]:
        rows=b["groups"][kind]
        chosen=[name for name in ["encoding","css/css-typed-om","css/css-fonts","css/WOFF2","css/CSS2","css/css-writing-modes"] if name in rows]
        by_gap=sorted((x for x in rows if x!="all"),key=lambda n:rows[n]["chromium"]-rows[n]["crowser"],reverse=True)
        for name in dict.fromkeys(chosen+by_gap[:5]):
            r=rows[name]
            lines.append(f"| {LABELS[kind]} | {name} | {r['files']:,} | {a['groups'][kind][name]['crowser']:,} | {r['crowser']:,} | {reference['groups'][kind][name]['blood']:,} | {r['chromium']:,} |")
    font=b["groups"]["reftest"]["css/WOFF2"]
    lines.extend(["","See the [0.2.0 and 0.2.1 comparison](https://github.com/adybag14-cyber/Crowser/tree/2d67f810329b26aaaf633a0be989cf7db64f2bc5/bench/wpt) for the earlier pass transitions."])
    lines.extend(["", "The [0.2.1 vertical writing-mode example](../../tests/wpt/README.md#checking-a-changed-visual-result) shows why a visual match can change after enabling styles that were previously ignored."])
    lines += ["",f"The WOFF2 comparison covers {font['files']:,} visual tests. Crowser 0.2.2 and Chromium shared {font['both']:,} passes. Crowser alone passed {font['crowser']-font['both']:,} and Chromium alone passed {font['chromium']-font['both']:,}. The shared count excludes passes unique to either browser.","",
        "## Reproduction and downloads","",
        f"The [lab guide](../../tests/wpt/README.md) describes the network namespace, timeouts and secure test reruns. All five programs ran on Linux x86-64. The control used Chrome for Testing headless shell {b['chromium']}. All Crowser versions used local Rust 1.99.0 native release builds. The distributed packages use portable CPU settings and are measured separately in the [speed benchmark](../PORTABLE.md).",""]
    for d in [initial,a,b]:
        v=d["version"]
        lines.append(f"- [Crowser {v} source](https://github.com/adybag14-cyber/Crowser/tree/{d['revision']}) · [directory totals]({v}/summary.json) · [per-file CSV, gzip]({v}/per-file.csv.gz)")
    lines.append("- [Blood release](https://github.com/context-dot-dev/blood-browser/releases/tag/v0.1.1) · [directory totals](blood-0.1.1/summary.json) · [per-file CSV, gzip](blood-0.1.1/per-file.csv.gz)")
    lines += ["","The directory totals include SHA-256 hashes of each binary and the selected inventory. CSV rows record the full test ID, group, outcome for both browsers and reported subtest counts.",""]
    (ROOT/"README.md").write_text("\n".join(lines),encoding="utf8")
    print("\n".join(lines[6:12]))


if __name__=="__main__":
    main()

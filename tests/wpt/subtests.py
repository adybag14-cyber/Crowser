"""Count per-run subtests and common file IDs without inventing missing results."""
import argparse
from collections import Counter
import csv
import gzip
from pathlib import Path
from compare import ROOT
from recheck import PASS

BROWSERS = ("Crowser", "Blood", "Chrome")


def harness(path):
    with gzip.open(path, "rt", encoding="utf8", newline="") as stream:
        selected = [row for row in csv.DictReader(stream) if row["kind"] == "testharness"]
    by_id = {r["id"]: r for r in selected}
    if len(by_id) != 21686 or len(selected) != len(by_id):
        raise ValueError("Expected 21,686 unique functional IDs")
    return by_id


def outcome(r, key):
    passed, total = r[key + "_passed"], r[key + "_total"]
    if bool(total) != bool(passed):
        raise ValueError("Cannot report only one of passed and total")
    n = int(total or "0")
    p = int(passed or "0")
    ok = r[key] in PASS
    if not 0 <= p <= n or (ok and (p == 0 or p != n)):
        raise ValueError("Inconsistent harness outcome")
    return ok, p, n, bool(total)


def render(v, musl=False):
    folder = ROOT / v
    crowser = harness(folder / ("musl.csv.gz" if musl else "per-file.csv.gz"))
    control = "0.3.1-dev.16" if musl and v == "0.3.1" else v
    source = ROOT / control / "recheck.csv.gz"
    others = harness(source)
    if crowser.keys() != others.keys():
        raise ValueError("Control inventory changed")
    results = {k: (outcome(row, "musl" if musl else "crowser"),
                   outcome(others[k], "blood"), outcome(others[k], "chromium"))
               for k, row in crowser.items()}
    label = "Linux musl x64" if musl else "CPU-specific Linux x64"
    lines = [
        f"# WPT files and subtests for Crowser {v} on {label}", "",
        "The [comparison inventory](../../../tests/wpt/README.md) uses 50,743 URL IDs. "
        "It contains 21,686 functional testharness IDs, 27,375 visual comparisons and 1,682 crash checks. "
        "One source file can generate several URLs. A functional URL can register many named subtests. "
        "One subtest can contain several assertions.", "",
        "## All selected functional IDs", "",
        "| Browser | Files fully passed | Nonempty reports | Zero-subtest reports | No count reported | Subtests passed | Subtests reported |",
        "| --- | ---: | ---: | ---: | ---: | ---: | ---: |",
    ]
    for i, name in enumerate(BROWSERS):
        rows = [r[i] for r in results.values()]
        counts = [sum(r[0] for r in rows), sum(r[2] > 0 for r in rows),
                  sum(r[3] and not r[2] for r in rows), sum(not r[3] for r in rows),
                  sum(r[1] for r in rows), sum(r[2] for r in rows)]
        if sum(counts[1:4]) != len(results):
            raise ValueError("File totals disagree")
        lines.append(f"| {name} | " + " | ".join(f"{n:,}" for n in counts) + " |")
    sample = max(sorted(results), key=lambda k: results[k][0][2])
    _, n, total, _ = results[sample][0]
    lines += [
        "", f"For example, Crowser reported {n:,} of {total:,} subtests passing in "
        f"`{sample}`. That contributes one functional file outcome.", "",
        "The file score requires a successful harness, at least one reported subtest and all subtests passing. "
        "Timeouts and errors remain file misses. Subtest counts include reported passes on partially failing pages. "
        "No subtests are assigned to a missing report. The totals can therefore differ between browsers, "
        "so their raw subtest percentages do not measure equivalent coverage.", "",
        "## Same IDs with equal nonzero totals", "",
    ]
    matched = {k: r for k, r in results.items() if r[0][2] and r[0][2] == r[1][2] == r[2][2]}
    shared = sum(r[0][2] for r in matched.values())
    lines += [f"All three browsers reported the same positive subtest count for {len(matched):,} IDs "
              f"({shared:,} subtests per browser). This excludes {len(results)-len(matched):,} IDs. "
              "Matching counts do not guarantee the same subtest names. This diagnostic favors pages "
              "all three engines could load, so it does not replace the full file comparison.", "",
              "| Browser | Passed subtests | Reported subtests | All subtests passed and harness OK |",
              "| --- | ---: | ---: | ---: |"]
    for i, name in enumerate(BROWSERS):
        lines.append(f"| {name} | {sum(r[i][1] for r in matched.values()):,} | {shared:,} | "
                     f"{sum(r[i][0] for r in matched.values()):,} |")
    ordinary = [r for key, r in matched.items() if not key.startswith("encoding/")]
    total_other = sum(r[0][2] for r in ordinary)
    lines += ["", "## Sensitivity to generated encoding cases", "",
              "The encoding directory contains large generated tables. This second view excludes that "
              "one directory from the equal-count subset above. Both views retain every other eligible ID.", "",
              "| Browser | IDs | Passed subtests outside encoding | Reported subtests outside encoding |",
              "| --- | ---: | ---: | ---: |"]
    for i, name in enumerate(BROWSERS):
        lines.append(f"| {name} | {len(ordinary):,} | {sum(r[i][1] for r in ordinary):,} | {total_other:,} |")
    areas = Counter()
    for key, r in results.items():
        areas[key.split("/")[0]] += r[0][2]
    lines += ["", "## What contributes most to the subtest counts", "",
              "The ten largest areas by Crowser subtests reported. Large generated tables can dominate raw counts.", "",
              "| Directory | Functional IDs | Crowser passed / reported | Blood passed / reported | Chrome passed / reported |",
              "| --- | ---: | ---: | ---: | ---: |"]
    for area, _ in sorted(areas.items(), key=lambda pair: (-pair[1], pair[0]))[:10]:
        rows = [r for k, r in results.items() if k.startswith(area + "/")]
        cells = [f"{sum(r[i][1] for r in rows):,} / {sum(r[i][2] for r in rows):,}" for i in range(3)]
        lines.append(f"| {area} | {len(rows):,} | " + " | ".join(cells) + " |")
    file = "musl.csv.gz" if musl else "per-file.csv.gz"
    cli = " --musl" if musl else ""
    lines += ["", f"[Crowser rows]({file}) · [Repeated controls](../{control}/recheck.csv.gz) · "
              "[WPT testharness documentation](https://web-platform-tests.org/writing-tests/testharness.html)", "",
              f"Verify with `python3 -B tests/wpt/subtests.py {v}{cli} --check`.", ""]
    return "\n".join(lines)


if __name__ == "__main__":
    p = argparse.ArgumentParser()
    p.add_argument("version")
    p.add_argument("--musl", action="store_true")
    p.add_argument("--check", action="store_true")
    args = p.parse_args()
    if not args.version.startswith("0.") or Path(args.version).name != args.version:
        p.error("Expected a Crowser version")
    text = render(args.version, args.musl)
    out = ROOT / args.version / ("SUBTESTS-MUSL.md" if args.musl else "SUBTESTS.md")
    if args.check:
        if out.read_text(encoding="utf8") != text:
            raise SystemExit("Subtest report differs")
    else:
        out.write_bytes(text.encode())
    print(text, end="")

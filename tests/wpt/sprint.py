"""Compare all completed heavy-JS builds against the same WPT controls."""
import argparse
import csv
import gzip
import io
from collections import Counter, defaultdict

from compare import LABELS, ROOT, read
from recheck import PASS
from same_files import compare, table


def area(path):
    parts = path.split("?", 1)[0].split("/")[:-1]
    depth = 3 if parts[:1] == ["html"] else 2
    return "/".join(parts[:depth]) or "(root)"


def inspect(last):
    controls = read("blood-0.1.1")
    start = table("0.3.0", controls)
    # Dev.15 stopped at the portable CLI regression, before any full
    # comparison. Require every completed inventory, even if it regressed.
    if last == 15:
        raise ValueError("Dev.15 did not complete a native trial")
    versions = ["0.3.0"] + [f"0.3.1-dev.{i}" for i in range(1, last + 1) if i != 15]
    passed = {k: int(r["crowser"] in PASS) for k, r in start.items()}
    for name in versions[1:]:
        current = table(name, controls)
        changes = compare(start, current)
        for key, row in current.items():
            passed[key] += row["crowser"] in PASS

    totals = defaultdict(Counter)
    groups = defaultdict(Counter)
    buf = io.StringIO(newline="")
    writer = csv.writer(buf, lineterminator="\n")
    writer.writerow(["kind", "id", "0.3.0", versions[-1], "blood", "chromium", "builds_passing", "builds"])
    for key in sorted(current):
        kind, path = key
        old = start[key]["crowser"]
        row = current[key]
        new = row["crowser"]
        before, now = old in PASS, new in PASS
        totals[kind].update({
            "before": before, "now": now, "gains": now and not before, "losses": before and not now,
            "became_visible": old == "pass-blank" and new == "pass",
            "became_blank": old == "pass" and new == "pass-blank",
        })
        blood, chrome = row["blood"] in PASS, row["chromium"] in PASS
        if not now and (blood or chrome):
            counts = {"blood": blood, "chrome": chrome, "both": blood and chrome, "either": 1,
                      "never": not passed[key], "timeout": new == "timeout", "lost": before}
            totals[kind].update(counts)
            groups[kind, area(path)].update(counts)
            writer.writerow([kind, path, old, new, row["blood"], row["chromium"], passed[key], len(versions)])
    for kind in LABELS:
        t = totals[kind]
        if (t["before"] + t["gains"] - t["losses"] != t["now"]
                or t["either"] != t["blood"] + t["chrome"] - t["both"]):
            raise ValueError(f"Unbalanced file counts in {kind}")
        for label in ("Blood", "Chrome", "Either"):
            if t[label.lower()] != changes[kind, label]["missing"]:
                raise ValueError(f"Coverage mismatch for {label} in {kind}")
    return versions, totals, groups, changes, gzip.compress(buf.getvalue().encode(), mtime=0)


def render(versions, totals, groups, changes):
    lines = [
        f"# Heavy JavaScript sprint through {versions[-1]}", "",
        f"Compared {len(versions)} native Crowser builds from [0.3.0](../0.3.0/RECHECK.md) through "
        "[the latest full run](RECHECK.md). All 50,743 file IDs and both repeated controls must agree "
        "across builds. A gain or loss compares the two endpoints. Separate retries never replace a score.", "",
        *(["Dev.15 failed the large JSON return check before its full trial. "
           "The [log](../../../WORKLOG.md) records the failure. Dev.16 follows dev.14 in this series.", ""]
          if "0.3.1-dev.16" in versions else []),
        "| Group | Start | Gained | Lost | End | Change |",
        "| --- | ---: | ---: | ---: | ---: | ---: |",
    ]
    for kind, label in LABELS.items():
        t = totals[kind]
        lines.append(f"| {label} | {t['before']:,} | {t['gains']:,} | {t['losses']:,} | "
                     f"{t['now']:,} | {t['now']-t['before']:+,} |")
    v = totals["reftest"]
    lines.extend(["", f"White matches count as passes throughout. {v['became_visible']:,} visual pairs "
                  f"changed from white passes to visible passes and {v['became_blank']:,} changed the other way.", "",
                  "## Reference files still missing", "",
                  "A shared miss means both controls passed the same file. The union counts it once. "
                  "Never passed covers files in that union that failed on every Crowser build here. "
                  "Different builds can fail for different reasons, including a deadline. "
                  "The [missing file inventory](missing.csv.gz) gives both endpoint results and the count of builds passing each file.", "",
                  "| Group | Blood | Chrome | Shared | Union | Never passed | Latest timeouts |",
                  "| --- | ---: | ---: | ---: | ---: | ---: | ---: |"])
    for kind, label in LABELS.items():
        t = totals[kind]
        lines.append(f"| {label} | {t['blood']:,} | {t['chrome']:,} | {t['both']:,} | "
                     f"{t['either']:,} | {t['never']:,} | {t['timeout']:,} |")
    lines.extend(["", "## Progress on the same files", "",
                  "| Group | Reference | Misses at start | Recovered | Lost | Misses at end |",
                  "| --- | --- | ---: | ---: | ---: | ---: |"])
    for kind, label in LABELS.items():
        for ref in ("Blood", "Chrome", "Either"):
            c = changes[kind, ref]
            lines.append(f"| {label} | {ref} | {c['earlier']:,} | {c['gained']:,} | {c['lost']:,} | {c['missing']:,} |")
    lines.extend(["", "## Largest groups of remaining misses", "",
                  "The first two directory levels group related tests. HTML uses three levels. "
                  "Each table lists up to 12 groups by shared misses, then by misses against Blood and by total union. "
                  "These counts describe the selected files. They do not count distinct engine bugs."])
    for kind, label in LABELS.items():
        ranked = [(prefix, c) for (k, prefix), c in groups.items() if k == kind]
        if not ranked:
            continue
        ranked.sort(key=lambda entry: (-entry[1]["both"], -entry[1]["blood"], -entry[1]["either"], entry[0]))
        lines.extend(["", "### " + label, "", "| Directory | Blood | Chrome | Shared | Union | Never passed | Latest timeouts |",
                      "| --- | ---: | ---: | ---: | ---: | ---: | ---: |"])
        for prefix, c in ranked[:12]:
            lines.append(f"| `{prefix}` | {c['blood']:,} | {c['chrome']:,} | {c['both']:,} | "
                         f"{c['either']:,} | {c['never']:,} | {c['timeout']:,} |")
    return "\n".join(lines) + "\n"


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--through", type=int, required=True)
    parser.add_argument("--check", action="store_true")
    parser.add_argument("--preview", action="store_true")
    args = parser.parse_args()
    if args.through < 1:
        parser.error("A development version is required")
    versions, totals, groups, changes, data = inspect(args.through)
    text = render(versions, totals, groups, changes)
    folder = ROOT / versions[-1]
    report = folder / "SPRINT.md"
    missing = folder / "missing.csv.gz"
    if args.check:
        if (report.read_text(encoding="utf8") != text
                or gzip.decompress(missing.read_bytes()) != gzip.decompress(data)):
            raise SystemExit("Sprint report or missing inventory differs")
    elif not args.preview:
        report.write_bytes(text.encode())
        missing.write_bytes(data)
    print(text, end="")


if __name__ == "__main__":
    main()

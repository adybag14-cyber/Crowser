"""Recheck the native CLI and HTTP trial against the release evidence."""
import argparse
from collections import Counter
import json
from pathlib import Path

from compare import JOBS, summarize


ROOT = Path(__file__).resolve().parent


def read(path):
    return json.loads(path.read_bytes())


def render(version):
    name = version + "-cli-http.json"
    run = read(ROOT / "dev" / name)
    controls = read(ROOT / "js" / version / "current" / "interactions.json")
    from js import report
    report.result_check(ROOT / "js" / version / "current" / "interactions.json")
    blood, crowser = run["binaries"]
    if (crowser["name"] != "crowser " + version
            or blood["name"] != "blood-browser 0.1.14"
            or blood["sha256"] != "54abd7f0cb42145f693a6f00c7dc41aefec8b1a920459214084040d1412be7ef"
            or run["cpu"] != controls["cpu"] or run["sample_order"] != ["blood", "crowser"]
            or [v["sha256"] for v in run["binaries"]] != [
                controls["browsers"][k]["sha256"] for k in ("blood", "crowser")]):
        raise ValueError("Different machine, browser or measurement order")
    jobs = [(title, command) for title, command, _ in JOBS] + [("Fetch HTML over loopback", "html")]
    expected = [(mode, title, command) for mode in ("CLI", "HTTP") for title, command in jobs]
    if (len(expected) != 26 or expected != [(j["mode"], j["name"], j["command"]) for j in run["jobs"]]
            or run["runs"] < 20 or run["runs"] % 2 or run["warmup"] != 4):
        raise ValueError("Incomplete trial")
    previous = read(ROOT / "results.json")
    lines = [f"# Crowser {version} and Blood Browser 0.1.14", "",
             f"The trial used {run['cpu']} on Linux x64, four warmups and {run['runs']} measured pairs per row. "
             "The launch order alternated. CLI times include process launch and exit. HTTP times use one warm worker. "
             "Validation happens outside the timer. Each row shows medians in milliseconds and a paired 95% bootstrap interval for Blood time divided by Crowser time. "
             "Intervals crossing 1 are inconclusive.", "",
             "The PDF checks verify one nonempty letter-size page in each browser. Page content may differ. "
             "The two PDF timings are excluded from the win counts.", ""]
    counts = Counter()
    for mode in ("CLI", "HTTP"):
        lines += [f"## {mode}", "", "| Operation | Crowser ms | Blood ms | Ratio | 95% interval | Faster |",
                  "| --- | ---: | ---: | ---: | ---: | --- |"]
        for row, old in zip(run["jobs"], previous["jobs"], strict=True):
            if row["mode"] != mode:
                continue
            if any(row[k] != old[k] for k in ("mode", "name", "command", "check", "canonical_sha256")):
                raise ValueError("Output differs from the recorded fixture for " + row["name"])
            pairs = row["samples_ns"]
            if (len(pairs) != run["runs"] or
                    any(len(p) != 2 or any(type(n) is not int or n < 1 for n in p) for p in pairs)):
                raise ValueError("Invalid pairs for " + row["name"])
            stats = summarize(pairs)
            if row["command"] == "pdf":
                stats["winner"] = "Different output"
                winner = "Unranked"
            else:
                winner = stats["winner"]
                counts[winner] += 1
            if any(row[k] != v for k, v in stats.items()):
                raise ValueError("Inconsistent result for " + row["name"])
            lo, hi = stats["ci95"]
            lines.append(f"| {row['name']} | {stats['crowser_ms']:.3f} | {stats['blood_ms']:.3f} | "
                         f"{stats['ratio']:.3f} | {lo:.3f}–{hi:.3f} | {winner} |")
        lines.append("")
    verdict = ("Crowser led on all 24 comparable jobs." if counts["Crowser"] == 24 else
               f"Of the 24 comparable jobs, Crowser led on {counts['Crowser']}, "
               f"Blood led on {counts['Blood']} and {counts['Unclear']} were inconclusive.")
    lines += [verdict, "",
              f"[Raw pairs and executable digests]({name}) · [Benchmark](../compare.py) · [Verifier](../compare_release.py)", ""]
    return "\n".join(lines)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("version")
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    if Path(args.version).name != args.version or not args.version.startswith("0."):
        parser.error("Expected a version label")
    content = render(args.version)
    target = ROOT / "dev" / (args.version + "-cli-http.md")
    if args.check:
        if content != target.read_text(encoding="utf8"):
            raise ValueError("Report differs")
    else:
        target.write_bytes(content.encode())
    print(content.splitlines()[-3])

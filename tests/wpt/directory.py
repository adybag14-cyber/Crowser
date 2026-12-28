"""Publish a directory diagnostic without merging it into full-run scores."""
import argparse
import csv
import gzip
import hashlib
import io
import re
import subprocess
from pathlib import Path
from compare import ROOT, read
from progress import ok, validate_controls
from report import load, status


def file_count(items):
    return "1 file" if len(items) == 1 else f"{len(items)} files"


def main():
    p = argparse.ArgumentParser()
    p.add_argument("lab", type=Path)
    p.add_argument("binary")
    p.add_argument("run")
    p.add_argument("directory")
    p.add_argument("commit")
    p.add_argument("--baseline", required=True)
    p.add_argument("--kind", choices=["testharness", "reftest"], default="testharness")
    p.add_argument("--profile", choices=["debug", "release"], required=True)
    p.add_argument("--also", action="append", nargs=3, default=[],
                   metavar=("RUN", "DIRECTORY", "KIND"),
                   help="Another complete directory run with the same browser")
    args = p.parse_args()
    if not re.fullmatch(r"[0-9a-f]{40}", args.commit):
        p.error("Pass the full Git revision")
    trial = args.lab / args.binary
    sha = hashlib.sha256(trial.read_bytes()).hexdigest()
    version = subprocess.check_output([str(trial), "version"], text=True).strip().split()[-1]
    if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+-(?:dev|rc)\.[0-9]+", version):
        raise ValueError("Unexpected browser version")
    old = read(args.baseline)
    blood = read("blood-0.1.1")
    validate_controls(blood, old)
    selection = []
    seen = set()
    for run, prefix, kind in [(args.run, args.directory, args.kind), *args.also]:
        directory = prefix.strip("/") + "/"
        if not re.fullmatch(r"[a-zA-Z0-9_-]+(?:/[a-zA-Z0-9_-]+)*/", directory):
            p.error("Expected a directory in the WPT selection")
        if not re.fullmatch(r"[a-zA-Z0-9_.-]+", run) or kind not in ("testharness", "reftest"):
            p.error("Invalid run name or test kind")
        if any(k == kind and (directory.startswith(d) or d.startswith(directory)) for k, d in seen):
            p.error("Overlapping directories in the same group")
        seen.add((kind, directory))
        selection.append((directory, kind, run))
    results = [publish(args, old, blood, directory, kind, run, version, sha)
               for directory, kind, run in selection]
    if args.also:
        summary(args, version, sha, results)


def publish(args, old, blood, directory, category, run, version, sha):
    expected = {key: row for (kind, key), row in old[1].items()
                if kind == category and key.startswith(directory)}
    if not expected:
        raise ValueError("No matching tests")
    current = load(args.lab / "results" / (run + ".jsonl"), expected)
    table = io.StringIO()
    writer = csv.writer(table, lineterminator="\n")
    writer.writerow(["id", args.baseline, version, "blood", "chromium", "passed", "total", "ms"])
    passes = [set() for _ in range(4)]
    for key, before in sorted(expected.items()):
        row = current[key]
        control = blood[1][category, key]
        writer.writerow([key, before["crowser"], status(row), control["blood"],
                         before["chromium"], row.get("passed", ""), row.get("total", ""), row["ms"]])
        for group, passed in zip(passes, (ok(before), row["pass"], ok(control, "blood"), ok(before, "chromium"))):
            if passed:
                group.add(key)
    prev, now, ref, chrome = passes
    dest = ROOT / "diagnostics" / version / (directory.rstrip("/").replace("/", "-") + "-" + category)
    dest.mkdir(parents=True, exist_ok=True)
    (dest / "per-file.csv.gz").write_bytes(gzip.compress(table.getvalue().encode(), mtime=0))
    text = f"""# {directory} directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/{args.commit}) ran every {category} file under `{directory}` from the [pinned selection](../../../../../tests/wpt/README.md). This is a {args.profile} build on Linux x64. The [full {args.baseline} run](../../../{args.baseline}/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser {args.baseline} | {len(prev)} | {len(expected)} |
| Crowser {version} | {len(now)} | {len(expected)} |
| Blood 0.1.1 | {len(ref)} | {len(expected)} |
| Chromium 151 | {len(chrome)} | {len(expected)} |

Crowser gained {file_count(now-prev)} and lost {len(prev-now)} against its baseline. Chromium passed {file_count(chrome-now)} this build missed. Crowser passed {file_count(now-chrome)} Chromium missed. The engines shared {len(chrome & now)} passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `{sha}`.
"""
    (dest / "README.md").write_bytes(text.encode())
    print(text)
    return (directory, category, dest.name, len(expected), len(prev), len(now),
            len(ref), len(chrome), len(now-prev), len(prev-now), len(chrome-now))


def summary(args, version, sha, rows):
    lines = [
        f"# Crowser {version} directory comparisons", "",
        f"The [independent {args.profile} build](https://github.com/adybag14-cyber/Crowser/commit/{args.commit}) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.", "",
        f"The [full {args.baseline} report](../../{args.baseline}/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.", "",
    ]
    for category, title in [("testharness", "Functional"), ("reftest", "Visual")]:
        group = [r for r in rows if r[1] == category]
        if not group:
            continue
        lines.extend([f"## {title}", "",
                      f"| Directory | Files | {args.baseline} | {version} | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |",
                      "| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |"])
        for directory, _, link, *counts in group:
            lines.append(f"| [{directory}]({link}/README.md) | " + " | ".join(map(str, counts)) + " |")
        lines.append("")
    lines.append(f"Native executable SHA-256 is `{sha}`.")
    (ROOT / "diagnostics" / version / "README.md").write_bytes(("\n".join(lines) + "\n").encode())


if __name__ == "__main__":
    main()

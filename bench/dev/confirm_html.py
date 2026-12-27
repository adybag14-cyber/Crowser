"""Confirm the previously unresolved CLI HTML timing on a newer native build.

Run the full 100-pair comparison first. This single-job check uses the
same paired driver, fixture, binary order, warmup and bootstrap. Never
combine these rows with the full comparison to manufacture a win count.
"""
import argparse
import datetime
import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent
sys.path.insert(0, str(ROOT.parent))
from compare import JOBS, cli, digest, measure, summarize


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("blood", type=Path)
    p.add_argument("crowser", type=Path)
    p.add_argument("version")
    args = p.parse_args()
    if not __debug__:
        p.error("Output checks require Python assertions")
    if Path(args.version).name != args.version or not args.version.startswith("0.3.0-dev."):
        p.error("Expected a dev release version")
    prior = json.loads((ROOT / f"{args.version}.json").read_text())
    base = json.loads((ROOT / "0.3.0-dev.40-repeat.json").read_text())
    name, cmd, fixture = JOBS[0]
    if prior["runs"] != 100 or prior["warmup"] != 4 or len(prior["jobs"]) != 26:
        p.error("First run the complete 100-pair comparison with four warmups")
    if base["jobs"][0]["winner"] != "Unclear" or base["jobs"][0]["name"] != name:
        p.error("Unexpected baseline job")
    binaries = [args.blood.resolve(), args.crowser.resolve()]
    for path, recorded in zip(binaries, prior["binaries"]):
        if (digest(path.read_bytes()) != recorded["sha256"]
                or subprocess.check_output([str(path), "version"]).decode().strip() != recorded["name"]):
            p.error("Different binary than the preceding full run")
    if prior["binaries"][0] != base["binaries"][0] or prior["binaries"][1]["name"] != "crowser " + args.version:
        p.error("Unexpected binary identity")
    args.runs = 1000
    args.warmup = 4
    started = datetime.datetime.now(datetime.timezone.utc).isoformat()
    row = measure(name, cmd, fixture, "CLI", [cli(b, cmd, fixture) for b in binaries], args)
    for key in ["name", "command", "mode", "check", "canonical_sha256"]:
        if not row[key] == prior["jobs"][0][key] == base["jobs"][0][key]:
            raise ValueError(f"Changed job or output for {key}")
    if len(row["samples_ns"]) != args.runs or any(min(pair) <= 0 for pair in row["samples_ns"]):
        raise ValueError("Missing samples")
    if any(v != row[k] for k, v in summarize(row["samples_ns"]).items()):
        raise ValueError("Inconsistent result")
    data = {k: prior[k] for k in ("binaries", "sample_order", "platform", "cpu", "python", "cores")}
    data.update(utc=started, runs=args.runs, warmup=args.warmup, jobs=[row])
    dest = ROOT / f"{args.version}-html"
    path = Path(str(dest) + ".json")
    if path.exists():
        raise FileExistsError(path)
    path.write_text(json.dumps(data, indent=2) + "\n", encoding="utf8")
    lo, hi = row["ci95"]
    text = f"""# Fresh CLI HTML confirmation

The [dev.40 repeat](0.3.0-dev.40-repeat.md) left one comparable job inconclusive. This follow-up took 1,000 new pairs for that job alone. Its results are separate from the [full {args.version} trial]({args.version}.md). No other jobs were retimed in this follow-up.

| Job | Blood ms | Crowser ms | Blood / Crowser | 95% interval | Result |
| --- | ---: | ---: | ---: | --- | --- |
| {name} | {row['blood_ms']:.3f} | {row['crowser_ms']:.3f} | {row['ratio']:.3f} | {lo:.3f} to {hi:.3f} | {row['winner']} |

The [driver](confirm_html.py) uses four warmup pairs and alternates launch order. Both executables start a fresh process per sample. The driver checks exact HTML bytes after each pair and verifies the output digest against both earlier runs. The interval uses 2,000 paired bootstrap resamples of the ratio of medians. A ratio above one favors Crowser. An interval crossing one is inconclusive.

[Raw pairs and binary hashes]({path.name})
"""
    Path(str(dest) + ".md").write_text(text, encoding="utf8")
    print(text)


if __name__ == "__main__":
    main()

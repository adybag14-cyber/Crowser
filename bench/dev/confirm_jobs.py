"""Follow up on every inconclusive job left by the new all-job trial.

First run confirm_html.py to resolve the dev.40 question using the new binary.
This driver never reruns an existing confirmation or changes the main report.
"""
import argparse
import contextlib
import datetime
import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent
sys.path.insert(0, str(ROOT.parent))
from compare import JOBS, cli, digest, fixture, http_job, measure, resident, summarize


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("blood", type=Path)
    p.add_argument("crowser", type=Path)
    p.add_argument("version")
    args = p.parse_args()
    version = args.version
    if not __debug__ or Path(version).name != version or not version.startswith("0.3.0-dev."):
        p.error("Expected a dev release version and Python assertions")
    full = json.loads((ROOT / f"{version}.json").read_text())
    html = json.loads((ROOT / f"{version}-html.json").read_text())
    if (full["runs"], full["warmup"], len(full["jobs"])) != (100, 4, 26):
        p.error("First run all browser jobs with 100 timed pairs")
    paths = [args.blood.resolve(), args.crowser.resolve()]
    if full["binaries"] != html["binaries"] or len(full["binaries"]) != len(paths):
        p.error("Mismatched binaries")
    for path, meta in zip(paths, full["binaries"]):
        if digest(path.read_bytes()) != meta["sha256"] or subprocess.check_output(
                [str(path), "version"]).decode().strip() != meta["name"]:
            p.error("Different binary than the preceding run")
    dest = ROOT / f"{version}-followup.json"
    if dest.exists():
        raise FileExistsError(dest)
    rows = []
    args.runs, args.warmup = 1000, 4
    start = datetime.datetime.now(datetime.timezone.utc).isoformat()
    with fixture() as url:
        jobs = {name: (cmd, job) for name, cmd, job in JOBS}
        jobs["Fetch HTML over loopback"] = ("html", dict(url=url))
        for prev in full["jobs"]:
            if prev["winner"] != "Unclear":
                continue
            mode, name = prev["mode"], prev["name"]
            cmd, job = jobs[name]
            existing = mode == "CLI" and name == JOBS[0][0]
            if existing:
                row = html["jobs"][0]
            else:
                with contextlib.ExitStack() as stack:
                    if mode == "CLI":
                        calls = [cli(binary, cmd, job) for binary in paths]
                    else:
                        calls = [http_job(stack.enter_context(resident(binary)), cmd, job)
                                 for binary in paths]
                    row = measure(name, cmd, job, mode, calls, args)
            for key in ("name", "command", "mode", "check", "canonical_sha256"):
                if row[key] != prev[key]:
                    raise ValueError(f"Unexpected output or job for {key}")
            pairs = row["samples_ns"]
            if len(pairs) != 1000 or any(len(pair) != 2 or min(pair) <= 0 for pair in pairs):
                raise ValueError("Unexpected samples")
            if any(row[k] != v for k, v in summarize(pairs).items()):
                raise ValueError("Inconsistent statistics")
            rows.append((prev, row, existing))

    result = {k: full[k] for k in ["binaries", "sample_order", "platform", "cpu", "python", "cores"]}
    result.update(utc=start, runs=1000, warmup=4, jobs=[r for _, r, existing in rows if not existing])
    dest.write_text(json.dumps(result, indent=2) + "\n", encoding="utf8")
    lines = ["# Follow-up on inconclusive browser jobs", "",
             f"Every inconclusive job in the [100-pair {version} trial]({version}.md) appears below. The [CLI HTML confirmation]({version}-html.md) already had 1,000 pairs from these binaries. The [follow-up driver](confirm_jobs.py) verified and reused those samples and collected 1,000 pairs each for the remaining rows. It uses four warmups and the same alternating order, output checks and paired bootstrap as the full trial.", "",
             "This follow-up selects jobs from a previous measurement. It does not give a 1,000-pair result for the entire suite. The 95% intervals describe individual jobs. Ratios above one favor Crowser.", "",
             "| Mode | Job | Original ratio | Blood ms | Crowser ms | Follow-up ratio | 95% interval | Result |",
             "| --- | --- | ---: | ---: | ---: | ---: | --- | --- |"]
    for prev, row, existing in rows:
        lo, hi = row["ci95"]
        lines.append(f"| {row['mode']} | {row['name']} | {prev['ratio']:.3f} | {row['blood_ms']:.3f} | {row['crowser_ms']:.3f} | {row['ratio']:.3f} | {lo:.3f} to {hi:.3f} | {row['winner']} |")
    lines.extend(["", f"[CLI HTML samples]({version}-html.json) · [Other new samples]({dest.name})", ""])
    report = "\n".join(lines)
    dest.with_suffix(".md").write_text(report, encoding="utf8")
    print(report)


if __name__ == "__main__":
    main()

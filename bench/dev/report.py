"""Verify a development benchmark against the fixed release jobs and publish all rows."""
import json
import sys
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parent
sys.path.insert(0, str(ROOT.parent))
from compare import summarize

def verify(run, reference):
    if run["sample_order"] != ["blood", "crowser"] or run["binaries"][0] != reference["binaries"][0]:
        raise ValueError("Different reference executable or binary order")
    if len(run["jobs"]) != len(reference["jobs"]) or len(run["jobs"]) != 26:
        raise ValueError("Incomplete inventory")
    for row, old in zip(run["jobs"], reference["jobs"]):
        for key in ("name", "mode", "command", "check", "canonical_sha256"):
            if row[key] != old[key]:
                raise ValueError("Output or job differs at " + row["name"])
        pairs = row["samples_ns"]
        if len(pairs) != run["runs"] or not all(len(p) == 2 and min(p) > 0 for p in pairs):
            raise ValueError("Invalid timing sample")
        computed = summarize(pairs)
        if row["command"] == "pdf":
            computed["winner"] = "Different output"
        if any(row[k] != value for k, value in computed.items()):
            raise ValueError("Timing summary differs at " + row["name"])


def main():
    label = sys.argv[1]
    run = json.loads((ROOT / f"{label}.json").read_text())
    reference = json.loads((ROOT.parent / "replication.json").read_text())
    verify(run, reference)
    binary = run["binaries"][1]
    if binary["name"] != "crowser " + label:
        raise ValueError("Version mismatch")
    wpt = ROOT.parent / "wpt" / label / "summary.json"
    if wpt.exists() and json.loads(wpt.read_text())["crowser_sha256"] != binary["sha256"]:
        raise ValueError("Timing and WPT used different builds")
    counts = Counter(row["winner"] for row in run["jobs"])
    lines = [
        f"# Crowser {label} native browser timings", "",
        f"On {run['cpu']}, {run['runs']} pairs per job gave **{counts['Crowser']} Crowser wins**, **{counts['Blood']} Blood wins** and **{counts['Unclear']} inconclusive results** out of 24 comparable jobs. The two PDF jobs check document structure but produce different output, so both remain unranked.", "",
        "The previous 0.2.2 measurement is a separate run. Its outcomes do not carry forward to this executable. These are browser timings for fixed inputs. The standalone language microbenchmarks do not measure Crowser.", "",
        "## Medians", "",
        "| Mode | Job | Blood ms | Crowser ms | Blood / Crowser | 95% interval | Result |",
        "| --- | --- | ---: | ---: | ---: | ---: | --- |"
    ]
    for row in run["jobs"]:
        lo, hi = row["ci95"]
        lines.append(f"| {row['mode']} | {row['name']} | {row['blood_ms']:.3f} | {row['crowser_ms']:.3f} | {row['ratio']:.3f} | {lo:.3f} to {hi:.3f} | {row['winner']} |")
    lines.extend(["", "## Method", "",
        f"The [paired driver](../compare.py) alternates which binary runs first. Each job has {run['warmup']} warmups. Fresh CLI processes include startup. Resident HTTP jobs reuse a server and connection. Network jobs use a loopback origin. The output check follows each timed pair. The ratio is the median Blood time divided by the median Crowser time. An interval including 1 is inconclusive. Intervals use 2,000 paired bootstrap resamples.", "",
        "The Linux x64 build used optimization level 3, fat LTO, one codegen unit, panic abort and target-cpu=native. These timings apply only to this native executable. Portable archives use different CPU settings.", "",
        f"- {binary['name']} SHA-256 `{binary['sha256']}`",
        f"- {run['binaries'][0]['name']} SHA-256 `{run['binaries'][0]['sha256']}`",
        "", f"[Samples and environment]({label}.json) · [Stable release results](../REPLICATION.md)", ""])
    (ROOT / f"{label}.md").write_text("\n".join(lines),encoding="utf8")
    print(lines[2])

if __name__ == "__main__":
    main()

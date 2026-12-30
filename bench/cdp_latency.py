"""Validate and summarize three-way warm CDP measurements."""
import argparse
import hashlib
import itertools
import json
from pathlib import Path
import random
from statistics import median

ROOT = Path(__file__).resolve().parent
ENGINES = ("crowser", "blood", "chrome")


def interval(rows, other):
    """Bootstrap full rounds, preserving the three measurements in each."""
    rng = random.Random(142 + other)
    values = []
    for _ in range(2000):
        sample = rng.choices(rows, k=len(rows))
        values.append(median(r[other] for r in sample) / median(r[0] for r in sample))
    values.sort()
    low, high = values[49], values[1949]
    verdict = "Faster" if low > 1 else "Slower" if high < 1 else "Unclear"
    return f"{verdict} ({low:.2f}–{high:.2f})", verdict


def render(data, version):
    runs = data["runs"]
    if runs != 300 or data["warmup"] != 12 or len(data["jobs"]) != 8:
        raise ValueError("Expected eight jobs with twelve warmups and 300 rounds each")
    if set(map(tuple, data["orders"])) != set(itertools.permutations(ENGINES)) or len(data["orders"]) != 6:
        raise ValueError("Each launch order must appear once per cycle")
    if hashlib.sha256((ROOT / "cdp_latency.mjs").read_bytes()).hexdigest() != data["script"]:
        raise ValueError("The driver has changed since this run")
    # The 0.3.2 WPT release report uses Chrome 159 and Blood 0.1.12.
    # The dedicated latency series keeps Chrome 151 and Blood 0.1.1.
    native_trial = version == "0.3.2" or version.startswith("0.3.2-dev.")
    baseline = "0.3.1" if native_trial else version
    meta = json.loads((ROOT / "wpt" / baseline / "summary.json").read_text())
    if native_trial:
        # These trials use the same control executables as the stable comparison.
        # Validate the candidate against the independent JavaScript runs.
        folder = ROOT / "js" / version
        for file in ("interactions.json", "repeat-interactions.json", "frameworks.json"):
            engines = json.loads((folder / file).read_bytes())["browsers"]
            for name in ENGINES:
                for field in ("sha256", "product"):
                    if data["browsers"][name][field] != engines[name][field]:
                        raise ValueError(f"{name} {field} differs from {file}")
        if data["browsers"]["crowser"]["product"] != "Crowser/" + version:
            raise ValueError("Unexpected Crowser version")
        meta["crowser_sha256"] = engines["crowser"]["sha256"]
    blood = json.loads((ROOT / "wpt" / "blood-0.1.1" / "summary.json").read_text())
    for name, expected in zip(ENGINES, (meta["crowser_sha256"], blood["blood_sha256"], meta["chromium_sha256"])):
        if data["browsers"][name]["sha256"] != expected:
            raise ValueError(f"Unexpected {name} binary")
    lines = [f"# Crowser {version} on live DevTools connections", "",
             "Each browser stayed open. The same Node driver sent CDP commands to all three. "
             "Every run checked the returned values or every decoded RGBA pixel. "
             "Times include the local WebSocket round trip and protocol handling. Lower is faster.", "",
             "| Operation | Crowser ms | Blood ms | Chrome ms | Crowser vs Blood | Crowser vs Chrome |",
             "| --- | ---: | ---: | ---: | --- | --- |"]
    verdicts = [[], []]
    names = set()
    for job in data["jobs"]:
        rows = job["samples_ns"]
        if job["label"] in names or len(rows) != runs or any(
            len(r) != 3 or any(type(n) is not int or n <= 0 for n in r) for r in rows
        ):
            raise ValueError("Missing, repeated or invalid latency data")
        names.add(job["label"])
        medians = [median(c) / 1e6 for c in zip(*rows)]
        results = []
        for other in [1, 2]:
            detail, result = interval(rows, other)
            results.append(detail)
            verdicts[other-1].append(result)
        lines.append("| " + " | ".join([job["label"], *(f"{n:.3f}" for n in medians), *results]) + " |")
    lines.append("")
    for name, outcomes in zip(("Blood", "Chrome"), verdicts):
        faster, slower, unclear = (outcomes.count(x) for x in ("Faster", "Slower", "Unclear"))
        statement = f"Crowser was faster than {name} on **{faster} of {len(outcomes)}** operations."
        if slower:
            statement += f" {name} was faster on {slower}."
        if unclear:
            statement += f" The comparison was inconclusive on {unclear}."
        lines.append(statement)
        lines.append("")
    lines.extend([
        "## What the intervals measure", "",
        "The table shows medians. Each interval is a 95% bootstrap interval for the reference median divided by "
        "Crowser’s median. An interval spanning 1 is inconclusive. The bootstrap resamples complete rounds "
        "2,000 times. These intervals describe variation during one run on one computer.", "",
        "Each operation had 12 warmups and 300 measured rounds. All six browser orders were used equally. "
        "Navigation used a fresh loopback URL, waited for load and verified the title, paragraph count and last "
        "paragraph. The other operations refreshed their fixture every 24 rounds outside the timed section. "
        "The timer includes the evaluation request, any compilation and the reply. Engines can reuse bytecode. Crowser caches up to eight short expressions per realm and evaluates each request against the live page. PNG checks compare the complete image "
        "against the expected 640 × 480 color blocks after timing stops.", "",
        f"The lab ran the CPU-native Rust binary, Blood Browser 0.1.1 and Chrome for Testing headless shell "
        f"{meta['chromium']} under Linux x86-64 on {data['cpu']} with Node {data['node']}. The run used "
        "an unprivileged account with isolated loopback networking. "
        + ("Engine hashes match the three JavaScript runs. " if native_trial else "Engine hashes match the WPT run. ")
        +
        "The release archives use portable CPU settings.", "",
        (f"The [JavaScript rendering comparison](../js/{version}/README.md) covers heavier workloads. "
         if version.startswith("0.3.1-dev.") or version == "0.3.1" or native_trial else
         "The [CLI and HTTP comparison](" + version + "-repeat.md) measures separate workloads. ")
        + "These eight local jobs do not predict throughput on arbitrary websites.", "",
        f"[Timings in nanoseconds]({version}-cdp-latency.json) · [Driver](../cdp_latency.mjs) · "
        "[Lab setup](../../tests/wpt/README.md) · [Report generator](../cdp_latency.py)", "",
    ])
    return "\n".join(lines)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("version")
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    path = ROOT / "dev" / f"{args.version}-cdp-latency.json"
    md = path.with_suffix(".md")
    text = render(json.loads(path.read_text(encoding="utf8")), args.version)
    if args.check:
        if text != md.read_text(encoding="utf8"):
            raise SystemExit("Latencies differ from the report")
    else:
        md.write_bytes(text.encode())
    print("\n".join(text.splitlines()[4:18]))

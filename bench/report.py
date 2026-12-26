"""Turn a verified compare.py run into the checked-in benchmark report."""
import json
from pathlib import Path

ROOT=Path(__file__).parent
data=json.loads((ROOT/"results.json").read_text(encoding="utf8"))
lines=["# Crowser and Blood Browser", "",
       "All times below are median milliseconds per completed job. Smaller is faster. "
       "The ratio divides Blood time by Crowser time, so values above 1 favour Crowser.", ""]
for mode,title in [("CLI","Fresh CLI processes"),("HTTP","Resident HTTP workers")]:
    entries=[r for r in data["jobs"] if r["mode"]==mode]
    winners=[r.get("winner") for r in entries]
    lines.extend([f"## {title}", "",
        f"Crowser led on **{winners.count('Crowser')}** workloads and Blood on **{winners.count('Blood')}**. "
        f"**{winners.count('Unclear')}** were inconclusive. PDF timings are shown separately from the win count.","",
        "| Browser job | Blood (ms) | Crowser (ms) | Ratio | 95% interval | Result |",
        "| --- | ---: | ---: | ---: | ---: | --- |"])
    for entry in entries:
        if "excluded" in entry:
            lines.append(f"| {entry['name']} | — | — | — | — | Output check failed |")
            continue
        lo,hi=entry["ci95"]
        difference=entry["winner"]=="Different output"
        ratio="—" if difference else f'{entry["ratio"]:.2f}×'
        interval="—" if difference else f"{lo:.2f}–{hi:.2f}"
        lines.append(f"| {entry['name']} | {entry['blood_ms']:.3f} | {entry['crowser_ms']:.3f} | {ratio} | {interval} | {entry['winner']} |")
    lines.append("")
lines.extend(["## How to read this comparison","",
    "One machine ran both Linux x64 programs under WSL2. The comparison includes differences in DOM, "
    "JavaScript, layout, networking and packaging. It cannot isolate the effect of Rust, Blood or a single compiler option.","",
    "Each CLI observation includes starting the executable, processing one page and reading its output. "
    "HTTP observations use one resident worker per program, one request at a time and a persistent client connection. "
    "Both services run with warm workers. The network fixture uses an independent local HTTP server. All other inputs are literal HTML.","",
    f"Each row has {data['warmup']} warm-up pairs followed by {data['runs']} measured pairs. "
    "The first program alternates by pair. The interval is the 2.5th to 97.5th percentile of 2,000 paired bootstrap resamples of the ratio of medians. "
    "An interval spanning 1 is marked unclear. Intervals describe variability in this run only. No adjustment was made for testing multiple workloads.","",
    "Every pair is checked outside the timed region. Text, HTML, Markdown and CSV must match byte for byte. "
    "Structured results must match after JSON parsing. PNG checks compare all decoded RGB pixels for the same 640 × 480 colour blocks. "
    "This fixture exercises solid fills and encoding. It says little about photographic images or text shaping. "
    "PDF checks verify a nonempty page and its dimensions. The PDF backends produce different documents, so there is no PDF winner.","",
    "## Build and host","",
    f"- Measured {data['utc']} on {data['cpu']} with {data['cores']} visible logical CPUs.",
    f"- {data['platform']}, Python {data['python']}.",
    "- Crowser source at [934c7ee](https://github.com/adybag14-cyber/Crowser/commit/934c7ee1a38129ffc10ed4304571d9f63a275ec9). Rust 1.99.0, opt-level 3, fat LTO, one codegen unit, panic abort and native CPU targeting.",
    "- Blood Browser from the [official v0.1.1 Linux x64 release](https://github.com/context-dot-dev/blood-browser/releases/tag/v0.1.1). The archive was checked against the release SHA256SUMS. This is the published build, which may target a wider range of CPUs.",""])
for b in data["binaries"]:
    lines.append(f"- {b['name']} • {b['bytes']:,} bytes • SHA-256 `{b['sha256']}`")
lines.extend(["","## Reproduce","",
    "See [the test instructions](../TESTING.md) for setup. The [driver](compare.py) defines all inputs and checks. "
    "The [raw results](results.json) record both binary digests, output digests, medians, intervals and every measured pair in nanoseconds, Blood first in each array.",""])
(ROOT/"RESULTS.md").write_text("\n".join(lines),encoding="utf8")

"""Turn a verified compare.py run into the checked-in benchmark report."""
import json
import argparse
from pathlib import Path
from statistics import median

ROOT=Path(__file__).parent
parser=argparse.ArgumentParser()
group=parser.add_mutually_exclusive_group()
group.add_argument("--portable", action="store_true", help="Report on the distributed Linux musl x64 executable")
group.add_argument("--replication", action="store_true", help="Use the second native run with 1000 pairs per job")
group.add_argument("--gnu",action="store_true",help="Report on the distributed Linux glibc x64 executable")
args=parser.parse_args()
if not __debug__:
    parser.error("enable assertions to verify benchmark data")
source="replication.json" if args.replication else "gnu.json" if args.gnu else "portable.json" if args.portable else "results.json"
out="REPLICATION.md" if args.replication else "GNU.md" if args.gnu else "PORTABLE.md" if args.portable else "RESULTS.md"
data=json.loads((ROOT/source).read_text(encoding="utf8"))
previous=json.loads((ROOT/"history/v0.1.0-native.json").read_text(encoding="utf8"))
build="gnu" if args.gnu else "musl" if args.portable else "native"
baseline=json.loads((ROOT/f"history/v0.2.1-{build}.json").read_text(encoding="utf8"))
if args.replication:
    primary=json.loads((ROOT/"results.json").read_text(encoding="utf8"))
    assert data["binaries"]==primary["binaries"]
    assert data["runs"]==1000 and primary["runs"]==100 and data["warmup"]==primary["warmup"]
    assert [(j["mode"],j["name"],j["canonical_sha256"]) for j in primary["jobs"]]==[
            (j["mode"],j["name"],j["canonical_sha256"]) for j in data["jobs"]]
assert data["binaries"][1]["name"]=="crowser 0.2.2"
assert previous["binaries"][0]==baseline["binaries"][0]==data["binaries"][0]
assert baseline["binaries"][1]["name"]=="crowser 0.2.1"
assert len(data["jobs"])==len(previous["jobs"])==len(baseline["jobs"])==26
for now, earlier, initial in zip(data["jobs"], baseline["jobs"], previous["jobs"]):
    for key in ("name","mode","command","check","canonical_sha256"):
        assert now[key]==earlier[key]==initial[key], (key,now["name"])
    assert len(now["samples_ns"])==data["runs"] and len(earlier["samples_ns"])==baseline["runs"]
for trial in [previous,baseline,data]:
    assert trial["sample_order"]==["blood","crowser"]
    for row in trial["jobs"]:
        pairs=row["samples_ns"]
        assert len(pairs)==trial["runs"] and all(len(pair)==2 and min(pair)>0 for pair in pairs)
        x,y=map(median,zip(*pairs))
        assert (x/1e6,y/1e6,x/y)==(row["blood_ms"],row["crowser_ms"],row["ratio"])
        lo,hi=row["ci95"]
        winner="Crowser" if lo>1 else "Blood" if hi<1 else "Unclear"
        assert row["winner"]==("Different output" if row["command"]=="pdf" else winner)
flavour=("Portable Linux glibc x64 release • Rust 1.99.1 with baseline CPU support. Both programs used the same Ubuntu 22.04.5 root filesystem with glibc 2.35, an isolated loopback network and the same Linux kernel. This is a different system environment than the original Ubuntu 20.04 trials." if args.gnu else
         "Portable Linux musl x64 release • Rust 1.99.1 with baseline CPU support." if args.portable else
         "Local Linux x64 release build • Rust 1.99.0 with native CPU targeting.")
lines=["# Crowser 0.2.2 and Blood Browser 0.1.1", "",flavour,"",
       "All times below are median milliseconds per completed job. Smaller is faster. "
       "The ratio divides Blood time by Crowser time, so values above 1 favour Crowser.", ""]
if args.replication:
    lines.extend(["The [first native run](RESULTS.md) left four comparisons inconclusive. This separate repeat increased every job to 1,000 pairs, including the earlier winners, with the same executables, inputs, output validation and ordering. The trials are reported separately. The repeat was chosen after reviewing the first run.",""])
elif not args.gnu and not args.portable:
    lines.extend(["See the [1,000-pair repeat](REPLICATION.md) for a second trial of every workload. The report below retains the first 100-pair result for each job.",""])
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
        interval="—" if difference else f"{lo:.3f}–{hi:.3f}"
        lines.append(f"| {entry['name']} | {entry['blood_ms']:.3f} | {entry['crowser_ms']:.3f} | {ratio} | {interval} | {entry['winner']} |")
    lines.append("")
if args.replication:
    lines.extend(["## Results across the two native runs","",
        "| Mode | Job | First 100 pairs | Next 1,000 pairs | First ratio | Second ratio |",
        "| --- | --- | --- | --- | ---: | ---: |"])
    for first,later in zip(primary["jobs"],data["jobs"]):
        if first["command"]!="pdf":
            lines.append(f'| {later["mode"]} | {later["name"]} | {first["winner"]} | {later["winner"]} | {first["ratio"]:.3f}× | {later["ratio"]:.3f}× |')
    lines.append("")
elif not args.portable and not args.gnu:
    lines.extend(["## Previously slower or inconclusive jobs","",
         "The workload definitions and output checks match the [0.1.0 run](history/v0.1.0-native.json) and [0.2.1 native run](history/v0.2.1-native.json). The 0.1.0 run used 30 pairs. The 0.2 releases used 100 pairs. The [0.2.0 samples](history/v0.2.0-native.json) are also available. Each cell compares Crowser to Blood in that experiment. Absolute times vary between runs.","",
         "| Mode | Workload | 0.1.0 | 0.2.1 | 0.2.2 | Latest ratio |",
         "| --- | --- | --- | --- | --- | ---: |"])
    for old,middle,new in zip(previous["jobs"],baseline["jobs"],data["jobs"]):
        if old["winner"] in ("Blood","Unclear"):
            lines.append(f'| {new["mode"]} | {new["name"]} | {old["winner"]} | {middle["winner"]} | {new["winner"]} | {new["ratio"]:.2f}× |')
if args.gnu or args.portable:
    lines.extend([f"The [0.2.1 {build} samples](history/v0.2.1-{build}.json) cover the same jobs with the previous release.", ""])
lines.extend(["", "## Changes from 0.2.1", "",
                  "The two releases ran in separate paired trials against the same Blood executable. Each ratio uses the corresponding Blood median. Changes in host load can affect the ratios.", "",
                  "| Mode | Job | 0.2.1 (ms) | 0.2.2 (ms) | Blood / 0.2.1 | Blood / 0.2.2 |",
                  "| --- | --- | ---: | ---: | ---: | ---: |"])
for first,latest in zip(baseline["jobs"],data["jobs"]):
    if first["command"]!="pdf":
        lines.append(f'| {latest["mode"]} | {latest["name"]} | {first["crowser_ms"]:.3f} | {latest["crowser_ms"]:.3f} | {first["ratio"]:.2f}× | {latest["ratio"]:.2f}× |')
if not args.portable and not args.gnu:
    lines.extend(["","The [standard Linux glibc report](GNU.md) and [static Linux musl report](PORTABLE.md) cover the distributed binaries.",""])
else:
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
    "- Crowser source at [fea22f6](https://github.com/adybag14-cyber/Crowser/commit/fea22f6f1a186e6a2c2cc820e580769ad28c3801). All profiles use opt-level 3, fat LTO, one codegen unit and panic abort.",
    "- Blood Browser from the [official v0.1.1 Linux x64 release](https://github.com/context-dot-dev/blood-browser/releases/tag/v0.1.1). The archive was checked against the release SHA256SUMS. This is the published build, which may target a wider range of CPUs.",""])
for b in data["binaries"]:
    lines.append(f"- {b['name']} • {b['bytes']:,} bytes • SHA-256 `{b['sha256']}`")
lines.extend(["","## Reproduce","",
    "See [the test instructions](../TESTING.md) for setup. The [driver](compare.py) defines all inputs and checks. "
    f"The [raw results]({source}) record both binary digests, output digests, medians, intervals and every measured pair in nanoseconds, Blood first in each array.",""])
(ROOT/out).write_text("\n".join(lines),encoding="utf8")

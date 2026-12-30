"""Verify alternating Linux memory samples for two Crowser builds."""
from argparse import ArgumentParser
import hashlib
from datetime import datetime
import json
from pathlib import Path
import re
from statistics import median

ROOT = Path(__file__).resolve().parent
APPS = ("react", "vue", "preact", "svelte")
VERSIONS = (89, 90)


def digest(file):
    h = hashlib.sha256()
    with file.open("rb") as handle:
        for chunk in iter(lambda:handle.read(1048576), b""):
            h.update(chunk)
    return h.hexdigest()


def point(record, name):
    sample = record[name]
    tree = sample["process"]
    heap = sample["heap"]
    if not (0 < heap["usedSize"] <= heap["totalSize"] and tree["processes"] == 1 and
            0 < tree["pss"] <= tree["rss"] == tree["rootRSS"] <= tree["peak"] and
            0 < tree["anon"] <= tree["rss"]):
        raise ValueError(f"Invalid sample at {name}")
    return heap["usedSize"], tree["anon"] / 1024, tree["pss"] / 1024


def report(source, tag, rounds, hashes):
    reference = json.loads((ROOT/"0.3.2-dev.89"/"frameworks.json").read_bytes())
    manifest = {r["id"]: r for r in reference["manifest"]["entries"]}
    if hashes[89] != reference["browsers"]["crowser"]["sha256"] or hashes[89] == hashes[90]:
        raise ValueError("Unexpected baseline or repeated binary")
    samples = {}
    sequence = []
    drivers = {s:digest(ROOT/f"idle_{s}.mjs") for s in ("framework","heap")}

    def load(name, version, driver):
        raw = (source/f"{tag}-{name}.json").read_bytes()
        info = json.loads(raw)
        identity = dict(product=f"Crowser/0.3.2-dev.{version}", sha256=hashes[version], flags=[])
        if info["browser"] != identity or info["driver"] != drivers[driver]:
            raise ValueError(f"{name} has different inputs")
        sequence.append(datetime.fromisoformat(info["utc"].replace("Z", "+00:00")))
        samples[name] = info
        return info

    for i in range(rounds):
        for j, app in enumerate(APPS):
            for v in (VERSIONS[::-1] if (i+j)%2 else VERSIONS):
                r = load(f"{app}-{i}-{v}", v, "framework")
                if r["entry"] != manifest[app]:
                    raise ValueError(f"Unexpected bundle for {app}")
                for step in ("loaded","updated","idle","restored"):
                    point(r,step)

    lines = ["# Quiet tabs on optimized Linux builds", "",
        "Both executables used Rust 1.99 with level 3 optimization, fat LTO, one code generation "
        "unit, panic abort and native CPU targeting. Each ran from a separate verified copy on the "
        "same private tmpfs. Other test work was active on the machine. This study measures "
        "memory and does not compare speed.", "",
        f"Each row gives medians from {rounds} separate processes per build. "
        "The launch order alternated. Each application began with 1,000 keyed rows and updated "
        "100. The driver checked all row values before and after a 3.2-second pause, then verified "
        "a restore. The application trial never requested garbage collection.", "",
        "## Anonymous resident memory", "",
        "Values are MiB. The change column compares the two builds after the pause. "
        "Differences are descriptive. A smaller managed heap does not always reduce resident memory.", "",
        "| Framework | Dev.89 updated | Dev.89 idle | Dev.90 updated | Dev.90 idle | Idle change |",
        "| --- | ---: | ---: | ---: | ---: | ---: |"]

    def values(app, index):
        return [median(point(samples[f"{app}-{i}-{v}"],stage)[index] for i in range(rounds))
                for v in VERSIONS for stage in ("updated","idle")]

    def append_table(index):
        for name in APPS:
            a,b,c,d = values(name,index)
            lines.append(f"| {name} | {a:.2f} | {b:.2f} | {c:.2f} | {d:.2f} | {d-b:+.2f} |")

    append_table(1)
    lines += ["","## Process-tree proportional memory (MiB)","",
              "| Framework | Dev.89 updated | Dev.89 idle | Dev.90 updated | Dev.90 idle | Idle change |",
              "| --- | ---: | ---: | ---: | ---: | ---: |"]
    append_table(2)
    lines += ["","## Managed heap (bytes)","",
              "| Framework | Dev.89 updated | Dev.89 idle | Dev.90 updated | Dev.90 idle |",
              "| --- | ---: | ---: | ---: | ---: |"]
    for app in APPS:
        lines.append("| "+app+" | "+" | ".join(f"{h:,.0f}" for h in values(app,0))+" |")

    lines += ["","## Idle collection and in-flight work","",
        "A separate two-tab check releases a 45,000-object cycle. It checks listeners, weak maps and "
        "reachable cycles in both tabs, then confirms that the other page stays usable after closure. "
        "Explicit collection follows the idle reading. Heap values are bytes.", "",
        "| Version | Activity before pause | Released | Idle | After explicit collection |",
        "| --- | --- | ---: | ---: | ---: |"]
    for v, mode in [(89,"baseline"),(90,"check"),(90,"active"),(90,"pending")]:
        info = load("graph-"+mode, v, "heap")
        if info["mode"] != mode or info["count"] != 45000 or info["pause"] < 3090:
            raise ValueError("Different graph or pause")
        start, idle, explicit = [point(info,k)[0] for k in ("released","idle","explicit")]
        if mode == "active" and (len(info["pulses"]) != 6 or
                any(p["heap"]["usedSize"] < .9*start for p in info["pulses"])):
            raise ValueError("Collection during active work")
        if mode == "pending" and point(info,"pending")[0] < .9*start:
            raise ValueError("Collection during a pending evaluation")
        if start-explicit <= 1048576 or (v==90 and start-idle <= .8*(start-explicit)):
            raise ValueError("Unverified graph collection")
        lines.append(f"| dev.{v} | {mode} | {start:,} | {idle:,} | {explicit:,} |")
    if sorted(sequence) != sequence or len(sequence) != len(set(sequence)):
        raise ValueError("Reordered run")
    lines += ["","[All observations and binary hashes](samples.json) · "
              "[Framework driver](../../../bench/js/idle_framework.mjs) · "
              "[Two-tab driver](../../../bench/js/idle_heap.mjs)",""]
    return {"README.md":"\n".join(lines).encode(),
            "samples.json":(json.dumps(dict(rounds=rounds, hashes=hashes, drivers=drivers, samples=samples),
                                      indent=2)+"\n").encode()}


if __name__ == "__main__":
    p = ArgumentParser(description=__doc__)
    p.add_argument("source", type=Path)
    p.add_argument("output", type=Path)
    p.add_argument("previous", type=Path)
    p.add_argument("current", type=Path)
    p.add_argument("--tag", default="idle-native90")
    p.add_argument("--rounds", type=int, default=4, choices=(2,4))
    p.add_argument("--check", action="store_true")
    args = p.parse_args()
    if not re.fullmatch("[a-z0-9-]+",args.tag):
        p.error("Invalid sample tag")
    results = report(args.source, args.tag, args.rounds, {89:digest(args.previous),90:digest(args.current)})
    if not args.check:
        args.output.mkdir(parents=True)
    for file, payload in results.items():
        target = args.output/file
        if args.check:
            if target.read_bytes()!=payload:
                raise ValueError(f"Stale {file}")
        else:
            with target.open("xb") as out:
                out.write(payload)
    print(results["README.md"].decode().split("## Process-tree")[0].split("Idle change |")[1])

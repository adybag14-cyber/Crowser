"""Verify the same deterministic encoding sample with two and ten workers."""
from argparse import ArgumentParser
from collections import Counter
import csv
import gzip
from hashlib import sha256
import json
from pathlib import Path

from dashboard_collect import complete, direct
from dashboard_compare import named
from dashboard_explorer import load_report


PRODUCTS = ("crowser", "blood")


def selected(folder):
    with gzip.open(folder / "urls.csv.gz", "rt", encoding="utf8", newline="") as stream:
        rows = {r["id"]: r for r in csv.DictReader(stream)
                if r["kind"] == "testharness" and r["id"].startswith("encoding/")}
    ids = sorted(rows, key=lambda k: sha256(("testharness/" + k).encode()).hexdigest())[:240]
    if len(ids) != 240:
        raise ValueError("Incomplete encoding selection")
    return {k: rows[k] for k in ids}


def label(engine):
    return "encoding2-" + ("rust034" if engine == "crowser" else "bb14")


def export(lab, folder):
    records = {}
    for engine in PRODUCTS:
        base = lab / "results" / label(engine)
        rows = {}
        with base.with_suffix(".jsonl").open("rb") as source:
            for line in source:
                record = direct(json.loads(line), "testharness")
                if record[0] in rows:
                    raise ValueError("Duplicate URL")
                rows[record[0]] = record[1:3]
        records[engine] = dict(meta=json.loads(base.with_suffix(".meta.json").read_bytes()), rows=rows)
    raw = json.dumps(records, sort_keys=True, separators=(",", ":")).encode()
    with (folder / "encoding-2.json.gz").open("xb") as dest:
        dest.write(gzip.compress(raw, compresslevel=6, mtime=0))


def breakdown(folder, report):
    # A single page can carry a thousand subtests. Separate the complete
    # encoding subtree from its complement, keeping the main totals fixed.
    counters = {"encoding/": Counter(), "All other URLs": Counter()}
    with gzip.open(folder / "urls.csv.gz", "rt", encoding="utf8", newline="") as stream:
        for row in csv.DictReader(stream):
            tally = counters["encoding/" if row["id"].startswith("encoding/") else "All other URLs"]
            tally["ids"] += 1
            tally["chrome_reported"] += int(row["chrome_reported"])
            for product in (*PRODUCTS, "chrome"):
                tally[product] += int(row[product + "_complete"])
                tally[product + "_passes_on_set"] += int(row[product + "_pass_on_chrome"])
    lines = ["## Contribution to the full comparison", "",
             "This table divides all seven groups by URL path using the original worker counts. "
             "It includes every URL and every named Chrome check once. The first row includes the whole encoding "
             "directory, including pages outside the two-worker sample.", ""]
    for count, title, suffix in [("ids","URLs",""), ("chrome_reported","Named checks","_passes_on_set")]:
        keys = [count] + [k + suffix for k in (*PRODUCTS, "chrome")]
        if any(sum(row[k] for row in counters.values()) != report["total"][k] for k in keys):
            raise ValueError("Breakdown differs from totals")
        lines += [f"| Area | {title} | Crowser passes | Blood passes | Chrome passes |",
                  "| --- | ---: | ---: | ---: | ---: |"]
        for key, row in counters.items():
            lines.append("| " + key + " | " + " | ".join(f"{row[k]:,}" for k in keys) + " |")
        lines += [""]
    return lines


def render(folder, report):
    urls = selected(folder)
    diagnostics = json.loads(gzip.decompress((folder / "encoding-2.json.gz").read_bytes()))
    for engine in PRODUCTS:
        meta = diagnostics[engine]["meta"]
        standard = report["evidence"]["testharness"][engine]["metadata"]
        if (meta != dict(standard, concurrency=2, limit=240, prefix="encoding/")
                or standard["concurrency"] != 10 or meta["binary"] != report["binaries"][engine]
                or urls.keys() != diagnostics[engine]["rows"].keys()):
            raise ValueError("Different inputs or executable for " + engine)
    tally = Counter()
    seen = set()
    with gzip.open(folder / "subtests.jsonl.gz", "rb") as archive:
        for line in archive:
            block = json.loads(line)
            url = block["url"]
            if block["group"] != "testharness" or url not in urls:
                continue
            if url in seen:
                raise ValueError("Duplicate name block")
            seen.add(url)
            names = {(t[0],t[1]) for t in block["subtests"] if t[4] is not None}
            tally["names"] += len(names)
            for engine in PRODUCTS:
                row = urls[url]
                status, pairs = diagnostics[engine]["rows"][url]
                outcomes = named(pairs)
                tally[engine, "ten"] += int(row[engine+"_complete"])
                tally[engine, "normal"] += int(row[engine+"_pass_on_chrome"])
                tally[engine, "two"] += complete(status,pairs,"testharness")
                tally[engine, "light"] += sum(outcomes.get(k)=="PASS" for k in names)
    if seen != urls.keys():
        raise ValueError("Missing encoding sample")
    lines = ["# Encoding test sensitivity", "",
             f"The two runs below cover the same 240 URLs and {tally['names']:,} Chrome subtests. "
             "The main report uses all original results at ten workers. The two-worker diagnostic uses the same "
             "executables, runner and time limits. It does not replace any result in the main report.", "",
             "| Browser | 10 workers, URLs | 2 workers, URLs | 10 workers, named passes | 2 workers, named passes |",
             "| --- | ---: | ---: | ---: | ---: |"]
    for engine in PRODUCTS:
        lines.append(f"| {engine.title()} {report['versions'][engine]} | {tally[engine,'ten']} | "
                     f"{tally[engine,'two']} | {tally[engine,'normal']:,} | {tally[engine,'light']:,} |")
    lines.extend(["", "Large encoding pages can run out of time before returning any names. The remaining host workload "
                  "also varied. Treat the differences as sensitivity to the run conditions. Do not extrapolate the sample "
                  "to the rest of WPT.", "",
                  "The [runner](../../../tests/wpt/run.cjs) selects the 240 smallest SHA-256 hashes of "
                  "`testharness/<URL>` among all IDs under `encoding/`. It selects by URL before checking any outcomes. "
                  "The choice of the encoding category followed the high number of missing reports in the full run.", "",
                  "[Two-worker outcomes](encoding-2.json.gz) · [Main table](urls.csv.gz) · "
                  "[Recheck](../../../tests/wpt/dashboard_encoding.py)", ""])
    return "\n".join(lines + breakdown(folder, report))


if __name__ == "__main__":
    p = ArgumentParser(description=__doc__)
    p.add_argument("folder", type=Path)
    p.add_argument("--lab", type=Path)
    p.add_argument("--check", action="store_true")
    args = p.parse_args()
    report = load_report(args.folder)
    if args.lab is not None and not args.check:
        export(args.lab, args.folder)
    content = render(args.folder, report)
    path = args.folder / "ENCODING.md"
    if args.check:
        if path.read_text(encoding="utf8") != content:
            raise ValueError("Different encoding report")
    else:
        path.write_bytes(content.encode())
    print("\n".join(line for line in content.splitlines() if line.startswith("| ")))

"""Record whole groups of IndexedDB retries separately from the primary run."""
import argparse
import gzip
import json
import re
from pathlib import Path

from indexed_report import ROOT, inventory, read, sha
from report import load, status


def report(path, data, raw):
    ids = inventory(gzip.decompress((path / "ids.json.gz").read_bytes()))
    baseline = {r["id"]: r for r in read(path)}
    initial = json.loads((path.parent / "summary.json").read_bytes())
    if initial["crowser_sha256"] != data["sha256"]:
        raise ValueError("The retries used a different executable")
    table, seen = [], set()
    recovered = losses = 0
    for group in data["groups"]:
        prefix = group["prefix"]
        selected = {k: v for k, v in ids.items() if k.startswith(prefix)}
        if not selected or set(selected) & seen:
            raise ValueError("Repeated or empty group " + prefix)
        seen.update(selected)
        rows = load(raw / (group["name"] + ".jsonl"), selected)
        for key in sorted(rows):
            row = rows[key]
            old, new = baseline[key]["Crowser"], status(row)
            recovered += old != "pass" and new == "pass"
            losses += old == "pass" and new != "pass"
            table.append(f'| {key} | {old} | {baseline[key]["Crowser_ms"]} | {new} | {row["ms"]} |')
    return "\n".join([
        "# IndexedDB repeat checks", "",
        f'The [full comparison](README.md) used five workers. These repeats used {data["workers"]} '
        "workers per group with the same binaries, pages and timeouts. Each listed prefix includes all "
        "its variants, including any that passed on the first attempt. These results do not replace the first run.", "",
        f"Of {len(table)} files, {recovered} changed to pass and {losses} lost a pass.", "",
        "| ID | First attempt | ms | Repeat | ms |", "| --- | --- | ---: | --- | ---: |", *table,
        "", "[Reproduction](../../../../tests/wpt/README.md#indexeddb-repeat-checks)", "",
    ])


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--version", required=True)
    p.add_argument("--check", action="store_true")
    p.add_argument("--lab", type=Path)
    p.add_argument("--binary")
    p.add_argument("--workers", type=int)
    p.add_argument("--group", nargs=2, action="append", metavar=("RUN", "PREFIX"))
    args = p.parse_args()
    if not re.fullmatch(r"0\.[a-z0-9.-]+", args.version):
        p.error("Expected a version name")
    path = ROOT / args.version / "indexed-db"
    raw = path / "repeats"
    meta = raw / "inputs.json"
    output = path / "REPEAT.md"
    if not args.check:
        if not (args.lab and args.binary and args.group and args.workers and args.workers > 0):
            p.error("Use --check or supply all run settings")
        raw.mkdir(exist_ok=True)
        data = dict(workers=args.workers, groups=[], sha256=sha((args.lab / args.binary).read_bytes()))
        for name, prefix in args.group:
            if not re.fullmatch(r"[a-z0-9_-]+", name) or not prefix.startswith("IndexedDB/"):
                p.error("Invalid run name or path")
            data["groups"].append(dict(name=name, prefix=prefix))
            src = args.lab / "results" / (name + ".jsonl")
            (raw / src.name).write_bytes(src.read_bytes())
        meta.write_bytes((json.dumps(data, indent=2) + "\n").encode())
    data = json.loads(meta.read_bytes())
    if not data["groups"] or data["workers"] < 1 or any(
        not re.fullmatch(r"[a-z0-9_-]+", g["name"]) for g in data["groups"]
    ):
        raise ValueError("Invalid repeat group")
    text = report(path, data, raw)
    if args.check:
        if output.read_text(encoding="utf8") != text:
            raise ValueError("Stale IndexedDB repeats")
    else:
        output.write_bytes(text.encode())
    print(text)


if __name__ == "__main__":
    main()

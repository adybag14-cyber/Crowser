"""Compare the separate numeric and indexed-write Test262 selection."""
import argparse
from collections import Counter
import gzip
import hashlib
import json
from pathlib import Path

from test262_report import ROOT, SUITE

BASE = "0.3.1-dev.12"
SELECTION = "508842627e80c7b79618f230b214850f16355cf201aad4c0276c900d5468c01c"


def read(version):
    directory = ROOT / version
    study = json.loads((directory / "interactions.json").read_bytes())["browsers"]["crowser"]
    raw = json.loads(gzip.decompress((directory / "numeric-262.json.gz").read_bytes()))
    if (raw["suite"] != SUITE or study["product"] != "Crowser/" + version
            or raw["engine"] != study["sha256"] or raw["driver"] != hashlib.sha256(
                (ROOT / "test262_scripts.py").read_bytes()).hexdigest()):
        raise ValueError("Unexpected revision, driver or Crowser build")
    keys = sorted(row[:2] for row in raw["rows"])
    if hashlib.sha256(json.dumps(keys, separators=(",", ":")).encode()).hexdigest() != SELECTION:
        raise ValueError("Changed variant set")
    values = {(name, mode): status for name, mode, status, *_ in raw["rows"]}
    if len(values) != 2227 or set(values.values()) - {"pass", "fail", "skip", "exit", "timeout", "invalid"}:
        raise ValueError("Unknown, missing or duplicate result")
    return values


def render(version):
    old, new = read(BASE), read(version)
    for key, status in old.items():
        if (status == "skip") != (new[key] == "skip"):
            raise ValueError("Changed exclusions")
    up = sum(v == "pass" and old[k] != "pass" for k, v in new.items())
    down = sum(v != "pass" and old[k] == "pass" for k, v in new.items())
    lines = ["# Typed arrays and assignments", "",
             "This separate selection includes integer shifts, bitwise expressions, assignment, "
             "compound assignment and TypedArray methods. It does not change the primary "
             "[Test262 selection](TEST262.md).",
             "", "| Native build | Passed | Failed | Timeout | Exit | Invalid | Skipped |",
             "| --- | ---: | ---: | ---: | ---: | ---: | ---: |"]
    for label, results in ((BASE, old), (version, new)):
        counts = Counter(results.values())
        values = [str(counts[k]) for k in ("pass", "fail", "timeout", "exit", "invalid", "skip")]
        lines.append(f"| [{label}](../{label}/numeric-262.json.gz) | " + " | ".join(values) + " |")
    lines += ["", f"{up} variants gained a pass and {down} lost one.",
              "", "| File | Mode | Baseline | Current |", "| --- | --- | --- | --- |"]
    for (name, mode), current in sorted(new.items()):
        prior = old[name, mode]
        if current != "skip" and (prior != current or current != "pass"):
            lines.append(f"| {name} | {mode} | {prior} | {current} |")
    return "\n".join(lines + ["", "[Run instructions](../README.md#typed-arrays-and-assignments)", ""])


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("version")
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    if Path(args.version).name != args.version or not args.version.startswith("0."):
        parser.error("Use a version label")
    dest = ROOT / args.version / "NUMERIC.md"
    result = render(args.version)
    if args.check:
        if dest.read_text(encoding="utf8") != result:
            raise ValueError("Stale numeric report")
    else:
        dest.write_bytes(result.encode())
    print(result)

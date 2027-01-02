"""Record a separate, one-worker check of the changed Test262 deadline cases."""
import argparse
import csv
import gzip
import hashlib
import json
from pathlib import Path

from dashboard_collect import direct, validate_meta
from dashboard_explorer import load_report

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "bench" / "wpt" / "0.3.4"
STEM = "third_party/test262/test/"
CASES = {
    "uri": "built-ins/decodeURI/S15.1.3.1_A2.5_T1.test262.html",
    "component": "built-ins/decodeURIComponent/S15.1.3.2_A2.5_T1.test262.html",
    "date": "staging/sm/Date/dst-offset-caching-",
}
BUILDS = {"0.3.3": "independent033", "0.3.4": "independent034"}


def source(lab):
    records = {}
    for version, engine in BUILDS.items():
        groups = {}
        for group in CASES:
            base = lab / "results" / f"devcheck-{engine}-{group}"
            blocks = []
            for line in base.with_suffix(".jsonl").read_bytes().split(b"\n"):
                if not line:
                    continue
                raw = json.loads(line)
                _, status, pairs, _ = direct(raw, "test262")
                blocks.append({"id": raw["id"], "ms": raw["ms"], "status": status,
                               "complete": raw["pass"], "subtests": pairs})
            groups[group] = {"metadata": json.loads(base.with_suffix(".meta.json").read_bytes()),
                             "rows": blocks}
        records[version] = groups
    full = lab / "results" / "rust034-test262.jsonl"
    keys = {row["id"] for g in records["0.3.4"].values() for row in g["rows"]}
    durations = {}
    for row in map(json.loads, full.read_bytes().splitlines()):
        if row["id"] in keys:
            durations[row["id"]] = {
                "ms": row["ms"],
                "deadline": row.get("error") == "page deadline exceeded",
            }
    records["full"] = {"digest": hashlib.sha256(full.read_bytes()).hexdigest(), "observations": durations}
    return records


def report(records):
    stamps = {}
    outcomes = {}
    for version in BUILDS:
        folder = OUT.parent / version
        run = load_report(folder)
        stamp = json.loads((ROOT / "bench" / "js" / version / "current" / "interactions.json").read_bytes())
        digest = stamp["browsers"]["crowser"]["sha256"]
        if version == "0.3.4" and run["binaries"]["crowser"] != digest:
            raise ValueError("Changed Crowser candidate")
        with gzip.open(folder / "urls.csv.gz", "rt", encoding="utf8", newline="") as f:
            stamps[version] = {r["id"]: (r["crowser_complete"] == "1", r["crowser_status"])
                               for r in csv.DictReader(f) if r["kind"] == "test262"}
        cases = {}
        for key, prefix in CASES.items():
            group = records[version][key]
            meta = group["metadata"]
            validate_meta(meta, "test262", run["selection"], digest, version, prefix=STEM+prefix)
            if meta["concurrency"] != 1:
                raise ValueError("Wrong number of workers")
            expected = {k for k in stamps[version] if k.startswith(STEM + prefix)}
            for row in group["rows"]:
                expected.remove(row["id"])
                if row["complete"] != (row["status"] == "OK" and bool(row["subtests"]) and
                                       all(x[1] == "PASS" for x in row["subtests"])):
                    raise ValueError("Different verdict")
                cases[row["id"]] = row
            if expected:
                raise ValueError("Missing cases")
        outcomes[version] = cases
    names = sorted(outcomes["0.3.4"])
    changed = {k for k, v in stamps["0.3.3"].items() if v[0] and not stamps["0.3.4"][k][0]}
    if len(names) != 10 or not changed <= set(names) or len(changed) != 9:
        raise ValueError("Different comparison group")
    main = records["full"]
    if main["digest"] != run["evidence"]["test262"]["crowser"]["raw_sha256"]:
        raise ValueError("Different Test262 log")
    if {key for key,row in main["observations"].items() if row["deadline"]} != changed:
        raise ValueError("Unexpected change in cause")
    lines = ["# Test262 deadline check", "",
             "Nine Test262 URLs that passed in the 0.3.3 report reached the 13-second page deadline in 0.3.4. "
             "They were two URI decoding cases and seven parts of the date offset caching test. "
             "We checked both URI cases and all eight date parts again with one worker per run and the same deadline. "
             "None of these runs replaces a score in the full WPT report.", "",
             "The first two columns use the archived full runs. The last two compare fresh Linux native builds "
             "from the release timing study on this machine. Times are per page including launch. A deadline may "
             "also reflect differences in system load.", "",
             "| Test262 page | 0.3.3 full | 0.3.4 full | 0.3.3 single | 0.3.4 single |",
             "| --- | --- | --- | --- | --- |"]
    for key in names:
        row = [key[len(STEM):]]
        for version in BUILDS:
            passed, status = stamps[version][key]
            full = "PASS" if passed else ("FAIL" if status=="OK" else status)
            if version == "0.3.4":
                item = main["observations"][key]
                label = full + (" (deadline)" if item["deadline"] else "")
                full = f"{label} {item['ms']/1000:.2f} s"
            row.append(full)
        for version in BUILDS:
            trial = outcomes[version][key]
            status = "PASS" if trial["complete"] else ("FAIL" if trial["status"] == "OK" else trial["status"])
            row.append(f"{status} ({trial['ms']/1000:.2f} s)")
        lines.append("| " + " | ".join(row) + " |")
    lines += ["", "[One-worker data](deadlines.json) · [Full URL changes](CHANGES.md) · "
              "[Verifier](../../../tests/wpt/deadline_check.py)", ""]
    return "\n".join(lines)


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--lab", type=Path)
    p.add_argument("--check", action="store_true")
    args = p.parse_args()
    archive = OUT / "deadlines.json"
    summary = OUT / "DEADLINES.md"
    data = source(args.lab) if args.lab else json.loads(archive.read_bytes())
    text = report(data)
    if args.check:
        if json.loads(archive.read_bytes()) != data or text != summary.read_text(encoding="utf8"):
            raise ValueError("Different deadline study")
    else:
        archive.write_bytes((json.dumps(data, indent=2, sort_keys=True) + "\n").encode())
        summary.write_bytes(text.encode())
    print(text)

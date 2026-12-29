"""Check the separate async array tests against the exact previously excluded IDs."""
from argparse import ArgumentParser
from collections import Counter
import gzip
import hashlib
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parent
BASE = "0.3.1-dev.5"
SUITE = "3bdf15a6e251c469fea90cc613486b84272785a7"


def checked(version):
    path = ROOT / version
    browser = json.loads((path / "interactions.json").read_bytes())["browsers"]["crowser"]
    if browser["product"] != "Crowser/" + version:
        raise ValueError("Unexpected browser product")
    def read(name, source):
        data = json.load(gzip.open(path / name))
        if (data["driver"] != hashlib.sha256((ROOT/source).read_bytes()).hexdigest()
                or data["suite"] != SUITE or data["engine"] != browser["sha256"]):
            raise ValueError("Wrong test revision, driver or binary")
        return data["rows"]
    source = read("test262.json.gz", "test262_scripts.py")
    expected = {(row[0],row[1]) for row in source
                if row[0].startswith("built-ins/Array/fromAsync/") and row[2:]==["skip","async"]}
    raw = read("async-array.json.gz", "test262_async.py")
    rows = {(row[0],row[1]):row[2] for row in raw}
    if len(expected)!=184 or rows.keys()!=expected or len(raw)!=len(expected):
        raise ValueError("Missing, extra or duplicate variants")
    if set(rows.values())-{"pass","fail","invalid","exit","timeout"}:
        raise ValueError("Unexpected outcome")
    return rows


def render(version):
    data, base = checked(version), checked(BASE)
    if data.keys()!=base.keys():
        raise ValueError("Changed selection")
    lines = [f"# Array.fromAsync in Crowser {version}", "",
             "These are the asynchronous variants excluded from the [script checks](TEST262.md). "
             "Their results are reported separately. A pass requires a single upstream Test262 completion "
             "message without a failure or an observed script error.", "",
             "| Crowser | Passed | Failed | Timeout | Process exit | Invalid output |",
             "| --- | ---: | ---: | ---: | ---: | ---: |"]
    for label, results in {BASE:base,version:data}.items():
        counts = Counter(results.values())
        fields = " | ".join(str(counts[key]) for key in ("pass","fail","timeout","exit","invalid"))
        lines.append(f"| [{label}](../{label}/async-array.json.gz) | {fields} |")
    lines.extend(["", "The runner executes 94 upstream files in 184 strict and non-strict variants. "
                  "It loads the original harness, completion handler, declared helpers and test source "
                  "as classic scripts in a new process for each variant. The page receives 4.5 seconds "
                  "and the parent process waits at most eight seconds. The process address space is limited to 1 GiB.",
                  "", "[Runner](../test262_async.py) · [Report checker](../async_report.py) · [Lab instructions](../README.md)", ""])
    return "\n".join(lines)


if __name__=="__main__":
    p=ArgumentParser(description=__doc__)
    p.add_argument("version")
    p.add_argument("--check",action="store_true")
    args=p.parse_args()
    report=render(args.version)
    path=ROOT / args.version / "ASYNC.md"
    if args.check:
        if path.read_text(encoding="utf8")!=report:
            raise ValueError("Stale report")
    else:
        path.write_bytes(report.encode("utf8"))
    print(report.split("\n\n")[2])

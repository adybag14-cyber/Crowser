"""Join complete CDP test reports by client, test name and occurrence."""
import argparse
import json
from collections import defaultdict
from pathlib import Path


def load(filename):
    rows = json.loads(Path(filename).read_text())
    # Repeated display names still represent distinct cases.
    occurrences = defaultdict(int)
    result = {}
    for row in rows:
        if type(row.get("ok")) is not bool:
            raise ValueError("Each case must have a boolean outcome")
        name = (row["lib"], row["name"])
        occurrences[name] += 1
        result[(*name, occurrences[name])] = row
    return result


def main():
    parser=argparse.ArgumentParser()
    parser.add_argument("blood",type=Path)
    parser.add_argument("crowser",type=Path)
    parser.add_argument("--chrome", type=Path)
    parser.add_argument("--local-files", type=Path, help="Separate explicitly file-enabled Crowser run")
    parser.add_argument("--output",type=Path,default=Path(__file__).parent/"protocol-results.json")
    args=parser.parse_args()
    reference,candidate=load(args.blood),load(args.crowser)
    reports = {"blood": reference, "crowser": candidate}
    if args.chrome:
        reports["chrome"] = load(args.chrome)
    if args.local_files:
        reports["crowser_local_files"] = load(args.local_files)
    for name, cases in reports.items():
        if len(cases) != 360:
            raise ValueError(f"Incomplete protocol matrix for {name}")
        if cases.keys() != reference.keys():
            raise ValueError(f"Different case inventory for {name}")
    rows = []
    for key in sorted(reference):
        entry = {"lib": key[0], "case": key[1]}
        for name, source in reports.items():
            entry[name] = source[key]["ok"]
            if "reason" in source[key]:
                entry[name+"_note"] = source[key]["reason"]
        rows.append(entry)
    args.output.parent.mkdir(parents=True,exist_ok=True)
    args.output.write_text(json.dumps(rows, indent=2)+"\n",encoding="utf-8")
    for lib in ["playwright","puppeteer","protocol","all"]:
        tests = [r for r in rows if lib=="all" or r["lib"]==lib]
        print(lib, "cases", len(tests), "Blood", sum(r["blood"] for r in tests),
              "Crowser", sum(r["crowser"] for r in tests),
              "both",sum(r["crowser"] and r["blood"] for r in tests),
              *(f"{k} {sum(r[k] for r in tests)}" for k in reports if k not in ("blood","crowser")))
    for r in rows:
        if any(r.get(k + "_note") for k in reports):
            print("Client limit", r)


if __name__ == "__main__":
    main()

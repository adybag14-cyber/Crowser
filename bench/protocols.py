"""Join the two independently collected CDP test reports by test name."""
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
        name = (row["lib"], row["name"])
        occurrences[name] += 1
        result[(*name, occurrences[name])] = row
    return result


def main():
    parser=argparse.ArgumentParser()
    parser.add_argument("blood",type=Path)
    parser.add_argument("crowser",type=Path)
    parser.add_argument("--output",type=Path,default=Path(__file__).parent/"protocol-results.json")
    args=parser.parse_args()
    reference,candidate=load(args.blood),load(args.crowser)
    if len(reference)!=360 or len(candidate)!=360:
        raise ValueError("An incomplete protocol matrix cannot be compared")
    if set(reference) != set(candidate):
        raise ValueError("Different case inventories")
    rows = []
    for key in sorted(reference):
        entry = {"lib":key[0], "case":key[1],
                 "blood":reference[key]["ok"], "crowser":candidate[key]["ok"]}
        for name, source in [("blood", reference), ("crowser", candidate)]:
            if "reason" in source[key]:
                entry[name+"_note"] = source[key]["reason"]
        rows.append(entry)
    args.output.parent.mkdir(parents=True,exist_ok=True)
    args.output.write_text(json.dumps(rows, indent=2)+"\n",encoding="utf-8")
    for lib in ["playwright","puppeteer","protocol","all"]:
        tests = [r for r in rows if lib=="all" or r["lib"]==lib]
        print(lib, "cases", len(tests), "Blood", sum(r["blood"] for r in tests),
              "Crowser", sum(r["crowser"] for r in tests),
              "both",sum(r["crowser"] and r["blood"] for r in tests))
    for r in rows:
        if r.get("crowser_note") or r.get("blood_note"):
            print("Client limit", r)


if __name__ == "__main__":
    main()

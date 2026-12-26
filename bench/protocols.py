"""Join the two independently collected CDP test reports by test name."""
import json
from collections import defaultdict
from pathlib import Path
import sys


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
    reference, candidate = [load(name) for name in sys.argv[1:]]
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
    out = Path(__file__).parent
    (out/"protocol-results.json").write_text(json.dumps(rows, indent=2)+"\n")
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

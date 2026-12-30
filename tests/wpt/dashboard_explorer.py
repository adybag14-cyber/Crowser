"""Build a self-contained local view of two verified full WPT comparisons.

Read-only with respect to the result files. The check mode rebuilds the
payload from both CSVs, checks the control data and compares the whole page.
"""
import argparse
import base64
from collections import Counter
import csv
import gzip
import hashlib
from io import BytesIO
import json
from pathlib import Path

from dashboard_collect import HARNESS
from dashboard_inputs import KINDS, PIN, RUN

HERE = Path(__file__).parent
REFERENCES = ("blood", "chrome")
ENGINES = ("crowser", *REFERENCES)
COLUMNS = ("status", "complete", "blank", "passes", "reported", "match",
           "pass_on_chrome", "missed_chrome_passes")
MARKER = "@@FULL_WPT_DATA@@"


def require(valid, message):
    if not valid:
        raise ValueError(message)


def load_report(folder):
    report = json.loads((folder / "comparison.json").read_bytes())
    require(report["run"] == RUN and set(report["groups"]) == set(KINDS),
            "A complete seven-group comparison is required")
    require(report["versions"]["chrome"] == "159.0.8154.112" and
            report["versions"]["blood"] == "0.1.12", "Wrong reference versions")
    require(report["total"]["ids"] == 130328 and
            report["total"]["chrome_reported"] == 2286038, "Unexpected inventory size")
    return report


def outcomes(folder, report, states):
    """Read each inventory row once and cross-check all per-group totals."""
    rows = {}
    counts = {kind: Counter() for kind in KINDS}
    with gzip.open(folder / "urls.csv.gz", "rt", encoding="utf8", newline="") as f:
        reader = csv.DictReader(f)
        fields = {"kind", "id", "testdriver", "h3"}
        fields.update(f"{engine}_{key}" for engine in ENGINES for key in COLUMNS)
        require(set(reader.fieldnames or ()) == fields and len(reader.fieldnames) == len(fields),
                "Incorrect URL report columns")
        for data in reader:
            kind, path = data["kind"], data["id"]
            require(kind in counts and path and (kind, path) not in rows and None not in data,
                    f"Unexpected or duplicate URL in {folder}")
            driver, h3 = int(data["testdriver"]), int(data["h3"])
            require(driver in (0, 1) and h3 in (0, 1), f"Bad input flags for {path}")
            record = [KINDS.index(kind), path, driver + 2 * h3]
            group = counts[kind]
            group["ids"] += 1
            for engine in ENGINES:
                status = data[engine + "_status"]
                ok, blank, passes, total, match, credited, missed = (
                    int(data[engine + "_" + field]) for field in COLUMNS[1:])
                require(0 <= credited <= match <= total and credited <= passes <= total and
                        missed >= 0 and blank in (0, 1) and status and ok in (0, 1),
                        f"Inconsistent counts for {path} in {engine}")
                expected = ((status == "OK" and total > 0 and passes == total)
                            if kind in HARNESS else status == "PASS")
                require(ok == expected, f"Page status differs for {path} in {engine}")
                if status not in states:
                    states.append(status)
                record.extend([states.index(status), ok + 2 * blank, passes, total, match, credited, missed])
                group[engine] += ok
                for key, value in (("blank", ok * blank), ("subpasses", passes),
                                   ("reported", total), ("matches", match),
                                   ("passes_on_set", credited), ("missed_passes", missed)):
                    group[engine + "_" + key] += value
            rows[kind, path] = record
    for kind, values in counts.items():
        require(all(report["groups"][kind].get(key, 0) == n for key, n in values.items()),
                f"CSV counts differ in {kind}")
    total = sum(counts.values(), Counter())
    require(all(report["total"].get(k, 0) == n for k, n in total.items()),
            "CSV and overall report totals differ")
    require(len(rows) == report["total"]["ids"], "URL count differs")
    return rows


def inventory(before, after):
    old, current = map(load_report, (before, after))
    require(old["selection"] == current["selection"] and
            old["binaries"]["blood"] == current["binaries"]["blood"],
            "Mismatched reference runs")
    states = []
    previous = outcomes(before, old, states)
    latest = outcomes(after, current, states)
    require(previous.keys() == latest.keys(), "Different URL inventories")
    data = []
    for key, row in latest.items():
        prior = previous[key]
        require(row[:3] == prior[:3] and row[10:] == prior[10:],
                f"Reference changed at {key}")
        # Four blocks of seven fields. Indexes are also documented in the viewer.
        data.append(row + prior[3:10])
    data.sort(key=lambda r: (r[0], r[1]))
    return {
        "run": str(RUN), "pin": PIN, "groups": KINDS, "states": states,
        "versions": {**current["versions"], "earlier": old["versions"]["crowser"]},
        "hashes": {**current["binaries"], "earlier": old["binaries"]["crowser"]},
        "rows": data,
    }


def render(data, dest, check):
    template = (HERE / "dashboard_explorer.html").read_text(encoding="utf8")
    pre, post = template.split(MARKER)
    raw = json.dumps(data, separators=(",", ":"), ensure_ascii=False).encode("utf8")
    if check:
        text = dest.read_text(encoding="utf8")
        require(text.startswith(pre) and text.endswith(post), "Viewer shell differs")
        payload = base64.b64decode(text[len(pre):-len(post)], validate=True)
        require(gzip.decompress(payload) == raw, "Viewer data differs")
    else:
        packed = BytesIO()
        with gzip.GzipFile(fileobj=packed, mode="wb", compresslevel=6, mtime=0) as f:
            f.write(raw)
        body = pre + base64.b64encode(packed.getvalue()).decode("ascii") + post
        if dest.exists():
            require(dest.read_text(encoding="utf8") == body,
                    "Existing viewer differs. Use a fresh output path.")
        else:
            with dest.open("xb") as f:
                f.write(body.encode("utf8"))
    print(len(data["rows"]), "verified URLs", hashlib.sha256(raw).hexdigest())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("earlier", type=Path)
    parser.add_argument("current", type=Path)
    parser.add_argument("--output", type=Path)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    render(inventory(args.earlier, args.current),
           args.output or args.current / "explorer.html", args.check)


if __name__ == "__main__":
    main()

"""Build a selection from one published wpt.fyi run, with no directory filters."""
import argparse
import collections
import csv
import gzip
import hashlib
import io
import json
from pathlib import Path
import re

from choose import leaves

RUN = 5112853464612864
PIN = "9aa0ce30538b3ceae3d8a9e85ed319fcfc159f7b"
HASHES = {
    "manifest-retained": "3dbb3fb7a2adaa5bedb0d1cc6a98e489e83a9c84e3d744388b5d2d3b19e102a5",
    "summary-retained": "2e41c0b171e5d33ddbd88f75451cb90d9ea433111be602407e77a689ffbdf4fe",
    "chrome159-full.json.gz": "7c02758f44fb434d4fc86ceca71c76cef99c9d9896ba58f9710aa9e016bc5ab1",
    "wpt.tar.gz": "7fa35f2dfd46df3d980281acc2027145daf56fdc859e686ec90300c226016836",
}
KINDS = ("testharness", "test262", "reftest", "crashtest", "print-reftest", "wdspec", "aamtest")
DEST = Path(__file__).resolve().parents[2] / "bench" / "wpt" / "dashboard" / str(RUN)


def sha(path):
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def build(lab):
    run, = json.loads((lab/"run.json").read_bytes())
    if (run["id"], run["full_revision_hash"], run["browser_name"], run["browser_version"]) != (
            RUN, PIN, "chrome", "159.0.8154.112") or "stable" not in run["labels"]:
        raise ValueError("Different reference run")
    for file, digest in HASHES.items():
        if sha(lab/file) != digest:
            raise ValueError("Different artifact " + file)
    manifest = json.loads((lab/"manifest-retained").read_bytes())["items"]
    reference = json.loads((lab/"summary-retained").read_bytes())
    cases = {}
    for kind in KINDS:
        for path, fields in leaves(manifest[kind]):
            key = (fields[0] or path).lstrip("/")
            if key in cases or "/" + key not in reference:
                raise ValueError(f"Missing or duplicated URL {key}")
            flags = set(key.split("?",1)[0].split("/")[-1].split(".")[1:])
            flags.update(re.findall(r"[?&]wpt_flags=([\w-]+)", key))
            meta = fields[-1]
            entry = dict(id=key, kind=kind, path=path, long=meta.get("timeout") == "long",
                         scheme="https" if flags & {"https", "serviceworker", "serviceworker-module", "h2"} else "http",
                         www="www" in flags, driver=bool(meta.get("testdriver")))
            if flags & {"websocket-h3", "webtransport-h3"}:
                entry["h3"] = True
            if kind in ("reftest", "print-reftest"):
                entry.update(refs=fields[1], fuzzy=meta.get("fuzzy", []))
                if "page_ranges" in meta:
                    entry["page_ranges"] = meta["page_ranges"]
            cases[key] = entry
    if {"/"+k for k in cases} != reference.keys() or len(cases) != 130328:
        raise ValueError("Selection differs from the published summary")
    output = io.StringIO(newline="")
    writer = csv.writer(output,lineterminator="\n")
    writer.writerow(["kind","id","testdriver","h3","chrome_status","chrome_passed","chrome_total"])
    counts = {kind: collections.Counter() for kind in KINDS}
    entries = sorted(cases.values(),key=lambda t:(t["kind"], t["id"]))
    for entry in entries:
        r = reference["/"+entry["id"]]
        passed, total = r["c"]
        if (not 0 <= passed <= total or r["s"] not in {"P","O","F","E","S","C","T","N","PF"}):
            raise ValueError("Invalid Chrome result")
        writer.writerow([entry["kind"],entry["id"],int(entry["driver"]),int(entry.get("h3",False)),
                         r["s"],passed,total])
        counts[entry["kind"]].update(ids=1, passed=passed, total=total, driver=entry["driver"],
                                     complete=r["s"] in ("P","O") and passed == total,
                                     skipped=r["s"] == "S")
    data = json.dumps(dict(run=RUN,pin=PIN,tests=entries),separators=(",",":"),sort_keys=True).encode()
    inventory = output.getvalue().encode()
    audit = dict(run=run, files=HASHES, counts=counts, selection_sha256=hashlib.sha256(data).hexdigest(),
                 rows_sha256=hashlib.sha256(inventory).hexdigest())
    return data, inventory, audit


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--lab", type=Path, required=True)
    modes = parser.add_mutually_exclusive_group()
    modes.add_argument("--check", action="store_true")
    modes.add_argument("--prepare", action="store_true", help="Write only the local inventory")
    args = parser.parse_args()
    data, inventory, audit = build(args.lab)
    rows, meta = DEST/"chrome.csv.gz", DEST/"reference.json"
    manifest = args.lab/"list.json"
    if args.check:
        if (manifest.read_bytes() != data or gzip.decompress(rows.read_bytes()) != inventory
                or json.loads(meta.read_bytes()) != audit):
            raise ValueError("Dashboard inventory changed")
    else:
        DEST.mkdir(exist_ok=True, parents=True)
        with manifest.open("xb") as f:
            f.write(data)
        if args.prepare:
            return
        rows.write_bytes(gzip.compress(inventory,mtime=0))
        meta.write_bytes((json.dumps(audit,indent=2,sort_keys=True)+"\n").encode())
    print(audit["selection_sha256"])
    for kind, count in audit["counts"].items():
        print(kind, dict(count))


if __name__ == "__main__":
    main()

"""Pair exact WPT IDs. Reject missing, duplicate, unrecognised or inconsistent rows."""
import argparse
import collections
import csv
import gzip
import hashlib
import io
import json
from pathlib import Path


def load(file, expected):
    records = {}
    for line in file.read_text().splitlines():
        r=json.loads(line)
        key=r["id"]
        if key in records or key not in expected:
            raise ValueError(f"{file}: duplicate or unexpected id {key}")
        if r["pass"] and "total" in r:
            if not r["total"] or r["status"] != 0 or r["total"] != r["passed"]:
                raise ValueError(f"{file}: inconsistent harness status {key}")
        records[key]=r
    if len(records)!=len(expected):
        raise ValueError(f"{file}: got {len(records)} entries for {len(expected)} tests")
    return records


def status(row):
    if row.get("blank") and row["pass"]:
        return "pass-blank"
    if row["pass"]:
        return "pass"
    if row.get("status")==2:
        return "timeout"
    if "error" in row:
        message=row["error"].lower()
        return "timeout" if "timeout" in message or "deadline" in message else "error"
    return "fail"


def main():
    p=argparse.ArgumentParser()
    p.add_argument("lab",type=Path)
    p.add_argument("--out",type=Path,default=Path("bench/wpt"))
    p.add_argument("--secure-controls",action="store_true",
                   help="Use the complete verified-TLS Chromium control for every secure ID.")
    p.add_argument("--kinds",nargs="+",default=["testharness","reftest","crashtest"])
    args=p.parse_args()
    args.out.mkdir(exist_ok=True,parents=True)
    selection=args.lab/"list.json"
    suite=json.loads(selection.read_text())
    summary={"pin":suite["pin"],"selection_sha256":hashlib.sha256(selection.read_bytes()).hexdigest(),
             "platform":"Linux x86-64","chromium":"151.0.7922.108","groups":{}}
    keys={"testharness":"harness","reftest":"ref","crashtest":"crash"}
    results=args.lab/"results"
    table=io.StringIO()
    writer=csv.writer(table,lineterminator="\n")
    writer.writerow(["kind","id","chromium","crowser","chromium_passed","chromium_total","crowser_passed","crowser_total"])
    for kind in args.kinds:
        key=keys[kind]
        ids={r["id"]:r for r in suite["tests"] if r["kind"]==kind}
        a=load(results/f"chrome-{key}.jsonl",ids)
        if args.secure_controls and kind in ("testharness","reftest"):
            secure={k for k,v in ids.items() if v["scheme"]=="https"}
            a.update(load(results/f"verified-{key}.jsonl",secure))
        b=load(results/f"rust-{key}.jsonl",ids)
        counters=collections.defaultdict(collections.Counter)
        for test in sorted(ids):
            x,y=a[test],b[test]
            writer.writerow([kind,test,status(x),status(y),x.get("passed"),x.get("total"),y.get("passed"),y.get("total")])
            path=test.split("/")
            area="/".join(path[:2]) if path[0] in ("css","html") else path[0]
            for bucket in ("all",area):
                counter=counters[bucket]
                counter.update({"files":1,"chromium":int(x["pass"]),"crowser":int(y["pass"]),
                                "both":int(x["pass"] and y["pass"]),
                                "both_matching_counts":int(x["pass"] and y["pass"] and x.get("total")==y.get("total")),
                                "chromium_blank":int(x.get("blank",False)),"crowser_blank":int(y.get("blank",False)),
                                "chromium_timeouts":int(status(x)=="timeout"),"crowser_timeouts":int(status(y)=="timeout"),
                                "chromium_errors":int(status(x)=="error"),"crowser_errors":int(status(y)=="error")})
        summary["groups"][kind]=dict(counters)
        print(kind,dict(counters["all"]))
    (args.out/"per-file.csv.gz").write_bytes(gzip.compress(table.getvalue().encode(),mtime=0))
    (args.out/"summary.json").write_text(json.dumps(summary,sort_keys=True,indent=2)+"\n")


if __name__=="__main__":
    main()

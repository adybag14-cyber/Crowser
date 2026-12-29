"""Verify a repeat of an entire WebDriver BiDi module, without merging builds."""
import argparse
from collections import Counter
import csv
import gzip
import io
import json
from pathlib import Path

from dashboard_collect import inventory,validate_meta
from dashboard_inputs import sha


def module(lab,run,version,selection,expected):
    meta=json.loads((lab/"results"/(run+".meta.json")).read_bytes())
    wanted=["webdriver/tests/bidi/script"]
    validate_meta(meta,"wdspec",selection,meta["binary"],version,
                  paths=[] if run=="fyi-m4-wdspec" else wanted)
    raw=lab/"results"/(run+".report.json")
    report=json.loads(raw.read_bytes())
    if report["run_info"]["product"]!="crowser" or report["run_info"]["browser_version"]!=version:
        raise ValueError("Different product")
    rows={}
    urls=set()
    for entry in report["results"]:
        if not entry["test"].startswith("/"+wanted[0]+"/"):
            if run=="fyi-m4-wdspec":
                continue
            raise ValueError("Unrelated test "+entry["test"])
        if entry["test"] in urls:
            raise ValueError("Duplicate URL")
        urls.add(entry["test"])
        seen=Counter()
        for sub in entry["subtests"]:
            name=sub["name"]
            seen[name]+=1
            rows[entry["test"],name,seen[name]]=sub["status"]
    if urls!=expected:
        raise ValueError("Incomplete module")
    return rows,dict(binary=meta["binary"],version=version,raw_sha256=sha(raw),
                     files=len(urls),counts=Counter(rows.values()),processes=meta["concurrency"])


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--lab",type=Path,required=True)
    parser.add_argument("--output",type=Path,required=True)
    parser.add_argument("--check",action="store_true")
    parser.add_argument("--repeat",action="append",default=[],help="Additional dev.7 module run label")
    args=parser.parse_args()
    selection,tests=inventory(args.lab)
    expected={"/"+x["id"] for x in tests if x["kind"]=="wdspec"
              and x["id"].startswith("webdriver/tests/bidi/script/")}
    series=[("fyi-m4-wdspec","0.3.2-dev.4"),("script07b","0.3.2-dev.7"),("script07d","0.3.2-dev.7")]
    for label in args.repeat:
        if not label.isalnum() or label in {x[0] for x in series}:
            parser.error("Unexpected or repeated label")
        series.append((label,"0.3.2-dev.7"))
    outcomes,builds=zip(*(module(args.lab,run,version,selection,expected) for run,version in series))
    if not all(results.keys()==outcomes[0].keys() for results in outcomes):
        raise ValueError("Inconsistent subtest identities")
    output=io.StringIO(newline="")
    csvout=csv.writer(output,lineterminator="\n")
    csvout.writerow(["url","name","occurrence",*(name for name,_ in series)])
    for key in sorted(outcomes[0]):
        csvout.writerow([*key,*(values[key] for values in outcomes)])
    raw=output.getvalue().encode()
    report=dict(builds=list(builds),
                gains=sum(code!="PASS" and outcomes[-1][key]=="PASS" for key,code in outcomes[0].items()),
                losses=sum(code=="PASS" and outcomes[-1][key]!="PASS" for key,code in outcomes[0].items()))
    summary=args.output/"bidi-script.json"
    table=args.output/"bidi-script.csv.gz"
    if args.check:
        if report!=json.loads(summary.read_bytes()) or raw!=gzip.decompress(table.read_bytes()):
            raise ValueError("Stale report")
    else:
        args.output.mkdir(exist_ok=True,parents=True)
        summary.write_bytes((json.dumps(report,indent=2,sort_keys=True)+"\n").encode())
        table.write_bytes(gzip.compress(raw,mtime=0))
    print(len(expected),"files",len(outcomes[0]),"tests",[b["counts"]["PASS"] for b in builds],
          report["gains"],"gains",report["losses"],"losses")


if __name__=="__main__":
    main()

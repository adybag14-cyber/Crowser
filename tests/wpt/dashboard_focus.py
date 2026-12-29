"""Make a local receipt for the development test subsets. Never merge those into a full run."""
import argparse
from collections import Counter
import csv
import gzip
import io
import json
from pathlib import Path

from dashboard_collect import direct, inventory, protocol
from dashboard_inputs import PIN, RUN, sha

SUBTREES = ["AsyncDisposableStack","DisposableStack","SuppressedError",
            "Iterator/prototype/Symbol.dispose","AsyncIteratorPrototype/Symbol.asyncDispose"]


def javascript(lab, tests, name, selection):
    rows = {}
    hashes = set()
    for i,subtree in enumerate(SUBTREES):
        path = f"third_party/test262/test/built-ins/{subtree}/"
        expected = {x["id"] for x in tests if x["kind"]=="test262" and x["id"].startswith(path)}
        prefix = lab/"results"/(name+"-"+str(i))
        meta = json.loads(prefix.with_suffix(".meta.json").read_bytes())
        hashes.add(meta["binary"])
        if (meta["selection"],meta["pin"],meta["prefix"],meta["limit"])!=(selection,PIN,path,0):
            raise ValueError("Wrong inputs for "+name)
        with prefix.with_suffix(".jsonl").open("rb") as f:
            for line in f:
                url,status,pairs,_ = direct(json.loads(line),"test262")
                expected.remove(url)
                if len(pairs)>1 or (pairs and pairs[0][0]!="Test"):
                    raise ValueError("Unexpected Test262 subtest")
                rows[(url,"Test")] = pairs[0][1] if status=="OK" and pairs else status
        if expected:
            raise ValueError("Missing "+subtree)
    digest, = hashes
    return rows,digest


def driver(lab, tests, label, binary):
    report = json.loads((lab/"results"/(label+".report.json")).read_bytes())
    if (report["run_info"]["product"],report["run_info"]["browser_version"])!=("crowser","0.3.2-dev.4"):
        raise ValueError("Wrong WebDriver build")
    available = {x["id"] for x in tests if x["kind"]=="wdspec"}
    rows = {}
    for entry in report["results"]:
        url,status,pairs,_ = protocol(entry)
        available.remove(url)
        if status!="OK" or not pairs:
            raise ValueError("Incomplete driver report")
        for name,code in pairs:
            if (url,name) in rows:
                raise ValueError("Duplicate WebDriver subtest")
            rows[url,name] = code
    return rows,sha(lab.parent/binary)


def render(lab):
    selection,tests = inventory(lab)
    records = {}
    output = io.StringIO(newline="")
    writer = csv.writer(output,lineterminator="\n")
    writer.writerow(["kind","url","name","initial","second","repeat"])
    for kind,runs in [
        ("test262",[javascript(lab,tests,s,selection) for s in ["erm03c","erm03e","erm03er"]]),
        ("wdspec",[driver(lab,tests,"wdfocus04a","m04a"),driver(lab,tests,"wdfocus04b","m04b")]),
    ]:
        baseline = runs[0][0]
        if any(rows.keys()!=baseline.keys() for rows,_ in runs):
            raise ValueError("Different named selections")
        records[kind] = dict(files=len({x[0] for x in baseline}),subtests=len(baseline),
                             results=[dict(sha256=digest,counts=Counter(outcomes.values()))
                                      for outcomes,digest in runs])
        for key in sorted(baseline):
            writer.writerow([kind,*key,*[rows[key] for rows,_ in runs],*([""] if len(runs)==2 else [])])
    if any(records[kind]["subtests"]!=size for kind,size in [("test262",234),("wdspec",419)]):
        raise ValueError("Unexpected selection")
    return output.getvalue().encode(),dict(run=RUN,revision=PIN,selection=selection,groups=records)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--lab",required=True,type=Path)
    p.add_argument("--output",required=True,type=Path)
    p.add_argument("--check",action="store_true")
    args = p.parse_args()
    data,summary = render(args.lab)
    out = args.output
    archive,meta = out/"focused.csv.gz",out/"focused.json"
    if args.check:
        if gzip.decompress(archive.read_bytes())!=data or json.loads(meta.read_bytes())!=summary:
            raise ValueError("Focused report changed")
    else:
        out.mkdir(exist_ok=True,parents=True)
        archive.write_bytes(gzip.compress(data,mtime=0))
        meta.write_text(json.dumps(summary,sort_keys=True,indent=2)+"\n",encoding="utf8")
    for kind,group in summary["groups"].items():
        print(kind,group["files"],group["subtests"],[dict(r["counts"]) for r in group["results"]])


if __name__=="__main__":
    main()

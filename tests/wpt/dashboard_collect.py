"""Validate local WPT run identities and normalize the outcomes without any Chrome data."""
import argparse
from collections import Counter
from contextlib import closing
import json
import lzma
from pathlib import Path
import sqlite3
import tempfile
import zlib

from dashboard_inputs import DEST, KINDS, PIN, RUN, sha

BLOOD = "d524402e482037fadcc42c19e8c83285f8bb3b5443ee7105deafb7d771e08c08"
BLOOD_RELEASES = {
    "0.1.12": BLOOD,
    "0.1.14": "54abd7f0cb42145f693a6f00c7dc41aefec8b1a920459214084040d1412be7ef",
}


def verify_blood(version, digest):
    if version not in BLOOD_RELEASES or digest != BLOOD_RELEASES[version]:
        raise ValueError("Blood release and executable digest do not match")


SCRIPTS = Path(__file__).parent
HARNESS = ("testharness","test262","wdspec","aamtest")
BRIDGE = ("OK","ERROR","TIMEOUT","PRECONDITION_FAILED")
SUBTEST = ("PASS","FAIL","TIMEOUT","NOTRUN","PRECONDITION_FAILED")
EXTRA = {"SKIP","CRASH","ERROR","INTERNAL-ERROR","EXTERNAL-TIMEOUT"}
KNOWN = set(BRIDGE) | set(SUBTEST) | EXTRA
PYTEST = ("wdspec","aamtest")


def complete(status, pairs, kind):
    if kind in HARNESS:
        return status=="OK" and bool(pairs) and all(value=="PASS" for _,value in pairs)
    return status=="PASS"


def code(codes, value):
    if type(value) is not int or not 0<=value<len(codes):
        raise ValueError(f"Invalid reporter status {value}")
    return codes[value]


def direct(row,kind):
    name = row["id"]
    pairs = []
    if "notrun" in row:
        status = "NOTRUN"
    elif "error" in row:
        message = row["error"].lower()
        status = "TIMEOUT" if "timeout" in message or "timed out" in message else "ERROR"
    elif kind in HARNESS:
        status = code(BRIDGE,row["status"])
        pairs = [[name,code(SUBTEST,result)] for name,result in row["subtests"]]
        if len(pairs)!=row["total"] or sum(v=="PASS" for _,v in pairs)!=row["passed"]:
            raise ValueError("Different counts for "+name)
    else:
        status = "PASS" if row["pass"] else "FAIL"
    if row["pass"] is not complete(status,pairs,kind):
        raise ValueError("URL verdict mismatch "+name)
    return [name,status,pairs,bool(row.get("blank",False))]


def protocol(row):
    if not row["test"].startswith("/") or row.get("subsuite"):
        raise ValueError("Invalid upstream test path")
    return [row["test"][1:],row["status"],[[s["name"],s["status"]] for s in row["subtests"]],False]


def rows(path,kind,product,version):
    if kind in PYTEST:
        report = json.loads(path.read_bytes())
        info = report["run_info"]
        if info["product"]!=product or info["browser_version"]!=version:
            raise ValueError("Mismatched protocol report")
        if info.get("revision") not in (None,PIN,PIN[:10]):
            raise ValueError("Unexpected source revision in protocol report")
        for row in report["results"]:
            yield protocol(row)
    else:
        with path.open("rb") as stream:
            for line in stream:
                yield direct(json.loads(line),kind)


def inventory(lab):
    expected = json.loads((DEST/"reference.json").read_bytes())["selection_sha256"]
    if sha(lab/"list.json")!=expected:
        raise ValueError("Different dashboard selection")
    return expected,json.loads((lab/"list.json").read_bytes())["tests"]


def validate_meta(meta,kind,selection,binary,version,*,paths=(),prefix=""):
    if (meta["run"],meta["group"],meta["selection"],meta["binary"])!=(RUN,kind,selection,binary):
        raise ValueError(f"Mismatched {kind} identity")
    if tuple(meta.get("paths",()))!=tuple(paths) or meta.get("prefix","")!=prefix or meta.get("limit"):
        raise ValueError("Unexpected filter or sample in the result metadata")
    if kind in PYTEST:
        if meta["version"]!=version or meta["manifest"]!=json.loads((DEST/"reference.json").read_bytes())["files"]["manifest-retained"]:
            raise ValueError("Unexpected WebDriver manifest or version")
        files = {"runner":"product/run_product.sh","product":"product/crowser_product.py",
                 "entry":"product/start_product.py"}
    else:
        if meta["pin"]!=PIN:
            raise ValueError("Unexpected source revision")
        files = {"runner":"dashboard_print.py"} if kind=="print-reftest" else {
            "runner":"run.cjs","reporter":"dashboard_reporter.js"}
    for key,file in files.items():
        if meta[key]!=sha(SCRIPTS/file):
            raise ValueError(f"Runner or plugin changed since collection: {file}")


def collect(lab,output,label,product,version,binary,selection,tests,kind,check):
    source = lab/"results"
    prefix = f"{label}-{kind}"
    path = source/(prefix+(".report.json" if kind in PYTEST else ".jsonl"))
    meta = json.loads((source/(prefix+".meta.json")).read_bytes())
    validate_meta(meta,kind,selection,binary,version)
    expected = {t["id"] for t in tests if t["kind"]==kind}
    tally = Counter()
    statuses = Counter()
    subtests = Counter()
    digest = sha(path)
    # Keep the potentially millions of subtest names on disk. Fail on duplicate,
    # foreign or missing URL IDs. Do not replace failed attempts with retries.
    with tempfile.TemporaryDirectory(dir=output) as folder, closing(sqlite3.connect("")) as db:
        archive = Path(folder)/(kind+".jsonl.xz")
        db.execute("CREATE TABLE rows (id TEXT PRIMARY KEY, result BLOB) WITHOUT ROWID")
        for row in rows(path,kind,product,version):
            name,status,pairs,blank = row
            if name not in expected:
                raise ValueError("Foreign or duplicate URL "+name)
            expected.remove(name)
            if status not in KNOWN or any(not isinstance(k,str) or v not in KNOWN for k,v in pairs):
                raise ValueError("Unexpected result status on "+name)
            statuses[status] += 1
            subtests.update(v for _,v in pairs)
            tally.update(ids=1,complete=complete(status,pairs,kind),blank=blank,
                         reported=len(pairs),passed=sum(v=="PASS" for _,v in pairs),
                         repeated_names=len(pairs)-len(set(n for n,_ in pairs)))
            line = (json.dumps(row,separators=(",",":"))+"\n").encode("ascii")
            db.execute("INSERT INTO rows VALUES(?,?)",(name,zlib.compress(line,1)))
        if expected:
            raise ValueError((kind,len(expected),"missing IDs",sorted(expected)[:3]))
        if digest!=sha(path):
            raise ValueError("Input changed during collection")
        with lzma.open(archive,"wb",preset=3) as stream:
            for (data,) in db.execute("SELECT result FROM rows ORDER BY id"):
                stream.write(zlib.decompress(data))
        audit = dict(version=version,product=product,raw_sha256=digest,archive_sha256=sha(archive),
                     counts=tally,statuses=statuses,subtests=subtests,metadata=meta)
        desc = output/(kind+".json")
        dest = output/archive.name
        if check:
            if audit!=json.loads(desc.read_bytes()) or sha(dest)!=audit["archive_sha256"]:
                raise ValueError("Different local report")
        else:
            if dest.exists() or desc.exists():
                raise FileExistsError("Use --check or a clean output directory")
            archive.rename(dest)
            desc.write_text(json.dumps(audit,indent=2,sort_keys=True)+"\n",encoding="utf-8")
    print(kind,dict(tally),dict(statuses),flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--lab",type=Path,required=True)
    parser.add_argument("--product",choices=["blood","crowser"],required=True)
    parser.add_argument("--version",required=True)
    parser.add_argument("--binary",required=True,type=Path)
    parser.add_argument("--label",required=True)
    parser.add_argument("--groups",choices=KINDS,nargs="+",default=KINDS)
    parser.add_argument("--check",action="store_true")
    args = parser.parse_args()
    for item in (args.label,args.version):
        if not item or any(c not in "0123456789abcdefghijklmnopqrstuvwxyz.-_" for c in item) or ".." in item:
            parser.error("Invalid run name or version")
    digest = sha(args.binary)
    if args.product == "blood":
        verify_blood(args.version, digest)
    selection,tests = inventory(args.lab)
    output = args.lab/"normalized"/(args.product+"-"+args.version)
    output.mkdir(exist_ok=True,parents=True)
    for kind in args.groups:
        collect(args.lab,output,args.label,args.product,args.version,digest,selection,tests,kind,args.check)


if __name__=="__main__":
    main()

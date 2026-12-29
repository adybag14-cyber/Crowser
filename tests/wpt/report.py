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
    # WPT messages can contain literal Unicode line and paragraph separators.
    # JSONL is framed only by LF, unlike str.splitlines().
    for line in file.read_text(encoding="utf8").rstrip("\n").split("\n"):
        r=json.loads(line)
        key=r["id"]
        if key in records or key not in expected:
            raise ValueError(f"{file}: duplicate or unexpected id {key}")
        if type(r.get("pass")) is not bool or r.get("ms", -1) < 0:
            raise ValueError(f"{file}: missing result for {key}")
        if r["pass"] and "error" in r:
            raise ValueError(f"{file}: error on passing file {key}")
        if expected[key]["kind"]=="testharness":
            if "total" not in r:
                if r["pass"] or "error" not in r:
                    raise ValueError(f"{file}: missing harness data for {key}")
            else:
                if not 0 <= r["passed"] <= r["total"]:
                    raise ValueError(f"{file}: inconsistent subtest counts {key}")
                success = r["status"]==0 and r["total"]>0 and r["total"]==r["passed"]
                if success!=r["pass"]:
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
        message=row["error"].lower().split("\n",1)[0]
        # An unclassified process exit includes the CLI arguments, including
        # "--timeout". That argument is not evidence of a timeout.
        if message.startswith("command failed:"):
            return "error"
        if message.startswith(("page deadline exceeded","waiting for ","timeout waiting for renderer")):
            return "timeout"
        return "timeout" if ": timeout " in message and "ms exceeded" in message else "error"
    return "fail"


def main():
    p=argparse.ArgumentParser()
    p.add_argument("lab",type=Path)
    p.add_argument("--out",type=Path,default=Path("bench/wpt"))
    p.add_argument("--version",default="0.2.2",choices=["0.2.0","0.2.1","0.2.2","0.3.0-dev","0.3.0-dev.2","0.3.0-dev.3","0.3.0-dev.5","0.3.0-dev.7","0.3.0-dev.8","0.3.0-dev.9","0.3.0-dev.11","0.3.0-dev.12","0.3.0-dev.13","0.3.0-dev.17","0.3.0-dev.23","0.3.0-dev.26","0.3.0-dev.33","0.3.0-dev.40","0.3.0-dev.49","0.3.0-dev.56","0.3.0-dev.60","0.3.0-dev.65","0.3.0-dev.72","0.3.0-dev.79","0.3.0-dev.85","0.3.0-dev.90","0.3.0-dev.98","0.3.0-dev.106","0.3.0-dev.112","0.3.0-dev.116","0.3.0-dev.133","0.3.0-dev.135","0.3.0-rc.3","0.3.0-rc.6","0.3.0-rc.7","0.3.0","0.3.1-dev.1","0.3.1-dev.2","0.3.1-dev.3","0.3.1-dev.4","0.3.1-dev.5","0.3.1-dev.6","0.3.1-dev.7","0.3.1-dev.8","0.3.1-dev.9","0.3.1-dev.10","0.3.1-dev.11","0.3.1-dev.12","0.3.1-dev.13","0.3.1-dev.14","0.3.1-dev.16","0.3.1","blood-0.1.1"])
    p.add_argument("--prefix",default="rust",help="result name before -harness, -ref and -crash")
    p.add_argument("--binary",default="candidate",help="Crowser executable in the lab")
    p.add_argument("--secure-controls",action="store_true",
                   help="Use the complete verified-TLS Chromium control for every secure ID.")
    p.add_argument("--blood-secure-rerun",action="store_true",
                   help="Use the full Blood HTTPS functional rerun after the TLS readiness fix.")
    p.add_argument("--kinds",nargs="+",default=["testharness","reftest","crashtest"])
    args=p.parse_args()
    args.out.mkdir(exist_ok=True,parents=True)
    selection=args.lab/"list.json"
    suite=json.loads(selection.read_text())
    summary={"pin":suite["pin"],"selection_sha256":hashlib.sha256(selection.read_bytes()).hexdigest(),
             "platform":"Linux x86-64","chromium":"151.0.7922.108","groups":{}}
    revisions={"0.2.0":"628f68c3ec660c02a4d96867f5c1063e9676b1c0",
               "0.2.1":"3785830a95d19d1bd2a96d17263673b02374db8e","0.2.2":"fea22f6f1a186e6a2c2cc820e580769ad28c3801"}
    revisions["0.3.0-dev"]="d2237896a93223a2a0228c72c1d61ed55ebf7ea4"
    revisions["0.3.0-dev.2"]="e03185343db9d70cdb89e0c68b922cca243f1562"
    revisions["0.3.0-dev.3"]="aa66453307152c0e1f6c3ccbd703f9abcf0fd964"
    revisions["0.3.0-dev.5"]="ef8747c82e46d845f5b73dc4ae2469cd667ed449"
    revisions["0.3.0-dev.7"]="96ee92581e4f7afb1767de714f8ff1c06b007a10"
    revisions["0.3.0-dev.8"]="2b394c1489846bfe80eb74b8c4ed6f461bf531d1"
    revisions["0.3.0-dev.9"]="88013a96fd827efac8933c14d433e44c9b3a7a0d"
    revisions["0.3.0-dev.11"]="79dc2051a15ba1cdf163c63a038b592922aefd7b"
    revisions["0.3.0-dev.12"]="2b105b1e5372db86211e02e8f5233d8cd746ff71"
    revisions["0.3.0-dev.13"]="249d7d13734566ee1903757f4387c16452e15bcd"
    revisions["0.3.0-dev.17"]="00ca656d3c53e6422415840ce06ff9f7dd249023"
    revisions["0.3.0-dev.23"]="1a75c614c20c70c3d9a3e97da112e28346445b87"
    revisions["0.3.0-dev.26"]="b4357e7a2e72eab489812d8cf059ac856b00e359"
    revisions["0.3.0-dev.33"]="cb76b14c3d0dddabaa3bcd3ffff688bbf41c4b93"
    revisions["0.3.0-dev.40"]="384899b85345a7ba5a298ebe9ddbf43698afdb41"
    revisions["0.3.0-dev.49"]="b96558126bfaf7e64f4006589054b2c615036b88"
    revisions["0.3.0-dev.56"]="b2757cf4571f4fc762ce70de7c2277cfc5024413"
    revisions["0.3.0-dev.60"]="48c6d55075bd425e79eb4c63f5b5fce017d380ce"
    revisions["0.3.0-dev.65"]="ac3fca49743af8376e0be9ac7ef45d022605dfb5"
    revisions["0.3.0-dev.72"]="b0162853fca7ae47b377f24bb1d014d8a2e50474"
    revisions["0.3.0-dev.79"]="99d1992571c1c32c6c57a716f6a8b377a26e9191"
    revisions["0.3.0-dev.85"]="1454fd5562b2f59db004a16153786537a30304c4"
    revisions["0.3.0-dev.90"]="bf03ed4ca5a38320800690fa96918a6d863a79cd"
    revisions["0.3.0-dev.98"]="271616b3567493be330ff696061f1d0dfd363d48"
    revisions["0.3.0-dev.106"]="20209862123f37356b87bae744eefd6bbd28452a"
    revisions["0.3.0-dev.112"]="466a5c87b7b92b27f5c90d317d6f76623166106c"
    revisions["0.3.0-dev.116"]="a4e483af2fa46c23bf52056adf5a6089447031e4"
    revisions["0.3.0-dev.133"]="6a9031c665643c378cfff9d2bda211fd287bdaa8"
    revisions["0.3.0-dev.135"]="6942aa028377f062368e60b0ce3ef07164153718"
    revisions["0.3.0-rc.3"]="1b2e9c72f6b9f14d92b92ee7a99b377cfd1883f2"
    revisions["0.3.0-rc.6"]="314ab4847722882eabb709be438e658e47c6b4b7"
    revisions["0.3.0-rc.7"]="499fef596ccc2471b08ed729f6def36df9d3f3c0"
    revisions["0.3.0"]="4865f40ccf38f4ac743affdcefbc20fcd239fff4"
    revisions["0.3.1-dev.1"]="9e185b9880cf249c4477c7ccf9321449dfd32a10"
    revisions["0.3.1-dev.2"]="8808895d75f89f0866afb17219351da27ce1bf5b"
    revisions["0.3.1-dev.3"]="f6e25d58f27e095a257d00ab0ff3a45a90ebaea3"
    revisions["0.3.1-dev.4"]="7b3512d336907117d5782e874ed3ace5a041c0dd"
    revisions["0.3.1-dev.5"]="5620e95ec7f6efee9e9e1ae2c1f0125f2ef69679"
    revisions["0.3.1-dev.6"]="5eea85c3cc94599792392c09ea58fcc398dc42a1"
    revisions["0.3.1-dev.7"]="5672dbead84634157fccd5dd0947775f4a1d3683"
    revisions["0.3.1-dev.8"]="eac4a84277f2e574839f36035bb766eeb467ba44"
    revisions["0.3.1-dev.9"]="41641b3998806442c169d7b0473eac53f2009fa5"
    revisions["0.3.1-dev.10"]="7eb24d745fc8ec7e48fc2646123e404a7156a5dd"
    revisions["0.3.1-dev.11"]="2136b4e385aead52367ea9f5b9074a4951a675da"
    revisions["0.3.1-dev.12"]="d879a36eb24ea3b34825eb978fd04fa55f58dac6"
    revisions["0.3.1-dev.13"]="cbc81213e4fef841010e6808f54c09bc3d52db25"
    revisions["0.3.1-dev.14"]="cbda00563422ff6a59c33a42c85fd94b977975b6"
    revisions["0.3.1-dev.16"]="71e26cdd3c886f165eb8789c1d81e5cd51a29514"
    revisions["0.3.1"]="bd005ab2f24b6c761b5279341513ce72752b49a9"
    program="blood" if args.version=="blood-0.1.1" else "crowser"
    if args.blood_secure_rerun and program!="blood":
        p.error("The Blood HTTPS rerun only applies to Blood")
    summary["blood_secure_rerun"]=args.blood_secure_rerun
    summary["program"]=program
    summary["version"]=args.version
    if program=="crowser":
        summary["revision"]=revisions[args.version]
    else:
        summary["release"]="https://github.com/context-dot-dev/blood-browser/releases/tag/v0.1.1"
    for name,executable in [(program,args.binary),("chromium","chrome-headless-shell-linux64/chrome-headless-shell")]:
        summary[name+"_sha256"]=hashlib.sha256((args.lab/executable).read_bytes()).hexdigest()
    if program=="blood" and summary["blood_sha256"]!="6cd83be6e387386ed6bb9106ce8cf79604e10cb27baed76771a5b1b610de897b":
        raise ValueError("Expected the pinned Blood 0.1.1 release")
    summary["secure_control_repeated"]=args.secure_controls
    if summary["selection_sha256"]!="9ac5925cd03e29bd9a2d9a36b2e78a75360b97a9dcc43a2650419fbf07ded145":
        raise ValueError("Inventory differs from the pinned test selection")
    keys={"testharness":"harness","reftest":"ref","crashtest":"crash"}
    results=args.lab/"results"
    table=io.StringIO()
    writer=csv.writer(table,lineterminator="\n")
    writer.writerow(["kind","id","chromium",program,"chromium_passed","chromium_total",program+"_passed",program+"_total"])
    for kind in args.kinds:
        key=keys[kind]
        ids={r["id"]:r for r in suite["tests"] if r["kind"]==kind}
        a=load(results/f"chrome-{key}.jsonl",ids)
        if args.secure_controls and kind in ("testharness","reftest"):
            secure={k:v for k,v in ids.items() if v["scheme"]=="https"}
            a.update(load(results/f"verified-{key}.jsonl",secure))
        b=load(results/f"{args.prefix}-{key}.jsonl",ids)
        if args.blood_secure_rerun and kind=="testharness":
            secure={k:v for k,v in ids.items() if v["scheme"]=="https"}
            b.update(load(results/"blood-trusted.jsonl",secure))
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
                                "chromium_subtests":x.get("total",0),"crowser_subtests":y.get("total",0),
                                "chromium_passing_subtests":x.get("passed",0),"crowser_passing_subtests":y.get("passed",0),
                                "chromium_errors":int(status(x)=="error"),"crowser_errors":int(status(y)=="error")})
        summary["groups"][kind]={area:{key.replace("crowser",program):value for key,value in counts.items()}
                                 for area,counts in counters.items()}
        print(kind,summary["groups"][kind]["all"])
    (args.out/"per-file.csv.gz").write_bytes(gzip.compress(table.getvalue().encode(),mtime=0))
    (args.out/"summary.json").write_text(json.dumps(summary,sort_keys=True,indent=2)+"\n")


if __name__=="__main__":
    main()

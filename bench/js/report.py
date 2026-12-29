"""Verify the matched script workloads, application outputs and timing intervals."""
import argparse
from collections import Counter
import gzip
from hashlib import sha256
from itertools import permutations
import json
from pathlib import Path
import random
from statistics import median

ROOT=Path(__file__).resolve().parent
ENGINES=("crowser","blood","chrome")
JOBS=("mount","template","patch","query","events","layout","json","models","paint")
BASE="0.3.0"


def read(path):
    return json.loads(path.read_text(encoding="utf8"))


def digest(path):
    return sha256(path.read_bytes()).hexdigest()


def result_check(path):
    result=read(path)
    if set(result["sources"])!={"interactions","workloads","transport"}:
        raise ValueError("Missing workload source")
    for key,value in result["sources"].items():
        if digest(ROOT/(key+".mjs"))!=value:
            raise ValueError(f"Driver changed: {key}")
    if result["runs"]<24 or result["runs"]%6 or result["warmup"]!=3:
        raise ValueError("Use complete six-order blocks and three warmups")
    if set(map(tuple,result["orders"])) != set(permutations(ENGINES)) or len(result["orders"])!=6:
        raise ValueError("Unbalanced orders")
    if tuple(j["id"] for j in result["jobs"])!=JOBS:
        raise ValueError("Incorrect job list")
    for job in result["jobs"]:
        if len(job["samples"])!=result["runs"] or job["errors"]:
            raise ValueError("Cannot rank failed or incomplete case: "+job["id"])
        orders=Counter()
        for i,sample in enumerate(job["samples"]):
            values=sample["ns"]
            if set(values)!=set(ENGINES) or any(type(v) is not int or v<=0 for v in values.values()):
                raise ValueError("Bad timing measurements")
            if sample["seed"]!=1001+(i+3)*73:
                raise ValueError("Trial inputs changed")
            orders[tuple(values)]+=1
        if len(orders)!=6 or len(set(orders.values()))!=1:
            raise ValueError("Incorrect execution order")
    return result


def app_check(path,name,reference,sha):
    d=read(path)
    for field in ("source","manifests","locks","scripts"):
        if d[field]!=reference[field]:
            raise ValueError("Different app suite")
    if (d["browser"]!=name or d["identity"]["sha256"]!=sha
            or d["scripts"]!=[digest(ROOT/f)for f in ("transport.mjs","apps.mjs")]):
        raise ValueError("Application identity mismatch")
    ids=set()
    failures=[]
    if len(d["rows"])!=92 or len(reference["rows"])!=92:
        raise ValueError("Incomplete application set")
    for row,base in zip(d["rows"],reference["rows"]):
        if row["id"] in ids or any(row[k]!=base[k] for k in ("id","group","expected")):
            raise ValueError("Duplicate case or inconsistent expectations")
        ids.add(row["id"])
        passed=not row["errors"] and row["text"]==row["expected"]
        if row["pass"] is not passed:
            raise ValueError("Invalid app verdict")
        if not passed:
            failures.append(row["id"])
    if len(ids)-len(failures)!=d["passed"]:
        raise ValueError("Invalid application count")
    return d["passed"],failures


def interval(pairs):
    rng=random.Random(2499)
    def ratio(sample):
        a,b=zip(*sample)
        return median(b)/median(a)
    spread=sorted(ratio(rng.choices(pairs,k=len(pairs))) for _ in range(2000))
    lo,hi=spread[49],spread[1949]
    outcome="faster" if lo>1 else "slower" if hi<1 else "unclear"
    return outcome,f"{ratio(pairs):.3f} ({lo:.3f}–{hi:.3f})"


def test262(path,binary):
    data=json.loads(gzip.decompress(path.read_bytes()))
    if data["engine"]!=binary or data["driver"]!=digest(ROOT/"test262_scripts.py"):
        raise ValueError("Different script tests or executable")
    rows={(r[0],r[1]):r[2:] for r in data["rows"]}
    if len(rows)!=9409 or len(data["rows"])!=len(rows):
        raise ValueError("Different Test262 selection")
    return rows


def render(version):
    folder=ROOT/version
    initial=result_check(ROOT/BASE/"interactions.json")
    result=result_check(folder/"interactions.json")
    control=read(ROOT.parent/"dev"/"0.3.0-cdp-latency.json")
    orig=read(ROOT/BASE/"crowser-apps.json")
    for engine in ENGINES:
        if initial["browsers"][engine]["sha256"]!=control["browsers"][engine]["sha256"]:
            raise ValueError("Unexpected release binary")
        if engine!="crowser" and initial["browsers"][engine]!=result["browsers"][engine]:
            raise ValueError("Changed reference binary")
    if result["browsers"]["crowser"]["product"]!="Crowser/"+version:
        raise ValueError("Wrong Rust build")
    if any(initial[k]!=result[k]for k in ("sources","cpu","arch","node","platform","png")):
        raise ValueError("Different machine or driver")
    binary=result["browsers"]["crowser"]["sha256"]
    lines=[
        f"# Crowser {version} · JavaScript rendering", "",
        f"Linux x64 on {result['cpu']}, with {result['runs']} measured rounds per operation. "
        "The three browsers ran each input in balanced order. Lower median elapsed times are better.", "",
        "| Interaction | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |",
        "| --- | ---: | ---: | ---: | --- | --- |",
    ]
    tally=[Counter(),Counter()]
    comparison=[]
    for job,old in zip(result["jobs"],initial["jobs"]):
        if job["fixture"]!=old["fixture"] or job["title"]!=old["title"]:
            raise ValueError("The tested page changed")
        values=[[sample["ns"][key]for sample in job["samples"]]for key in ENGINES]
        medians=[median(v)/1e6 for v in values]
        details=[]
        for i in range(2):
            outcome,ratio=interval(list(zip(values[0],values[i+1])))
            tally[i][outcome]+=1
            details.append(f"{ratio} · {outcome}")
        lines.append("| "+" | ".join([job["title"],*(f"{n:.3f}"for n in medians),*details])+" |")
        release=median(s["ns"]["crowser"]for s in old["samples"])/1e6
        comparison.append(f"| {job['title']} | {release:.3f} | {medians[0]:.3f} | {release/medians[0]:.3f} |")
    lines.append("")
    for name,bucket in zip(("Blood","Chrome"),tally):
        lines += [f"Against {name}, Crowser was faster on {bucket['faster']} of 9 operations, slower on "
                  f"{bucket['slower']} and inconclusive on {bucket['unclear']}.",""]
    lines += ["The intervals use 2,000 paired bootstrap draws at 95%. Ratios above one favor Crowser. "
              "The verdict requires the entire interval to fall on one side of one. Browser order, raw "
              "samples and input hashes are in [interactions.json](interactions.json). See the [lab notes](../README.md) "
              "for the output checks. These measurements describe the specified local operations.", ""]
    if version!=BASE:
        lines+=["## Change since 0.3.0", "",
                "Separate trials on the same host. The ratio is the original release time divided by the new time. "
                "These rows are descriptive and are not paired across runs.", "",
                f"| Operation | 0.3.0 ms | {version} ms | Ratio |","| --- | ---: | ---: | ---: |", *comparison, ""]
    lines += ["## Application checks","", "| Product | Passed | Missed cases |","| --- | ---: | --- |"]
    for n,name in zip(ENGINES,("Crowser","Blood","Chrome")):
        source=folder if n=="crowser" else ROOT/BASE
        passed,failures=app_check(source/(n+"-apps.json"),n,orig,result["browsers"][n]["sha256"])
        rel="" if source==folder else "../"+BASE+"/"
        lines.append(f"| [{name}]({rel}{n}-apps.json) | {passed}/92 | "+(", ".join(failures) or "None")+" |")
    lines+=["","The scene case expects a WebGL-unavailable fallback. A system that provides a WebGL context "
            "can miss that expectation. This is not evidence that the fallback provides better graphics support.", ""]
    if (folder/"test262.json.gz").exists():
        prior=test262(ROOT/BASE/"test262.json.gz",initial["browsers"]["crowser"]["sha256"])
        current=test262(folder/"test262.json.gz",binary)
        if set(current)!=set(prior) or any((x[0]=="skip" or prior[k][0]=="skip") and x!=prior[k]for k,x in current.items()):
            raise ValueError("Test262 variant or skip mismatch")
        counts=Counter(r[0]for r in current.values())
        gains=sum(v[0]=="pass" and prior[k][0]!="pass"for k,v in current.items())
        lost=sum(v[0]!="pass" and prior[k][0]=="pass"for k,v in current.items())
        change=("" if version==BASE else
                f"Against 0.3.0, {gains} variants gained a pass and {lost} lost one. ")
        lines+=["## Selected Test262 script variants","",
                f"Passed {counts['pass']:,} of {len(current)-counts['skip']:,} executed variants, with {counts['skip']:,} skipped. "
                +change+"The [script-mode results](test262.json.gz) cover only these selected directories.", ""]
    lines.extend(["## Executable identities",""])
    for key,entry in result["browsers"].items():
        lines.append(f"- {key} · {entry['product']} · SHA-256 `{entry['sha256']}`")
    lines+=["","Blood advertises a Chrome product string over CDP. Its identity is checked against the SHA-256 "
            "of Blood Browser 0.1.1 before comparing results.",""]
    return "\n".join(lines)


if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("version")
    p.add_argument("--check",action="store_true")
    args=p.parse_args()
    text=render(args.version)
    out=ROOT/args.version/"README.md"
    if args.check:
        if out.read_text(encoding="utf8")!=text:
            raise ValueError("Published JavaScript rendering report differs")
    else:
        out.write_bytes(text.encode("utf8"))
    print("\n".join(text.splitlines()[:19]))

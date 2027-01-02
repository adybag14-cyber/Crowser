"""Generate and validate a two-build run of the same checked interaction fixtures."""
import argparse
from collections import Counter
import hashlib
import json
from pathlib import Path
from statistics import median
from report import ROOT, JOBS, result_check, digest, interval

SOURCE = "76aeed0be48818d459ff8fcee4fc07be609cac0de4b4d333ac44c23a2e3b4dff"
ORDERS = [["before","after"],["after","before"]]


def paired_driver():
    path = ROOT / "interactions.mjs"
    if digest(path) != SOURCE:
        raise ValueError("Inspect the changed interaction driver before generating a paired run")
    script = path.read_text(encoding="utf8")
    script = script.replace("binary,blood,shell,png,output","before,after,png,output")
    script = script.replace("const names=['crowser','blood','chrome'];","const names=['before','after'];")
    script = script.replace("const files={crowser:binary,blood,chrome:shell};","const files={before,after};")
    script = script.replace("runs%6===0","runs%4===0")
    orders, end = script.index("const orders="), script.index("const subset=")
    script = script[:orders] + "const orders=" + json.dumps(ORDERS) + ";\n" + script[end:]
    script = script.replace("1001+(r+warmup)*73+Number(start)","2657+(r+warmup)*97")
    script = script.replace("((r+6)%6+Math.floor(Math.max(r,0)/6))%6","(r+4+Math.floor(Math.max(r,0)/2))%2")
    script = script.replace("for(const name of order) {","sample.order=order;for(const name of order) {")
    script = script.replace("const result={runs,", "const result={driver:hash(readFileSync(new URL(import.meta.url))),runs,")
    return script.encode("utf8")


def render(before,after,additional=False):
    raw_name = f"paired-interactions-{before}.json" if additional else "paired-interactions.json"
    raw = json.loads((ROOT/after/raw_name).read_bytes())
    if raw["driver"] != hashlib.sha256(paired_driver()).hexdigest():
        raise ValueError("Paired driver changed")
    if raw["warmup"] != 3 or raw["runs"]<24 or raw["runs"]%4 or raw["orders"]!=ORDERS:
        raise ValueError("Wrong warmup, order or round count")
    if tuple(job["id"] for job in raw["jobs"]) != JOBS:
        raise ValueError("Missing interaction")
    for name, version in zip(("before","after"),(before,after)):
        path = ROOT / version / "interactions.json"
        if not path.is_file():
            path = path.parent / "current" / path.name
        main = result_check(path)
        if (main["browsers"]["crowser"] != raw["browsers"][name] or raw["browsers"][name]["product"]!="Crowser/"+version
                or any(raw[k] != main[k] for k in ("sources","node","cpu","platform","arch","png"))):
            raise ValueError("Executable, machine or inputs changed")
        for job,expected in zip(raw["jobs"],main["jobs"]):
            if job["errors"] or job["fixture"]!=expected["fixture"] or job["title"]!=expected["title"]:
                raise ValueError("Failed or changed job")
    count=raw["runs"]
    lines=[f"# Paired interaction timings for {before} and {after}","",
           f"Each operation used three warmups and {count} pairs. Both native binaries received the same inputs. "
           "Each four-round block starts with the older, newer, newer and older build in that order. "
           "The sequence differs from the three-browser trial. Every result uses the same row, geometry, value and pixel checks.", "",
           f"| Interaction | {before} ms | {after} ms | Ratio and result for {after} |", "| --- | ---: | ---: | --- |"]
    verdicts=Counter()
    for job in raw["jobs"]:
        samples=job["samples"]
        if len(samples)!=count:
            raise ValueError("Missing samples")
        for i,sample in enumerate(samples):
            if (sample["seed"]!=2657+(i+3)*97 or sample["order"]!=ORDERS[(i+i//2)%2]
                    or set(sample["ns"])!={"before","after"} or any(type(t) is not int or t<=0 for t in sample["ns"].values())):
                raise ValueError("Invalid paired sample or test order")
        pairs=[(s["ns"]["after"],s["ns"]["before"]) for s in samples]
        new,old=(median(values)/1e6 for values in zip(*pairs))
        verdict,ratio=interval(pairs)
        verdicts[verdict]+=1
        lines.append(f"| {job['title']} | {old:.3f} | {new:.3f} | {ratio} · {verdict} |")
    lines.extend(["",f"The newer build was faster on {verdicts['faster']} of 9 operations and slower on {verdicts['slower']}. "
                 f"The other {verdicts['unclear']} comparisons were inconclusive.","",
                 "The ratio divides the earlier build’s median by the newer build’s median. "
                 "The intervals use 2,000 paired bootstrap draws at 95%. "
                 "The results describe the workloads on this machine. Comparisons to Blood and Chrome use the separate "
                 "[three-browser run](README.md).","",
                 f"[Raw pairs]({raw_name}) · [Generator and checker](../paired_interactions.py) · [Fixtures](../workloads.mjs)",""])
    return "\n".join(lines)


if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--generate",type=Path)
    parser.add_argument("--before")
    parser.add_argument("--after")
    parser.add_argument("--check",action="store_true")
    parser.add_argument("--additional",action="store_true",help="Keep a second earlier-build comparison alongside the primary one")
    args=parser.parse_args()
    if args.generate:
        with args.generate.open("xb") as dest:
            dest.write(paired_driver())
    else:
        if not args.before or not args.after:
            parser.error("Provide both version names")
        if any(Path(v).name!=v or not v.startswith("0.") for v in (args.before,args.after)):
            parser.error("Use version names")
        name=f"PAIRED-{args.before}.md" if args.additional else "PAIRED-INTERACTIONS.md"
        output=ROOT/args.after/name
        text=render(args.before,args.after,args.additional)
        if args.check:
            if output.read_text(encoding="utf8")!=text:
                raise ValueError("Stale comparison")
        else:
            output.write_bytes(text.encode("utf8"))
        print(text.split("\n\n")[3])

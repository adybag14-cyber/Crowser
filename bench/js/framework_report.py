"""Recompute the application rendering tables from the timed and validated output."""
import argparse
from collections import Counter
from pathlib import Path
from statistics import median

from report import BASE, ENGINES, ROOT, digest, interval, read, result_check

FRAMEWORKS = ("react", "preact", "vue", "svelte")
OPERATIONS = ("load", "update", "move", "filter", "restore")


def load(version):
    root = ROOT / version
    data = read(root/"frameworks.json")
    checks = result_check(root/"interactions.json")
    if (data["driver"] != digest(ROOT/"frameworks.mjs")
            or data["transport"] != digest(ROOT/"transport.mjs")
            or data["manifest"]["generator"] != digest(ROOT/"build-frameworks.mjs")):
        raise ValueError("Inconsistent driver")
    for field in ("browsers", "orders", "cpu", "node", "platform"):
        if data[field] != checks[field]:
            raise ValueError("Inconsistent " + field)
    if tuple(s["id"] for s in data["scenarios"]) != FRAMEWORKS:
        raise ValueError("Unexpected frameworks")
    if data["runs"] < 12 or data["runs"]%6 or data["warmup"]!=1:
        raise ValueError("Expected complete blocks of six after one untimed round")
    for app in data["scenarios"]:
        if len(app["samples"]) != data["runs"]:
            raise ValueError("Incomplete trial")
        if not set(app["errors"]).issubset(ENGINES):
            raise ValueError("Unknown browser")
        for i,row in enumerate(app["samples"]):
            if row["seed"] != 111+(i+1)*71:
                raise ValueError("Different input sequence")
            planned = data["orders"][(i + i//6)%6]
            actual = [k for k in planned if k not in app["errors"] or app["errors"][k]["round"]>i]
            if list(row["ns"]) != actual:
                raise ValueError("Missing round or incorrect order")
            for times in row["ns"].values():
                if tuple(times) != OPERATIONS or any(type(v) is not int or v<=0 for v in times.values()):
                    raise ValueError("Incorrect operation or sample")
    return data


def render(version):
    data = load(version)
    baseline = load(BASE)
    if data["manifest"] != baseline["manifest"]:
        raise ValueError("Framework bundles changed")
    versions = {e["id"]:e["version"] for e in data["manifest"]["entries"]}
    totals = [Counter(), Counter()]
    lines = [f"# Framework rendering in Crowser {version}", "",
        "Each application renders 1,000 keyed records. The same row fields, order, active classes and "
        "geometry are checked after each change. Each number below is a median in milliseconds, including "
        "the local DevTools round trip. Lower is faster.", "",
        "| Framework | Task | 0.3.0 ms | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |",
        "| --- | --- | ---: | ---: | ---: | ---: | --- | --- |"]
    for old, app in zip(baseline["scenarios"],data["scenarios"]):
        name=app["id"]
        for op in OPERATIONS:
            row=[name+" "+versions[name],op]
            original=old["samples"]
            row.append("failed" if "crowser" in old["errors"] else
                       f"{median(r['ns']['crowser'][op] for r in original)/1e6:.2f}")
            times={}
            for browser in ENGINES:
                if browser in app["errors"]:
                    row.append("failed")
                    continue
                values=[r["ns"][browser][op] for r in app["samples"]]
                times[browser]=values
                row.append(f"{median(values)/1e6:.2f}")
            for i,browser in enumerate(("blood","chrome")):
                if "crowser" not in times or browser not in times:
                    row.append("unranked")
                    totals[i]["unranked"]+=1
                else:
                    outcome,ratio=interval(list(zip(times["crowser"],times[browser])))
                    totals[i][outcome]+=1
                    row.append(f"{ratio} · {outcome}")
            if version==BASE:
                row.pop(2)
            lines.append("| "+" | ".join(row)+" |")
    if version==BASE:
        lines[4]=lines[4].replace(" 0.3.0 ms |","")
        lines[5]=lines[5].replace(" ---: |","",1)
    lines.extend(["","| Reference | Crowser faster | Slower | Unclear | Unranked |",
                  "| --- | ---: | ---: | ---: | ---: |"])
    for label,c in zip(("Blood","Chrome"),totals):
        lines.append(f"| {label} | {c['faster']} | {c['slower']} | {c['unclear']} | {c['unranked']} |")
    lines.extend(["","## Method","",
        f"The trial used {data['runs']} measured rounds per framework after one warmup on {data['cpu']} "
        f"with Node {data['node']}. Each round has a new context, a navigation and four updates. "
        "The load includes local script transfer, execution, initial rendering and geometry. "
        "Each update measures a framework commit through synchronous geometry. Checks of all row data are outside "
        "the timer. The ratios divide the paired reference median by Crowser’s median. Their 95% intervals use "
        "2,000 paired bootstrap draws. A result is unranked if either browser failed validation for that application.",
        "", "The release column, when present, comes from the separate original run on the same machine. "
        "These cases test specific keyed lists with local production bundles. Results may differ for other routes and updates.",
        "", "[Raw samples, checks and bundle identities](frameworks.json) · [Lab setup](../README.md#framework-rendering) · "
        "[Driver](../frameworks.mjs) · [Report checker](../framework_report.py)", ""])
    return "\n".join(lines)


if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("version")
    p.add_argument("--check",action="store_true")
    args=p.parse_args()
    text=render(args.version)
    dest=ROOT/args.version/"FRAMEWORKS.md"
    if args.check:
        if dest.read_text(encoding="utf8")!=text:
            raise ValueError("Different framework report")
    else:
        dest.write_bytes(text.encode("utf8"))
    print("\n".join(text.splitlines()[26:30]))

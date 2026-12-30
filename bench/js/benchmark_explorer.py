"""Make a self-contained local comparison from verified performance samples."""
from argparse import ArgumentParser
from pathlib import Path
from statistics import median
import hashlib
import json
import re

import framework_goals
import paired_builds
import paired_interactions
from framework_report import OPERATIONS
from memory_report import LISTS, APPS
from report import ENGINES, ROOT, interval, read
from tree_memory import values


def checked_report(path, actual):
    if path.read_text(encoding="utf-8") != actual:
        raise ValueError(f"Report no longer matches its samples: {path}")


def times(left, right):
    if len(left)!=len(right) or not left or any(n<=0 for n in left+right):
        raise ValueError("Incomplete timings")
    result,ratio=interval(list(zip(left,right)))
    return {"verdict":result, "ratio":ratio, "new":median(left)/1e6, "other":median(right)/1e6}


def clock_row(group, title, main, pair):
    direct = {engine:times([r["crowser"] for r in main],[r[engine] for r in main])
              for engine in ENGINES[1:]}
    direct["previous"] = times([r["after"] for r in pair],[r["before"] for r in pair])
    return {"group":group,"title":title,"comparisons":direct,"trials":len(main)}


def additional_pairs(primary,version,current):
    checked_report(primary/f"PAIRED-FRAMEWORKS-{version}.md",paired_builds.render(version,current,True))
    checked_report(primary/f"PAIRED-{version}.md",paired_interactions.render(version,current,True))
    apps = read(primary/f"paired-frameworks-{version}.json")
    ops = read(primary/f"paired-interactions-{version}.json")
    result = {}
    for case in apps["scenarios"]:
        for op in OPERATIONS:
            ns = [s["ns"] for s in case["samples"]]
            result[case["id"],op] = times([r["after"][op] for r in ns],[r["before"][op] for r in ns])
    for job in ops["jobs"]:
        ns = [s["ns"] for s in job["samples"]]
        result["interaction",job["title"]] = times([r["after"] for r in ns],[r["before"] for r in ns])
    return result


def build(folder,previous,current,additional=None):
    versions = [previous,current] if additional is None else [previous,current,additional]
    if len(set(versions)) != len(versions):
        raise ValueError("Choose different builds for each comparison")
    for version in versions:
        if not re.fullmatch(r"\d+\.\d+\.\d+(?:-dev\.\d+)?",version):
            raise ValueError("Use a numeric Crowser release or development version")
    here = folder/("interactions-"+current)
    before = folder/("interactions-"+previous)
    primary = ROOT/current
    text,wins,goals=framework_goals.render(folder,previous,current)
    checked_report(here/"GOALS.md",text)
    checked_report(primary/"PAIRED.md",paired_builds.render(previous,current))
    checked_report(primary/"PAIRED-INTERACTIONS.md",paired_interactions.render(previous,current))
    old = framework_goals.verified(before.resolve())
    interactions,apps,scores,trees = framework_goals.verified(here.resolve())
    paired_apps = read(primary/"paired-frameworks.json")
    paired_ops = read(primary/"paired-interactions.json")
    rows=[]
    for case,pair in zip(apps["scenarios"],paired_apps["scenarios"]):
        if case["id"]!=pair["id"]:
            raise ValueError("Framework order differs")
        for op in OPERATIONS:
            main=[{k:v[op] for k,v in item["ns"].items()} for item in case["samples"]]
            a_b=[{k:v[op] for k,v in item["ns"].items()} for item in pair["samples"]]
            rows.append(clock_row(case["id"],op,main,a_b))
    for case,pair in zip(interactions["jobs"],paired_ops["jobs"]):
        if case["id"]!=pair["id"] or case["title"]!=pair["title"]:
            raise ValueError("Workload order differs")
        rows.append(clock_row("interaction",case["title"],
                              [s["ns"] for s in case["samples"]],
                              [s["ns"] for s in pair["samples"]]))
    memory=[]
    for task in LISTS+APPS:
        record={"task":task}
        for engine in (*ENGINES,"previous"):
            data=old[3]["crowser"] if engine=="previous" else trees[engine]
            records=[trial for trial in data["trials"] if trial["kind"]==task]
            if len(records)!=3:
                raise ValueError("Expected three process samples")
            processes,loaded,last,peak,closed,_,_=values(data,task)
            record[engine]={"processes":processes,"loaded":loaded,"last":last,"peak":peak,
                            "closed":closed,"anonymous":median(t["samples"][-1]["anon"] for t in records)/1024}
        memory.append(record)
    for name in ["framework","interaction"]:
        items=[r for r in rows if (r["group"]=="interaction")== (name=="interaction")]
        joint=sum(all(r["comparisons"][k]["verdict"]=="faster" for k in ENGINES[1:]) for r in items)
        if len(items)!=goals[name] or joint!=wins[name]:
            raise ValueError("Comparison disagrees with the verified scorecard")
    if (len(memory)!=goals["memory"] or
        sum(r["crowser"]["last"]<min(r[k]["last"] for k in ENGINES[1:]) for r in memory)!=wins["memory"]):
        raise ValueError("Memory score mismatch")
    data={"current":current,"previous":previous,"timings":rows,"memory":memory,
          "scores":scores,"cpu":interactions["cpu"],"ids":interactions["browsers"]}
    if additional:
        extra = additional_pairs(primary,additional,current)
        if set(extra) != {(r["group"],r["title"]) for r in rows} or len(extra)!=len(rows):
            raise ValueError("Additional run must match every measured operation")
        data["additional"] = additional
        for row in rows:
            row["comparisons"]["additional"] = extra[row["group"],row["title"]]
    payload=json.dumps(data,ensure_ascii=True,sort_keys=True,separators=(",",":")).replace("<","\\u003c")
    template=Path(__file__).with_suffix(".html").read_text(encoding="utf-8")
    if template.count("__RUN_DATA__")!=1:
        raise ValueError("Unexpected comparison template")
    return template.replace("__RUN_DATA__",payload).encode("utf-8")


if __name__=="__main__":
    parser=ArgumentParser(description=__doc__)
    parser.add_argument("folder",type=Path)
    parser.add_argument("previous")
    parser.add_argument("current")
    parser.add_argument("--check",action="store_true")
    parser.add_argument("--output",type=Path)
    parser.add_argument("--additional",help="Second earlier release with verified paired timings")
    args=parser.parse_args()
    report=build(args.folder,args.previous,args.current,args.additional)
    out=args.output or args.folder/("interactions-"+args.current)/"explorer.html"
    if args.check:
        if out.read_bytes()!=report:
            raise ValueError("Outdated dashboard")
    else:
        with out.open("xb") as f:
            f.write(report)
    print(args.current,hashlib.sha256(report).hexdigest())

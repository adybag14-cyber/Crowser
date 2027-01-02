"""Compare two Crowser builds with the existing keyed framework checks."""
import argparse
import hashlib
import json
from pathlib import Path
import statistics
from report import ROOT, digest, interval

DRIVER = "ade809ac143b35fdcdf1d17b17466b6d45d56db7640f6167096679b1b3b710f1"


def paired_driver():
    # Reuse the exact fixture, validation and timing boundaries. Only the
    # launch list, order and seeds change for this separate experiment.
    path = ROOT / "frameworks.mjs"
    if digest(path) != DRIVER:
        raise ValueError("Review the comparison against the updated framework driver")
    source = path.read_text(encoding="utf8")
    source = source.replace("binary,blood,shell,folder", "before,after,folder")
    source = source.replace("runs%6===0", "runs%2===0")
    source = source[:source.index("const agents=")] + (
        "const agents=['before','after'];\n"
        "const paths={before,after};\n"
        "const orders=[['before','after'],['after','before']];\n"
    ) + source[source.index("const subjects="):]
    source = source.replace("111+(r+1)*71","349+(r+1)*53")
    source = source.replace("(r+6+Math.max(0,Math.floor(r/6)))%6","(r+2)%2")
    return source.encode("utf8")


def render(before, after, additional=False):
    name = f"paired-frameworks-{before}.json" if additional else "paired-frameworks.json"
    data = json.loads((ROOT / after / name).read_bytes())
    if data["driver"] != hashlib.sha256(paired_driver()).hexdigest():
        raise ValueError("Different paired driver")
    if data["transport"] != digest(ROOT / "transport.mjs"):
        raise ValueError("Different CDP transport")
    if data["orders"] != [["before","after"],["after","before"]] or data["warmup"] != 1:
        raise ValueError("Different warmup or order")
    if data["runs"] < 12 or data["runs"] % 2:
        raise ValueError("Expected balanced rounds")
    for label, version in [("before",before),("after",after)]:
        folder = ROOT / version
        if not (folder / "frameworks.json").is_file():
            folder = folder / "current"
        other = json.loads((folder / "frameworks.json").read_bytes())
        if (other["driver"] != DRIVER or other["manifest"] != data["manifest"]
                or other["browsers"]["crowser"] != data["browsers"][label]
                or data["browsers"][label]["product"] != "Crowser/"+version):
            raise ValueError("Different source inputs or browser")
    names = [entry["id"] for entry in data["manifest"]["entries"]]
    if names != [s["id"] for s in data["scenarios"]] or len(set(names)) != 4:
        raise ValueError("Different applications")
    lines = [f"# Paired framework timings for {before} and {after}", "",
             f"One warmup and {data['runs']} measured rounds per framework, alternating which "
             "build ran first. Each pair used identical data in fresh contexts. The input "
             "sequence differs from the full three-browser comparison. Times are medians in "
             "milliseconds. The ratio is the older median divided by the newer median, "
             "with a 95% interval from 2,000 paired bootstrap samples. Ratios above 1 favor the newer build.", "",
             f"| Framework | Operation | {before} ms | {after} ms | Ratio and result for {after} |",
             "| --- | --- | ---: | ---: | --- |"]
    for scenario in data["scenarios"]:
        samples = scenario["samples"]
        if scenario["errors"] or [r["seed"] for r in samples] != [349+(i+1)*53 for i in range(data["runs"])]:
            raise ValueError("An error occurred or samples are missing")
        for op in ["load","update","move","filter","restore"]:
            pairs = [(s["ns"]["after"][op],s["ns"]["before"][op]) for s in samples]
            if any(type(x) is not int or x <= 0 for pair in pairs for x in pair):
                raise ValueError("Invalid duration")
            outcome, ratio = interval(pairs)
            new,old = (statistics.median(values)/1e6 for values in zip(*pairs))
            lines.append(f"| {scenario['id']} | {op} | {old:.2f} | {new:.2f} | {ratio} · {outcome} |")
    lines.extend(["", f"The trial ran on {data['cpu']} with {data['node']} on {data['platform']}. "
                  "These results compare specific workloads on this machine. "
                  f"[Samples]({name}) · [Generator](../paired_builds.py) · "
                  + ("[Three-browser study](FRAMEWORKS.md)" if (ROOT / after / "frameworks.json").is_file()
                   else "[Three-browser study](current/README.md)"), ""])
    return "\n".join(lines)


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--generate",type=Path)
    p.add_argument("--check",action="store_true")
    p.add_argument("--before")
    p.add_argument("--after")
    p.add_argument("--additional", action="store_true",
                   help="Keep a second earlier-build comparison alongside the primary one")
    args=p.parse_args()
    if args.generate:
        with args.generate.open("xb") as dest:
            dest.write(paired_driver())
    else:
        if not args.before or not args.after:
            p.error("Provide both version names")
        if any(Path(v).name != v or not v.startswith("0.") for v in (args.before, args.after)):
            p.error("Use version names")
        result=render(args.before,args.after,args.additional)
        name = f"PAIRED-FRAMEWORKS-{args.before}.md" if args.additional else "PAIRED.md"
        dest=ROOT/args.after/name
        if args.check:
            if result != dest.read_text(encoding="utf8"):
                raise ValueError("Stale paired report")
        else:
            dest.write_bytes(result.encode("utf8"))
        print("\n".join(line for line in result.splitlines() if "| update |" in line))

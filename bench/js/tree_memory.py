"""Run the checked memory workloads with a Linux process tree sampler."""
import argparse
from hashlib import sha256
from pathlib import Path
from statistics import median

from framework_report import load as frameworks
from memory_report import APPS, LISTS, validate
from report import ENGINES, ROOT, digest, read, result_check

SOURCE = "40fd3aafcf2c856110b0f14ac845cee6d3069c0fcf33c33a655ce981e4255023"


def generate():
    template = ROOT/"memory.mjs"
    if digest(template)!=SOURCE:
        raise ValueError("Review changes to the underlying measurements before generating the driver")
    source = template.read_text(encoding="utf8")
    source = source[source.index("import assert"):]
    source = source[:source.index("function memory(pid)")] + source[source.index("function expected("):]
    source = "import {sampler} from './process_tree.mjs';\n"+source
    source = source.replace("const [binary, bundles", "const [engine, binary, bundles")
    source = source.replace("launch('crowser', binary)", "launch(engine, binary)")
    source = source.replace("const read = () => memory(browser.pid);", "const read = sampler(browser.pid);")
    source = source.replace("const record = {utc:", """const record = {engine,
  sampler:hash(readFileSync(new URL('process_tree.mjs',import.meta.url))),
  driver:hash(readFileSync(new URL(import.meta.url))),utc:""")
    source = source.replace("'loaded',data.loaded.rss,'last',last.rss,'peak',last.peak,'after close',data.disposed.rss",
        "'processes',last.processes,'root RSS',last.rootRSS,'PSS',last.pss,'peak',last.peakPSS,'closed',data.disposed.pss")
    if "memory(browser.pid)" in source or "launch(engine, binary)" not in source or "sampler(browser.pid)" not in source:
        raise ValueError("Incomplete driver generation")
    return source.encode()


def validate_tree(folder,engine,interactions,apps):
    data=read(folder/(engine+"-tree.json"))
    if (data["sampler"]!=digest(ROOT/"process_tree.mjs") or data["driver"]!=sha256(generate()).hexdigest()
            or data["engine"]!=engine):
        raise ValueError("Mismatched process tree driver")
    validate(data,interactions,apps,engine)
    for trial in data["trials"]:
        peak=peak_pss=0
        for r in [trial["empty"], trial["loaded"], *trial["samples"], trial["navigated"], trial["disposed"]]:
            if any(type(r[k]) is not int for k in ("processes","pss","peakPSS","rootRSS","private")):
                raise ValueError("Noninteger process statistic")
            if not (0<r["rootRSS"]<=r["rss"] and 0<r["pss"]<=r["rss"] and 0<=r["private"]<=r["rss"] and r["processes"]>0):
                raise ValueError("Invalid process tree")
            peak=max(peak,r["rss"])
            peak_pss=max(peak_pss,r["pss"])
            if r["peak"]!=peak or r["peakPSS"]!=peak_pss:
                raise ValueError("Different observed peak")
    return data


def values(data,kind):
    trials=[trial for trial in data["trials"] if trial["kind"]==kind]
    last=[trial["samples"][-1] for trial in trials]
    fields=[("loaded","pss"),("last","pss"),("last","peakPSS"),("disposed","pss"),("last","rss"),("last","rootRSS")]
    return [median(s["processes"] for s in last)]+[
        median((trial["samples"][-1] if moment=="last" else trial[moment])[field] for trial in trials)/1024
        for moment,field in fields]


def render(folder):
    interactions=result_check(folder/"interactions.json")
    apps=frameworks(folder)
    if interactions["browsers"]["blood"]["sha256"]!="d524402e482037fadcc42c19e8c83285f8bb3b5443ee7105deafb7d771e08c08":
        raise ValueError("Unexpected Blood release")
    data={k:validate_tree(folder,k,interactions,apps) for k in ENGINES}
    lines=["# Browser process tree memory","",
           "Each figure is a median over three fresh processes, in MiB. Each browser performed the same 96 replacements of a 1,000-row list or eight cycles of four framework operations. The driver verified rows and geometry before sampling.","",
           "Proportional set size (PSS) apportions shared mappings across the processes that use them. The comparison includes the browser and its live descendants. "
           "The driver checks process identity and membership before and after reading Linux smaps_rollup. The fixture server and controller are outside the measured tree. "
           "The peak is the largest observed PSS through the last sample. Shorter spikes may occur between samples. Summed RSS can double-count shared pages. The root column shows why sampling a launcher alone can understate memory use.","",
           "| Task | Browser | Processes | Loaded PSS | Last PSS | Peak PSS | Closed PSS | Last RSS | Root RSS |",
           "| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |"]
    for kind in LISTS+APPS:
        for engine in ENGINES:
            processes,*samples=values(data[engine],kind)
            lines.append(f"| {kind} | {engine.title()} | {processes} | "+" | ".join(f"{v:.2f}" for v in samples)+" |")
    lines+=["","An idle local page loaded before the browser context closed. The closed sample followed 150 ms later. "
            "Collection and allocator behavior can vary across trials. These observations measure memory for these fixtures.",""]
    for engine in ENGINES:
        entry=data[engine]["browser"]
        lines.append(f"- [{engine.title()} samples]({engine}-tree.json) · SHA-256 \x60{entry['sha256']}\x60")
    return "\n".join(lines)+"\n"


if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    mode=p.add_mutually_exclusive_group(required=True)
    mode.add_argument("--generate",type=Path)
    mode.add_argument("--folder",type=Path)
    p.add_argument("--check",action="store_true")
    args=p.parse_args()
    if args.generate:
        args.generate.write_bytes(generate())
    else:
        target=args.folder/"PROCESS-MEMORY.md"
        body=render(args.folder.resolve())
        if args.check:
            if target.read_text(encoding="utf8")!=body:
                raise ValueError("Memory report differs")
        else:
            target.write_bytes(body.encode())
        print("\n".join(line for line in body.splitlines() if line.startswith("| mount") or line.startswith("| template")))

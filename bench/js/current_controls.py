"""Verify independent local trials against pinned Blood releases."""
from argparse import ArgumentParser
from collections import Counter
from pathlib import Path
from statistics import median

from framework_report import OPERATIONS, load as load_frameworks
from report import BASE, ENGINES, ROOT, app_check, interval, read, result_check

CONTROL = "d524402e482037fadcc42c19e8c83285f8bb3b5443ee7105deafb7d771e08c08"


CONTROLS = {CONTROL: "0.1.12",
            "54abd7f0cb42145f693a6f00c7dc41aefec8b1a920459214084040d1412be7ef": "0.1.14"}


def control_version(browsers):
    version = CONTROLS.get(browsers["blood"]["sha256"])
    if version is None:
        raise ValueError("Unexpected Blood executable")
    return version


def scores(name, sets):
    tally = {k:Counter() for k in ENGINES[1:]}
    lines = [f"## {name}", "",
             "| Task | Crowser ms | Blood ms | Chrome ms | Blood / Crowser | Chrome / Crowser |",
             "| --- | ---: | ---: | ---: | --- | --- |"]
    for title, samples in sets:
        values = [f"{median(samples[k])/1e6:.3f}" if k in samples else "failed" for k in ENGINES]
        for engine in ENGINES[1:]:
            if engine not in samples or "crowser" not in samples:
                values.append("unranked")
                tally[engine]["unranked"] += 1
                continue
            outcome,ratio = interval(list(zip(samples["crowser"],samples[engine])))
            values.append(f"{ratio} · {outcome}")
            tally[engine][outcome] += 1
        lines.append("| "+" | ".join([title,*values])+" |")
    lines += ["","| Control | Crowser faster | Slower | Inconclusive | Unranked |",
              "| --- | ---: | ---: | ---: | ---: |"]
    for engine,t in tally.items():
        lines.append(f"| {engine.title()} | {t['faster']} | {t['slower']} | {t['unclear']} | {t['unranked']} |")
    return lines+[""]


def framework_totals(frameworks):
    lines = ["## Measured time by framework", "",
             "We added the durations within each round and took the median of those totals. "
             "The first table covers load, update, move, filter and restore. The second omits the initial load. "
             "Both exclude validation, setup and resets. Each interval resamples paired rounds. "
             "These summaries use the same 20 operations as the detailed results below.", ""]
    for name, ops in [("All five operations", OPERATIONS), ("After load", OPERATIONS[1:])]:
        totals = []
        for app in frameworks["scenarios"]:
            totals.append((app["id"].title(), {
                engine: [sum(row["ns"][engine][op] for op in ops) for row in app["samples"]]
                for engine in ENGINES if engine not in app["errors"]
            }))
        result = scores(name, totals)
        result[0] = "### " + name
        lines.extend(result[:len(totals)+5])
    return lines


def render(folder,version):
    comparisons = result_check(folder/"interactions.json")
    frameworks = load_frameworks(folder)
    identities = comparisons["browsers"]
    blood = control_version(identities)
    # New trials use the original fixtures and Chrome binary directly,
    # without a separate run against the first Blood release.
    reference = version if blood == "0.1.12" else BASE
    previous = result_check(ROOT/reference/"interactions.json")
    ref = load_frameworks(reference)
    if (comparisons["runs"] != 48 or frameworks["runs"] != 12
            or identities["crowser"]["product"]!="Crowser/"+version
            or ref["manifest"]!=frameworks["manifest"]):
        raise ValueError("Different control, workload or trial count")
    for key in (("crowser","chrome") if reference == version else ("chrome",)):
        if identities[key]!=previous["browsers"][key]:
            raise ValueError(f"Changed {key} executable")
    interactions = []
    for old,new in zip(previous["jobs"],comparisons["jobs"]):
        if (old["fixture"],old["title"]) != (new["fixture"],new["title"]):
            raise ValueError("Interaction fixture changed")
        interactions.append((new["title"],{k:[s["ns"][k] for s in new["samples"]] for k in ENGINES}))
    steps = []
    for app in frameworks["scenarios"]:
        for op in OPERATIONS:
            steps.append((app["id"]+" "+op,{k:[s["ns"][k][op] for s in app["samples"]]
                         for k in ENGINES if k not in app["errors"]}))
    lines=[f"# Crowser {version} with Blood {blood} and Chrome 151","",
           "These timings use isolated Linux processes and the same local fixtures. Chrome is the local headless shell. "
           "The public Chrome 159 WPT report has no timing role. Ratios above 1 favor Crowser. "
           "The verdict requires the full paired 95% bootstrap interval to lie on one side of 1.",""]
    if folder.name == "linux-musl-x64":
        build = read(ROOT.parent / "dev" / (version + "-downloads.json"))[folder.name]
        if (build["binary_sha256"] != identities["crowser"]["sha256"]
                or build["version"] != version or build["platform"] != folder.name):
            raise ValueError("Unexpected Linux musl download")
        native = result_check(ROOT / version / "current" / "interactions.json")
        if any(identities[e] != native["browsers"][e] for e in ("blood", "chrome")):
            raise ValueError("Different comparison binaries")
        if any(comparisons[k] != native[k] for k in ("cpu", "node", "platform", "sources", "png", "arch")):
            raise ValueError("Unexpected machine or fixtures")
        lines[0] += " · Linux musl x64 download"
        lines[2:2] = [
            f"This trial used the executable from the [portable archive](https://github.com/adybag14-cyber/Crowser/releases/download/v{version}/crowser-{version}-linux-musl-x64.tar.gz). "
            f"The executable digest matches the [build record](../../../dev/{version}-downloads.json). "
            "The [native CPU build](../current/README.md) ran separately on the same machine.", ""]
    lines+=scores("48 rounds per interaction",interactions)
    if blood == "0.1.14":
        lines += framework_totals(frameworks)
    lines+=scores("12 rounds per framework",steps)
    if (folder/"PROCESS-MEMORY.md").is_file():
        lines += ["[Process tree memory](PROCESS-MEMORY.md) compares the browser and its live descendants.",""]
    if (folder/"blood-apps.json").is_file():
        lines+=["## Application correctness",""]
        for product in ENGINES:
            count,_=app_check(folder/(product+"-apps.json"),product,read(ROOT/BASE/"crowser-apps.json"),
                              identities[product]["sha256"])
            lines.append(f"- {product.title()} passed {count}/92")
        lines += [""]
    lines += ["## Executable identities",""]
    lines += [f"- {k} · SHA-256 \x60{v['sha256']}\x60" for k,v in identities.items()]
    return "\n".join(lines)+"\n"


if __name__=="__main__":
    p=ArgumentParser(description=__doc__)
    p.add_argument("version")
    p.add_argument("folder",type=Path)
    p.add_argument("--check",action="store_true")
    args=p.parse_args()
    folder=args.folder.resolve()
    content=render(folder,args.version)
    dest=folder/"README.md"
    if args.check:
        if dest.read_text(encoding="utf8")!=content:
            raise ValueError("Changed local trial")
    else:
        dest.write_bytes(content.encode())
    print("\n".join(line for line in content.splitlines() if line.startswith(("| Blood |","| Chrome |"))))

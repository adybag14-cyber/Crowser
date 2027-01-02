"""Summarize verified native trials for the current and previous Crowser builds."""
import argparse
from collections import Counter
from pathlib import Path
from statistics import median

from current_controls import control_version
from framework_goals import rows, verified
from framework_report import FRAMEWORKS, OPERATIONS
from memory_pair import verified as paired_memory
from memory_report import LISTS, APPS
import paired_builds
import paired_interactions
from report import ENGINES, ROOT, interval, read
from tree_memory import values


def write_row_table(data, wanted, versions):
    counts = {k: Counter() for k in ENGINES[1:]}
    lines = ["| Task | " + " | ".join(versions) + " | vs Blood | vs Chrome |",
             "| --- | ---: | ---: | ---: | --- | --- |"]
    for name, task, times, verdicts in data:
        if name not in wanted:
            continue
        for engine, outcome in verdicts.items():
            counts[engine][outcome] += 1
            counts[engine]["median"] += times["crowser"] < times[engine]
        label = task if name == "interaction" else name.title() + " " + task
        lines.append("| " + label + " | " + " | ".join(f"{times[k]:.3f}" for k in ENGINES)
                     + f" | {verdicts['blood']} | {verdicts['chrome']} |")
    lines.extend(["", "| Reference | Lower Crowser median | Faster | Slower | Inconclusive |",
                  "| --- | ---: | ---: | ---: | ---: |"])
    for key, count in counts.items():
        lines.append(f"| {key.title()} | {count['median']} | {count['faster']} | {count['slower']} | {count['unclear']} |")
    return lines + [""]


def render(before, version):
    folder = ROOT / version
    current = verified((folder / "current").resolve())
    observations = list(rows(current))
    identities = current[0]["browsers"]
    blood = control_version(identities)
    old = paired_memory(before)
    new = paired_memory(version)
    labels = ["Crowser " + version, "Blood " + blood, identities["chrome"]["product"].split("/")[0]
              + " " + identities["chrome"]["product"].split("/")[1].split(".")[0]]
    for checker, path in [(paired_builds, "PAIRED.md"), (paired_interactions, "PAIRED-INTERACTIONS.md")]:
        if checker.render(before, version) != (folder / path).read_text(encoding="utf8"):
            raise ValueError("Different release pair for " + path)
    frameworks = read(folder / "paired-frameworks.json")
    interactions = read(folder / "paired-interactions.json")
    lines = [f"# Crowser {version} rendering measurements", "",
             f"All three browsers ran on Linux x64 with the same {current[0]['cpu']}. "
             "These are local measurements with native CPU targeting for Crowser. "
             "The public Chrome 159 WPT run supplies the standards reference only. The portable builds target more CPUs.", "",
             "[Interactive viewer](explorer.html) · [Collection budget study](TUNING.md) · "
             "[Timing intervals](current/README.md) · [Process memory](current/PROCESS-MEMORY.md) · "
             "[Linux musl x64 package](linux-musl-x64/README.md)", "",
             "## Change from " + before, "",
             "Direct release pairs alternate execution order. The totals sum five operation medians in milliseconds. "
             "They are descriptive and use a separate seed sequence from the three-browser trials.", "",
             "| Framework | " + before + " | " + version + " | Change | Faster | Slower | Inconclusive |",
             "| --- | ---: | ---: | ---: | ---: | ---: | ---: |"]
    for case in frameworks["scenarios"]:
        totals = [sum(median(s["ns"][label][op] for s in case["samples"]) / 1e6
                      for op in OPERATIONS) for label in ("before", "after")]
        c = Counter(interval([(s["ns"]["after"][op], s["ns"]["before"][op])
                              for s in case["samples"]])[0] for op in OPERATIONS)
        a, b = totals
        lines.append(f"| {case['id'].title()} | {a:.2f} | {b:.2f} | {(b/a-1)*100:+.1f}% | "
                     f"{c['faster']} | {c['slower']} | {c['unclear']} |")
    c = Counter(interval([(s["ns"]["after"], s["ns"]["before"]) for s in j["samples"]])[0]
                for j in interactions["jobs"])
    lines.extend(["", f"Of nine other interactions, {c['faster']} were faster, {c['slower']} slower "
                  f"and {c['unclear']} inconclusive.", "",
                  f"[All direct framework pairs](PAIRED.md) · [Other direct pairs](PAIRED-INTERACTIONS.md) · "
                  f"[Earlier three-browser trial](../{before}/current/README.md)", "",
                  "## Three-browser measurements", "",
                  "Times are medians in milliseconds, including protocol communication. "
                  "Faster and slower refer to Crowser. A verdict requires a 95% paired bootstrap interval "
                  "entirely on one side of equality. A lower median alone can be inconclusive. "
                  "Each result stands on its own. There is no correction for multiple comparisons.", "",
                  "### Frameworks", "",
                  "Each of the 12 balanced rounds loads a production bundle in a fresh browser context. "
                  "The runner verifies every field and the geometry of the 1,000-row list. "
                  "It also verifies the remaining rows after filtering. "
                  "[Raw samples](current/frameworks.json) · [Driver](../frameworks.mjs)", ""])
    lines += write_row_table(observations, FRAMEWORKS, labels)
    lines += ["### Other interactions", "",
              "Each case uses 48 balanced rounds after three warmups. "
              "[Raw samples](current/interactions.json) · [Driver](../interactions.mjs)", ""]
    lines += write_row_table(observations, ("interaction",), labels)
    lines += ["## Application checks", ""]
    for name, title in zip(ENGINES, labels):
        lines.append(f"- [{title}](current/{name}-apps.json) passed {current[2][name]}/92.")
    lines += ["", "The scene fixture expects a WebGL fallback message. A browser providing WebGL can miss this expectation.", "",
              "## Process memory", "",
              "Median final proportional set size in MiB over three fresh browser process trees per workload. "
              "The release comparison uses the same longer server keep-alive for both Crowser versions. "
              "The last three columns use the original server settings. "
              "Lower values mean less resident memory after accounting for shared mappings.", "",
              "| Task | " + before + " paired | " + version + " paired | Change | " + " | ".join(labels) + " |",
              "| --- | ---: | ---: | ---: | ---: | ---: | ---: |"]
    for name in LISTS + APPS:
        a, b = (values(d, name)[2] for d in (old, new))
        lines.append(f"| {name.title()} | {a:.2f} | {b:.2f} | {(b/a-1)*100:+.1f}% | "
                     + " | ".join(f"{values(current[3][k],name)[2]:.2f}" for k in ENGINES) + " |")
    lines += ["", "[Load, peak and close samples](current/PROCESS-MEMORY.md) · [Matched release memory](MEMORY.md) · "
              "[All timing intervals and hashes](current/README.md) · [CLI and HTTP](../../dev/" + version + "-cli-http.md)", ""]
    return "\n".join(lines)


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("before")
    p.add_argument("version")
    p.add_argument("--check", action="store_true")
    args = p.parse_args()
    if any(Path(v).name != v or not v.startswith("0.") for v in (args.before, args.version)):
        p.error("Expected version labels")
    path = ROOT / args.version / "README.md"
    text = render(args.before, args.version)
    if args.check:
        if path.read_text(encoding="utf8") != text:
            raise ValueError("Rendering summary differs")
    else:
        path.write_bytes(text.encode())
    print("\n".join(row for row in text.splitlines() if row.startswith(("| Blood |", "| Chrome |"))))

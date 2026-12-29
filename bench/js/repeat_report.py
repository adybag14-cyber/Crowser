"""Check the second three-browser trial and keep both verdicts."""
import argparse
from collections import Counter
from statistics import median

from report import ENGINES, ROOT, interval, result_check


def render(version):
    path = ROOT / version
    first = result_check(path / "interactions.json")
    repeat = result_check(path / "repeat-interactions.json")
    if (first["runs"], repeat["runs"]) != (24, 48) or first["utc"] >= repeat["utc"]:
        raise ValueError("Wrong sample sizes or trial order")
    for field in ("sources", "png", "cpu", "node", "arch", "platform", "orders", "browsers"):
        if first[field] != repeat[field]:
            raise ValueError("Changed " + field)
    if repeat["browsers"]["crowser"]["product"] != "Crowser/" + version:
        raise ValueError("Unexpected version")
    lines = [f"# Second interaction trial for Crowser {version}", "",
             "Each browser repeated the nine interactions over 48 measured rounds after three warmups. "
             "The full sequence starts again at the original input. Both trials balance browser order "
             "and check each result. The [24-round primary trial](README.md) keeps its original scores.", "",
             "Medians below are milliseconds from the second run. Each ratio divides the reference median "
             "by Crowser’s median. Above one favors Crowser. The paired 95% intervals use 2,000 bootstrap draws.", "",
             "| Interaction | Crowser | Blood | Chrome | Blood / Crowser | Chrome / Crowser |",
             "| --- | ---: | ---: | ---: | --- | --- |"]
    verdicts = {k: [] for k in ("blood", "chrome")}
    for previous, job in zip(first["jobs"], repeat["jobs"]):
        if any(job[f] != previous[f] for f in ("id", "fixture", "title")):
            raise ValueError("Different fixture")
        if [s["seed"] for s in previous["samples"]] != [s["seed"] for s in job["samples"][:24]]:
            raise ValueError("Different inputs")
        fields = [job["title"]]
        for name in ENGINES:
            fields.append(f"{median(s['ns'][name] for s in job['samples'])/1e6:.3f}")
        for ref in verdicts:
            def compare(trial):
                return interval([(s["ns"]["crowser"], s["ns"][ref]) for s in trial["samples"]])
            earlier, _ = compare(previous)
            now, ratio = compare(job)
            verdicts[ref].append((job["title"], earlier, now))
            fields.append(f"{ratio} · {now}")
        lines.append("| " + " | ".join(fields) + " |")
    lines.extend(["", "## Both trials", "",
                  "| Reference | Rounds | Crowser faster | Slower | Inconclusive |",
                  "| --- | ---: | ---: | ---: | ---: |"])
    for ref, items in verdicts.items():
        for n, k in [(24, 1), (48, 2)]:
            c = Counter(item[k] for item in items)
            lines.append(f"| {ref.title()} | {n} | {c['faster']} | {c['slower']} | {c['unclear']} |")
    lines.append("")
    for ref, items in verdicts.items():
        confirmed = [title for title, a, b in items if a == b == "faster"]
        if confirmed:
            lines.append(f"Crowser was faster than {ref.title()} in both trials on the following interactions.")
            lines.extend(["", *["- " + title for title in confirmed]])
        else:
            lines.append(f"No interaction had a Crowser advantage over {ref.title()} in both trials.")
        lines.append("")
    lines.extend(["The two runs share one host and test inputs. No samples were pooled. "
                  "An inconclusive interval cannot establish equal speed. "
                  "[Raw repeat](repeat-interactions.json) · [Lab method](../README.md)", ""])
    return "\n".join(lines)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("version")
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    content = render(args.version)
    out = ROOT / args.version / "REPEAT.md"
    if args.check:
        if out.read_text(encoding="utf8") != content:
            raise SystemExit("Repeat report differs")
    else:
        out.write_bytes(content.encode("utf8"))
    print(content, end="")


if __name__ == "__main__":
    main()

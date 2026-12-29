"""Check and combine overlapping Test262 script groups without counting variants twice."""
import argparse
from collections import Counter
import gzip
import hashlib
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parent
BASE = "0.3.0"
SUITE = "3bdf15a6e251c469fea90cc613486b84272785a7"
SETS = {"test262": 9409, "language-262": 3644, "records-262": 6234}


def variants(version):
    folder = ROOT / version
    browser = json.loads((folder / "interactions.json").read_bytes())["browsers"]["crowser"]
    if browser["product"] != "Crowser/" + version:
        raise ValueError("Unexpected browser version")
    driver = hashlib.sha256((ROOT / "test262_scripts.py").read_bytes()).hexdigest()
    combined = {}
    for name, count in SETS.items():
        with gzip.open(folder / (name + ".json.gz")) as stream:
            raw = json.load(stream)
        if raw["driver"] != driver or raw["suite"] != SUITE or raw["engine"] != browser["sha256"]:
            raise ValueError("Unexpected Test262 revision, script driver or browser")
        seen = set()
        for path, mode, status, *details in raw["rows"]:
            key = path, mode
            if mode not in ("strict", "sloppy") or key in seen:
                raise ValueError("Duplicate or invalid variant")
            seen.add(key)
            if key in combined and not path.startswith("built-ins/Proxy/set/"):
                raise ValueError("Unexpected overlap between groups")
            if combined.setdefault(key, status) != status:
                raise ValueError(f"Inconsistent repeated variant {key}")
        if len(seen) != count:
            raise ValueError("Different selection")
    if len(combined) != 19233:
        raise ValueError("Wrong number of distinct variants")
    return combined


def render(version):
    reference = variants(BASE)
    current = variants(version)
    if reference.keys() != current.keys():
        raise ValueError("Test coverage changed")
    if any((reference[key] == "skip") != (value == "skip") for key, value in current.items()):
        raise ValueError("Exclusion set changed")
    gains = [k for k, value in current.items() if value == "pass" and reference[k] != value]
    losses = [k for k, value in current.items() if value != "pass" and reference[k] == "pass"]
    totals = Counter(current.values())
    passed = totals["pass"]
    summary = (
        f"**{passed:,} of {len(current) - totals['skip']:,} executed variants passed.** "
        f"The runner excluded {totals['skip']:,} other variants."
    )
    if version != BASE:
        summary += (f" Compared with [0.3.0](../0.3.0/TEST262.md), {len(gains):,} gained a pass "
                    f"and {len(losses):,} lost one.")
    lines = [f"# Selected Test262 scripts in Crowser {version}", "", summary, ""]
    if version == BASE:
        lines.extend(["| Outcome | Baseline |", "| --- | ---: |"])
        lines.extend(f"| {s} | {totals[s]:,} |" for s in sorted(totals))
    else:
        lines.extend(["| Outcome | 0.3.0 | " + version + " |", "| --- | ---: | ---: |"])
        older = Counter(reference.values())
        lines.extend(f"| {label} | {older[label]:,} | {totals[label]:,} |" for label in sorted(older.keys() | totals.keys()))
        lines.extend([
            "", "## Changed passes", "",
            "| File | Mode | 0.3.0 | " + version + " |", "| --- | --- | --- | --- |",
        ])
        for path, mode in sorted(gains + losses):
            lines.append(f"| `{path}` | {mode} | {reference[path, mode]} | {current[path, mode]} |")
        if not gains and not losses:
            lines.append("| None | | | |")
    lines.extend([
        "", "## Coverage", "",
        f"The [Test262 revision](https://github.com/tc39/test262/tree/{SUITE}) is the same for each build. "
        "The [script runner](../test262_scripts.py) launches a separate process for each executed variant. "
        "It loads a classic script harness and invokes the test by indirect evaluation. "
        "This limited selection cannot establish full JavaScript or Web Platform Tests conformance.", "",
        "Each file and execution mode counts once. The 54 Proxy set variants in both extra groups "
        "must agree. An exception, process failure or timeout remains in the denominator. "
        "The [setup instructions](../README.md) explain exclusions and reproduction.", "",
        "[Arrays, iterators and JSON](test262.json.gz) · [Functions and proxies](language-262.json.gz) · "
        "[Object literals and descriptors](records-262.json.gz) · [Report checker](../test262_report.py)", "",
    ])
    return "\n".join(lines)


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("version")
    p.add_argument("--check", action="store_true")
    args = p.parse_args()
    text = render(args.version)
    output = ROOT / args.version / "TEST262.md"
    if args.check:
        if output.read_text(encoding="utf8") != text:
            raise ValueError("Stale report")
    else:
        output.write_bytes(text.encode("utf8"))
    print(text.splitlines()[2])
